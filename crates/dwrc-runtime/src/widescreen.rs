//! Widescreen: more of the picture at the sides, nothing stretched.
//!
//! The games draw 3D scenes with polygons that reach past the edges of the
//! 4:3 screen, and the console's GPU clips them there. With widescreen on,
//! the GPU model also draws those parts into strips beside the picture
//! (`dwrc_psx::gpu::wide`), so frames come out wider (426×240 instead of
//! 320×240 for 16:9) with square pixels as before. The middle of the
//! picture is the console's own, pixel for pixel, and the console runs
//! exactly as it does without widescreen: only the host draws more.
//!
//! What the strips show is what the game sent past the edges. Pictures the
//! games draw flat (menus, text, movies, pre-drawn screens) end at the 4:3
//! edges, so the strips stay black beside them.

use crate::config::Widescreen;
use dwrc_disc::{GameId, PsxExe};
use dwrc_psx::gpu::{Backdrop, UiRules};
use dwrc_psx::{HookAction, Psx};

/// Whether a game is shown in widescreen when it is switched on.
pub fn supported(game: GameId) -> bool {
    matches!(game, GameId::Dw1 | GameId::Dw2 | GameId::Dw3)
}

impl Widescreen {
    pub const ALL: [Widescreen; 4] = [Widescreen::Off, Widescreen::W16x9, Widescreen::W16x10, Widescreen::W21x9];

    pub fn label(self) -> &'static str {
        match self {
            Widescreen::Off => "Off",
            Widescreen::W16x9 => "16:9",
            Widescreen::W16x10 => "16:10",
            Widescreen::W21x9 => "21:9",
        }
    }

    /// The screen's width and height (None: off).
    pub fn ratio(self) -> Option<(u32, u32)> {
        match self {
            Widescreen::Off => None,
            Widescreen::W16x9 => Some((16, 9)),
            Widescreen::W16x10 => Some((16, 10)),
            Widescreen::W21x9 => Some((21, 9)),
        }
    }

    /// How much wider than 4:3 the picture is, as a fraction: 3w / 4h
    /// (16:9 gives 4/3).
    pub fn widening(self) -> Option<(u32, u32)> {
        let (w, h) = self.ratio()?;
        let (n, d) = (3 * w, 4 * h);
        let g = gcd(n, d);
        Some((n / g, d / g))
    }

    /// How much wider than 4:3 the picture is shown (1.0 when off).
    pub fn stretch(self) -> f32 {
        match self.widening() {
            Some((n, d)) => n as f32 / d as f32,
            None => 1.0,
        }
    }

    /// Reads "off", "16:9", "16:10" or "21:9".
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|w| w.label().eq_ignore_ascii_case(s))
    }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// How a game draws its UI, for Widescreen UI.
///
/// Digimon World 2003/3 keeps its UI pictures and text on texture pages 5,
/// 6 and 8 (VRAM x 320, 384 and 512, top half): battle menu, health panels,
/// Start menu, text boxes. Its 3D scenes, field backgrounds and characters
/// use other pages. Its bar fills are untextured, and the partner camera
/// feed in battle is drawn in its own small area inside the picture.
///
/// Digimon World 2's dungeon HUD (name, HP/EP) is on pages 7 and 15 in
/// small flat pieces (battle draws its 3D walls and floor on page 15 in
/// shaded polygons), its
/// letters on page 12 with CLUT row 248. In battle its panels and windows
/// are flat pieces on page 30 (the partner models on the same page are
/// shaded) and dim letters on page 12 rows 249-253, which the
/// dungeon floor also uses, in pieces of 30 pixels and more (letters are 7×18). The talk
/// portraits (page 12, rows 240-242) stay with their frames. Its dungeon walls are
/// untextured, so untextured shapes are not UI there. The world map's labels
/// share page 5 and its CLUT rows with the dungeon walls, so they stay.
/// Its full-screen menus (Continue, and Status, Items, Digimon, Save from
/// the world map and in dungeons) start with a backdrop of five 64×240
/// tiles across the screen, on the last CLUT row of their half of VRAM (page
/// 27 on the title, 7 on the world map, 31 in dungeons; the grid and signs
/// over it are other sizes). It is UI, so it holds the whole screen in place:
/// of the panels and letters on it only some are UI (which, depends on where
/// the menu was opened), and those near an edge left the others. Town floors
/// on those pages are 255 high.
///
/// Digimon World 2003's memory card screens (load, save) draw their panel
/// on pages 10 and 11 (CLUT rows 202-205 and 209-210), which hold the screen's
/// tiled background too (rows 206-208); without the panel its text, alone
/// near the left edge, went out to the edge. Its item and equipment screens
/// draw their panels and tiled background on pages 26 and 27 (rows 502-504):
/// all of it is UI there, and the background's tiles, past both edges, keep
/// the screen in place.
///
/// Digimon World 1 shares texture pages between its HUD and the map, so it
/// goes by page and CLUT row: the clock (page 30, rows 496-499), the field
/// status bars (page 5, rows 498-503, flat: the poop piles left in the
/// field are shaded triangles on rows 501-502 and stay in the scene; next to
/// the bars they moved with them), the battle command icon (page 31,
/// rows 496-497), the partner's HP/MP in battle (page 30, rows 491-492) and
/// battle text such as "Your Call" (page 27). The enemy's HP readout floats
/// over it in the scene (page 31 row 499, digits on page 22 row 496, outline
/// in lines), so it is left out. Map tiles are on rows 480-486, models on
/// 488-495 (other pages). Page 5 rows 488-495 hold item icons (shop and
/// bank lists) and window labels ("MENU", "PRICE", tabs), UI when flat and
/// bigger than 8×8: the windows' corners on row 492 are 5×5 pieces, which
/// follow their window as frame pieces. Items lying in the field use the
/// same icons; a hook marks those as scene (`install_item_sprites`). Rows
/// 240-255 of page 5 are the page's own empty bottom right, where nothing of
/// the game's has a palette: DW1 Expanded Roster's new items put their icons'
/// palettes there (x 352), so they count as UI the same way. Its
/// windows are untextured (a battle command window spans the screen, so what
/// it covers stays with it).
pub fn ui_rules(game: GameId) -> Option<UiRules> {
    match game {
        GameId::Dw3 => Some(UiRules {
            pages: vec![
                (Some(5), 0, 511, 0, false, 0),
                (Some(6), 0, 511, 0, false, 0),
                (Some(8), 0, 511, 0, false, 0),
                (Some(10), 202, 205, 0, true, 0),
                (Some(10), 209, 210, 0, true, 0),
                (Some(11), 202, 205, 0, true, 0),
                (Some(11), 209, 210, 0, true, 0),
                (Some(26), 502, 504, 0, true, 0),
                (Some(27), 502, 504, 0, true, 0),
            ],
            opaque: vec![],
            placed: vec![],
            untextured: true,
            flat_polygons: true,
            insets: true,
            stretch: true,
        }),
        GameId::Dw2 => Some(UiRules {
            pages: vec![(Some(7), 0, 511, 48, true, 0), (Some(15), 0, 511, 48, true, 0), (Some(12), 248, 248, 0, false, 0), (Some(12), 249, 253, 24, false, 0), (Some(30), 0, 511, 0, true, 0), (None, 255, 255, 240, true, 239), (None, 511, 511, 240, true, 239)],
            opaque: vec![],
            placed: vec![],
            untextured: false,
            flat_polygons: false,
            insets: false,
            stretch: false,
        }),
        GameId::Dw1 => Some(UiRules {
            // Page 30 row 482 is the battle's "PUSH" sign (field, tournament and Vs battles) and, semi-transparent,
            // the yellow rings around a stunned Digimon (ETCHI/MAHI.TMD), which touch the HUD up close.
            pages: vec![(Some(30), 491, 499, 0, false, 0), (Some(30), 482, 482, 0, true, 0), (Some(5), 496, 511, 0, true, 0), (Some(31), 496, 498, 0, false, 0), (Some(27), 0, 511, 0, false, 0), (Some(5), 488, 495, 0, true, 8), (Some(5), 240, 255, 0, true, 8)],
            opaque: vec![(30, 482, 482)],
            placed: vec![(31, 498, 498, dw1_charge_meters())],
            untextured: true,
            flat_polygons: false,
            insets: false,
            stretch: false,
        }),
    }
}

/// Where Digimon World 1 draws the meter filled with L1/R1 before a finisher
/// when it is part of the HUD: at a fixed place in tournaments
/// (`STD_renderFinisherChargeup`) and Vs battles (`VS_renderTargetCursor`,
/// one for each player). It is a 46×12 box and up to ten 4×6 segments, whose
/// palette (page 31, CLUT row 498) draws nothing else. In the other battles the
/// same pictures float above the partner (`BTL_initializeFinisherChargeup`
/// projects them there, never left of x 60 or right of 260), where they
/// would join whatever HUD they touch. The same on every release.
fn dw1_charge_meters() -> Vec<[i32; 4]> {
    let meter = |x: i32, y: i32| std::iter::once([x, x + 46, y, y + 12]).chain((0..10).map(move |i| [x + 3 + i * 4, x + 7 + i * 4, y + 3, y + 9]));
    [(20, 46), (254, 46)].into_iter().flat_map(|(x, y)| meter(x, y)).collect()
}

/// The backdrops a game tiles behind its screens with only as many tiles as
/// its 4:3 picture needs (see `Backdrop`): Digimon World 2003's item and
/// equipment screens scroll nine columns of 48×48 tiles (page 27, CLUT rows
/// 502-503) whose pictures repeat every second column. Digimon World 1's
/// fog is two layers drawn over the field, each 2×2
/// semi-transparent quads of 320×240 (page 11, CLUT row 486; one adds, the
/// other adds a quarter) scrolling their own way, so where a layer's two
/// columns meet the 4:3 picture's edge, the strip beyond had none of it.
/// Its ice attacks (Coelamon's, SLUS-01032) lay a grid of 32×32 additive
/// quads over the screen (page 25, CLUT row 506; each a random piece of the
/// ice, eleven columns from about x -27, shaking sideways), which stopped
/// some 30 px short of each side.
pub fn backdrops(game: GameId) -> Vec<Backdrop> {
    match game {
        GameId::Dw1 => vec![
            Backdrop { page: 11, rows: (486, 486), size: (320, 240), period: 320 },
            Backdrop { page: 25, rows: (506, 506), size: (32, 32), period: 32 },
        ],
        GameId::Dw3 => vec![Backdrop { page: 27, rows: (502, 503), size: (48, 48), period: 96 }],
        _ => Vec::new(),
    }
}

/// Switches widescreen on or off, with Widescreen UI when `ui` is set and
/// the game's UI is known (it lasts across resets, and can change at any time).
pub fn apply(psx: &mut Psx, game: GameId, w: Widescreen, ui: bool) {
    psx.bus.gpu.set_widescreen_ui(if ui { ui_rules(game) } else { None });
    psx.bus.gpu.set_widescreen_backdrops(backdrops(game));
    psx.bus.gpu.set_widescreen(w.widening());
}

