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
//! **Hands drawn behind their sleeves in the menus** (all three releases).
//! The Player page shows the tamer big (and the Digimon page the partner),
//! drawn by `renderDigiviceEntity` (USA 0x800BEEBC, Europe 0x800C5354, Japan
//! 0x800C6A90) into an ordering table of its own: 512 entries (`length` 9),
//! filled with `GsSortObject4J(obj, ot, 5, ...)`. A polygon's place is its
//! `AVSZ3/4` (ZSF3 0x155, ZSF4 0x100: average depth / 4) >> 5, so each bucket
//! is 128 units deep; the field sorts the same models with shift 2, 16 units.
//! That coarse, the open end of the tamer's left sleeve (on the right of the
//! picture) is drawn over the back of his hand, which looks cut off from the
//! arm. Shifts 5, 4 and 3 all show it, 2 (the field's) and finer don't. The
//! two tables lie in `TEXTURE_BUFFER` 0x2000 bytes apart (0x80088828 and
//! 0x8008A828 on all three releases), room for 2048 entries each: the fix
//! makes them that long (`li 9` → `li 11`, both stores) and sorts with shift
//! 2, which holds depths up to 32767 (the menu camera stands 3500 units from
//! the origin and every Digimon's `RAISE_DATA` view spot lies between them).
//! Nothing else is kept there while the menus draw models (script arrays
//! start at the tables' own headers; Battle Mode's list and the card
//! directory lie past 0x80088800 + 0x4800). Pulling the whole hand nearer
//! instead doesn't work: its wrist, meant to stay inside the sleeve, then
//! shows over the jacket.
//!
//! 1.13.3 turned the tamer's wrists straight in the standing pose instead
//! (`CHDAT/MMD0/BOYS.MMD`, read whole into `TAMER_MODEL_BUFFER`: USA
//! 0x801A1398, Europe 0x801B83E8, Japan 0x801B84A8; standing pose at +0x3B70,
//! wrists' z rotation -248 at +0x3BB2 and +0x3BD6), which left the left hand
//! behind its sleeve and pulled the right one out of his. A save state keeps
//! that pose until the model is read again, so the shipped one is written
//! back wherever the arms hold 1.13.3's.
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
//!
//! **The trading Mojyamon in Freezeland** (all three releases). Three
//! Mojyamon trade items (`openMojyamonShop`, the script's `CALL_ROUTINE 2`;
//! each has three trades, triggers 5..13), and after each trade, and on
//! entering their map, each does one of three dances by how many of his
//! trades are done (`PLAY_ANIMATION id 29/30/31`, looping). Two bugs:
//!
//! * The one on the first Freezeland map (map 134, DG.SCN script 129, Japan
//!   122; NPC 7) never danced: his script names NPC 5 in all ten of its
//!   `PLAY_ANIMATION`s, and that map has no NPC 5 (the other two, on map 133,
//!   are 5 and 6). The fix points them at 7, in the script file on the
//!   virtual disc (`fix_disc`; the map's script runs its entering section in
//!   the frame it is read, too soon for a patch in RAM). The script is found
//!   by what it does (`SET_PSTAT 254 7`, `SET_PSTAT 249 0`, `CALL_ROUTINE 2`):
//!   SCN/DG.SCN (USA, Japan), SCN/DG0.SCN (Europe, the only one it reads).
//! * Dances 30 and 31 move him about his spot and back, and every start of
//!   an animation (`startAnimation`) takes the place he is at as its start.
//!   Talking to him turns him to the tamer and stands him where the dance had
//!   taken him, and the trade's (or the talk's) dance then starts from there:
//!   each talk moved him a little, towards the tamer (12 talks: ~140 units),
//!   until he stood in a wall or in the way. The fix rewrites
//!   `scriptNPCStartAnimation` (USA 0x800B78C4, Europe 0x800BC4D8, Japan
//!   0x800BDA34) in its own words, ending in a jump to `startAnimation`
//!   instead of a call, which leaves room to put an NPC of type 170 (the
//!   trading Mojyamon; only their scripts give it animations 29..31) back on
//!   its map spot (`MAP_DIGIMON_TABLE[i]` x, z at +0xA8/+0xAC) before one of
//!   those dances starts. Every other NPC and animation is started as before.
//!   The word a call of `startAnimation` returned to, and the epilogue it
//!   leads to, stay as shipped, for a state saved in that call.

use dwrc_disc::iso9660::IsoFs;
use dwrc_disc::PsxExe;
use dwrc_mods::disc::DiscContext;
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

/// The menus' model sort (see the module notes) on each release:
/// `renderDigiviceEntity`, the table length's `li` words (shipped 9) and the
/// sort's shift `li a2, 5`, with their registers.
struct MenuSort {
    serial: &'static str,
    function: u32,
    lengths: &'static [u32],
    length_reg: u32,
    shift: u32,
}

