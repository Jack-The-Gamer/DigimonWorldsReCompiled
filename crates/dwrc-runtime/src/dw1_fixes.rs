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
//! **Pieces of the map and of a list's names erased by text** (Digimon World
//! (USA)). The English text is set in letters of different widths, so its
//! `drawString2` (0x80100948) has seven codes of its own, 0x16..0x1C, that move
//! to a column (105, 105, 96, 156, 180, 160, 100) and clear the text area there
//! first. They clear as many pixels as the column's number, from where the
//! text is, instead of clearing up to the column: the shop's amount box ("name,
//! price, amount, total") reaches the last one (180) at pixel 172 and clears
//! 172..352 of an area 256 wide, and the 48x12 texels behind it in VRAM
//! (768, 256) are a piece of the field's map: the black rectangle on File
//! City's ground after buying something, until that piece is loaded again.
//! Birdramon's list does the same from its column 160, and the item bank's
//! left list (column 100, in the left half, 128 wide) erases the first letters
//! of the right list's names on the same line. The fix keeps what they clear,
//! cut off at the end of the text area, and for the bank's column at the end of
//! its half. Japan and Europe have no such codes.
//!
//! **The tamer's hands apart from his sleeves** (all three releases). The
//! Player page of the Triangle menu shows the tamer big, in the first pose of
//! his standing animation (`renderDigiviceEntity`: `startAnimation(entity, 0)`
//! and one tick, every frame). In that pose each wrist is turned by -248
//! (-22°, of 4096) about its z axis, so the hand nearest the camera sits
//! beside its open cuff instead of coming out of it: it looks cut off from the
//! arm. The pose is the same, mirrored, for both arms, in the model file
//! `CHDAT/MMD0/BOYS.MMD` (the same on all three discs), which the game reads
//! whole into `TAMER_MODEL_BUFFER` (USA 0x801A1398, Europe 0x801B83E8, Japan
//! 0x801B84A8): its animation table at +0x3AD0, the standing animation at
//! +0x3B70 (frame count, then rotation and location of bones 1..16, three
//! halfwords each; bone 6 holds the right hand on screen, bone 9 the left,
//! after the arms' 4, 5 and 7, 8). The fix turns both wrists to 0 there. The
//! animation moves each bone by steps from its first pose, so in the field the
//! wrists stay that much straighter while he stands; nothing else uses the
//! pose. Written while the two arms' first pose is as shipped.
//!
//! **The end of an older, longer name left in a save's names** (Digimon
//! World (USA)). The memory card list shows each save's tamer and Digimon
//! from the save's header (`loadSaveSlotData` reads 13 bytes at 0x12 and 17
//! at 0x20 of the file: the title at +0xE and +0x1C). Each save builds the
//! title in `SAVE_FILE` (0x8013192C), which still holds the last save's: the
//! template "Digimon" in Shift-JIS (14 bytes and a zero), the slot's label at
//! +8, then the two names with `_strncpy` (0x80112CF4), which copies up to its
//! source's zero but writes no zero itself. So saving Agumon over a save of
//! MetalGreymon lists "Agumonreymon". Europe and Japan copy the template with
//! the real `strncpy`, which clears the whole title first. The fix rewrites
//! `_strncpy` in its own 16 words to fill the rest of its field with zeros,
//! like `strncpy`, and the label's three calls (new game, overwrite, in-game
//! save; 0x801108AC, 0x80111430, 0x80111FEC) copy its 2 characters instead
//! of 4: a padded label would end the card's title right after it (the BIOS's
//! card screen shows "Ｄｉｇｉ 1ｏｎＪａｃｋ"), and the labels of slots 7 and 8
//! (" 7 ", " 8 ") wrote their space over half of a Shift-JIS letter. Saves
//! made before keep their names until saved again. Nothing else calls
//! `_strncpy` (its 9 calls are these three triples, on the whole disc).
//!
//! The list also showed only 96 pixels of the Digimon's name, beside the
//! tamer's (`drawSaveSlotText` draws it at 0x6C in the text area, and
//! `renderSaveSlotBox` shows 0x60 from there): MetalGreymon, MetalMamemon
//! and Machinedramon lost their last letter, and the 17 characters a save
//! holds (more with mods that add Digimon: "HerculesKabu") never fit. The
//! slot's second line, for a location the English release never fills (its
//! header has none), shows 224 pixels from under the tamer's name: the
//! Digimon's name goes there, as in the European release, and the empty
//! location where it was (the two strings' pointers swapped, in the list and
//! in the box above the slot's Yes/No question).
//!
//! The patches are written every frame while the USA executable is in RAM
//! (the first two entries of `BGM_TRACK_NAMES` hold their shipped values) or
//! the battle overlay is (its shipped bytes), or the tamer's model, through the same per-frame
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

