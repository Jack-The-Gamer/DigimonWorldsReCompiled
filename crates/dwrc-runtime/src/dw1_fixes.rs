//! DW1 Bug Fixes (Settings → Emulation, on by default): fixes for bugs in
//! Digimon World's own code, written into RAM as memory patches.
//!
//! **Giromon's jukebox crash** (Digimon World (USA), SLUS-01032). The
//! jukebox list in the File City restaurant (`calculateMusicMenuStrings`)
//! pads each song title to 12 columns with `padWithSpaces(out, 12, len)`,
//! which writes full-width spaces `while (pad != 0)` with
//! `pad = 12 - len / 2`. Ten English titles are longer than 25 characters:
//! `pad` starts negative and the loop writes spaces over all of RAM until
//! the game crashes, as soon as one of them scrolls into view (from the File
//! City themes the list opens on: three presses down or seven up). The fix:
//!
//! * `padWithSpaces` (0x800FF51C) is rewritten in its own 16 words to pad
//!   while `pad > 0` and, when `pad < 0`, to step back over the overflow, so a
//!   title that doesn't fit is cut at the column. Every title that fits comes
//!   out byte for byte as before. Its other callers (Mojyamon's trade list,
//!   the naming screen) only ever pass names that fit.
//! * The ten long titles get shorter names, written over the old ones in
//!   place (each is shorter), so the pointer table `BGM_TRACK_NAMES`
//!   (0x8012FEC8) is unchanged. None has an apostrophe: the list's font draws
//!   `'` (and full-width ’) as a triangle, as in the game's own
//!   "Partner's Entrance Theme".
//!
//! Japan (SLPS-01797) has the same loop, but its titles all fit 12 columns;
//! Europe (SLES-02914) guards the loop and its titles fit its 18 columns.
//!
//! The patches are written every frame while the USA executable is in RAM
//! (the first two entries of `BGM_TRACK_NAMES` hold their shipped values),
//! through the same per-frame patch list as the mods' `[[patch]]`
//! (`ModRuntime::patches`), so they also come back after a reset or after
//! loading a state made without them. Addresses from dw_decomp's `us`
//! symbols; the executable matches it byte for byte.

use dwrc_disc::PsxExe;
use dwrc_mods::patches::MemoryPatch;

const SERIAL: &str = "SLUS-01032";

/// `BGM_TRACK_NAMES`: 63 pointers to the jukebox's titles (index = the
/// list's "No." - 1).
const TITLE_TABLE: u32 = 0x8012_FEC8;

/// `padWithSpaces(u8 *str, s32 width, s32 used)`.
const PAD_WITH_SPACES: u32 = 0x800F_F51C;

/// Its first 14 words as shipped: `pad = width - (used >> 1)`, then
/// `while (pad != 0) { *str++ = 0x81; *str++ = 0x40; pad--; }`.
const PAD_SHIPPED: [u32; 14] = [
    0x0006_1043, 0x1000_000A, 0x00A2_3022, 0x0080_1021, 0x2403_0081, 0xA043_0000, 0x2444_0001,
    0x0080_1021, 0x2403_0040, 0x2444_0001, 0xA043_0000, 0x20C6_FFFF, 0x14C0_FFF6, 0x0000_0000,
];

/// The fixed version (the last two words, `jr ra` / `addu v0, a0, zero`,
/// stay as shipped and are no longer reached).
const PAD_FIXED: [u32; 14] = [
    0x0006_1043, // sra   v0, a2, 1
    0x00A2_3022, // sub   a2, a1, v0        pad = width - used / 2
    0x18C0_0007, // blez  a2, done
    0x2403_0081, // li    v1, 0x81          (full-width space: 81 40)
    0x2408_0040, // li    t0, 0x40
    0xA083_0000, // loop: sb v1, 0(a0)
    0xA088_0001, // sb    t0, 1(a0)
    0x24C6_FFFF, // addiu a2, a2, -1
    0x1CC0_FFFC, // bgtz  a2, loop
    0x2484_0002, // addiu a0, a0, 2
    0x0006_1040, // done: sll v0, a2, 1     0 unless the title overflowed
    0x03E0_0008, // jr    ra
    0x0082_1021, // addu  v0, a0, v0        str + 2 * min(pad, 0)
    0x0000_0000, // nop
];