/// Digimon World 1's field scroll limits (`0x800D7F68` on SLUS-01032), with
/// what to take from each word: the function's instructions, address
/// fields (`lui`, and loads/stores off `at` or `gp`) masked, as `(word, mask)`.
///
/// Every frame the field code calls it before it scrolls: it keeps the
/// scroll (a halfword per axis, in pixels) between 0 and the map's size
/// (a byte per axis, in 128-pixel tiles) less the screen (320×240), and
/// says per axis (flags at `a0`, `a1`) whether the scroll may move. When it
/// stops one, a companion word (gp-relative; the base it was set from at
/// the map's load, less the scroll) is reset to the base at that end.
///
/// Its callers: the camera following the player, a scripted camera pan
/// (`tickCameraMovement` in the dw_decomp decompilation: back to the player
/// after training, after "Agumon joins the city!") and a camera jump. The
/// pan's call is the first one after the function in the executable.
const DW1_SCROLL_LIMITS: [(u32, u32); 53] = {
    const F: u32 = 0xFFFF_FFFF;
    const A: u32 = 0xFFFF_0000;
    [
        (0x24020001, F), (0xACA20000, F), (0xAC820000, F), (0x3C010000, A), (0x84220000, A), (0x00000000, F), (0x04410007, F), (0x00401821, F),
        (0x87820000, A), (0x3C010000, A), (0xA4200000, A), (0xAF820000, A), (0x1000000E, F), (0xAC800000, F), (0x3C010000, A), (0x80220000, A),
        (0x00000000, F), (0x000211C0, F), (0x2042FEC0, F), (0x0043082A, F), (0x10200006, F), (0x00403021, F), (0x87820000, A), (0x3C010000, A),
        (0xA4260000, A), (0xAF820000, A), (0xAC800000, F), (0x3C010000, A), (0x84220000, A), (0x00000000, F), (0x04410007, F), (0x00401821, F),
        (0x87820000, A), (0x3C010000, A), (0xA4200000, A), (0xAF820000, A), (0x1000000E, F), (0xACA00000, F), (0x3C010000, A), (0x80220000, A),
        (0x00000000, F), (0x000211C0, F), (0x2042FF10, F), (0x0043082A, F), (0x10200006, F), (0x00402021, F), (0x87820000, A), (0x3C010000, A),
        (0xA4240000, A), (0xAF820000, A), (0xACA00000, F), (0x03E00008, F), (0x00000000, F),
    ]
};

/// The same function as the Europe and Japan executables have it (`0x800E16F0`
/// on SLES-02914, `0x800E2EF4` on SLPS-01797 rev 1), masked like
/// `DW1_SCROLL_LIMITS`. Those two were compiled with less optimisation: the
/// flags' addresses are kept in `s1` and `s0`, and every value is loaded
/// again each time it is used, so the function is 85 words instead of 53.
/// What it does, its callers and their order are the same.
const DW1_SCROLL_LIMITS_EU_JP: [(u32, u32); 85] = {
    const F: u32 = 0xFFFF_FFFF;
    const A: u32 = 0xFFFF_0000;
    [
        (0x27BDFFF8, F), (0xAFB10004, F), (0xAFB00000, F), (0x00808821, F), (0x00A08021, F), (0x24020001, F), (0xAE020000, F), (0xAE220000, F),
        (0x3C010000, A), (0x84220000, A), (0x00000000, F), (0x04410009, F), (0x00000000, F), (0x3C010000, A), (0xA4200000, A), (0x87820000, A),
        (0x00000000, F), (0xAF820000, A), (0xAE200000, F), (0x10000018, F), (0x00000000, F), (0x3C010000, A), (0x84230000, A), (0x3C010000, A),
        (0x80220000, A), (0x00000000, F), (0x000211C0, F), (0x2042FEC0, F), (0x0043082A, F), (0x1020000E, F), (0x00000000, F), (0x3C010000, A),
        (0x80220000, A), (0x00000000, F), (0x000211C0, F), (0x2042FEC0, F), (0x00021400, F), (0x00021403, F), (0x3C010000, A), (0xA4220000, A),
        (0x87820000, A), (0x00000000, F), (0xAF820000, A), (0xAE200000, F), (0x3C010000, A), (0x84220000, A), (0x00000000, F), (0x04410009, F),
        (0x00000000, F), (0x3C010000, A), (0xA4200000, A), (0x87820000, A), (0x00000000, F), (0xAF820000, A), (0xAE000000, F), (0x10000018, F),
        (0x00000000, F), (0x3C010000, A), (0x84230000, A), (0x3C010000, A), (0x80220000, A), (0x00000000, F), (0x000211C0, F), (0x2042FF10, F),
        (0x0043082A, F), (0x1020000E, F), (0x00000000, F), (0x3C010000, A), (0x80220000, A), (0x00000000, F), (0x000211C0, F), (0x2042FF10, F),
        (0x00021400, F), (0x00021403, F), (0x3C010000, A), (0xA4220000, A), (0x87820000, A), (0x00000000, F), (0xAF820000, A), (0xAE000000, F),
        (0x8FB10004, F), (0x8FB00000, F), (0x27BD0008, F), (0x03E00008, F), (0x00000000, F),
    ]
};

/// One way the executables have the scroll limits: the function's words
/// and, among them, where the horizontal axis's addresses are read from. The
/// vertical axis's are the same, `y` words further on.
struct LimitsShape {
    words: &'static [(u32, u32)],
    /// The `lui at` of the scroll's first load, and of the map size's.
    scroll: usize,
    size: usize,
    /// The companion word's store, and the loads of its bases at the low and
    /// the high end (all off `gp`).
    other: usize,
    low_base: usize,
    high_base: usize,
    y: usize,
}

const DW1_LIMITS_SHAPES: [LimitsShape; 2] = [
    LimitsShape { words: &DW1_SCROLL_LIMITS, scroll: 3, size: 14, other: 11, low_base: 8, high_base: 22, y: 24 },
    LimitsShape { words: &DW1_SCROLL_LIMITS_EU_JP, scroll: 8, size: 23, other: 17, low_base: 15, high_base: 40, y: 36 },
];

/// An executable's code as instruction words.
fn code_words(exe: &PsxExe) -> Vec<u32> {
    exe.text.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
}

/// Where `pattern` (`(word, mask)` pairs) is first found in `words`.
fn find_words(words: &[u32], pattern: &[(u32, u32)]) -> Option<usize> {
    words.windows(pattern.len()).position(|w| w.iter().zip(pattern).all(|(&x, &(want, mask))| x & mask == want))
}

/// One axis of Digimon World 1's field scroll: where its values are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ScrollAxis {
    /// The scroll (halfword) and the map's size in tiles (signed byte).
    scroll: u32,
    size: u32,
    /// The screen's size on this axis.
    screen: i32,
    /// The companion word and its bases at either end (gp-relative).
    other: i16,
    low_base: i16,
    high_base: i16,
}

impl ScrollAxis {
    /// Keeps the scroll `margin` pixels inside the map's ends (the game: 0),
    /// as the game does; returns whether it may move.
    ///
    /// `pan`: the call is a camera pan's. A pan ends once each axis has
    /// either reached its target or been stopped here, and the game keeps
    /// its targets inside its own limits, so there a pan that has run out of
    /// steps is on its target. With a margin the target can lie past the
    /// limit: the pan then stands on the limit, never past it and never on
    /// its target, and would go on for ever (the camera stuck, a script
    /// waiting for it hung). So for a pan, standing on a limit moved in by
    /// the margin counts as stopped by it.
    fn limit(&self, bus: &mut dwrc_psx::Bus, gp: u32, margin: i32, pan: bool) -> bool {
        let scroll = bus.peek16(self.scroll) as i16 as i32;
        let max = bus.peek8(self.size) as i8 as i32 * 128 - self.screen;
        // A map narrower than the wide picture: the scroll stays in its middle.
        let margin = margin.min(max.max(0) / 2);
        let (lo, hi) = (margin, max - margin);
        let on = pan && margin > 0;
        let gpw = |off: i16| gp.wrapping_add(off as i32 as u32);
        let base = |bus: &dwrc_psx::Bus, off: i16| bus.peek16(gpw(off)) as i16 as i32;
        let (at, other) = if scroll < lo || (on && scroll == lo) {
            (lo, base(bus, self.low_base) - lo)
        } else if scroll > hi || (on && scroll == hi) {
            (hi, base(bus, self.high_base) + (max - hi))
        } else {
            return true;
        };
        bus.poke16(self.scroll, at as u16);
        bus.poke32(gpw(self.other), other as u32);
        false
    }
}

/// Finds Digimon World 1's field scroll limits in the executable: the
/// function's address, its two axes, and where the camera pan's call of it
/// returns to (see `DW1_SCROLL_LIMITS`), if the calls are laid out as known.
fn find_scroll_limits(exe: &PsxExe) -> Option<(u32, [ScrollAxis; 2], Option<u32>)> {
    let words = code_words(exe);
    let (shape, at) = DW1_LIMITS_SHAPES.iter().find_map(|s| Some((s, find_words(&words, s.words)?)))?;
    let w = &words[at..];
    let imm = |i: usize| w[i] as u16 as i16;
    // `lui at, hi` then a load off `at`.
    let abs = |i: usize| ((w[i] & 0xFFFF) << 16).wrapping_add(imm(i + 1) as i32 as u32);
    let axis = |base: usize, screen: i32| ScrollAxis { scroll: abs(base + shape.scroll), size: abs(base + shape.size), screen, other: imm(base + shape.other), low_base: imm(base + shape.low_base), high_base: imm(base + shape.high_base) };
    let addr = exe.load_addr + 4 * at as u32;
    // Its callers, in the executable's order: following the player (before
    // the function), the pan, the jump.
    let jal = 0x0C00_0000 | (addr >> 2 & 0x03FF_FFFF);
    let calls: Vec<usize> = words.iter().enumerate().filter(|&(_, &x)| x == jal).map(|(i, _)| i).collect();
    let pan = match calls[..] {
        [follow, pan, jump] if follow < at && pan > at && jump > pan => Some(exe.load_addr + 4 * (pan as u32 + 2)),
        _ => None,
    };
    Some((addr, [axis(0, 320), axis(shape.y, 240)], pan))
}

/// Digimon World 1's field scrolls until the edge of its 4:3 screen meets
/// the end of the map, so a wide picture would show past the map's ends
/// (black). Hooks the game's scroll limits to stop the scroll the
/// widescreen margin earlier, while widescreen is on; with it off the game's
/// own code runs. Returns whether the executable has the function.
fn install_scroll_limits(psx: &mut Psx, game: GameId, exe: &PsxExe) -> bool {
    if game != GameId::Dw1 {
        return false;
    }
    let Some((addr, [x, y], pan)) = find_scroll_limits(exe) else {
        log::warn!("widescreen: Digimon World 1's field scroll limits not found; the field may scroll past the map's ends");
        return false;
    };
    if pan.is_none() {
        log::warn!("widescreen: Digimon World 1's camera pan not found among the scroll limits' callers; every caller is taken for one");
    }
    psx.bus.add_hook(
        addr,
        Box::new(move |cpu, bus| {
            let Some((num, den)) = bus.gpu.widescreen() else { return HookAction::Continue };
            let margin = dwrc_psx::gpu::widescreen_margin(320, num, den) as i32;
            let (gp, flag_x, flag_y, ra) = (cpu.regs[28], cpu.regs[4], cpu.regs[5], cpu.regs[31]);
            let panning = pan.is_none_or(|p| p == ra);
            let mx = x.limit(bus, gp, margin, panning);
            let my = y.limit(bus, gp, 0, panning);
            bus.poke32(flag_x, mx as u32);
            bus.poke32(flag_y, my as u32);
            cpu.set_pc(ra);
            HookAction::Redirect
        }),
    );
    true
}