/// `drawString2(u8 *str, s16 x, s16 y)`.
const DRAW_STRING2: u32 = 0x8010_0948;

/// The column codes of `drawString2` (see the module notes): (address,
/// shipped word, fixed word). What lies between them stays as shipped, the
/// seven old returns of `jal clearTextSubArea` included: a save state taken
/// in one of those calls carries on with them.
const COLUMNS: [(u32, u32, u32); 45] = [
    (0x8010_09BC, 0x1041_00A9, 0x1041_0063), // beq   v0, at, column
    (0x8010_09C0, 0x0000_0000, 0x2411_00B4), // li    s1, 180
    (0x8010_09C8, 0x1041_0098, 0x1041_0060), // beq   v0, at, column
    (0x8010_09CC, 0x0000_0000, 0x2411_009C), // li    s1, 156
    (0x8010_09D4, 0x1041_0087, 0x1041_005D), // beq   v0, at, column
    (0x8010_09D8, 0x0000_0000, 0x2411_0060), // li    s1, 96
    (0x8010_09E0, 0x1041_0076, 0x1041_004F), // beq   v0, at, column1c
    (0x8010_09E4, 0x0000_0000, 0x2411_0064), // li    s1, 100
    (0x8010_09EC, 0x1041_0065, 0x1041_0057), // beq   v0, at, column
    (0x8010_09F0, 0x0000_0000, 0x2411_00A0), // li    s1, 160
    (0x8010_09F8, 0x1041_0054, 0x1041_0054), // beq   v0, at, column
    (0x8010_09FC, 0x0000_0000, 0x2411_0069), // li    s1, 105
    (0x8010_0A04, 0x1041_0042, 0x1041_0042), // beq   v0, at, column16
    (0x8010_0A08, 0x0000_0000, 0x2411_0069), // li    s1, 105
    (0x8010_0B10, 0x0270_1020, 0x2403_0100), // column16: li v1, 256
    (0x8010_0B14, 0x2042_FFFA, 0x0270_1020), // add   v0, s3, s0         x + pos
    (0x8010_0B18, 0xA7A2_003C, 0x1000_000E), // b     width
    (0x8010_0B1C, 0xA7B4_003E, 0x2042_FFFA), // addi  v0, v0, -6
    (0x8010_0B20, 0x2402_0069, 0x1000_000B), // column1c: b left
    (0x8010_0B24, 0xA7A2_0040, 0x2663_0080), // addiu v1, s3, 128
    (0x8010_0B28, 0x2402_000C, 0x0000_0000), // nop
    (0x8010_0B2C, 0x2652_0001, 0x0000_0000), // nop
    (0x8010_0B30, 0xA7A2_0042, 0x0000_0000), // nop
    (0x8010_0B34, 0x0C04_32F1, 0x0000_0000), // nop
    (0x8010_0B38, 0x27A4_003C, 0x0000_0000), // nop
    (0x8010_0B4C, 0x0270_1020, 0x2403_0100), // column: li v1, 256
    (0x8010_0B50, 0xA7A2_003C, 0x0270_1020), // left: add v0, s3, s0
    (0x8010_0B54, 0xA7B4_003E, 0x0062_1822), // width: sub v1, v1, v0    room up to the end
    (0x8010_0B58, 0x2402_0069, 0x0223_082A), // slt   at, s1, v1
    (0x8010_0B5C, 0xA7A2_0040, 0x1020_0002), // beq   at, zero, done
    (0x8010_0B60, 0x2402_000C, 0xA7A2_003C), // sh    v0, 60(sp)         rect.x
    (0x8010_0B64, 0x2652_0001, 0x0220_1821), // addu  v1, s1, zero
    (0x8010_0B68, 0xA7A2_0042, 0x1000_0006), // done: b clear
    (0x8010_0B6C, 0x0C04_32F1, 0xA7B4_003E), // sh    s4, 62(sp)         rect.y
    (0x8010_0B70, 0x27A4_003C, 0x0000_0000), // nop
    (0x8010_0B84, 0x0270_1020, 0x1860_0005), // clear: blez v1, next
    (0x8010_0B88, 0xA7A2_003C, 0xA7A3_0040), // sh    v1, 64(sp)         rect.w
    (0x8010_0B8C, 0xA7B4_003E, 0x2402_000C), // li    v0, 12
    (0x8010_0B90, 0x2402_00A0, 0xA7A2_0042), // sh    v0, 66(sp)         rect.h
    (0x8010_0B94, 0xA7A2_0040, 0x0C04_32F1), // jal   clearTextSubArea
    (0x8010_0B98, 0x2402_000C, 0x27A4_003C), // addiu a0, sp, 60
    (0x8010_0B9C, 0x2652_0001, 0x2652_0001), // next: addiu s2, s2, 1
    (0x8010_0BA0, 0xA7A2_0042, 0x1000_FF78), // b     0x80100984         the next character
    (0x8010_0BA4, 0x0C04_32F1, 0x0220_8021), // addu  s0, s1, zero       pos = the column
    (0x8010_0BA8, 0x27A4_003C, 0x0000_0000), // nop
];

