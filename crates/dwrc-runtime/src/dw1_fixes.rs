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
//! **Battle results freeze at 700, 800, 900 and 999 Brains** (Digimon World
//! (USA)). When a won battle lifts the partner's Brains past one of those, the
//! results box adds the "MP Consumption Bonus" message
//! (`BTL_appendMPBonusText`, in the battle overlay `BTL_REL.BIN`, loaded at
//! 0x80052AE0). The box is done when the rows it has drawn (one per `#R` or
//! `#W`) reach `BATTLE_END_BOX_LINE_COUNT`; the message adds 4 to the count,
//! as in the Japanese text's four rows (Europe's has seven and adds 7), but
//! the English text was cut to one row, `#C1MP Consumption Bonus!` +
//! `reduced by` + `20` + `%!#W`. So the box never finishes: the battle hangs on
//! its results for good. The drawing loop (`BTL_drawBattleEndText`) also
//! takes the character `'0'` for the end of the text instead of the zero
//! byte (`addiu at, zero, 48` at 0x80062EC8): it runs on past the end,
//! filling the box with triangles, and stops for good at the first `0` in a
//! message, so at 800 and 999 Brains ("10", "20") no line count helps
//! (1.12.1 fixed only 700 and 900). No other text in the box has a `0`. The row is also wider than the box ("MP Consumption Bonu"),
//! and the font has no `%` (a triangle too; no other USA text uses one). The
//! fix makes it two rows that fit, "MP Consumption" / "Bonus: -20 pct!": the
//! first string becomes `#C1MP Consumption#R`, the second `Bonus: -`, the
//! last (`%!#W`, in the main executable) is replaced by ` pct!#W` written in
//! the bytes the first one freed (its load at 0x80062D4C, `addiu a1, gp,
//! -29648`, becomes `addiu a1, a0, -0xED0` with `a0` = the text buffer), and
//! the count becomes 2 (`addi v0, v0, 4` at 0x80062D58), and the end check
//! compares with zero. The message's code, its text and the check are each written while their shipped bytes are in RAM, so after
//! every load of the battle overlay.
//!
//! The patches are written every frame while the USA executable is in RAM
//! (the first two entries of `BGM_TRACK_NAMES` hold their shipped values) or
//! the battle overlay is (its shipped bytes), through the same per-frame
//! patch list as the mods' `[[patch]]` (`ModRuntime::patches`), so they also
//! come back after a reset or after loading a state made without them.
//! Addresses from dw_decomp's `us` symbols; the executable and the overlay
//! match it byte for byte.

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

/// The end of `BTL_appendMPBonusText`: `strcat(BTL_END_BOX_TEXTBUFFER,
/// BTL_STR_MP_BONUS_PERCENT)`, then `BATTLE_END_BOX_LINE_COUNT += 4`.
const MP_BONUS_CODE: u32 = 0x8006_2D40;
const MP_BONUS_CODE_SHIPPED: [u32; 8] = [
    0x3C04_8007, // lui   a0, 0x8007
    0x2484_3EA0, // addiu a0, a0, 0x3EA0     BTL_END_BOX_TEXTBUFFER
    0x0C02_4473, // jal   strcat
    0x2785_8C30, // addiu a1, gp, -29648     "%!#W"
    0x8782_9584, // lh    v0, -27260(gp)     BATTLE_END_BOX_LINE_COUNT
    0x0000_0000, // nop
    0x2042_0004, // addi  v0, v0, 4
    0xA782_9584, // sh    v0, -27260(gp)
];
/// Words 3..6 fixed (written at `MP_BONUS_CODE + 12`).
const MP_BONUS_CODE_FIXED: [u32; 4] = [
    0x2485_F130, // addiu a1, a0, -0xED0     0x80072FD0: " pct!#W"
    0x8782_9584,
    0x0000_0000,
    0x2042_0002, // addi  v0, v0, 2
];