/// Where Digimon World 1 places the camera on entering a map, or on loading
/// a save (dw_decomp's `initializeDrawingOffsets`, `0x800D6A4C` on
/// SLUS-01032): having centred it on the player, it brings the horizontal
/// scroll back between its own limits with code of its own (`0x800D6BB4`),
/// not the function above. That code, masked like `DW1_SCROLL_LIMITS`.
const DW1_MAP_ENTRY: [(u32, u32); 22] = {
    const F: u32 = 0xFFFF_FFFF;
    const A: u32 = 0xFFFF_0000;
    [
        (0x3C010000, A), (0x84220000, A), (0x00000000, F), (0x04410006, F), (0x00401821, F), (0x87820000, A), (0x3C010000, A), (0xA4200000, A),
        (0x1000000D, F), (0xAF820000, A), (0x3C010000, A), (0x80220000, A), (0x00000000, F), (0x000211C0, F), (0x2042FEC0, F), (0x0043082A, F),
        (0x10200005, F), (0x00402021, F), (0x87820000, A), (0x3C010000, A), (0xA4240000, A), (0xAF820000, A),
    ]
};

/// The same in the Europe and Japan executables (`0x800DFA80` on SLES-02914,
/// `0x800E1284` on SLPS-01797 rev 1).
const DW1_MAP_ENTRY_EU_JP: [(u32, u32); 34] = {
    const F: u32 = 0xFFFF_FFFF;
    const A: u32 = 0xFFFF_0000;
    [
        (0x3C010000, A), (0x84220000, A), (0x00000000, F), (0x04410008, F), (0x00000000, F), (0x3C010000, A), (0xA4200000, A), (0x87820000, A),
        (0x00000000, F), (0xAF820000, A), (0x10000017, F), (0x00000000, F), (0x3C010000, A), (0x84230000, A), (0x3C010000, A), (0x80220000, A),
        (0x00000000, F), (0x000211C0, F), (0x2042FEC0, F), (0x0043082A, F), (0x1020000D, F), (0x00000000, F), (0x3C010000, A), (0x80220000, A),
        (0x00000000, F), (0x000211C0, F), (0x2042FEC0, F), (0x00021400, F), (0x00021403, F), (0x3C010000, A), (0xA4220000, A), (0x87820000, A),
        (0x00000000, F), (0xAF820000, A),
    ]
};

/// Finds where Digimon World 1 limits the scroll on entering a map (see
/// `DW1_MAP_ENTRY`), if that code works on `x`'s values.
fn find_map_entry(exe: &PsxExe, x: &ScrollAxis) -> Option<u32> {
    let words = code_words(exe);
    // In either shape: the scroll's load, its size's, the companion word's
    // store at the low end, and the loads of its bases at the low and the high end.
    let shapes = [(&DW1_MAP_ENTRY[..], 10, 9, 5, 18), (&DW1_MAP_ENTRY_EU_JP[..], 14, 9, 7, 31)];
    let (at, size, other, low, high) = shapes.into_iter().find_map(|(p, size, other, low, high)| Some((find_words(&words, p)?, size, other, low, high)))?;
    let w = &words[at..];
    let imm = |i: usize| w[i] as u16 as i16;
    let abs = |i: usize| ((w[i] & 0xFFFF) << 16).wrapping_add(imm(i + 1) as i32 as u32);
    let same = (abs(0), abs(size), imm(other), imm(low), imm(high)) == (x.scroll, x.size, x.other, x.low_base, x.high_base);
    same.then_some(exe.load_addr + 4 * at as u32)
}

/// Makes Digimon World 1's camera start inside the limits `install_scroll_limits`
/// keeps it in, while widescreen is on: entering a map near its end left it
/// at the 4:3 limit (a black strip) until the first step, when it jumped.
/// The hook limits the scroll just before the game does, which leaves the
/// game nothing to change; the game then works out which of the map's tiles to
/// load into VRAM from that place, as it does from any other.
fn install_map_entry(psx: &mut Psx, exe: &PsxExe) -> bool {
    let Some((x, addr)) = find_scroll_limits(exe).and_then(|(_, [x, _], _)| Some((x, find_map_entry(exe, &x)?))) else {
        log::warn!("widescreen: Digimon World 1's camera set-up for a map not found; entering one near its end may show a black strip until the first step");
        return false;
    };
    psx.bus.add_hook(
        addr,
        Box::new(move |cpu, bus| {
            if let Some((num, den)) = bus.gpu.widescreen() {
                let margin = dwrc_psx::gpu::widescreen_margin(320, num, den) as i32;
                x.limit(bus, cpu.regs[28], margin, false);
            }
            HookAction::Continue
        }),
    );
    true
}

/// Digimon World 1's field background loop (in `0x800D5920..0x800D5AEC` on
/// SLUS-01032), from where it has set a tile's quad (`0x800D5A64`), as
/// `(word, mask)` like `DW1_SCROLL_LIMITS`; `jal` targets masked too.
///
/// A field's map is a grid of 128×128 tiles, all in RAM (8 bits per pixel,
/// one palette), and a table holds a 20-byte entry per tile: pixels' address
/// (+0), map x and y (+6, +8), VRAM x and y (+10, +12: the tile's place in a
/// ring of 4 columns × 3 rows at VRAM x 768..1023), texture page (+14) and
/// CLUT (+16); a byte per tile before the table says whether it has a picture
/// (-1: drawn black). Every picture the loop draws a window of 4 columns × 3
/// rows of tiles from the ring, one quad each (`s0` the packet, `s2` the
/// tile, `s3` its column in the window of `s5`). Four columns are 512 pixels
/// and the screen 320, so a wide picture (426 at 16:9) often reaches past
/// the window's first or last column, where VRAM has no tile.
const DW1_FIELD_TILES: [(u32, u32); 34] = {
    const F: u32 = 0xFFFF_FFFF;
    const A: u32 = 0xFFFF_0000;
    const J: u32 = 0xFC00_0000;
    [
        (0x3C020000, A), (0x24420000, A), (0x00511021, F), (0x84420000, F), (0x3C010000, A), (0xA6020016, F), (0x3C020000, A), (0x24420000, A),
        (0x00511021, F), (0x84420000, F), (0x02003821, F), (0xA602000E, F), (0x84250000, A), (0x3C020000, A), (0x3C010000, A), (0x24420000, A),
        (0x84260000, A), (0x0C000000, J), (0x00512021, F), (0x02C02021, F), (0x0C000000, J), (0x02002821, F), (0x26100028, F), (0x0C000000, J),
        (0x02002021, F), (0x22730001, F), (0x22520001, F), (0x0275082A, F), (0x1420FF9C, F), (0x00000000, F), (0x22940001, F), (0x2A810003, F),
        (0x1420FF8E, F), (0x00000000, F),
    ]
};

/// The end of the same loop as the Europe and Japan executables have it
/// (in `0x800DE090..0x800DE3A0` on SLES-02914, `0x800DFA00..0x800DFD10` on
/// SLPS-01797 rev 1), from where it works out the tile's table entry for the
/// call that sets its quad (`0x800DE2FC`, `0x800DFC6C`). Compiled with less
/// optimisation, the loop keeps only the packet (`s0`), the column (`s1`) and
/// the row (`s2`) in registers; the window's first tile, the map's width and
/// the window's columns are halfwords on the stack, and the tile's number is
/// worked out from them each time it is used.
const DW1_FIELD_TILES_EU_JP: [(u32, u32); 41] = {
    const F: u32 = 0xFFFF_FFFF;
    const A: u32 = 0xFFFF_0000;
    const J: u32 = 0xFC00_0000;
    [
        (0x87A20032, F), (0x00000000, F), (0x00520018, F), (0x00001812, F), (0x87A20030, F), (0x00000000, F), (0x00431020, F), (0x02221820, F),
        (0x00031080, F), (0x00431020, F), (0x00021880, F), (0x3C020000, A), (0x24420000, A), (0x00432021, F), (0x3C010000, A), (0x84250000, A),
        (0x3C010000, A), (0x84260000, A), (0x02003821, F), (0x0C000000, J), (0x00000000, F), (0x8FA2002C, F), (0x00000000, F), (0x24443FFC, F),
        (0x02002821, F), (0x0C000000, J), (0x00000000, F), (0x26100028, F), (0x02002021, F), (0x0C000000, J), (0x00000000, F), (0x22310001, F),
        (0x87A20034, F), (0x00000000, F), (0x0222082A, F), (0x1420FF44, F), (0x00000000, F), (0x22520001, F), (0x2A410003, F), (0x1420FF3D, F),
        (0x00000000, F),
    ]
};

/// Tiles in Digimon World 1's tile table: the biggest map is 7 × 5.
const DW1_MAP_TILES: u32 = 35;

/// Where Digimon World 1's field background loop keeps what the hook needs
/// when it gets there: the packet is in `s0` either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TileWindow {
    /// `s2` the tile, `s3` its column in the window, `s5` the window's columns (USA).
    Registers,
    /// `s1` the column and `s2` the row; halfwords at these offsets off `sp`
    /// hold the window's first tile, the map's width and the window's
    /// columns (Europe, Japan).
    Stack { first: i16, width: i16, columns: i16 },
}

impl TileWindow {
    /// The tile being drawn, its column in the window and the window's columns.
    fn read(self, cpu: &dwrc_psx::Cpu, bus: &dwrc_psx::Bus) -> (u32, u32, u32) {
        match self {
            TileWindow::Registers => (cpu.regs[18], cpu.regs[19], cpu.regs[21]),
            TileWindow::Stack { first, width, columns } => {
                let half = |off: i16| bus.peek16(cpu.regs[29].wrapping_add(off as i32 as u32)) as i16 as i32;
                let (col, row) = (cpu.regs[17] as i32, cpu.regs[18] as i32);
                (half(first).wrapping_add(half(width).wrapping_mul(row)).wrapping_add(col) as u32, col as u32, half(columns) as u32)
            }
        }
    }
}

/// Digimon World 1's field background loop in an executable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TileLoop {
    /// The hook address: after a quad is set, before it is added to the drawing list.
    hook: u32,
    /// The tile table and the table of which tiles have a picture.
    table: u32,
    has: u32,
    window: TileWindow,
}