/// `_strncpy(u8 *dst, u8 *src, s32 n)`: 16 words.
const STRNCPY: u32 = 0x8011_2CF4;
const STRNCPY_SHIPPED: [u32; 16] = [
    0x1000_000A, 0x0000_3821, 0x80A3_0000, 0x0000_0000, 0x1060_0009, 0x0000_0000, 0x0080_1021, 0x24A5_0001, //
    0x2444_0001, 0xA043_0000, 0x20E7_0001, 0x00E6_082A, 0x1420_FFF5, 0x0000_0000, 0x03E0_0008, 0x0080_1021,
];
/// The fixed version: the same copy, then zeros up to `n` bytes; returns the
/// end of what it copied, as before.
const STRNCPY_FIXED: [u32; 16] = [
    0x0080_1021, // addu  v0, a0, zero
    0x18C0_000B, // loop: blez a2, out
    0x24C6_FFFF, // addiu a2, a2, -1
    0x90A3_0000, // lbu   v1, 0(a1)
    0x24A5_0001, // addiu a1, a1, 1
    0x1060_0004, // beq   v1, zero, pad
    0x0046_4021, // addu  t0, v0, a2        the last byte of the field
    0xA043_0000, // sb    v1, 0(v0)
    0x1000_FFF8, // b     loop
    0x2442_0001, // addiu v0, v0, 1
    0xA100_0000, // pad: sb zero, 0(t0)     zeros from the field's end back to v0
    0x1502_FFFE, // bne   t0, v0, pad
    0x2508_FFFF, // addiu t0, t0, -1
    0x03E0_0008, // out: jr ra
    0x0000_0000, // nop
    0x0000_0000, // nop
];
/// The slot label's `_strncpy` calls: `addiu a2, zero, 4` in their delay
/// slots, made 2.
const LABEL_LENGTHS: [u32; 3] = [0x8011_08AC, 0x8011_1430, 0x8011_1FEC];
const LABEL_LENGTH_SHIPPED: u32 = 0x2406_0004;
const LABEL_LENGTH_FIXED: u32 = 0x2406_0002;