/// Titles too long for the list: (index, address of the shipped title,
/// shipped title, new title).
const TITLES: [(usize, u32, &str, &str); 10] = [
    (0, 0x8012_F6D0, "Non Bewildering Forest Theme", "Native Forest Theme"),
    (1, 0x8012_F6F0, "Non Bewildering Forest Night Theme", "Native Forest Night Theme"),
    (14, 0x8012_F80C, "Dark Aristcrat's Mansion Theme", "Dark Mansion Theme"),
    (21, 0x8012_F8B4, "The Ancient Region of Dino Speedy Time Zone Theme", "Speedy Time Zone Theme"),
    (22, 0x8012_F8E8, "The Ancient Region of Dino Speedy Time Zone Night Theme", "Speedy Zone Night Theme"),
    (23, 0x8012_F920, "The Ancient Region of Dino Glacial Time Zone Theme", "Glacial Time Zone Theme"),
    (24, 0x8012_F954, "The Ancient Region of Dino Glacial Time Zone Night Theme", "Glacial Zone Night Theme"),
    (41, 0x8012_FACC, "Trash Mountain Night Theme", "Trash Mt. Night Theme"),
    (51, 0x8012_FB94, "Tornament Championship Theme", "Championship Theme"),
    (53, 0x8012_FBD0, "Competition Battle Opponent's Entrance Theme", "Opponent Entrance Theme"),
];

/// `n` bytes of the executable's image at `addr`, if it has them.
fn exe_bytes(exe: &PsxExe, addr: u32, n: usize) -> Option<&[u8]> {
    let off = addr.wrapping_sub(exe.load_addr) as usize;
    exe.text.get(off..off + n)
}