/// Finds Digimon World 1's field background loop (see `DW1_FIELD_TILES`).
fn find_field_tiles(exe: &PsxExe) -> Option<TileLoop> {
    let words = code_words(exe);
    let abs = |hi: u32, lo: u32| ((hi & 0xFFFF) << 16).wrapping_add(lo as u16 as i16 as i32 as u32);
    // The picture check, earlier in the loop: `lui v0, hi; addiu v0, v0, lo; addu v0, v0, <tile>; lb v0, 0(v0)`.
    let has = |p: usize, add: u32| (words[p] & 0xFFFF_0000 == 0x3C02_0000 && words[p + 1] & 0xFFFF_0000 == 0x2442_0000 && words[p + 2] == add && words[p + 3] == 0x8042_0000).then(|| abs(words[p], words[p + 1]));
    let hook = |i: usize| exe.load_addr + 4 * i as u32;
    let found = if let Some(at) = find_words(&words, &DW1_FIELD_TILES) {
        TileLoop { hook: hook(at + 19), table: abs(words[at + 13], words[at + 15]), has: has(at.checked_sub(66)?, 0x0052_1021)?, window: TileWindow::Registers }
    } else {
        let at = find_words(&words, &DW1_FIELD_TILES_EU_JP)?;
        let imm = |i: usize| words[at + i] as u16 as i16;
        TileLoop { hook: hook(at + 21), table: abs(words[at + 11], words[at + 12]), has: has(at.checked_sub(138)?, 0x0043_1021)?, window: TileWindow::Stack { first: imm(4), width: imm(0), columns: imm(32) } }
    };
    // The two tables are apart (which comes first differs between releases).
    let apart = |a: u32, b: u32, len: u32| a.checked_add(len).is_some_and(|end| end <= b);
    (apart(found.has, found.table, DW1_MAP_TILES) || apart(found.table, found.has, 20 * DW1_MAP_TILES)).then_some(found)
}

/// Digimon World 1's field map, as `install_field_tiles` sees it.
struct FieldTiles {
    /// The tile table and the "has a picture" bytes (see `DW1_FIELD_TILES`).
    table: u32,
    has: u32,
    /// Tiles the table has room for.
    tiles: u32,
    /// The map's tiles as last seen whole in RAM (VRAM halfwords, 64×128 each).
    copy: Vec<Option<Vec<u16>>>,
}

impl FieldTiles {
    fn entry(&self, n: u32) -> u32 {
        self.table + 20 * n
    }

    /// Tile `n`'s pixels in RAM, while RAM still holds the map: a battle
    /// loads over it (the game goes on drawing from VRAM). Each tile's pixels
    /// come after its place on the map (`y << 16 | x / 2`), and the next
    /// tile's after them, so both places must be there.
    fn in_ram(&self, bus: &dwrc_psx::Bus, n: u32) -> Option<Vec<u16>> {
        if n >= self.tiles || bus.peek8(self.has + n) as i8 == -1 {
            return None;
        }
        let place = |e: u32| (bus.peek16(e + 8) as u32) << 16 | bus.peek16(e + 6) as u32 / 2;
        let at = (bus.peek32(self.entry(n)) & 0x1F_FFFF) as usize;
        if at < 4 || at + 128 * 128 + 4 > bus.ram.len() {
            return None;
        }
        let word = |a: usize| u32::from_le_bytes([bus.ram[a], bus.ram[a + 1], bus.ram[a + 2], bus.ram[a + 3]]);
        if word(at - 4) != place(self.entry(n)) {
            return None;
        }
        let next = self.entry(n + 1);
        if n + 1 < self.tiles && (bus.peek32(next) & 0x1F_FFFF) as usize == at + 128 * 128 + 4 && word(at + 128 * 128) != place(next) {
            return None;
        }
        Some(bus.ram[at..at + 128 * 128].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect())
    }

    /// Copies every tile RAM holds.
    fn take_copy(&mut self, bus: &dwrc_psx::Bus) {
        self.copy = (0..self.tiles).map(|n| self.in_ram(bus, n)).collect();
    }
}

/// VRAM `rect` (x, y, width, height), row by row.
fn vram_rect(bus: &dwrc_psx::Bus, [x, y, w, h]: [u32; 4]) -> Vec<u16> {
    (y..y + h).flat_map(|r| bus.gpu.vram[(r * 1024 + x) as usize..][..w as usize].iter().copied()).collect()
}

/// Draws the tiles beside Digimon World 1's field window in the widescreen
/// margins (see `DW1_FIELD_TILES`): when the loop sets the quad of a tile in
/// the window's first (last) column, the GPU is given the tile to its left
/// (right) on the map, to draw beside that quad when it draws it. The tiles
/// come from RAM while it holds the map (the tile being drawn is the same
/// there as in VRAM), else from a copy of the map taken then, if the copy's
/// tile is the one in VRAM (in battle). Only the host's picture changes: the
/// console runs as without it.
fn install_field_tiles(psx: &mut Psx, exe: &PsxExe) -> bool {
    let Some(TileLoop { hook, table, has, window }) = find_field_tiles(exe) else {
        log::warn!("widescreen: Digimon World 1's field tiles not found; the field's sides may be black in places");
        return false;
    };
    let mut map = FieldTiles { table, has, tiles: DW1_MAP_TILES, copy: Vec::new() };
    psx.bus.add_hook(
        hook,
        Box::new(move |cpu, bus| {
            if bus.gpu.widescreen().is_none() {
                return HookAction::Continue;
            }
            let packet = cpu.regs[16];
            let (tile, col, cols) = window.read(cpu, bus);
            let edges = [(-1i32, col == 0), (1, col + 1 == cols)];
            if tile >= map.tiles || !edges.iter().any(|e| e.1) {
                return HookAction::Continue;
            }
            let e = map.entry(tile);
            let (x, y) = (bus.peek16(e + 6) as i16, bus.peek16(e + 8) as i16);
            let rect = [bus.peek16(e + 10) as u32, bus.peek16(e + 12) as u32, 64, 128];
            if rect[0] + 64 > 1024 || rect[1] + 128 > 512 {
                return HookAction::Continue;
            }
            let shown = vram_rect(bus, rect);
            let ram_ok = map.in_ram(bus, tile).is_some_and(|t| t == shown);
            for (side, edge) in edges {
                let n = tile.wrapping_add(side as u32);
                if !edge || n >= map.tiles {
                    continue;
                }
                // The neighbour on the same row of the map.
                let (nx, ny) = (bus.peek16(map.entry(n) + 6) as i16, bus.peek16(map.entry(n) + 8) as i16);
                if ny != y || nx as i32 - x as i32 != 128 * side {
                    continue;
                }
                let copied = |m: &FieldTiles, i: u32, want: &Vec<u16>| m.copy.get(i as usize).and_then(|c| c.as_ref()) == Some(want);
                // RAM's tile (copying the map again when the copy is of another
                // map), else the copy's, when it is of this map.
                let texels = match ram_ok.then(|| map.in_ram(bus, n)).flatten() {
                    Some(t) => {
                        if !copied(&map, tile, &shown) || !copied(&map, n, &t) {
                            map.take_copy(bus);
                        }
                        t
                    }
                    None if copied(&map, tile, &shown) => match map.copy.get(n as usize) {
                        Some(Some(t)) => t.clone(),
                        _ => continue,
                    },
                    None => continue,
                };
                bus.gpu.add_wide_beside(packet, dwrc_psx::gpu::Beside { dx: 128 * side, rect, texels });
            }
            HookAction::Continue
        }),
    );
    true
}

/// Where Digimon World 1's `renderOverworldItem` (dw_decomp; `0x800C4E94`
/// on SLUS-01032) adds an item lying in the field to the drawing list (its
/// `AddPrim` call, `a1` the primitive): found from where it sets the
/// sprite's texture page and passes the item's type (`li v0, 5; sh v0,
/// 22(s0)`, then `lw a1, 8(s2)` within two words, once in each executable),
/// as the `jal` next to the first `addiu s0, a1, 40` after it.
fn find_item_sprite(exe: &PsxExe) -> Option<u32> {
    let words = code_words(exe);
    let at = (0..words.len().saturating_sub(4)).find(|&i| words[i] == 0x2402_0005 && words[i + 1] == 0xA602_0016 && words[i + 2..i + 4].contains(&0x8E45_0008))?;
    let next = (at..(at + 96).min(words.len() - 1)).find(|&i| words[i] == 0x24B0_0028)?;
    let jal = |i: usize| words[i] >> 26 == 3;
    let call = if jal(next - 1) { next - 1 } else if jal(next + 1) { next + 1 } else { return None };
    Some(exe.load_addr + 4 * call as u32)
}

/// Digimon World 1 draws items lying in the field with the item icons of its
/// menus (a UI texture), scaled and sorted among the scene's models; Widescreen
/// UI would move one near an edge out with the HUD, off its shadow, until the
/// camera brought it away from the edge. The hook tells the GPU each one
/// belongs to the scene.
fn install_item_sprites(psx: &mut Psx, exe: &PsxExe) -> bool {
    let Some(addr) = find_item_sprite(exe) else {
        log::warn!("widescreen: Digimon World 1's field item sprites not found; with Widescreen UI, items near an edge may move with the HUD");
        return false;
    };
    psx.bus.add_hook(
        addr,
        Box::new(|cpu, bus| {
            bus.gpu.add_wide_scene(cpu.regs[5]);
            HookAction::Continue
        }),
    );
    true
}

/// Digimon World 1's `renderMapOverlays` (dw_decomp; `0x800B43C0` on
/// SLUS-01032), where it works out how far from the camera it draws a map's
/// pieces: scenery in front of or behind the characters (the Green Gym's
/// boulder), up to 188 sprites placed on the map. It skips the ones that end
/// 40 pixels left of the 4:3 screen or start 40 pixels right of it, so in a
/// wide picture big ones came in late, in parts. The USA executable puts both
/// limits on the stack before its loop: `addi v0, s4, -40; sw v0, 72(sp);
/// addi v0, v1, 360; sw v0, 76(sp)`, then the vertical ones.
const DW1_MAP_PIECES: [u32; 6] = [0x2282_FFD8, 0xAFA2_0048, 0x2062_0168, 0xAFA2_004C, 0x02A0_1021, 0x22BE_FFC4];

/// The same in the Europe and Japan executables (`0x800B7CC0` on SLES-02914,
/// `0x800B921C` on SLPS-01797 rev 1), which work the limits out again for
/// each piece: `addi a0, v0, -40` and the test of its right end, then `addi
/// v0, v0, 360` and the test of its left end.
const DW1_MAP_PIECES_EU_JP: [u32; 13] = [
    0x2044_FFD8, 0x8603_0002, 0x9242_000A, 0x0000_0000, 0x0062_1020, 0x0082_082A, 0x1020_0019, 0x0000_0000, 0x8603_0002, 0x87A2_003C, 0x0000_0000, 0x2042_0168,
    0x0062_082A,
];