/// The Digimon's name on the slot's second line (see the module notes):
/// the string pointers of the two last `drawString` calls swapped, Digimon
/// and location (address, shipped word, fixed word).
const NAME_ROWS: [(u32, u32, u32); 4] = [
    (0x8010_FB34, 0x2604_0018, 0x2604_002C), // drawSaveSlotText: addiu a0, s0, 44   location at (0x6C, row + 12)
    (0x8010_FB50, 0x2604_002C, 0x2604_0018), //                   addiu a0, s0, 24   Digimon at (0x18, row + 24)
    (0x8010_F04C, 0x2444_0018, 0x2444_002C), // the question's box: addiu a0, v0, 44 location at (0x6C, 12)
    (0x8010_F080, 0x2444_002C, 0x2444_0018), //                     addiu a0, v0, 24 Digimon at (0, 24)
];

/// The save names fix (see the module notes), written while the executable
/// is in RAM (`cond`), if the executable is the shipped one.
fn save_name_patches(exe: &PsxExe, cond: &Option<(u32, Vec<u8>)>) -> Vec<MemoryPatch> {
    let code_ok = STRNCPY_SHIPPED.iter().enumerate().all(|(i, &w)| exe_word(exe, STRNCPY + 4 * i as u32) == Some(w));
    let rows_ok = NAME_ROWS.iter().all(|&(at, old, _)| exe_word(exe, at) == Some(old));
    if !code_ok || !rows_ok || LABEL_LENGTHS.iter().any(|&at| exe_word(exe, at) != Some(LABEL_LENGTH_SHIPPED)) {
        log::warn!("unexpected executable; the save names fix left out");
        return Vec::new();
    }
    let mut out = vec![MemoryPatch::always(STRNCPY, words(&STRNCPY_FIXED), cond.clone())];
    out.extend(LABEL_LENGTHS.iter().map(|&at| MemoryPatch::always(at, LABEL_LENGTH_FIXED.to_le_bytes().to_vec(), cond.clone())));
    out.extend(NAME_ROWS.iter().map(|&(at, _, new)| MemoryPatch::always(at, new.to_le_bytes().to_vec(), cond.clone())));
    out
}

/// `TAMER_MODEL_BUFFER` on each release.
const TAMER_MODEL_BUFFERS: [(&str, u32); 3] = [("SLUS-01032", 0x801A_1398), ("SLES-02914", 0x801B_83E8), ("SLPS-01797", 0x801B_84A8)];

/// Where the first pose of bone 4 (the first arm's upper arm) is in the
/// model file: the standing animation at +0x3B70, a frame count, then 12
/// bytes per bone from bone 1.
const ARMS_POSE: u32 = 0x3B70 + 2 + 3 * 12;

/// Bones 4..9 in the first pose as shipped: rotation x, y, z and location x,
/// y, z (the two arms, mirrored: upper arm, forearm, hand).
const ARMS_SHIPPED: [i16; 36] = [
    -145, 1854, 400, 50, 0, -42, //
    11, 14, -888, 45, 0, 0, //
    152, 383, -248, 47, 0, 0, //
    145, -1854, 400, 50, 0, 42, //
    -11, -14, -888, 45, 0, 0, //
    -152, -383, -248, 47, 0, 0,
];

/// The wrists' z rotations among them (halfword indices into `ARMS_SHIPPED`).
const WRISTS_Z: [usize; 2] = [14, 32];

/// The hands fix (see the module notes): the arms' pose with both wrists'
/// z rotation 0, written from the first wrist on, while it is as shipped.
fn hands_patch(serial: &str) -> Option<MemoryPatch> {
    let &(_, buffer) = TAMER_MODEL_BUFFERS.iter().find(|(s, _)| *s == serial)?;
    let mut fixed = ARMS_SHIPPED;
    for i in WRISTS_Z {
        fixed[i] = 0;
    }
    let bytes = |p: &[i16]| p.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let at = buffer + ARMS_POSE;
    Some(MemoryPatch::always(at + 2 * WRISTS_Z[0] as u32, bytes(&fixed[WRISTS_Z[0]..=WRISTS_Z[1]]), Some((at, bytes(&ARMS_SHIPPED)))))
}