const MENU_SORTS: [MenuSort; 3] = [
    MenuSort { serial: "SLUS-01032", function: 0x800B_EEBC, lengths: &[0x800B_EEE8], length_reg: 4, shift: 0x800B_F114 },
    MenuSort { serial: "SLES-02914", function: 0x800C_5354, lengths: &[0x800C_5370, 0x800C_5390], length_reg: 3, shift: 0x800C_5674 },
    MenuSort { serial: "SLPS-01797", function: 0x800C_6A90, lengths: &[0x800C_6AAC, 0x800C_6ACC], length_reg: 3, shift: 0x800C_6DC0 },
];

/// `addiu <reg>, zero, <v>`.
const fn li(reg: u32, v: u32) -> u32 {
    0x2400_0000 | reg << 16 | v
}

/// The menus' tables: 2048 entries, depth / 16 (as the field sorts).
const MENU_SORT_LENGTH: (u32, u32) = (9, 11);
const MENU_SORT_SHIFT: (u32, u32) = (5, 2);

/// The finer menu sort, written while the executable is in RAM (the
/// function's first words), if the executable is the shipped one.
fn menu_sort_patches(serial: &str, exe: &PsxExe) -> Vec<MemoryPatch> {
    let Some(m) = MENU_SORTS.iter().find(|m| m.serial == serial) else {
        return Vec::new();
    };
    let lengths_ok = m.lengths.iter().all(|&at| exe_word(exe, at) == Some(li(m.length_reg, MENU_SORT_LENGTH.0)));
    let Some(head) = exe_bytes(exe, m.function, 16).filter(|_| lengths_ok && exe_word(exe, m.shift) == Some(li(6, MENU_SORT_SHIFT.0))) else {
        log::warn!("{serial}: unexpected executable; the menu model fix left out");
        return Vec::new();
    };
    let cond = Some((m.function, head.to_vec()));
    let mut out: Vec<MemoryPatch> = m.lengths.iter().map(|&at| MemoryPatch::always(at, li(m.length_reg, MENU_SORT_LENGTH.1).to_le_bytes().to_vec(), cond.clone())).collect();
    out.push(MemoryPatch::always(m.shift, li(6, MENU_SORT_SHIFT.1).to_le_bytes().to_vec(), cond));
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

/// The arms' pose as 1.13.3 left it: both wrists' z rotation 0.
fn arms_1_13_3() -> [i16; 36] {
    let mut p = ARMS_SHIPPED;
    for i in WRISTS_Z {
        p[i] = 0;
    }
    p
}

/// Puts the shipped wrists back where a state holds 1.13.3's pose (see the
/// module notes), from the first wrist on.
fn hands_restore_patch(serial: &str) -> Option<MemoryPatch> {
    let &(_, buffer) = TAMER_MODEL_BUFFERS.iter().find(|(s, _)| *s == serial)?;
    let bytes = |p: &[i16]| p.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let at = buffer + ARMS_POSE;
    Some(MemoryPatch::always(at + 2 * WRISTS_Z[0] as u32, bytes(&ARMS_SHIPPED[WRISTS_Z[0]..=WRISTS_Z[1]]), Some((at, bytes(&arms_1_13_3())))))
}

/// The script file on each release.
const SCRIPT_FILES: [(&str, &str); 3] = [("SLUS-01032", "SCN/DG.SCN"), ("SLES-02914", "SCN/DG0.SCN"), ("SLPS-01797", "SCN/DG.SCN")];

/// The map 134 trader's script, by what it does: `SET_PSTAT 254 7` (he is
/// the dialogue's owner), `SET_PSTAT 249 0` (his trades), `CALL_ROUTINE 2`.
const TRADER_SIGNATURE: [u8; 10] = [0x1E, 0x00, 0xFE, 0x07, 0x1E, 0x00, 0xF9, 0x00, 0x64, 0x02];

/// His dances: `PLAY_ANIMATION` (0x56, a pad byte, the NPC, the animation),
/// five on entering the map and five after a trade.
const TRADER_DANCES: usize = 10;

/// Points the map 134 trader's dances at him (see the module notes) in a
/// script file (a u32 offset per script, then the scripts): whether it held
/// the shipped script.
fn fix_trader_script(scn: &mut [u8]) -> bool {
    let word = |s: &[u8], o: usize| s.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let Some(count) = word(scn, 0).map(|first| first / 4) else { return false };
    let starts: Vec<usize> = (0..count).filter_map(|i| word(scn, 4 * i)).filter(|&o| o < scn.len()).collect();
    for &start in &starts {
        let end = starts.iter().copied().filter(|&o| o > start).min().unwrap_or(scn.len());
        let script = &scn[start..end];
        let Some(call) = script.windows(TRADER_SIGNATURE.len()).position(|w| w == TRADER_SIGNATURE) else { continue };
        // The live script's: the slot also holds an older copy after its end,
        // never run, left as it is.
        let dances: Vec<usize> = (0..script.len().saturating_sub(3)).filter(|&i| script[i..i + 3] == [0x56, 0x00, 0x05] && (29..=31).contains(&script[i + 3])).take(TRADER_DANCES).collect();
        let half = TRADER_DANCES / 2;
        if dances.len() != TRADER_DANCES || !(dances[half - 1] < call && call < dances[half]) {
            return false;
        }
        for i in dances {
            scn[start + i + 2] = 7;
        }
        return true;
    }
    false
}

/// The disc part of DW1 Bug Fixes, written into the virtual disc before the
/// mods' changes (a mod editing the same file starts from the fixed one):
/// how many fixes were made (logged when the release has one and the disc
/// isn't as expected).
pub fn fix_disc(serial: &str, ctx: &mut DiscContext) -> usize {
    let Some(&(_, path)) = SCRIPT_FILES.iter().find(|(s, _)| *s == serial) else { return 0 };
    let fixed = (|| -> anyhow::Result<bool> {
        let fs = IsoFs::mount(ctx.disc)?;
        let entry = fs.find(ctx.disc, path)?.ok_or_else(|| anyhow::anyhow!("{path} missing"))?;
        let old = fs.read(ctx.disc, &entry)?;
        let mut new = old.clone();
        if !fix_trader_script(&mut new) {
            return Ok(false);
        }
        // Only the sectors that changed.
        let changed: Vec<usize> = (0..new.len()).filter(|&i| new[i] != old[i]).collect();
        let (first, last) = (changed[0] / 2048, changed[changed.len() - 1] / 2048);
        ctx.write_data(entry.lba + first as u32, &new[first * 2048..((last + 1) * 2048).min(new.len())], false)?;
        Ok(true)
    })();
    match fixed {
        Ok(true) => 1,
        Ok(false) => {
            log::warn!("{serial}: unexpected {path}; the Freezeland trader's dance fix left out");
            0
        }
        Err(e) => {
            log::warn!("{serial}: {path}: {e}; the Freezeland trader's dance fix left out");
            0
        }
    }
}

/// `scriptNPCStartAnimation(u8 scriptId, u8 animId)` on a release, and what
/// the fixed one uses (see the module notes).
struct Trader {
    serial: &'static str,
    func: u32,
    /// Its length in words.
    len: usize,
    entity_table: u32,
    npc_entities: u32,
    digimon_table: u32,
    start_animation: u32,
    /// The game's gp, when `MAP_DIGIMON_TABLE` is near it (one word less).
    gp: Option<u32>,
    /// Words kept as shipped: the return from `startAnimation` (the word
    /// after the call's delay slot) up to the epilogue it leads to.
    keep: &'static [std::ops::Range<usize>],
    /// Where the loop's step goes (in words).
    next: usize,
}

const TRADERS: [Trader; 3] = [
    Trader {
        serial: "SLUS-01032",
        func: 0x800B_78C4,
        len: 35,
        entity_table: 0x8012_F344,
        npc_entities: 0x8015_5828,
        digimon_table: 0x8013_CB50,
        start_animation: 0x800C_1A04,
        gp: Some(0x8013_BB2C),
        keep: &[23..25, 32..35],
        next: 25,
    },
    Trader {
        serial: "SLES-02914",
        func: 0x800B_C4D8,
        len: 45,
        entity_table: 0x8013_A4AC,
        npc_entities: 0x8016_C878,
        digimon_table: 0x8014_4118,
        start_animation: 0x800C_8A20,
        gp: None,
        keep: &[32..45],
        next: 24,
    },
    Trader {
        serial: "SLPS-01797",
        func: 0x800B_DA34,
        len: 45,
        entity_table: 0x8013_D7D4,
        npc_entities: 0x8016_C938,
        digimon_table: 0x8014_6E3C,
        start_animation: 0x800C_A258,
        gp: None,
        keep: &[32..45],
        next: 24,
    },
];

/// The NPC type of the trading Mojyamon, and his dances.
const TRADER_TYPE: u16 = 170;
const TRADER_ANIMS: std::ops::RangeInclusive<u8> = 29..=31;

/// `scriptNPCStartAnimation` as shipped: the USA one, or Europe's and
/// Japan's (the same code at other addresses).
fn trader_shipped(t: &Trader) -> Vec<u32> {
    if t.len == 35 {
        return vec![
            0x27BD_FFE8, 0x3C06_8015, 0xAFBF_0010, 0x24C6_5828, 0x0000_3821, 0x1000_0016, 0x2408_0002, 0x3C02_8013, 0x0008_1880, 0x2442_F344, //
            0x0043_1021, 0x8C42_0000, 0x0000_0000, 0x1440_0003, 0x0000_0000, 0x1000_000A, 0x24C6_0068, 0x90C2_0065, 0x0000_0000, 0x1444_0005, //
            0x0000_0000, 0x0C03_0681, 0x00C0_2021, 0x1000_0008, 0x8FBF_0010, 0x24C6_0068, 0x20E7_0001, 0x2108_0001, 0x28E1_0008, 0x1420_FFE9, //
            0x0000_0000, 0x8FBF_0010, 0x0000_0000, 0x03E0_0008, 0x27BD_0018,
        ];
    }
    let (npc, table) = (t.npc_entities, t.entity_table);
    vec![
        0x27BD_FFE0, 0xAFBF_0018, 0xAFB1_0014, 0xAFB0_0010, 0xAFA4_0020, 0xAFA5_0024, lui(S0, hi(npc)), addiu(S0, S0, lo(npc)), 0x0000_8821, 0x1000_001A, //
        0x0000_0000, 0x2222_0002, 0x0002_1880, lui(V0, hi(table)), addiu(V0, V0, lo(table)), 0x0043_1021, 0x8C42_0000, 0x0000_0000, 0x1440_0004, 0x0000_0000, //
        0x2610_0068, 0x1000_000D, 0x0000_0000, 0x9203_0065, 0x93A2_0020, 0x0000_0000, 0x1462_0007, 0x0000_0000, 0x83A5_0024, 0x0200_2021, //
        jal(t.start_animation), 0x0000_0000, 0x1000_0006, 0x0000_0000, 0x2610_0068, 0x2231_0001, 0x2A21_0008, 0x1420_FFE5, 0x0000_0000, 0x8FBF_0018, //
        0x8FB1_0014, 0x8FB0_0010, 0x27BD_0020, 0x03E0_0008, 0x0000_0000,
    ]
}

/// The fixed `scriptNPCStartAnimation`, word by word: `None` = kept as shipped.
///
/// ```text
///       a2 = NPC_ENTITIES, t1 = &ENTITY_TABLE[2], t2 = MAP_DIGIMON_TABLE
///       t3 = t1 + 32, t5 = animId - 29 < 3
/// loop: if (*t1 && npc->scriptId == scriptId) {
///           if (npc->type == 170 && t5) npc->posData->location.x, z = t2->posX, posZ
///           goto startAnimation(npc, animId)        (j, its return is ours)
///       }
/// next: t1 += 4, a2 += 0x68, t2 += 0xC4; until t1 == t3; return
/// ```
fn trader_fixed(t: &Trader) -> Vec<Option<u32>> {
    let mut c = vec![lui(A2, hi(t.npc_entities)), addiu(A2, A2, lo(t.npc_entities)), lui(T1, hi(t.entity_table + 8)), addiu(T1, T1, lo(t.entity_table + 8))];
    match t.gp {
        Some(gp) => c.push(addiu(T2, GP, (t.digimon_table.wrapping_sub(gp)) as u16)),
        None => c.extend([lui(T2, hi(t.digimon_table)), addiu(T2, T2, lo(t.digimon_table))]),
    }
    c.extend([addiu(T3, T1, 32), addiu(T5, A1, (-(*TRADER_ANIMS.start() as i16)) as u16), sltiu(T5, T5, TRADER_ANIMS.len() as u16)]);
    let top = c.len();
    c.extend([lw(V0, 0, T1), lbu(V1, 101, A2)]);
    let empty = c.len();
    c.extend([0, lw(V0, 0, A2)]); // beq v0, zero, next; the NPC's type
    let other = c.len();
    c.extend([0, lw(V1, 4, A2)]); // bne v1, a0, next; posData
    c.extend([xori(V0, V0, TRADER_TYPE), sltu(V0, V0, T5)]);
    let dance = c.len();
    c.extend([0, lh(V0, 0xA8, T2), lh(T4, 0xAC, T2), sw(V0, 0x78, V1), sw(T4, 0x80, V1)]); // beq v0, zero, call
    let call = c.len();
    c.extend([j(t.start_animation), addu(A0, A2, ZERO)]);
    debug_assert!(c.len() <= t.next && t.keep.iter().all(|r| r.start >= c.len() && (r.end <= t.next || r.start >= t.next + 6)));
    c[empty] = branch(0x1000_0000, V0, ZERO, empty, t.next);
    c[other] = branch(0x1400_0000, V1, A0, other, t.next);
    c[dance] = branch(0x1000_0000, V0, ZERO, dance, call);
    let step = [addiu(T1, T1, 4), addiu(A2, A2, 0x68), branch(0x1400_0000, T1, T3, t.next + 2, top), addiu(T2, T2, 0xC4), 0x03E0_0008, 0];
    let mut out: Vec<Option<u32>> = vec![Some(0); t.len];
    for (i, w) in c.into_iter().enumerate() {
        out[i] = Some(w);
    }
    for (i, w) in step.into_iter().enumerate() {
        out[t.next + i] = Some(w);
    }
    for r in t.keep {
        for w in &mut out[r.clone()] {
            *w = None;
        }
    }
    out
}

/// The trader's spot fix (see the module notes) for this release, written
/// while the executable is in RAM (the 16 bytes after the function), if the
/// function is the shipped one.
fn trader_patches(serial: &str, exe: &PsxExe) -> Vec<MemoryPatch> {
    let Some(t) = TRADERS.iter().find(|t| t.serial == serial) else { return Vec::new() };
    let shipped = trader_shipped(t);
    let guard = exe_bytes(exe, t.func + 4 * t.len as u32, 16).map(|b| (t.func + 4 * t.len as u32, b.to_vec()));
    if guard.is_none() || shipped.iter().enumerate().any(|(i, &w)| exe_word(exe, t.func + 4 * i as u32) != Some(w)) {
        log::warn!("{serial}: unexpected executable; the Freezeland trader's spot fix left out");
        return Vec::new();
    }
    let mut runs: Vec<(u32, Vec<u8>)> = Vec::new();
    for (i, w) in trader_fixed(t).into_iter().enumerate() {
        let (Some(w), at) = (w, t.func + 4 * i as u32) else { continue };
        match runs.last_mut() {
            Some((start, b)) if *start + b.len() as u32 == at => b.extend(w.to_le_bytes()),
            _ => runs.push((at, w.to_le_bytes().to_vec())),
        }
    }
    runs.into_iter().map(|(at, b)| MemoryPatch::always(at, b, guard.clone())).collect()
}

// Just enough of an R3000 assembler for the code above.
const ZERO: u32 = 0;
const V0: u32 = 2;
const V1: u32 = 3;
const A0: u32 = 4;
const A1: u32 = 5;
const A2: u32 = 6;
const T1: u32 = 9;
const T2: u32 = 10;
const T3: u32 = 11;
const T4: u32 = 12;
const T5: u32 = 13;
const S0: u32 = 16;
const GP: u32 = 28;

fn hi(addr: u32) -> u16 {
    (addr.wrapping_add(0x8000) >> 16) as u16
}
fn lo(addr: u32) -> u16 {
    addr as u16
}
fn imm(op: u32, rt: u32, rs: u32, imm: u16) -> u32 {
    op << 26 | rs << 21 | rt << 16 | imm as u32
}
fn lui(rt: u32, v: u16) -> u32 {
    imm(0x0F, rt, 0, v)
}
fn addiu(rt: u32, rs: u32, v: u16) -> u32 {
    imm(0x09, rt, rs, v)
}
fn sltiu(rt: u32, rs: u32, v: u16) -> u32 {
    imm(0x0B, rt, rs, v)
}
fn xori(rt: u32, rs: u32, v: u16) -> u32 {
    imm(0x0E, rt, rs, v)
}
fn lh(rt: u32, off: u16, rs: u32) -> u32 {
    imm(0x21, rt, rs, off)
}
fn lw(rt: u32, off: u16, rs: u32) -> u32 {
    imm(0x23, rt, rs, off)
}
fn lbu(rt: u32, off: u16, rs: u32) -> u32 {
    imm(0x24, rt, rs, off)
}
fn sw(rt: u32, off: u16, rs: u32) -> u32 {
    imm(0x2B, rt, rs, off)
}
fn sltu(rd: u32, rs: u32, rt: u32) -> u32 {
    rs << 21 | rt << 16 | rd << 11 | 0x2B
}
fn addu(rd: u32, rs: u32, rt: u32) -> u32 {
    rs << 21 | rt << 16 | rd << 11 | 0x21
}
fn j(target: u32) -> u32 {
    0x0800_0000 | (target >> 2 & 0x03FF_FFFF)
}
fn jal(target: u32) -> u32 {
    0x0C00_0000 | (target >> 2 & 0x03FF_FFFF)
}
/// `beq`/`bne` (`op`) at word `from` to word `to` of the same function.
fn branch(op: u32, rs: u32, rt: u32, from: usize, to: usize) -> u32 {
    op | rs << 21 | rt << 16 | ((to as i32 - from as i32 - 1) as u32 & 0xFFFF)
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
    let mut out: Vec<MemoryPatch> = hands_restore_patch(serial).into_iter().collect();
    out.extend(menu_sort_patches(serial, exe));
    out.extend(trader_patches(serial, exe));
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
        put(TRADERS[0].func, &words(&trader_shipped(&TRADERS[0])));
        let m = &MENU_SORTS[0];
        put(m.function, &words(&MENU_SORT_HEAD));
        put(m.lengths[0], &li(m.length_reg, MENU_SORT_LENGTH.0).to_le_bytes());
        put(m.shift, &li(6, MENU_SORT_SHIFT.0).to_le_bytes());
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

    /// A stand-in for `renderDigiviceEntity`'s first words (the sort's guard).
    const MENU_SORT_HEAD: [u32; 4] = [0x27BD_FF48, 0xAFBF_00B0, 0xAFB6_00A8, 0xAFB5_00A4];

    /// The USA menu sort's patches: the length, the shift.
    const MENU_SORT: usize = 2;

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
        assert_eq!(p.len(), 1 + MENU_SORT + TRADER_RUNS + 3 + COLUMN_RUNS + SAVE_NAMES + 1 + TITLES.len());
        // Europe and Japan: the restored wrists (and the menu sort and the
        // trader with their own executable).
        assert_eq!(patches("SLES-02914", &exe).len(), 1);
        assert!(patches("SLUS-01193", &exe).is_empty());
        // Another build of the executable keeps its jukebox (the battle
        // results fix checks the battle overlay in RAM instead).
        let mut other = usa_exe();
        other.text[(PAD_WITH_SPACES - other.load_addr) as usize] ^= 1;
        assert_eq!(patches("SLUS-01032", &other).len(), 1 + MENU_SORT + TRADER_RUNS + 3 + COLUMN_RUNS + SAVE_NAMES);
        other.text[(TRADERS[0].func + 8 - other.load_addr) as usize] ^= 1;
        assert_eq!(patches("SLUS-01032", &other).len(), 1 + MENU_SORT + 3 + COLUMN_RUNS + SAVE_NAMES);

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
    fn the_menus_sort_models_as_finely_as_the_field() {
        let exe = usa_exe();
        let m = &MENU_SORTS[0];
        let bios = vec![0u8; 512 * 1024];
        let mut psx = Psx::new(&bios, VideoStandard::Ntsc);
        let mut p = menu_sort_patches("SLUS-01032", &exe);
        assert_eq!(p.len(), MENU_SORT);
        for x in &mut p {
            x.apply(&mut psx.bus);
        }
        assert_eq!(psx.bus.peek32(m.shift), 0, "nothing written before the executable is in RAM");
        for (i, w) in MENU_SORT_HEAD.iter().enumerate() {
            psx.bus.poke32(m.function + 4 * i as u32, *w);
        }
        psx.bus.poke32(m.lengths[0], li(4, 9));
        psx.bus.poke32(m.shift, li(6, 5));
        for x in &mut p {
            x.apply(&mut psx.bus);
        }
        assert_eq!(psx.bus.peek32(m.lengths[0]), 0x2404_000B); // addiu a0, zero, 11
        assert_eq!(psx.bus.peek32(m.shift), 0x2406_0002); // addiu a2, zero, 2
        // 2048 entries hold every depth up to 32767: AVSZ (depth / 4) >> 2.
        assert_eq!(1u32 << MENU_SORT_LENGTH.1, 0x2000 / 4);
        assert!((32767 / 4) >> MENU_SORT_SHIFT.1 < 1 << MENU_SORT_LENGTH.1);
        // Another executable keeps its sort.
        let mut other = usa_exe();
        other.text[(m.shift - other.load_addr) as usize] ^= 1;
        assert!(menu_sort_patches("SLUS-01032", &other).is_empty());
    }

    #[test]
    fn the_wrists_of_1_13_3_are_put_back() {
        let bios = vec![0u8; 512 * 1024];
        let mut psx = Psx::new(&bios, VideoStandard::Ntsc);
        let at = 0x801B_83E8 + ARMS_POSE;
        let mut p = hands_restore_patch("SLES-02914").unwrap();
        let pose = |psx: &Psx| (0..36).map(|i| psx.bus.peek16(at + 2 * i) as i16).collect::<Vec<i16>>();
        let put = |psx: &mut Psx, pose: &[i16]| {
            for (i, v) in pose.iter().enumerate() {
                psx.bus.poke16(at + 2 * i as u32, *v as u16);
            }
        };
        // The shipped pose stays as it is.
        put(&mut psx, &ARMS_SHIPPED);
        p.apply(&mut psx.bus);
        assert_eq!(pose(&psx), ARMS_SHIPPED);
        // 1.13.3's gets the shipped wrists back.
        put(&mut psx, &arms_1_13_3());
        p.apply(&mut psx.bus);
        assert_eq!(pose(&psx), ARMS_SHIPPED);
        // The wrists in the file: bone 6's and bone 9's z rotation.
        assert_eq!(ARMS_POSE + 2 * WRISTS_Z[0] as u32, 0x3BB2);
        assert_eq!(ARMS_POSE + 2 * WRISTS_Z[1] as u32, 0x3BD6);
    }

    /// The USA trader fix's runs of words: the code up to the kept return,
    /// the loop's step after it.
    const TRADER_RUNS: usize = 2;

    #[test]
    fn the_map_134_trader_dances_himself() {
        // A script file of three scripts; the second is the trader's: five
        // dances, the trade, five dances, then an older copy after its end.
        let dance = |a: u8| [0x56, 0x00, 0x05, a];
        let mut trader = vec![0x19, 0x00];
        for a in [29, 30, 30, 30, 31] {
            trader.extend(dance(a));
        }
        trader.extend(TRADER_SIGNATURE);
        for a in [29, 30, 30, 30, 31] {
            trader.extend([0x19, 0x00]);
            trader.extend(dance(a));
        }
        trader.extend([0xFE, 0xFF]);
        let live = trader.len();
        let stale = trader.clone();
        trader.extend(&stale);
        let other = [0x56, 0x00, 0x05, 0x1D, 0xFF].to_vec(); // NPC 5 elsewhere is left alone
        let mut scn = Vec::new();
        for o in [12, 12 + other.len(), 12 + other.len() + trader.len()] {
            scn.extend((o as u32).to_le_bytes());
        }
        scn.extend(&other);
        scn.extend(&trader);
        scn.extend(&other);
        let shipped = scn.clone();
        assert!(fix_trader_script(&mut scn));
        let changed: Vec<usize> = (0..scn.len()).filter(|&i| scn[i] != shipped[i]).collect();
        assert_eq!(changed.len(), TRADER_DANCES);
        let start = 12 + other.len();
        assert!(changed.iter().all(|&i| scn[i] == 7 && shipped[i] == 5 && i >= start && i < start + live));
        // Not as shipped: left alone.
        let mut odd = shipped.clone();
        odd[start + 4] = 0x57;
        let before = odd.clone();
        assert!(!fix_trader_script(&mut odd));
        assert_eq!(odd, before);
        assert!(!fix_trader_script(&mut [0u8; 3]));
    }

    const STUB_A0: u32 = 0x7F00; // where the stub startAnimation writes its arguments
    const HOME: [(i16, i16); 4] = [(100, -200), (2012, -3381), (392, -2355), (733, -1881)];

    /// A console with four NPCs (slot 0 not on the map, 1: Mojyamon 5, 2: a
    /// type 57 as 6, 3: Mojyamon 7), each off its spot, a stub
    /// `startAnimation`, and `scriptNPCStartAnimation` as shipped or fixed.
    fn npc_console(t: &Trader, fixed: bool) -> Psx {
        let bios = vec![0u8; 512 * 1024];
        let mut psx = Psx::new(&bios, VideoStandard::Ntsc);
        for (i, w) in trader_shipped(t).iter().enumerate() {
            psx.bus.poke32(t.func + 4 * i as u32, *w);
        }
        if fixed {
            for (i, w) in trader_fixed(t).iter().enumerate() {
                if let Some(w) = w {
                    psx.bus.poke32(t.func + 4 * i as u32, *w);
                }
            }
        }
        for (i, w) in [sw(A0, STUB_A0 as u16, ZERO), sw(A1, STUB_A0 as u16 + 4, ZERO), 0x03E0_0008, 0].iter().enumerate() {
            psx.bus.poke32(t.start_animation + 4 * i as u32, *w);
        }
        for (slot, (ty, id)) in [(170u32, 5u8), (170, 5), (57, 6), (170, 7)].into_iter().enumerate() {
            let npc = t.npc_entities + 0x68 * slot as u32;
            let pos = 0x8018_0000 + 0x100 * slot as u32;
            psx.bus.poke32(t.entity_table + 8 + 4 * slot as u32, if slot == 0 { 0 } else { npc });
            psx.bus.poke32(npc, ty);
            psx.bus.poke32(npc + 4, pos);
            psx.bus.poke8(npc + 101, id);
            let (x, z) = HOME[slot];
            psx.bus.poke16(t.digimon_table + 0xC4 * slot as u32 + 0xA8, x as u16);
            psx.bus.poke16(t.digimon_table + 0xC4 * slot as u32 + 0xAC, z as u16);
            psx.bus.poke32(pos + 0x78, (x as i32 + 40) as u32);
            psx.bus.poke32(pos + 0x7C, 7);
            psx.bus.poke32(pos + 0x80, (z as i32 - 30) as u32);
        }
        psx.cpu.set_reg(GP as usize, 0x8013_BB2C);
        psx.cpu.set_reg(29, 0x801F_FF00);
        psx
    }

    /// Runs `pc` until it returns to `ret` (at most 2000 instructions).
    fn run_to(psx: &mut Psx, pc: u32, ret: u32) {
        psx.cpu.set_pc(pc);
        let mut steps = 0;
        while psx.cpu.pc != ret {
            psx.cpu.step(&mut psx.bus);
            steps += 1;
            assert!(steps < 2000, "runs away at {:#x}", psx.cpu.pc);
        }
    }

    /// `scriptNPCStartAnimation(id, anim)`: the NPC startAnimation got (0 =
    /// none), the animation, and every NPC's x, y, z after it.
    fn start(t: &Trader, fixed: bool, id: u32, anim: u32) -> (u32, u32, Vec<(i32, i32, i32)>) {
        const RET: u32 = 0x8000_1000;
        let mut psx = npc_console(t, fixed);
        psx.cpu.set_reg(4, id);
        psx.cpu.set_reg(5, anim);
        psx.cpu.set_reg(31, RET);
        run_to(&mut psx, t.func, RET);
        assert_eq!(psx.cpu.reg(29), 0x801F_FF00);
        let spots = (0..4).map(|s| 0x8018_0000 + 0x100 * s).map(|p| (psx.bus.peek32(p + 0x78) as i32, psx.bus.peek32(p + 0x7C) as i32, psx.bus.peek32(p + 0x80) as i32)).collect();
        (psx.bus.peek32(STUB_A0), psx.bus.peek32(STUB_A0 + 4) & 0xFF, spots)
    }

    #[test]
    fn the_traders_dances_start_on_their_spot() {
        for t in &TRADERS {
            assert_eq!(trader_fixed(t).len(), t.len);
            let npc = |slot: u32| t.npc_entities + 0x68 * slot;
            for (id, anim) in [(5, 29), (5, 30), (5, 31), (5, 0), (5, 28), (5, 32), (6, 30), (7, 31), (7, 2), (9, 30), (0, 0)] {
                let (old_npc, old_anim, old_spots) = start(t, false, id, anim);
                let (new_npc, new_anim, new_spots) = start(t, true, id, anim);
                // The same NPC started on the same animation, as shipped...
                assert_eq!((new_npc, new_anim), (old_npc, old_anim), "{} {id} {anim}", t.serial);
                let want = match id {
                    5 => npc(1),
                    6 => npc(2),
                    7 => npc(3),
                    _ => 0,
                };
                assert_eq!(new_npc, want, "{} {id} {anim}", t.serial);
                // ...and a trader starting a dance is back on his spot first.
                for slot in 0..4 {
                    let (x, z) = HOME[slot];
                    let dance = new_npc == npc(slot as u32) && slot != 2 && (29..=31).contains(&anim);
                    let off = (x as i32 + 40, 7, z as i32 - 30);
                    assert_eq!(old_spots[slot], off);
                    assert_eq!(new_spots[slot], if dance { (x as i32, 7, z as i32) } else { off }, "{} {id} {anim} slot {slot}", t.serial);
                }
            }
        }
    }

    #[test]
    fn a_call_saved_in_startanimation_still_returns() {
        // A state saved inside the shipped function's call of startAnimation
        // returns to the kept word after the call, which leads to the shipped
        // epilogue: the caller's ra, sp and saved registers come back.
        const CALLER: u32 = 0x8000_2000;
        for t in &TRADERS {
            let mut psx = npc_console(t, true);
            let sp = 0x801F_FF00 - if t.len == 35 { 24 } else { 32 };
            psx.cpu.set_reg(29, sp);
            let ra_at = if t.len == 35 { 16 } else { 24 };
            psx.bus.poke32(sp + ra_at, CALLER);
            if t.len != 35 {
                psx.bus.poke32(sp + 16, 0x1111_1111);
                psx.bus.poke32(sp + 20, 0x2222_2222);
            }
            let landing = t.keep[0].start;
            assert_eq!(trader_shipped(t)[landing - 2], jal(t.start_animation));
            run_to(&mut psx, t.func + 4 * landing as u32, CALLER);
            assert_eq!(psx.cpu.reg(29), 0x801F_FF00, "{}", t.serial);
            if t.len != 35 {
                assert_eq!((psx.cpu.reg(16), psx.cpu.reg(17)), (0x1111_1111, 0x2222_2222));
            }
        }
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