/// Where Digimon World 1's limits for drawing a map's pieces are when a hook
/// there can move them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PieceLimits {
    /// Both on the stack, once a picture (USA): the hook, and the words' offsets off `sp`.
    Stack { hook: u32, left: u32, right: u32 },
    /// Each just worked out for one piece (Europe, Japan): `a0` at the first hook, `v0` at the second.
    Registers { left: u32, right: u32 },
}

/// Finds Digimon World 1's limits for drawing a map's pieces (see `DW1_MAP_PIECES`).
fn find_map_pieces(exe: &PsxExe) -> Option<PieceLimits> {
    let words = code_words(exe);
    let find = |p: &[u32]| words.windows(p.len()).position(|w| w == p).map(|i| exe.load_addr + 4 * i as u32);
    if let Some(at) = find(&DW1_MAP_PIECES) {
        return Some(PieceLimits::Stack { hook: at + 4 * 4, left: 72, right: 76 });
    }
    find(&DW1_MAP_PIECES_EU_JP).map(|at| PieceLimits::Registers { left: at + 4, right: at + 4 * 12 })
}

/// Makes Digimon World 1 draw a map's pieces as far out as the wide picture
/// shows (see `DW1_MAP_PIECES`): both limits move out by the strip's width
/// while widescreen is on. The added pieces lie outside the 4:3 screen, so
/// the GPU draws none of them there; each is one more 40-byte packet (a field
/// fills about a fifth of the game's 80 KiB for them, and all 188 pieces are
/// 7.5 KiB).
fn install_map_pieces(psx: &mut Psx, exe: &PsxExe) -> bool {
    let Some(limits) = find_map_pieces(exe) else {
        log::warn!("widescreen: Digimon World 1's map pieces not found; scenery may come in late at the sides");
        return false;
    };
    let margin = |bus: &dwrc_psx::Bus| bus.gpu.widescreen().map_or(0, |(num, den)| dwrc_psx::gpu::widescreen_margin(320, num, den));
    match limits {
        PieceLimits::Stack { hook, left, right } => {
            psx.bus.add_hook(
                hook,
                Box::new(move |cpu, bus| {
                    let (m, sp) = (margin(bus), cpu.regs[29]);
                    if m > 0 {
                        let (l, r) = (sp.wrapping_add(left), sp.wrapping_add(right));
                        bus.poke32(l, bus.peek32(l).wrapping_sub(m));
                        bus.poke32(r, bus.peek32(r).wrapping_add(m));
                    }
                    HookAction::Continue
                }),
            );
        }
        PieceLimits::Registers { left, right } => {
            psx.bus.add_hook(
                left,
                Box::new(move |cpu, bus| {
                    cpu.regs[4] = cpu.regs[4].wrapping_sub(margin(bus));
                    HookAction::Continue
                }),
            );
            psx.bus.add_hook(
                right,
                Box::new(move |cpu, bus| {
                    cpu.regs[2] = cpu.regs[2].wrapping_add(margin(bus));
                    HookAction::Continue
                }),
            );
        }
    }
    true
}

/// Digimon World 1's `renderDigimon` (dw_decomp; `0x800A11A8` on SLUS-01032),
/// from where it looks its Digimon up to where it returns if the Digimon's
/// "on screen" flag is clear, masked like `DW1_SCROLL_LIMITS`.
///
/// The flag (entity +53) is the game's own, per Digimon: every tick a field's
/// partner and NPCs set it from `entityIsOffScreen`, whose box test is the 4:3
/// screen. It is more than drawing: an off-screen partner catches up along
/// its path in jumps, a battle takes off-screen Digimon off the map, sounds
/// stay silent. Menus clear the tamer's and the partner's to hide them.
const DW1_RENDER_DIGIMON: [(u32, u32); 17] = {
    const F: u32 = 0xFFFF_FFFF;
    const A: u32 = 0xFFFF_0000;
    [
        (0x3C030000, A), (0x00112080, F), (0x24630000, A), (0xAFB00010, F), (0x00641821, F), (0x8C650000, F), (0x0080A021, F), (0x80A30034, F),
        (0x02201021, F), (0x24010002, F), (0x10610007, F), (0x00602021, F), (0x10800000, A), (0x00000000, F), (0x80A30035, F), (0x00000000, F),
        (0x10600000, A),
    ]
};

/// The same in the Europe and Japan executables (`0x8009FDD4` on SLES-02914,
/// `0x800A1864` on SLPS-01797 rev 1).
const DW1_RENDER_DIGIMON_EU_JP: [(u32, u32); 19] = {
    const F: u32 = 0xFFFF_FFFF;
    const A: u32 = 0xFFFF_0000;
    [
        (0x00111880, F), (0x3C020000, A), (0x24420000, A), (0x00431021, F), (0x8C420000, F), (0x00000000, F), (0x80420034, F), (0x00000000, F),
        (0x10400000, A), (0x00000000, F), (0x00111880, F), (0x3C020000, A), (0x24420000, A), (0x00431021, F), (0x8C420000, F), (0x00000000, F),
        (0x80420035, F), (0x00000000, F), (0x10400000, A),
    ]
};

/// Where `entityIsOffScreen` sets the GTE's matrix and looks a Digimon's
/// radius up (`0x800D548C` on SLUS-01032): the matrix and the table's entry
/// (a halfword; its height is the next one) are read from here. The
/// Europe release's table has shorter entries (32 bytes, the others' 52).
const DW1_DIGIMON_BOX: [(u32, u32); 15] = {
    const F: u32 = 0xFFFF_FFFF;
    const A: u32 = 0xFFFF_0000;
    const J: u32 = 0xFC00_0000;
    [
        (0x3C040000, A), (0x0C000000, J), (0x24840000, A), (0x8EE20004, F), (0x8EE30000, F), (0x24550078, F), (0x00031040, F), (0x00431020, F),
        (0x00021080, F), (0x00431020, F), (0x00021880, F), (0x3C020000, A), (0x24420000, A), (0x00431021, F), (0x845E0000, A),
    ]
};

/// The same on SLES-02914 (`0x800DDC28`).
const DW1_DIGIMON_BOX_EU: [(u32, u32); 14] = {
    const F: u32 = 0xFFFF_FFFF;
    const A: u32 = 0xFFFF_0000;
    const J: u32 = 0xFC00_0000;
    [
        (0x3C040000, A), (0x24840000, A), (0x0C000000, J), (0x00000000, F), (0x8E020004, F), (0x00000000, F), (0x24510078, F), (0x8E020000, F),
        (0x00000000, F), (0x00021940, F), (0x3C020000, A), (0x24420000, A), (0x00431021, F), (0x84420000, A),
    ]
};

/// The same on SLPS-01797 rev 1 (`0x800DF40C`).
const DW1_DIGIMON_BOX_JP: [(u32, u32); 18] = {
    const F: u32 = 0xFFFF_FFFF;
    const A: u32 = 0xFFFF_0000;
    const J: u32 = 0xFC00_0000;
    [
        (0x3C040000, A), (0x24840000, A), (0x0C000000, J), (0x00000000, F), (0x8E020004, F), (0x00000000, F), (0x24510078, F), (0x8E030000, F),
        (0x00000000, F), (0x00031040, F), (0x00431020, F), (0x00021080, F), (0x00431020, F), (0x00021880, F), (0x3C020000, A), (0x24420000, A),
        (0x00431021, F), (0x84420000, A),
    ]
};

/// The start of `partnerTick` (`0x800DD7B8` on SLUS-01032), on every release:
/// its first load is the game's state (a byte off `gp`: 0 in a field).
const DW1_GAME_STATE: [(u32, u32); 13] = {
    const F: u32 = 0xFFFF_FFFF;
    const A: u32 = 0xFFFF_0000;
    [
        (0x83820000, A), (0x00000000, F), (0x14400005, F), (0x00000000, 0), (0x83820000, A), (0x24010001, F), (0x1041000A, F), (0x00000000, F),
        (0x8F820000, A), (0x00000000, F), (0x14400006, F), (0x00000000, F), (0x8F840000, A),
    ]
};

/// Where `isBoxOffScreen` (doors, chests, warp crystals: only whether they are
/// drawn) asks whether a corner is on the 320×240 screen: `li a1, 320`, then
/// the call, which the hook is on (`0x800E20F0` on SLUS-01032).
const DW1_BOX_CULL: [(u32, u32); 4] = [(0x24050140, 0xFFFF_FFFF), (0x0C000000, 0xFC00_0000), (0x240600F0, 0xFFFF_FFFF), (0x14400003, 0xFFFF_FFFF)];

/// The same in the Europe and Japan executables (`0x800F58EC` on SLES-02914,
/// `0x800F8928` on SLPS-01797 rev 1).
const DW1_BOX_CULL_EU_JP: [(u32, u32); 5] = [(0x24050140, 0xFFFF_FFFF), (0x240600F0, 0xFFFF_FFFF), (0x0C000000, 0xFC00_0000), (0x00000000, 0xFFFF_FFFF), (0x14400004, 0xFFFF_FFFF)];

/// Digimon World 1's drawing of a field's Digimon, in an executable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FieldDigimon {
    /// The hook (`renderDigimon`'s branch on the "on screen" flag) and the register with the flag.
    hook: u32,
    flag: usize,
    /// The instructions (`lui`, `addiu`) with the entity table's address, and
    /// with the radius table's. Read from RAM each time: a mod that makes room
    /// for more Digimon moves tables.
    entities: (u32, u32),
    radius: (u32, u32),
    /// Added to the radius table's address, and its entries' size.
    radius_at: i16,
    size: u32,
    /// The GTE matrix `entityIsOffScreen` uses.
    matrix: u32,
    /// The game's state and the drawing offset (words), gp-relative.
    state: i16,
    offset: [i16; 2],
}

/// How far inside the 4:3 screen's left and right edges (pixels) a Digimon
/// whose flag is clear is taken to be hidden on purpose. The flag is set
/// before the camera moves, so at the edge it can be a picture late.
const HIDDEN_INSIDE: i32 = 32;

impl FieldDigimon {
    /// Finds it, with the scroll limits' axes for the drawing offset.
    fn find(exe: &PsxExe) -> Option<Self> {
        let words = code_words(exe);
        let addr = |i: usize| exe.load_addr + 4 * i as u32;
        let (hook, flag, entities) = match find_words(&words, &DW1_RENDER_DIGIMON) {
            Some(at) => (addr(at + 16), 3, (addr(at), addr(at + 2))),
            None => find_words(&words, &DW1_RENDER_DIGIMON_EU_JP).map(|at| (addr(at + 18), 2, (addr(at + 11), addr(at + 12))))?,
        };
        // Per shape: the matrix's `addiu` and the radius table's `lui` (its `addiu` follows), the radius's load, and the entries' size.
        let shapes = [(&DW1_DIGIMON_BOX[..], 2, 11, 14, 52), (&DW1_DIGIMON_BOX_EU[..], 1, 10, 13, 32), (&DW1_DIGIMON_BOX_JP[..], 1, 14, 17, 52)];
        let (at, lo, radius, load, size) = shapes.into_iter().find_map(|(p, lo, radius, load, size)| Some((find_words(&words, p)?, lo, radius, load, size)))?;
        let (_, [x, y], _) = find_scroll_limits(exe)?;
        Some(FieldDigimon {
            hook,
            flag,
            entities,
            radius: (addr(at + radius), addr(at + radius + 1)),
            radius_at: words[at + load] as u16 as i16,
            size,
            matrix: lui_addiu(words[at], words[at + lo]),
            state: words[find_words(&words, &DW1_GAME_STATE)?] as u16 as i16,
            offset: [x.other, y.other],
        })
    }