fn exe_word(exe: &PsxExe, addr: u32) -> Option<u32> {
    exe_bytes(exe, addr, 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn words(w: &[u32]) -> Vec<u8> {
    w.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Whether a release (by serial) has fixes here.
pub fn supported(serial: &str) -> bool {
    serial == SERIAL
}

/// The patches for this release, or none for another release or when the
/// executable is not the one the fixes were written for (logged).
pub fn patches(serial: &str, exe: &PsxExe) -> Vec<MemoryPatch> {
    if serial != SERIAL {
        return Vec::new();
    }
    let code_ok = PAD_SHIPPED.iter().enumerate().all(|(i, &w)| exe_word(exe, PAD_WITH_SPACES + 4 * i as u32) == Some(w));
    let titles_ok = TITLES.iter().all(|&(i, at, old, _)| {
        exe_word(exe, TITLE_TABLE + 4 * i as u32) == Some(at)
            && exe_bytes(exe, at, old.len() + 1).is_some_and(|b| &b[..old.len()] == old.as_bytes() && b[old.len()] == 0)
    });
    let Some(guard) = exe_bytes(exe, TITLE_TABLE, 8).filter(|_| code_ok && titles_ok) else {
        log::warn!("{serial}: unexpected executable; DW1 Bug Fixes left out");
        return Vec::new();
    };
    let cond = Some((TITLE_TABLE, guard.to_vec()));
    let mut out = vec![MemoryPatch::always(PAD_WITH_SPACES, words(&PAD_FIXED), cond.clone())];
    for &(_, at, old, new) in &TITLES {
        debug_assert!(new.len() < old.len() && new.len() <= 25 && !new.contains('\''));
        let mut b = new.as_bytes().to_vec();
        b.push(0);
        out.push(MemoryPatch::always(at, b, cond.clone()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use dwrc_psx::{Psx, VideoStandard};

    /// An executable image holding the shipped function, table and titles.
    fn usa_exe() -> PsxExe {
        let load = 0x8009_0800u32;
        let mut text = vec![0u8; (0x8013_0000 - load) as usize];
        let mut put = |addr: u32, b: &[u8]| {
            let off = (addr - load) as usize;
            text[off..off + b.len()].copy_from_slice(b);
        };
        put(PAD_WITH_SPACES, &words(&PAD_SHIPPED));
        for &(i, at, old, _) in &TITLES {
            put(TITLE_TABLE + 4 * i as u32, &at.to_le_bytes());
            put(at, old.as_bytes());
        }
        PsxExe {
            pc: 0x800A_0000,
            gp: 0,
            load_addr: load,
            text_size: text.len() as u32,
            bss_addr: 0,
            bss_size: 0,
            sp_base: 0x801F_FFF0,
            sp_offset: 0,
            region_marker: String::new(),
            text,
        }
    }

    /// Runs `padWithSpaces(buf, width, used)` (as `code`) on the reference
    /// interpreter: the bytes it wrote and the pointer it returned.
    fn pad(code: &[u32], width: u32, used: u32) -> (Vec<u8>, u32) {
        const BUF: u32 = 0x8010_0000;
        const RET: u32 = 0x8000_1000;
        let bios = vec![0u8; 512 * 1024];
        let mut psx = Psx::new(&bios, VideoStandard::Ntsc);
        for (i, &w) in code.iter().enumerate() {
            psx.bus.poke32(PAD_WITH_SPACES + 4 * i as u32, w);
        }
        psx.bus.poke32(PAD_WITH_SPACES + 56, 0x03E0_0008); // the shipped tail: jr ra
        psx.bus.poke32(PAD_WITH_SPACES + 60, 0x0080_1021); // addu v0, a0, zero
        for i in 0..64 {
            psx.bus.poke8(BUF + i, 0xEE);
        }
        psx.cpu.set_reg(4, BUF);
        psx.cpu.set_reg(5, width);
        psx.cpu.set_reg(6, used);
        psx.cpu.set_reg(31, RET);
        psx.cpu.set_pc(PAD_WITH_SPACES);
        let mut steps = 0;
        while psx.cpu.pc != RET {
            psx.cpu.step(&mut psx.bus);
            steps += 1;
            assert!(steps < 1000, "padWithSpaces({width}, {used}) runs away");
        }
        ((0..64).map(|i| psx.bus.peek8(BUF + i)).collect(), psx.cpu.reg(2))
    }

    #[test]
    fn padding_matches_the_original_and_cuts_long_titles() {
        const BUF: u32 = 0x8010_0000;
        // Titles that fit: the same bytes and the same end as the shipped code.
        for used in 0..=25 {
            assert_eq!(pad(&PAD_FIXED, 12, used), pad(&PAD_SHIPPED, 12, used), "used {used}");
        }
        let (b, end) = pad(&PAD_FIXED, 12, 10);
        assert_eq!(end, BUF + 14);
        assert_eq!(&b[..4], &[0x81, 0x40, 0x81, 0x40]);
        // Too long: nothing written, the end steps back to the column.
        for used in [26, 27, 34, 56] {
            let (b, end) = pad(&PAD_FIXED, 12, used);
            assert!(b.iter().all(|&x| x == 0xEE), "used {used}");
            assert_eq!(end, BUF - 2 * ((used >> 1) - 12), "used {used}");
        }
    }

    #[test]
    fn only_the_usa_executable_gets_the_fixes() {
        let exe = usa_exe();
        assert!(supported("SLUS-01032") && !supported("SLES-02914") && !supported("SLPS-01797"));
        let p = patches("SLUS-01032", &exe);
        assert_eq!(p.len(), 1 + TITLES.len());
        assert!(patches("SLES-02914", &exe).is_empty());
        // Another build of the executable is left alone.
        let mut other = usa_exe();
        other.text[(PAD_WITH_SPACES - other.load_addr) as usize] ^= 1;
        assert!(patches("SLUS-01032", &other).is_empty());

        // The patches wait for the executable to be in RAM, then write.
        let bios = vec![0u8; 512 * 1024];
        let mut psx = Psx::new(&bios, VideoStandard::Ntsc);
        let mut p = p;
        for x in &mut p {
            x.apply(&mut psx.bus);
        }
        assert_eq!(psx.bus.peek32(PAD_WITH_SPACES), 0);
        for (i, b) in exe.text.iter().enumerate() {
            if *b != 0 {
                psx.bus.poke8(exe.load_addr + i as u32, *b);
            }
        }
        for x in &mut p {
            x.apply(&mut psx.bus);
        }
        assert_eq!(psx.bus.peek32(PAD_WITH_SPACES + 8), PAD_FIXED[2]);
        let (_, at, _, new) = TITLES[4];
        let got: Vec<u8> = (0..=new.len() as u32).map(|i| psx.bus.peek8(at + i)).collect();
        assert_eq!(&got[..new.len()], new.as_bytes());
        assert_eq!(got[new.len()], 0);
    }
}