/// The battle results fix (see the module notes), each part written while
/// its own shipped bytes are in RAM.
fn battle_results_patches() -> Vec<MemoryPatch> {
    vec![
        MemoryPatch::always(MP_BONUS_CODE + 12, words(&MP_BONUS_CODE_FIXED), Some((MP_BONUS_CODE, words(&MP_BONUS_CODE_SHIPPED)))),
        MemoryPatch::always(MP_BONUS_TEXT, MP_BONUS_TEXT_FIXED.to_vec(), Some((MP_BONUS_TEXT, MP_BONUS_TEXT_SHIPPED.to_vec()))),
        MemoryPatch::always(END_CHECK, END_CHECK_FIXED.to_le_bytes().to_vec(), Some((END_CHECK, words(&END_CHECK_SHIPPED)))),
    ]
}

/// The text column fix (see the module notes): runs of words, written while
/// the executable is in RAM (the function's shipped first words).
fn column_patches(exe: &PsxExe) -> Vec<MemoryPatch> {
    let guard = exe_bytes(exe, DRAW_STRING2, 16).map(|b| (DRAW_STRING2, b.to_vec()));
    if guard.is_none() || COLUMNS.iter().any(|&(at, old, _)| exe_word(exe, at) != Some(old)) {
        log::warn!("unexpected executable; the text column fix left out");
        return Vec::new();
    }
    let mut runs: Vec<(u32, Vec<u8>)> = Vec::new();
    for &(at, _, new) in &COLUMNS {
        match runs.last_mut() {
            Some((start, b)) if *start + b.len() as u32 == at => b.extend(new.to_le_bytes()),
            _ => runs.push((at, new.to_le_bytes().to_vec())),
        }
    }
    runs.into_iter().map(|(at, b)| MemoryPatch::always(at, b, guard.clone())).collect()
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
    TAMER_MODEL_BUFFERS.iter().any(|(s, _)| *s == serial)
}