    /// Whether a Digimon the game takes for off screen stands in the wide
    /// picture's strips of `margin` pixels: the box test of
    /// `entityIsOffScreen`, done by the host on a copy of the GTE.
    fn in_strips(&self, cpu: &dwrc_psx::Cpu, bus: &dwrc_psx::Bus, margin: i32) -> bool {
        let gpw = |off: i16| cpu.regs[28].wrapping_add(off as i32 as u32);
        let s16 = |a: u32| bus.peek16(a) as i16;
        let in_code = |(hi, lo): (u32, u32)| lui_addiu(bus.peek32(hi), bus.peek32(lo));
        let entities = in_code(self.entities);
        let (tamer, entity) = (bus.peek32(entities), bus.peek32(entities.wrapping_add(4 * cpu.regs[17])));
        // Only in a field, and not while a menu hides the tamer and the partner.
        if bus.peek8(gpw(self.state)) != 0 || tamer == 0 || entity == 0 || bus.peek8(tamer.wrapping_add(53)) != 1 {
            return false;
        }
        let para = in_code(self.radius).wrapping_add(self.radius_at as i32 as u32).wrapping_add(bus.peek32(entity).wrapping_mul(self.size));
        let (radius, height) = (s16(para) as i32, s16(para.wrapping_add(2)) as i32);
        let location = bus.peek32(entity.wrapping_add(4)).wrapping_add(0x78);
        let at = [0, 4, 8].map(|o| bus.peek32(location.wrapping_add(o)) as i32);
        let mut gte = cpu.gte.clone();
        for (i, m) in gte.rt.iter_mut().flatten().enumerate() {
            *m = s16(self.matrix + 2 * i as u32);
        }
        gte.tr = [20, 24, 28].map(|o| bus.peek32(self.matrix + o) as i32);
        let offset = self.offset.map(|o| bus.peek32(gpw(o)) as i32);
        let (mut shown, mut inside) = (false, false);
        for corner in 0..8 {
            let side = |bit: i32| if corner & bit != 0 { radius } else { -radius };
            gte.v[0] = [at[0] + side(1), at[1] - if corner & 4 != 0 { height } else { 0 }, at[2] + side(2)].map(|v| v as i16);
            gte.execute(0x0018_0001);
            let (sx, sy) = (gte.sxy[2][0] as i32 - (160 - offset[0]), gte.sxy[2][1] as i32 - (120 - offset[1]));
            if sy.abs() <= 120 {
                shown |= sx.abs() <= 160 + margin;
                inside |= sx.abs() <= 160 - HIDDEN_INSIDE;
            }
        }
        shown && !inside
    }
}

/// The address a `lui`/`addiu` pair of instruction words makes.
fn lui_addiu(hi: u32, lo: u32) -> u32 {
    (hi << 16).wrapping_add(lo as u16 as i16 as i32 as u32)
}

/// Draws the Digimon that stand in the widescreen strips. The game skips those
/// off its 4:3 screen, so at a map's end, where the camera stops the strip's
/// width early, the partner beside the tamer was missing, and Digimon popped in
/// and out at the 4:3 edges. The hook only changes what `renderDigimon` reads
/// for one of them; the game's own flag (see `DW1_RENDER_DIGIMON`) stays as it
/// was set, so the Digimon act as on a 4:3 screen.
fn install_field_digimon(psx: &mut Psx, exe: &PsxExe) -> bool {
    let Some(digimon) = FieldDigimon::find(exe) else {
        log::warn!("widescreen: Digimon World 1's drawing of Digimon not found; they may be missing at the sides");
        return false;
    };
    psx.bus.add_hook(
        digimon.hook,
        Box::new(move |cpu, bus| {
            if let Some((num, den)) = bus.gpu.widescreen() {
                let margin = dwrc_psx::gpu::widescreen_margin(320, num, den) as i32;
                if cpu.regs[digimon.flag] == 0 && digimon.in_strips(cpu, bus, margin) {
                    cpu.regs[digimon.flag] = 1;
                }
            }
            HookAction::Continue
        }),
    );
    true
}

/// Finds the call where Digimon World 1 asks whether a door, chest or warp
/// crystal is on screen (see `DW1_BOX_CULL`).
fn find_box_cull(exe: &PsxExe) -> Option<u32> {
    let words = code_words(exe);
    let at = find_words(&words, &DW1_BOX_CULL).map(|at| at + 1).or_else(|| find_words(&words, &DW1_BOX_CULL_EU_JP).map(|at| at + 2))?;
    Some(exe.load_addr + 4 * at as u32)
}

/// Draws the doors, chests and warp crystals in the widescreen strips: the
/// screen they are tested against is as wide as the picture.
fn install_box_cull(psx: &mut Psx, exe: &PsxExe) -> bool {
    let Some(addr) = find_box_cull(exe) else {
        log::warn!("widescreen: Digimon World 1's test for drawing doors and chests not found; they may be missing at the sides");
        return false;
    };
    psx.bus.add_hook(
        addr,
        Box::new(|cpu, bus| {
            if let Some((num, den)) = bus.gpu.widescreen() {
                cpu.regs[5] += 2 * dwrc_psx::gpu::widescreen_margin(320, num, den);
            }
            HookAction::Continue
        }),
    );
    true
}

/// Installs what widescreen needs in a game's own code: Digimon World 1's
/// field scroll limits (moving and on entering a map), field tiles, field
/// items, map pieces, and the Digimon, doors and chests in the strips. All
/// do nothing while widescreen is off.
pub fn install_hooks(psx: &mut Psx, game: GameId, exe: &PsxExe) {
    if game == GameId::Dw1 {
        install_scroll_limits(psx, game, exe);
        install_map_entry(psx, exe);
        install_field_tiles(psx, exe);
        install_item_sprites(psx, exe);
        install_map_pieces(psx, exe);
        install_field_digimon(psx, exe);
        install_box_cull(psx, exe);
    }
}