/// `BTL_STR_MP_CONSUMPTION_BONUS` (25 bytes), 3 bytes of padding, then
/// `BTL_STR_REDUCED_BY` (11 bytes) and 1 more.
const MP_BONUS_TEXT: u32 = 0x8007_2FBC;
const MP_BONUS_TEXT_SHIPPED: &[u8; 40] = b"#C1MP Consumption Bonus!\0\0\0\0reduced by\0\0";
/// The first string at its place, the last one after it (0x80072FD0), the
/// second at its place (0x80072FD8).
const MP_BONUS_TEXT_FIXED: &[u8; 40] = b"#C1MP Consumption#R\0 pct!#W\0Bonus: -\0\0\0\0";

/// `BTL_drawBattleEndText`'s end of text: `addiu at, zero, '0'`, `beq a0, at,
/// done`, `nop`, where it should compare with zero.
const END_CHECK: u32 = 0x8006_2EC8;
const END_CHECK_SHIPPED: [u32; 3] = [0x2401_0030, 0x1081_0015, 0x0000_0000];
/// The first word fixed: `addiu at, zero, 0`.
const END_CHECK_FIXED: u32 = 0x2401_0000;

/// The battle results fix (see the module notes), each part written while
/// its own shipped bytes are in RAM.
fn battle_results_patches() -> Vec<MemoryPatch> {
    vec![
        MemoryPatch::always(MP_BONUS_CODE + 12, words(&MP_BONUS_CODE_FIXED), Some((MP_BONUS_CODE, words(&MP_BONUS_CODE_SHIPPED)))),
        MemoryPatch::always(MP_BONUS_TEXT, MP_BONUS_TEXT_FIXED.to_vec(), Some((MP_BONUS_TEXT, MP_BONUS_TEXT_SHIPPED.to_vec()))),
        MemoryPatch::always(END_CHECK, END_CHECK_FIXED.to_le_bytes().to_vec(), Some((END_CHECK, words(&END_CHECK_SHIPPED)))),
    ]
}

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
    let mut out = battle_results_patches();
    let Some(guard) = exe_bytes(exe, TITLE_TABLE, 8).filter(|_| code_ok && titles_ok) else {
        log::warn!("{serial}: unexpected executable; the jukebox fix left out");
        return out;
    };
    let cond = Some((TITLE_TABLE, guard.to_vec()));
    out.push(MemoryPatch::always(PAD_WITH_SPACES, words(&PAD_FIXED), cond.clone()));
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
        assert_eq!(p.len(), 3 + 1 + TITLES.len());
        assert!(patches("SLES-02914", &exe).is_empty());
        // Another build of the executable keeps its jukebox (the battle
        // results fix checks the battle overlay in RAM instead).
        let mut other = usa_exe();
        other.text[(PAD_WITH_SPACES - other.load_addr) as usize] ^= 1;
        assert_eq!(patches("SLUS-01032", &other).len(), 3);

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

    /// `BTL_drawBattleEndText` (USA) on a text until nothing more is drawn:
    /// the rows counted (one per `#R` or `#W`) and the characters drawn.
    /// `end` is the byte its end check compares with; the text's terminator
    /// and a little of what lies behind it are given to it too.
    fn draw(text: &[u8], end: u8) -> (usize, String) {
        let mem = [text, b"\0C\0\0"].concat();
        let (mut at, mut rows, mut drawn) = (0, 0, String::new());
        while at < mem.len() {
            match (mem[at], mem.get(at + 1)) {
                (b'#', Some(b'C')) => at += 3,
                (b'#', Some(b'R' | b'W')) => (at, rows) = (at + 2, rows + 1),
                (c, _) if c == end => break,
                (c, _) => {
                    drawn.push(c as char);
                    at += 1;
                }
            }
        }
        (rows, drawn)
    }

    #[test]
    fn the_mp_bonus_message_has_as_many_rows_as_it_counts() {
        let (shipped, fixed) = (MP_BONUS_TEXT_SHIPPED, MP_BONUS_TEXT_FIXED);
        let cstr = |b: &[u8]| b.iter().position(|&c| c == 0).map(|n| b[..n].to_vec()).unwrap();
        // The message: the first and second strings, the percentage, the last.
        let shipped_message = [cstr(&shipped[..]), cstr(&shipped[28..]), b"20".to_vec(), b"%!#W".to_vec()].concat();
        assert_eq!(draw(&shipped_message, b'0').0, 0); // stuck at "20", and it counts 4: the freeze
        assert_eq!(draw(&shipped_message, 0).0, 1);
        let end = (END_CHECK_FIXED & 0xFFFF) as u8;
        assert_eq!((END_CHECK_SHIPPED[0] & 0xFFFF) as u8, b'0');
        assert_eq!(MP_BONUS_CODE_SHIPPED[6] & 0xFFFF, 4);
        // The last string's new address: a0 (the text buffer) - 0xED0.
        let last = (0x8007_3EA0u32 - 0xED0 - MP_BONUS_TEXT) as usize;
        assert_eq!(MP_BONUS_CODE_FIXED[0] & 0xFFFF, (-0xED0i16) as u16 as u32);
        let message = |pct: &[u8]| [cstr(&fixed[..]), cstr(&fixed[28..]), pct.to_vec(), cstr(&fixed[last..])].concat();
        for pct in [&b"5"[..], b"10", b"15", b"20"] {
            let (rows, drawn) = draw(&message(pct), end);
            assert_eq!(rows, (MP_BONUS_CODE_FIXED[3] & 0xFFFF) as usize);
            assert_eq!(drawn, format!("MP ConsumptionBonus: -{} pct!", std::str::from_utf8(pct).unwrap()));
            // With the shipped end check the two lines alone are not enough
            // (1.12.1): "10" and "20" stop it at their 0, before the last row.
            assert_eq!(draw(&message(pct), b'0').0 == 2, !pct.contains(&b'0'), "{pct:?}");
        }
        assert_eq!(message(b"20"), b"#C1MP Consumption#RBonus: -20 pct!#W");
        assert!(!fixed.contains(&b'%'));

        // Written while the overlay's shipped bytes are there, once.
        let bios = vec![0u8; 512 * 1024];
        let mut psx = Psx::new(&bios, VideoStandard::Ntsc);
        let mut p = battle_results_patches();
        for (i, w) in MP_BONUS_CODE_SHIPPED.iter().enumerate() {
            psx.bus.poke32(MP_BONUS_CODE + 4 * i as u32, *w);
        }
        for (i, b) in shipped.iter().enumerate() {
            psx.bus.poke8(MP_BONUS_TEXT + i as u32, *b);
        }
        for (i, w) in END_CHECK_SHIPPED.iter().enumerate() {
            psx.bus.poke32(END_CHECK + 4 * i as u32, *w);
        }
        for x in &mut p {
            x.apply(&mut psx.bus);
        }
        let code: Vec<u32> = (0..8).map(|i| psx.bus.peek32(MP_BONUS_CODE + 4 * i)).collect();
        assert_eq!([0, 4, 8].map(|o| psx.bus.peek32(END_CHECK + o)), [END_CHECK_FIXED, END_CHECK_SHIPPED[1], END_CHECK_SHIPPED[2]]);
        assert_eq!(&code[..3], &MP_BONUS_CODE_SHIPPED[..3]);
        assert_eq!(&code[3..7], &MP_BONUS_CODE_FIXED[..]);
        assert_eq!(code[7], MP_BONUS_CODE_SHIPPED[7]);
        let got: Vec<u8> = (0..40).map(|i| psx.bus.peek8(MP_BONUS_TEXT + i)).collect();
        assert_eq!(&got[..], &fixed[..]);
    }
}