/// The patches for this release, or none for another release; the USA ones
/// only when the executable is the one they were written for (logged).
pub fn patches(serial: &str, exe: &PsxExe) -> Vec<MemoryPatch> {
    let mut out: Vec<MemoryPatch> = hands_patch(serial).into_iter().collect();
    if serial != SERIAL {
        return out;
    }
    let code_ok = PAD_SHIPPED.iter().enumerate().all(|(i, &w)| exe_word(exe, PAD_WITH_SPACES + 4 * i as u32) == Some(w));
    let titles_ok = TITLES.iter().all(|&(i, at, old, _)| {
        exe_word(exe, TITLE_TABLE + 4 * i as u32) == Some(at)
            && exe_bytes(exe, at, old.len() + 1).is_some_and(|b| &b[..old.len()] == old.as_bytes() && b[old.len()] == 0)
    });
    out.extend(battle_results_patches());
    out.extend(column_patches(exe));
    // The executable is in RAM: the title table's first two entries (no fix changes them).
    let in_ram = exe_bytes(exe, TITLE_TABLE, 8).map(|b| (TITLE_TABLE, b.to_vec()));
    if in_ram.is_some() {
        out.extend(save_name_patches(exe, &in_ram));
    }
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
        for (i, w) in DRAW_STRING2_SHIPPED.iter().enumerate() {
            put(DRAW_STRING2 + 4 * i as u32, &w.to_le_bytes());
        }
        for &(at, old, _) in &COLUMNS {
            put(at, &old.to_le_bytes());
        }
        put(STRNCPY, &words(&STRNCPY_SHIPPED));
        for at in LABEL_LENGTHS {
            put(at, &LABEL_LENGTH_SHIPPED.to_le_bytes());
        }
        for &(at, old, _) in &NAME_ROWS {
            put(at, &old.to_le_bytes());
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
        assert!(supported("SLUS-01032") && supported("SLES-02914") && supported("SLPS-01797") && !supported("SLUS-01193"));
        let p = patches("SLUS-01032", &exe);
        assert_eq!(p.len(), 1 + 3 + COLUMN_RUNS + SAVE_NAMES + 1 + TITLES.len());
        // Europe and Japan: the hands only.
        assert_eq!(patches("SLES-02914", &exe).len(), 1);
        assert!(patches("SLUS-01193", &exe).is_empty());
        // Another build of the executable keeps its jukebox (the battle
        // results fix checks the battle overlay in RAM instead).
        let mut other = usa_exe();
        other.text[(PAD_WITH_SPACES - other.load_addr) as usize] ^= 1;
        assert_eq!(patches("SLUS-01032", &other).len(), 1 + 3 + COLUMN_RUNS + SAVE_NAMES);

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

    #[test]
    fn the_wrists_are_straightened_once_the_pose_is_as_shipped() {
        let bios = vec![0u8; 512 * 1024];
        let mut psx = Psx::new(&bios, VideoStandard::Ntsc);
        let at = 0x801B_83E8 + ARMS_POSE;
        let mut p = hands_patch("SLES-02914").unwrap();
        p.apply(&mut psx.bus);
        assert_eq!(psx.bus.peek32(at), 0, "nothing written without the model");
        for (i, v) in ARMS_SHIPPED.iter().enumerate() {
            psx.bus.poke16(at + 2 * i as u32, *v as u16);
        }
        p.apply(&mut psx.bus);
        let pose: Vec<i16> = (0..36).map(|i| psx.bus.peek16(at + 2 * i) as i16).collect();
        for (i, (&got, &shipped)) in pose.iter().zip(&ARMS_SHIPPED).enumerate() {
            assert_eq!(got, if WRISTS_Z.contains(&i) { 0 } else { shipped }, "halfword {i}");
        }
        // The wrists in the file: bone 6's and bone 9's z rotation.
        assert_eq!(ARMS_POSE + 2 * WRISTS_Z[0] as u32, 0x3BB2);
        assert_eq!(ARMS_POSE + 2 * WRISTS_Z[1] as u32, 0x3BD6);
    }

    /// The save names fix: `_strncpy`, the three label lengths and the four name rows.
    const SAVE_NAMES: usize = 8;

    /// Runs `_strncpy(buf, src, n)` (as `code`) on the reference interpreter
    /// over a buffer of 0xEE: the buffer after it, and the pointer it returned.
    fn copy(code: &[u32], src: &[u8], n: u32) -> (Vec<u8>, u32) {
        const BUF: u32 = 0x8010_0000;
        const SRC: u32 = 0x8010_0100;
        const RET: u32 = 0x8000_1000;
        let bios = vec![0u8; 512 * 1024];
        let mut psx = Psx::new(&bios, VideoStandard::Ntsc);
        for (i, &w) in code.iter().enumerate() {
            psx.bus.poke32(STRNCPY + 4 * i as u32, w);
        }
        for i in 0..32 {
            psx.bus.poke8(BUF + i, 0xEE);
        }
        for (i, &b) in src.iter().chain([0u8].iter()).enumerate() {
            psx.bus.poke8(SRC + i as u32, b);
        }
        psx.cpu.set_reg(4, BUF);
        psx.cpu.set_reg(5, SRC);
        psx.cpu.set_reg(6, n);
        psx.cpu.set_reg(31, RET);
        psx.cpu.set_pc(STRNCPY);
        let mut steps = 0;
        while psx.cpu.pc != RET {
            psx.cpu.step(&mut psx.bus);
            steps += 1;
            assert!(steps < 1000, "_strncpy({n}) runs away");
        }
        ((0..32).map(|i| psx.bus.peek8(BUF + i)).collect(), psx.cpu.reg(2))
    }

    #[test]
    fn save_names_are_padded_with_zeros() {
        const BUF: u32 = 0x8010_0000;
        let full_width_jack = [0x82, 0x69, 0x82, 0x81, 0x82, 0x83, 0x82, 0x8B];
        for src in [&b""[..], b" 7 ", b"Agumon", b"MetalGreymon", b"HerculesKabuterimon", &full_width_jack] {
            for n in [0u32, 2, 4, 13, 17] {
                let (old, old_end) = copy(&STRNCPY_SHIPPED, src, n);
                let (new, new_end) = copy(&STRNCPY_FIXED, src, n);
                let len = src.len().min(n as usize);
                // The same copy and the same returned end...
                assert_eq!(new_end, old_end, "{src:?} {n}");
                assert_eq!(new_end, BUF + len as u32);
                assert_eq!(&new[..len], &src[..len]);
                assert_eq!(new[..len], old[..len]);
                assert!(old[len..].iter().all(|&b| b == 0xEE));
                // ...then zeros to the field's end, and nothing past it.
                assert!(new[len..n as usize].iter().all(|&b| b == 0), "{src:?} {n}: {new:?}");
                assert!(new[n as usize..].iter().all(|&b| b == 0xEE), "{src:?} {n}: {new:?}");
            }
        }
    }

    /// `drawString2`'s first words.
    const DRAW_STRING2_SHIPPED: [u32; 4] = [0x27BD_FFB8, 0xAFBF_0030, 0xAFB7_002C, 0xAFB6_0028];

    /// How many runs of words `COLUMNS` is: seven in the dispatch, three after it.
    const COLUMN_RUNS: usize = 10;

    /// A column code of `drawString2` at text position `pos`, with the shipped
    /// or the fixed words: what it clears (x, width), if anything.
    fn column(fixed: bool, code: u32, x: u32, pos: u32) -> Option<(i32, i32)> {
        const SP: u32 = 0x8018_0000;
        let bios = vec![0u8; 512 * 1024];
        let mut psx = Psx::new(&bios, VideoStandard::Ntsc);
        // The dispatch's own loads of the codes.
        for (at, c) in [(0x8010_09B8, 0x1A), (0x8010_09C4, 0x19), (0x8010_09D0, 0x18), (0x8010_09DC, 0x1C), (0x8010_09E8, 0x1B), (0x8010_09F4, 0x17), (0x8010_0A00, 0x16)] {
            psx.bus.poke32(at, 0x2401_0000 | c);
        }
        for &(at, old, new) in &COLUMNS {
            psx.bus.poke32(at, if fixed { new } else { old });
        }
        // clearTextSubArea: the rectangle's address kept, back to the caller.
        psx.bus.poke32(0x8010_CBC4, 0x03E0_0008); // jr ra
        psx.bus.poke32(0x8010_CBC8, 0xAFA4_0000); // sw a0, 0(sp)
        for (r, v) in [(2, code), (16, pos), (18, 0x8013_0000), (19, x), (20, 24), (29, SP)] {
            psx.cpu.set_reg(r, v);
        }
        psx.cpu.set_pc(0x8010_09B8);
        let mut steps = 0;
        while !matches!(psx.cpu.pc, 0x8010_0984 | 0x8010_0B3C) {
            psx.cpu.step(&mut psx.bus);
            steps += 1;
            assert!(steps < 200, "code {code:#x} runs away");
        }
        let rect = psx.bus.peek32(SP);
        if fixed {
            let column = [105, 105, 96, 156, 180, 160, 100][code as usize - 0x16];
            assert_eq!((psx.cpu.reg(16), psx.cpu.reg(18)), (column, 0x8013_0001));
        }
        let half = |o: u32| psx.bus.peek8(rect + o) as i32 | (psx.bus.peek8(rect + o + 1) as i8 as i32) << 8;
        (rect != 0).then(|| {
            assert_eq!((half(2), half(6)), (24, 12));
            (half(0), half(4))
        })
    }

    #[test]
    fn column_codes_clear_the_text_area_only() {
        let widths = [105, 105, 96, 156, 180, 160, 100];
        for code in 0x16..=0x1Cu32 {
            let w = widths[code as usize - 0x16];
            for x in [0, 128] {
                for pos in [0u32, 6, 60, 77, 100, 127, 141, 172, 200, 250] {
                    let from = (x + pos) as i32 - if code == 0x16 { 6 } else { 0 };
                    let end = if code == 0x1C { x as i32 + 128 } else { 256 };
                    let want = w.min(end - from);
                    assert_eq!(column(true, code, x, pos), (want > 0).then_some((from, want)), "code {code:#x} at {x}+{pos}");
                }
            }
        }
        // As shipped: past the end.
        assert_eq!(column(false, 0x16, 128, 60), Some((182, 105)));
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