/// The middle `keep` columns of a frame (a widescreen frame cut to 4:3).
pub fn crop_middle(pixels: &[u32], width: u32, height: u32, keep: u32) -> Vec<u32> {
    let keep = keep.min(width);
    let x0 = ((width - keep) / 2) as usize;
    pixels.chunks_exact(width as usize).take(height as usize).flat_map(|row| row[x0..x0 + keep as usize].iter().copied()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratios() {
        assert_eq!(Widescreen::Off.widening(), None);
        assert_eq!(Widescreen::W16x9.widening(), Some((4, 3)));
        assert_eq!(Widescreen::W16x10.widening(), Some((6, 5)));
        assert_eq!(Widescreen::W21x9.widening(), Some((7, 4)));
        assert_eq!(Widescreen::parse("16:9"), Some(Widescreen::W16x9));
        assert_eq!(Widescreen::parse("OFF"), Some(Widescreen::Off));
        assert!((Widescreen::W16x9.stretch() - 4.0 / 3.0).abs() < 1e-6);
        assert_eq!(crop_middle(&[1, 2, 3, 4, 5, 6, 7, 8], 4, 2, 2), vec![2, 3, 6, 7]);
    }

    /// A camera pan standing on a limit the margin moved in counts as
    /// stopped there (its target may lie past it); anything else on a limit
    /// may move, as in the game's own function.
    #[test]
    fn a_pan_on_a_moved_limit_is_stopped() {
        const GP: u32 = 0x8001_0000;
        let mut psx = Psx::new(&vec![0u8; 512 * 1024], dwrc_psx::VideoStandard::Ntsc);
        let bus = &mut psx.bus;
        let axis = ScrollAxis { scroll: 0x8000_2000, size: 0x8000_2004, screen: 320, other: 0x10, low_base: 0x20, high_base: 0x24 };
        let (other, low, high) = (GP + 0x10, GP + 0x20, GP + 0x24);
        // A map of 5 tiles: the game's scroll runs 0..=320, at 16:9 53..=267.
        bus.poke8(axis.size, 5);
        bus.poke16(low, 320);
        bus.poke16(high, 0);
        let at = |bus: &mut dwrc_psx::Bus, scroll: i32, margin: i32, pan: bool| {
            bus.poke16(axis.scroll, scroll as u16);
            bus.poke32(other, 0x7777);
            let moves = axis.limit(bus, GP, margin, pan);
            (moves, bus.peek16(axis.scroll) as i16 as i32, bus.peek32(other) as i32)
        };
        assert_eq!(at(bus, 100, 53, true), (true, 100, 0x7777));
        // Past a limit: put back on it, for every caller.
        assert_eq!(at(bus, 50, 53, false), (false, 53, 267));
        assert_eq!(at(bus, 300, 53, true), (false, 267, 53));
        // On it: only a pan is stopped.
        assert_eq!(at(bus, 53, 53, false), (true, 53, 0x7777));
        assert_eq!(at(bus, 267, 53, false), (true, 267, 0x7777));
        assert_eq!(at(bus, 53, 53, true), (false, 53, 267));
        assert_eq!(at(bus, 267, 53, true), (false, 267, 53));
        // The game's own limits (no margin: the other axis, widescreen's 4:3 part) are the game's.
        assert_eq!(at(bus, 0, 0, true), (true, 0, 0x7777));
        assert_eq!(at(bus, 320, 0, true), (true, 320, 0x7777));
        // A map narrower than the wide picture (3 tiles: 0..=64) stays in its middle.
        bus.poke8(axis.size, 3);
        bus.poke16(high, 256);
        assert_eq!(at(bus, 32, 53, true), (false, 32, 288));
        assert_eq!(at(bus, 32, 53, false), (true, 32, 0x7777));
    }

    /// `renderOverworldItem`'s `AddPrim` call, laid out as on the USA
    /// executable (`jal` before `addiu s0, a1, 40`) and on the European and
    /// Japanese ones (after it); and not without the item's type load.
    #[test]
    fn item_sprite_hook() {
        let head = [0x2402_0005, 0xA602_0016, 0x8E45_0008, 0x0C03_977F, 0x0200_2021, 0, 0];
        let us: Vec<u32> = head.iter().copied().chain([0x0200_2821, 0x0C02_4AB5, 0x24B0_0028, 0x0C02_630A]).collect();
        assert_eq!(find_item_sprite(&exe_of(&us)), Some(0x8001_0000 + 4 * 8));
        let eu: Vec<u32> = head.iter().copied().chain([0x0200_2821, 0x24B0_0028, 0x0C02_5549, 0]).collect();
        assert_eq!(find_item_sprite(&exe_of(&eu)), Some(0x8001_0000 + 4 * 9));
        let mut other = us.clone();
        other[2] = 0x8E45_000C;
        assert_eq!(find_item_sprite(&exe_of(&other)), None);
    }

    /// The limits for drawing a map's pieces, in either shape, and none elsewhere.
    #[test]
    fn map_pieces_hooks() {
        let exe = |p: &[u32]| exe_of(&[&[0; 7], p, &[0; 3]].concat());
        assert_eq!(find_map_pieces(&exe(&DW1_MAP_PIECES)), Some(PieceLimits::Stack { hook: 0x8001_0000 + 4 * 11, left: 72, right: 76 }));
        assert_eq!(find_map_pieces(&exe(&DW1_MAP_PIECES_EU_JP)), Some(PieceLimits::Registers { left: 0x8001_0000 + 4 * 8, right: 0x8001_0000 + 4 * 19 }));
        let mut other = DW1_MAP_PIECES;
        other[2] = 0x2062_0140;
        assert_eq!(find_map_pieces(&exe(&other)), None);
    }

    /// The hooks move the limits out by the strip's width, and leave them
    /// alone with widescreen off.
    #[test]
    fn map_pieces_limits_move_out() {
        let run = |pieces: &[u32], wide: Option<(u32, u32)>| {
            let usa = pieces.len() == DW1_MAP_PIECES.len();
            let mut psx = Psx::new(&vec![0u8; 512 * 1024], dwrc_psx::VideoStandard::Ntsc);
            let mut words = pieces.to_vec();
            if !usa {
                // Past the left limit's test either way, on to the right limit.
                words[6] = 0;
            }
            // Stay there.
            words.extend([0x1000_FFFF, 0]);
            for (i, w) in words.iter().enumerate() {
                psx.bus.poke32(0x8001_0000 + 4 * i as u32, *w);
            }
            assert!(install_map_pieces(&mut psx, &exe_of(pieces)));
            psx.bus.gpu.set_widescreen(wide);
            let sp = 0x8002_0000;
            // The camera at 1000 (USA: s4 and v1; else v0 and the stack), the piece and its sprite at s0 and s2.
            for (r, v) in [(29, sp), (20, 1000), (3, 1000), (2, 1000), (16, sp + 0x100), (18, sp + 0x200)] {
                psx.cpu.regs[r] = v;
            }
            psx.bus.poke16(sp + 60, 1000);
            psx.cpu.set_pc(0x8001_0000);
            psx.run_frame();
            if usa { (psx.bus.peek32(sp + 72) as i32, psx.bus.peek32(sp + 76) as i32) } else { (psx.cpu.regs[4] as i32, psx.cpu.regs[2] as i32) }
        };
        for pieces in [&DW1_MAP_PIECES[..], &DW1_MAP_PIECES_EU_JP[..]] {
            assert_eq!(run(pieces, None), (960, 1360));
            assert_eq!(run(pieces, Some((4, 3))), (960 - 53, 1360 + 53));
            assert_eq!(run(pieces, Some((7, 4))), (960 - 120, 1360 + 120));
        }
    }

    /// An executable of `words` at 0x80010000.
    fn exe_of(words: &[u32]) -> PsxExe {
        let text: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        PsxExe { pc: 0, gp: 0, load_addr: 0x8001_0000, text_size: text.len() as u32, bss_addr: 0, bss_size: 0, sp_base: 0, sp_offset: 0, region_marker: String::new(), text }
    }

    /// A pattern's words, each masked field holding the word's place in it.
    fn filled(pattern: &[(u32, u32)]) -> Vec<u32> {
        pattern.iter().enumerate().map(|(i, &(word, mask))| word | (i as u32 & !mask)).collect()
    }

    /// Both ways the executables have the scroll limits are found, with
    /// each address read from its own instruction and the pan's call told
    /// from the other two.
    #[test]
    fn scroll_limits_in_both_shapes() {
        let axis = |scroll: u32, size: u32, screen, other, low_base, high_base| ScrollAxis { scroll: (scroll << 16) + scroll + 1, size: (size << 16) + size + 1, screen, other, low_base, high_base };
        let want = [
            (&DW1_SCROLL_LIMITS[..], [axis(3, 14, 320, 11, 8, 22), axis(27, 38, 240, 35, 32, 46)]),
            (&DW1_SCROLL_LIMITS_EU_JP[..], [axis(8, 23, 320, 17, 15, 40), axis(44, 59, 240, 53, 51, 76)]),
        ];
        for (pattern, axes) in want {
            let at = 8;
            let jal = 0x0C00_0000 | (0x8001_0000u32 + 4 * at as u32) >> 2 & 0x03FF_FFFF;
            let mut words = vec![0u32; at];
            words[2] = jal;
            words.extend(filled(pattern));
            words.extend([0, jal, 0, 0, jal, 0]);
            let pan = 0x8001_0000 + 4 * (at + pattern.len() + 1 + 2) as u32;
            assert_eq!(find_scroll_limits(&exe_of(&words)), Some((0x8001_0020, axes, Some(pan))));
            // Callers laid out another way: the function is still found.
            words[2] = 0;
            assert_eq!(find_scroll_limits(&exe_of(&words)), Some((0x8001_0020, axes, None)));
        }
        assert_eq!(find_scroll_limits(&exe_of(&[0; 200])), None);
    }

    /// The executables' own words where the scroll is limited on entering a
    /// map (USA, Europe), with the axis they work on.
    fn map_entries() -> [(Vec<u32>, ScrollAxis); 2] {
        let words = |p: &[(u32, u32)], fields: &[u32]| {
            let mut f = fields.iter();
            let w = p.iter().map(|&(w, m)| if m == 0xFFFF_0000 { w | f.next().unwrap() } else { w }).collect();
            assert!(f.next().is_none());
            w
        };
        let usa = words(&DW1_MAP_ENTRY, &[0x8015, 0x0C38, 0x928A, 0x8015, 0x0C38, 0x9394, 0x8015, 0x0C3C, 0x928C, 0x8015, 0x0C38, 0x9394]);
        let eu = words(
            &DW1_MAP_ENTRY_EU_JP,
            &[0x8016, 0x820C, 0x8016, 0x820C, 0x92A6, 0x94A4, 0x8016, 0x820C, 0x8016, 0x8210, 0x8016, 0x8210, 0x8016, 0x820C, 0x92A4, 0x94A4],
        );
        let axis = |scroll: u32, size: u32, other: u16, low: u16, high: u16| ScrollAxis { scroll, size, screen: 320, other: other as i16, low_base: low as i16, high_base: high as i16 };
        [(usa, axis(0x8015_0C38, 0x8015_0C3C, 0x9394, 0x928A, 0x928C)), (eu, axis(0x8015_820C, 0x8015_8210, 0x94A4, 0x92A6, 0x92A4))]
    }

    /// The map entry's limits are found in either shape, and only where they
    /// work on the scroll the other limits do.
    #[test]
    fn map_entry_in_both_shapes() {
        for (words, x) in map_entries() {
            let exe = exe_of(&[&[0; 9], &words[..], &[0; 3]].concat());
            assert_eq!(find_map_entry(&exe, &x), Some(0x8001_0000 + 4 * 9));
            for other in [ScrollAxis { scroll: x.scroll + 2, ..x }, ScrollAxis { size: x.size + 1, ..x }, ScrollAxis { other: x.other + 4, ..x }, ScrollAxis { low_base: x.low_base + 4, ..x }, ScrollAxis { high_base: x.high_base + 4, ..x }] {
                assert_eq!(find_map_entry(&exe, &other), None);
            }
            assert_eq!(find_map_entry(&exe_of(&words[1..]), &x), None);
        }
    }

    /// Entering a map, the camera starts inside the widescreen limits, with
    /// its companion word on the same place; with widescreen off the game's
    /// own limits hold.
    #[test]
    fn a_map_is_entered_inside_the_limits() {
        const GP: u32 = 0x8013_BB2C;
        for (entry, x) in map_entries() {
            // The scroll limits' own function, with the same addresses.
            let usa = entry.len() == DW1_MAP_ENTRY.len();
            let shape = &DW1_LIMITS_SHAPES[if usa { 0 } else { 1 }];
            let mut limits: Vec<u32> = shape.words.iter().map(|&(w, _)| w).collect();
            for (at, addr) in [(shape.scroll, x.scroll), (shape.size, x.size)] {
                let lo = addr & 0xFFFF;
                limits[at] |= (addr >> 16) + (lo >> 15);
                limits[at + 1] |= lo;
            }
            for (at, off) in [(shape.other, x.other), (shape.low_base, x.low_base), (shape.high_base, x.high_base)] {
                limits[at] |= off as u16 as u32;
            }
            // Both, with a loop to stay in between them.
            let words = [&entry[..], &[0x1000_FFFF, 0], &limits[..]].concat();
            let run = |wide: Option<(u32, u32)>, tiles: i32, scroll: i32| {
                let mut psx = Psx::new(&vec![0u8; 512 * 1024], dwrc_psx::VideoStandard::Ntsc);
                for (i, w) in words.iter().enumerate() {
                    psx.bus.poke32(0x8001_0000 + 4 * i as u32, *w);
                }
                assert!(install_map_entry(&mut psx, &exe_of(&words)));
                psx.bus.gpu.set_widescreen(wide);
                let gpw = |off: i16| GP.wrapping_add(off as i32 as u32);
                // The bases as the game sets them for a map: half its width at
                // the low end; scroll and companion word add up to it.
                let (max, low) = (tiles * 128 - 320, tiles * 64);
                psx.bus.poke8(x.size, tiles as u8);
                psx.bus.poke16(gpw(x.low_base), low as u16);
                psx.bus.poke16(gpw(x.high_base), (low - max) as u16);
                psx.bus.poke16(x.scroll, scroll as u16);
                psx.bus.poke32(gpw(x.other), (low - scroll) as u32);
                psx.cpu.regs[28] = GP;
                psx.cpu.set_pc(0x8001_0000);
                psx.run_frame();
                let at = psx.bus.peek16(x.scroll) as i16 as i32;
                assert_eq!(psx.bus.peek32(gpw(x.other)) as i32, low - at, "{wide:?} {tiles} {scroll}");
                at
            };
            // Widescreen off, 16:9 and 21:9, on a map of 5 tiles (0..=320).
            for (wide, lo, hi) in [(None, 0, 320), (Some((4, 3)), 53, 267), (Some((7, 4)), 120, 200)] {
                for scroll in [-200, -1, 0, 1, 52, 53, 54, 120, 160, 200, 266, 267, 268, 319, 320, 321, 500] {
                    assert_eq!(run(wide, 5, scroll), scroll.clamp(lo, hi), "{wide:?} {scroll}");
                }
            }
            // A map narrower than the wide picture (3 tiles: 0..=64) stays in its middle.
            for scroll in [-50, 0, 32, 64, 100] {
                assert_eq!(run(None, 3, scroll), scroll.clamp(0, 64));
                assert_eq!(run(Some((4, 3)), 3, scroll), 32);
                assert_eq!(run(Some((7, 4)), 3, scroll), 32);
            }
        }
    }

    /// The three ways the executables have what drawing Digimon needs: USA,
    /// Europe, Japan. Each word's masked field holds its place, but the
    /// tables' and the matrix's addresses.
    fn digimon_exes() -> [(PsxExe, FieldDigimon); 3] {
        let exe = |render: &[(u32, u32)], bounds: &[(u32, u32)], limits: &[(u32, u32)]| exe_of(&[filled(render), filled(bounds), filled(&DW1_GAME_STATE), filled(limits)].concat());
        let at = |i: usize| 0x8001_0000 + 4 * i as u32;
        let (r, e) = (DW1_RENDER_DIGIMON.len(), DW1_RENDER_DIGIMON_EU_JP.len());
        [
            (
                exe(&DW1_RENDER_DIGIMON, &DW1_DIGIMON_BOX, &DW1_SCROLL_LIMITS),
                FieldDigimon { hook: at(16), flag: 3, entities: (at(0), at(2)), radius: (at(r + 11), at(r + 12)), radius_at: 14, size: 52, matrix: 2, state: 0, offset: [11, 35] },
            ),
            (
                exe(&DW1_RENDER_DIGIMON_EU_JP, &DW1_DIGIMON_BOX_EU, &DW1_SCROLL_LIMITS_EU_JP),
                FieldDigimon { hook: at(18), flag: 2, entities: (at(11), at(12)), radius: (at(e + 10), at(e + 11)), radius_at: 13, size: 32, matrix: 1, state: 0, offset: [17, 53] },
            ),
            (
                exe(&DW1_RENDER_DIGIMON_EU_JP, &DW1_DIGIMON_BOX_JP, &DW1_SCROLL_LIMITS_EU_JP),
                FieldDigimon { hook: at(18), flag: 2, entities: (at(11), at(12)), radius: (at(e + 14), at(e + 15)), radius_at: 17, size: 52, matrix: 1, state: 0, offset: [17, 53] },
            ),
        ]
    }

    #[test]
    fn field_digimon_in_three_shapes() {
        for (exe, want) in digimon_exes() {
            assert_eq!(FieldDigimon::find(&exe), Some(want));
            // Without the first word it is not.
            assert_eq!(FieldDigimon::find(&exe_of(&code_words(&exe)[1..])), None);
        }
        assert_eq!(FieldDigimon::find(&exe_of(&[0; 200])), None);
    }

    /// A Digimon off the 4:3 screen is drawn when it stands in the strips, its
    /// own flag left alone; not further out, not with widescreen off, not
    /// outside a field, not while a menu hides the tamer, and not when it was
    /// hidden on the 4:3 screen.
    #[test]
    fn digimon_in_the_strips_are_drawn() {
        const GP: u32 = 0x8004_8000;
        for (exe, mut d) in digimon_exes() {
            let (ents, radii, matrix, tamer, other, pos) = (0x8005_0000u32, 0x8005_1000u32, 0x8005_8000u32, 0x8005_9000u32, 0x8005_A000u32, 0x8005_B000u32);
            // Apart from the code, and from each other.
            (d.matrix, d.radius_at, d.state, d.offset) = (matrix, 4, 0x100, [0x110, 0x114]);
            let shown = |wide: Option<(u32, u32)>, x: i32, y: i32, change: &dyn Fn(&mut Psx)| {
                let mut psx = Psx::new(&vec![0u8; 512 * 1024], dwrc_psx::VideoStandard::Ntsc);
                for (i, w) in code_words(&exe).iter().enumerate() {
                    psx.bus.poke32(0x8001_0000 + 4 * i as u32, *w);
                }
                for ((hi, lo), a) in [(d.entities, ents), (d.radius, radii)] {
                    psx.bus.poke32(hi, a >> 16);
                    psx.bus.poke32(lo, a & 0xFFFF);
                }
                // Digimon 3 (type 5, radius 50, height 80) at (x, y) with
                // nothing turned or scaled, the camera 64 left of the middle
                // (drawing offset 224) and a pixel a unit.
                psx.bus.poke32(ents, tamer);
                psx.bus.poke32(ents + 12, other);
                psx.bus.poke8(tamer + 53, 1);
                psx.bus.poke32(other, 5);
                psx.bus.poke32(other + 4, pos);
                psx.bus.poke16(radii + 4 + 5 * d.size, 50);
                psx.bus.poke16(radii + 6 + 5 * d.size, 80);
                psx.bus.poke32(pos + 0x78, (x - 64) as u32);
                psx.bus.poke32(pos + 0x7C, y as u32);
                for i in [0, 4, 8] {
                    psx.bus.poke16(matrix + 2 * i, 0x1000);
                }
                psx.bus.poke32(matrix + 28, 1000);
                psx.bus.poke32(GP + 0x110, 224);
                psx.bus.poke32(GP + 0x114, 120);
                psx.cpu.gte.h = 1000;
                psx.cpu.regs[28] = GP;
                psx.cpu.regs[17] = 3;
                psx.bus.gpu.set_widescreen(wide);
                change(&mut psx);
                let margin = psx.bus.gpu.widescreen().map(|(n, w)| dwrc_psx::gpu::widescreen_margin(320, n, w) as i32);
                let before = psx.cpu.gte.clone();
                let drawn = margin.is_some_and(|m| d.in_strips(&psx.cpu, &psx.bus, m));
                assert_eq!(psx.cpu.gte, before);
                drawn
            };
            let none = |_: &mut Psx| {};
            let (w169, w219) = (Some((4, 3)), Some((7, 4)));
            // Corners at z 950 and 1050: the nearer side is a little wider.
            for side in [1, -1] {
                assert!(shown(w169, side * 220, 0, &none), "{side}");
                assert!(!shown(w169, side * 300, 0, &none));
                assert!(shown(w219, side * 300, 0, &none));
                assert!(!shown(w219, side * 400, 0, &none));
                assert!(!shown(None, side * 220, 0, &none));
                // Too high or low.
                assert!(!shown(w169, side * 220, 300, &none));
                assert!(!shown(w169, side * 220, -200, &none));
                // Inside the 4:3 screen: hidden on purpose.
                assert!(!shown(w219, side * 150, 0, &none));
                assert!(!shown(w219, 0, 0, &none));
                // A battle, a menu, no such Digimon.
                assert!(!shown(w169, side * 220, 0, &|p| p.bus.poke8(GP + 0x100, 1)));
                assert!(!shown(w169, side * 220, 0, &|p| p.bus.poke8(tamer + 53, 0)));
                assert!(!shown(w169, side * 220, 0, &|p| p.cpu.regs[17] = 4));
            }
        }
    }

    /// The box test's call is found in either shape, and its screen is as wide
    /// as the picture while widescreen is on.
    #[test]
    fn doors_and_chests_are_tested_against_the_wide_picture() {
        for (pattern, call) in [(&DW1_BOX_CULL[..], 1u32), (&DW1_BOX_CULL_EU_JP[..], 2)] {
            // A function to call: back at once.
            let mut words: Vec<u32> = pattern.iter().map(|p| p.0).collect();
            words[call as usize] |= 0x8001_0100u32 >> 2 & 0x03FF_FFFF;
            let exe = exe_of(&words);
            assert_eq!(find_box_cull(&exe), Some(0x8001_0000 + 4 * call));
            let width = |wide: Option<(u32, u32)>| {
                let mut psx = Psx::new(&vec![0u8; 512 * 1024], dwrc_psx::VideoStandard::Ntsc);
                for (i, w) in words.iter().enumerate() {
                    psx.bus.poke32(0x8001_0000 + 4 * i as u32, *w);
                }
                // Stay there.
                psx.bus.poke32(0x8001_0100, 0x1000_FFFF);
                assert!(install_box_cull(&mut psx, &exe));
                psx.bus.gpu.set_widescreen(wide);
                psx.cpu.set_pc(0x8001_0000);
                psx.run_frame();
                (psx.cpu.regs[5], psx.cpu.regs[6])
            };
            assert_eq!(width(None), (320, 240));
            assert_eq!(width(Some((4, 3))), (426, 240));
            assert_eq!(width(Some((7, 4))), (560, 240));
        }
        assert_eq!(find_box_cull(&exe_of(&[0x2405_0140, 0x2406_00F0, 0])), None);
    }

    /// Both ways the executables have the field background loop are found:
    /// the hook's place, the two tables, and where the loop keeps its count.
    #[test]
    fn field_tiles_in_both_shapes() {
        // The check of whether a tile has a picture, `back` words before the pattern.
        let exe = |pattern: &[(u32, u32)], back: usize, add: u32| {
            let mut words = vec![0u32; back];
            words[..4].copy_from_slice(&[0x3C02_8015, 0x2442_F060, add, 0x8042_0000]);
            words.extend(filled(pattern));
            exe_of(&words)
        };
        let has = 0x8014_F060;
        let us = find_field_tiles(&exe(&DW1_FIELD_TILES, 66, 0x0052_1021));
        assert_eq!(us, Some(TileLoop { hook: 0x8001_0000 + 4 * (66 + 19), table: (13 << 16) + 15, has, window: TileWindow::Registers }));
        let eu = find_field_tiles(&exe(&DW1_FIELD_TILES_EU_JP, 138, 0x0043_1021));
        assert_eq!(eu, Some(TileLoop { hook: 0x8001_0000 + 4 * (138 + 21), table: (11 << 16) + 12, has, window: TileWindow::Stack { first: 48, width: 50, columns: 52 } }));
        // Without the check where it belongs, the loop is not taken.
        assert_eq!(find_field_tiles(&exe(&DW1_FIELD_TILES_EU_JP, 138, 0)), None);
    }

    /// The Europe and Japan loop's tile is worked out from the stack:
    /// first tile + map width × row + column.
    #[test]
    fn a_tile_window_on_the_stack() {
        let mut psx = Psx::new(&vec![0u8; 512 * 1024], dwrc_psx::VideoStandard::Ntsc);
        let sp = 0x8000_3000u32;
        for (off, v) in [(48u32, 8u16), (50, 6), (52, 4)] {
            psx.bus.poke16(sp + off, v);
        }
        psx.cpu.regs[29] = sp;
        (psx.cpu.regs[17], psx.cpu.regs[18]) = (3, 2);
        assert_eq!(TileWindow::Stack { first: 48, width: 50, columns: 52 }.read(&psx.cpu, &psx.bus), (8 + 6 * 2 + 3, 3, 4));
        (psx.cpu.regs[18], psx.cpu.regs[19], psx.cpu.regs[21]) = (23, 3, 4);
        assert_eq!(TileWindow::Registers.read(&psx.cpu, &psx.bus), (23, 3, 4));
    }

    #[test]
    fn settings_key() {
        let mut c = crate::Config::default();
        c.video.widescreen = Widescreen::W16x9;
        let t = toml::to_string_pretty(&c).unwrap();
        assert!(t.contains("widescreen = \"16:9\""), "{t}");
        assert_eq!(crate::Config::from_toml(&t).unwrap().video.widescreen, Widescreen::W16x9);
        assert_eq!(crate::Config::from_toml("").unwrap().video.widescreen, Widescreen::Off);
    }
}
