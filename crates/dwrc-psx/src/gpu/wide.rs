//! Widescreen: picture beside the console's own.
//!
//! The games draw 3D scenes with polygons that often reach past the edges of
//! the screen; the GPU clips them at the drawing area. With widescreen on,
//! primitives are drawn a second time, through the same pixel pipeline
//! (textures, shading, dithering, semi-transparency, mask bit), into a
//! host-side canvas that extends their drawing area by a margin on each side.
//!
//! Two ways of using it:
//!
//! * Strips only (the default): only primitives that cross the left or right
//!   edge go to the canvas, and only their parts beside the area. The picture
//!   between the strips always comes from VRAM, pixel for pixel.
//! * Widescreen UI ([`UiRules`]): every primitive goes to the canvas, which
//!   then holds the whole wide picture (uploads, copies and fills into the
//!   area are mirrored into it). Pieces of the game's UI (recognised by the
//!   texture pages the game keeps its UI pictures on) are drawn moved by the
//!   margin when they sit near the left or right edge, so they stay at the
//!   edges of the wider picture (when clearly on that side). Pieces that
//!   touch move together when drawn one after another (unless one lies
//!   inside the other) or when they overlap by no more than a sliver. A
//!   group inside another one's bounds and drawn after it (text on its
//!   panel) moves with the smallest such holder; HUD that a window is drawn
//!   over keeps its own place. A group near no edge right beside a moved
//!   one follows it. A group held at one edge that reaches well
//!   past the middle (a banner across the screen) is stretched instead: the
//!   opaque pieces of its left half move left, those of its right half
//!   right, and its middle, drawn in place, fills the gap between them; its
//!   letters move with the group's edge. The groups come from the pieces drawn in the
//!   last few pictures. A piece no group holds yet goes with the group it
//!   lies on or touches, or a moved piece beside it in the same picture, or
//!   where it went the last time it was seen (`Remembered`).
//!
//! None of this is part of the console: VRAM, the GPU's registers and the
//! game see exactly what a PlayStation does, and save states leave it out.
//! What the margins show is what the game sent past the edges. Things the
//! game skipped because they were off screen are missing there.
//!
//! An untextured rectangle, or a screen-aligned quad untextured or with a
//! texture of one colour, across the whole width of the area is a screen
//! layer (a backdrop colour, a fade) and is drawn across the margins too (in
//! `raster`).
//!
//! The margins are cleared when the game starts on a new picture in that
//! drawing area: when the display moves to another buffer (double
//! buffering), when a fill covers the whole width of the area, and next to
//! any upload or copy of at least 8×8 pixels that writes the area's edge
//! column (a movie frame, a pre-drawn background).

use super::{Gpu, VRAM_H, VRAM_W};

/// Drawing areas smaller than this are render targets, not screens.
const MIN_W: i32 = 256;
const MIN_H: i32 = 192;
/// Canvases kept at once (least recently drawn goes first).
const MAX_CANVASES: usize = 4;
/// UI within this many pixels of an edge stays at that edge.
const EDGE: i32 = 24;
/// A group this close to a moved one (and near no edge) moves with it...
const BESIDE: i32 = 8;
/// ...unless it is centred on the screen to within half this many pixels.
const CENTRED: i32 = 4;
/// UI pieces drawn in this many recent pictures make up the groups (a
/// picture: the frames in which something was drawn there; a game may
/// draw a new picture in a buffer only every few frames).
const WINDOW: u32 = 8;
/// Touching pieces this close in drawing order belong together...
const RUN: u64 = 4;
/// ...and so do ones drawn further apart that overlap by at most this many
/// pixels (a border's pieces; a wider overlap is one element over another),
/// unless one is small (a letter, at most 12×16: text sitting on another
/// element's edge belongs to what holds it, found by bounds).
const SLIVER: i64 = 16;

/// A window's frame lies at most this far outside its fill (see `Canvas::frame_shift`).
const FRAME: i32 = 6;
/// Frame pieces other than lines are at most this big.
pub(super) const FRAME_PIECE: i32 = 8;
/// A window's frame is drawn within this many primitives after it.
const FRAME_RUN: u32 = 24;

/// Pieces of UI seen before and which way their group moved (-1, 0, 1),
/// by the size of their drawing area and their box in it; kept across
/// pictures without them and save state loads (canvases are not).
type Remembered = std::collections::HashMap<(i32, i32, [i32; 4]), i8>;
/// Pieces remembered at most (then it starts over).
const REMEMBER: usize = 8192;

/// How a game draws its UI, for Widescreen UI.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UiRules {
    /// Where the UI's pictures and text are: (texture page, or `None` for
    /// any; first and last CLUT row, the VRAM line of the palette; the
    /// largest piece, width and height, or 0 for any size: a page a game
    /// shares between small UI pieces and big scenery; whether only
    /// unshaded pieces count: a page shared with Gouraud-shaded 3D models).
    /// Pages are GP0 texpage bits 0-4: x in units of 64 halfwords, bit 4 =
    /// the lower half of VRAM. Last, the smallest piece: pieces no bigger
    /// than this both ways don't count (0: any; a window's corners).
    pub pages: Vec<(Option<u8>, u16, u16, u16, bool, u16)>,
    /// Pages and CLUT rows (first, last) where only opaque pieces are UI: a
    /// palette shared with an effect in the scene, drawn semi-transparent.
    pub opaque: Vec<(u8, u16, u16)>,
    /// Pages and CLUT rows (first, last) where only pieces at exactly one of
    /// these boxes (x0, x1, y0, y1 of its corners, in the drawing area) are UI:
    /// a picture a game draws both in its HUD and floating in the scene. The
    /// floating one is no frame piece of a window either (`Canvas::frame_shift`).
    pub placed: Vec<(u8, u16, u16, Vec<[i32; 4]>)>,
    /// Untextured shapes (bar fills, panels) are UI, except screen layers.
    pub untextured: bool,
    /// Untextured flat-shaded polygons count among them (Digimon World 1
    /// draws its windows with rectangles and shaded quads, and the black
    /// edge of the "BATTLE" banner flying over the scene with flat quads).
    pub flat_polygons: bool,
    /// Insets are UI: drawing into a smaller area inside the picture (a
    /// view drawn in a window, like Digimon World 2003's partner camera), and
    /// copies into the picture from elsewhere in VRAM.
    pub insets: bool,
    /// Stretch a group held at one edge that reaches well past the middle
    /// (Digimon World 2003's Start menu banner) instead of moving it.
    pub stretch: bool,
}

pub(super) struct Canvas {
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    /// Columns added on each side.
    margin: i32,
    /// (width + 2 * margin) x height pixels. Strips only: the middle is unused.
    px: Vec<u16>,
    used: u64,
    /// Widescreen UI: the middle is kept too, and the whole row is shown.
    full: bool,
    /// Widescreen UI may stretch groups (`UiRules::stretch`).
    stretch: bool,
    /// UI pieces drawn in recent pictures (area coordinates x0, x1, y0, y1),
    /// with the pictures since each was last drawn and when in drawing order.
    boxes: Vec<([i32; 4], u32, u64)>,
    /// UI pieces drawn so far (drawing order).
    seq: u64,
    /// Groups of touching UI pieces, how far each moves, and where the
    /// stretched group it belongs to splits, if any (the first column of
    /// its right half: a piece starting there or later goes right).
    groups: Vec<([i32; 4], i32, Option<i32>)>,
    /// The pieces the groups were made from, with their own group's move and split.
    homes: std::collections::HashMap<[i32; 4], (i32, Option<i32>)>,
    /// UI pieces drawn since the groups were last made, and how far each moved.
    drawn: Vec<([i32; 4], i32)>,
    /// The untextured ones among them (window fills: what a frame goes with, see `frame_shift`).
    fills: Vec<([i32; 4], i32)>,
    /// The split of the last piece of `drawn` (see `groups`).
    last_split: Option<i32>,
    /// Primitives drawn here since the last UI piece.
    since_ui: u32,
}

impl Canvas {
    fn width(&self) -> i32 {
        self.x2 - self.x1 + 1
    }

    fn stride(&self) -> usize {
        (self.width() + 2 * self.margin) as usize
    }

    /// Clears the margins of rows `y0..=y1` (screen coordinates) to `color`.
    fn clear_rows(&mut self, y0: i32, y1: i32, left: bool, right: bool, color: u16) {
        let (stride, m, w) = (self.stride(), self.margin as usize, self.width() as usize);
        for y in y0.max(self.y1)..=y1.min(self.y2) {
            let row = &mut self.px[(y - self.y1) as usize * stride..][..stride];
            if left {
                row[..m].fill(color);
            }
            if right {
                row[m + w..].fill(color);
            }
        }
    }

    /// Copies VRAM `x, y, w, h` into the canvas, moved right by `dx`.
    /// Only VRAM columns of the area itself are taken: a margin's columns in
    /// VRAM belong to whatever lies beside the area (Digimon World 2's
    /// battle draws two buffers side by side).
    fn mirror(&mut self, vram: &[u16], x: i32, y: i32, w: i32, h: i32, dx: i32) {
        let stride = self.stride();
        for row in y.max(self.y1)..(y + h).min(self.y2 + 1) {
            let line = &vram[(row as usize & (VRAM_H - 1)) * VRAM_W..][..VRAM_W];
            let out = &mut self.px[(row - self.y1) as usize * stride..][..stride];
            for col in x.max(self.x1)..(x + w).min(self.x2 + 1) {
                let cx = col + dx - (self.x1 - self.margin);
                if cx >= 0 && (cx as usize) < stride {
                    out[cx as usize] = line[col as usize & (VRAM_W - 1)];
                }
            }
        }
    }

    /// Where to draw a UI piece (`b` in area coordinates), and notes it for
    /// the groups: moves, each with a column range (area coordinates) to clip
    /// to. A piece of a stretched group is drawn twice: moved to its half's
    /// edge, and in place clipped to the gap that opens in the middle. A
    /// letter or a semi-transparent piece is drawn once.
    fn ui_shift(&mut self, b: [i32; 4], semi: bool, seen: &Remembered) -> Draws {
        self.seq += 1;
        let seq = self.seq;
        let known = match self.boxes.iter_mut().rev().find(|(x, _, _)| *x == b) {
            // Drawn again in the same picture, it keeps its place in the
            // drawing order: Digimon World 1's chart detail box has the menu
            // window's exact bounds and is drawn last, and the window must
            // still hold the tabs, the chart and the box's contents drawn
            // after its first draw (else they all move by their own edges).
            Some((_, age, _)) if *age == 0 => true,
            Some((_, age, s)) => {
                (*age, *s) = (0, seq);
                true
            }
            None => {
                self.boxes.push((b, 0, seq));
                false
            }
        };
        // A piece goes with its own group; one not drawn before with the
        // innermost group holding the whole piece. (By bounds alone, Digimon
        // World 1's MP bar went with the line of text on the battle item
        // menu's window that happens to lie over it.)
        let m = self.margin;
        let holding = |p: &[i32; 4], g: &[i32; 4]| p[0] >= g[0] && p[1] <= g[1] && p[2] >= g[2] && p[3] <= g[3];
        let is_window = |g: &[i32; 4]| g[1] - g[0] >= 15 && g[3] - g[2] >= 15;
        // The group of a piece not drawn before may be under a window drawn
        // before the piece in this picture (Digimon World 1's battle item
        // menu opening: the first item's icon lies inside the bounds of the
        // command icons the window covers): then it goes with the window.
        let under = |g: &[i32; 4]| !known && self.drawn.iter().rev().find(|(w, _)| *w != b && is_window(w) && holding(&b, w)).is_some_and(|(w, _)| !holding(w, g));
        // A group on a window across the screen that this picture hasn't
        // drawn yet holds a piece drawn before the window only when no other
        // group does (the MP bar, at a new width, under that menu's lines).
        let later = |g: &[i32; 4]| {
            let on_window = |w: &[i32; 4]| spans(*w, self.width()) && !spans(*g, self.width()) && holding(g, w);
            self.groups.iter().any(|(w, _, _)| on_window(w)) && !self.drawn.iter().any(|(w, _)| on_window(w))
        };
        let holder = || {
            let mut all = self.groups.iter().filter(|(g, _, _)| holding(&b, g));
            let inner = all.next()?;
            let other = if inner.2.is_none() && later(&inner.0) { all.find(|(g, _, _)| !spans(*g, self.width()) && !later(g)) } else { None };
            Some(other.unwrap_or(inner))
        };
        let (dx, split) = column(b, self.y2 - self.y1 + 1)
            .then_some((0, None))
            .or_else(|| self.homes.get(&b).copied())
            // Text and its shadow: the same box 1 pixel apart, drawn one after
            // the other, move together. Each by its own rules, Digimon World
            // 1's finisher shout, growing in, was drawn twice: its shadow
            // touched where it was drawn smaller before, the text didn't.
            .or_else(|| self.drawn.last().filter(|(p, _)| *p != b && (0..4).all(|i| (p[i] - b[i]).abs() <= 1) && p[1] - p[0] == b[1] - b[0]).map(|&(_, dx)| (dx, self.last_split)))
            .or_else(|| holder().filter(|(g, _, s)| s.is_some() || !under(g)).map(|(_, dx, s)| (*dx, *s)))
            // A piece no group holds yet on a window drawn before it in this
            // picture (a window just opened: its contents go with it, not by
            // their own place; Digimon World 1's item list beside the left edge),
            // or starting on it and reaching past it (a text strip, see `group_members`).
            .or_else(|| {
                let holds = |g: &[i32; 4]| g[0] - 2 <= b[0] && b[1] <= g[1] + 2 && g[2] - 2 <= b[2] && b[3] <= g[3] + 2 || starts_in(b, *g);
                self.drawn.iter().rev().find(|(g, _)| *g != b && is_window(g) && holds(g)).map(|&(_, dx)| (dx, None))
            })
            // A piece seen before, in pictures since forgotten (the field HUD
            // back after a battle or a talk, or after a save state load).
            .or_else(|| seen.get(&(self.width(), self.y2 - self.y1 + 1, b)).map(|&d| (d as i32 * m, None)))
            // A piece no group holds yet (an element drawn bigger than in the
            // last pictures, growing or sliding in): with the group it lies
            // on or touches most, if any.
            .or_else(|| {
                // A window opening in the middle or across the screen, over the HUD, stays there.
                if middle_window(b, self.width()) || spans(b, self.width()) {
                    return Some((0, None));
                }
                let touch = |g: &[i32; 4]| b[0] <= g[1] + 1 && g[0] <= b[1] + 1 && b[2] <= g[3] + 1 && g[2] <= b[3] + 1;
                let common = |g: &[i32; 4]| (b[1].min(g[1]) - b[0].max(g[0]) + 1).max(0) as i64 * (b[3].min(g[3]) - b[2].max(g[2]) + 1).max(0) as i64;
                self.groups.iter().filter(|(g, _, _)| touch(g)).max_by_key(|(g, _, _)| common(g)).map(|(_, dx, s)| (*dx, *s))
            })
            .unwrap_or_else(|| {
                let (dx, stretch) = anchor(b, self.width(), m);
                if dx != 0 {
                    // Against a window across the screen drawn before it in
                    // this picture, or lined up with it, it stays with the
                    // window, as `anchored_groups` has it once there are
                    // groups (Digimon World 1's menu tabs and their labels in
                    // the first picture after a save state load went to the
                    // left edge). With the pieces just drawn that it joins
                    // (`group_members`): a label's text, 3 pixels above the
                    // window, is drawn right after its shadow, which touches it.
                    let area = |g: &[i32; 4]| (g[1] - g[0] + 1) as i64 * (g[3] - g[2] + 1) as i64;
                    let inside = |p: &[i32; 4], q: &[i32; 4]| holding(p, q) || on(*p, *q);
                    let joins = |g: &[i32; 4]| *g != b && b[0] <= g[1] + 1 && g[0] <= b[1] + 1 && b[2] <= g[3] + 1 && g[2] <= b[3] + 1 && !inside(&b, g) && !inside(g, &b);
                    let n = self.drawn.len();
                    let group = self.drawn[n.saturating_sub(RUN as usize)..].iter().filter(|(g, _)| joins(g)).fold(b, |u, (g, _)| [u[0].min(g[0]), u[1].max(g[1]), u[2].min(g[2]), u[3].max(g[3])]);
                    let window = self.drawn.iter().filter(|(w, _)| *w != b && spans(*w, self.width()) && (against(w, &group) || lined_up(w, &group, dx))).max_by_key(|(w, _)| area(w));
                    if let Some(&(_, wdx)) = window {
                        return (wdx, None);
                    }
                    return (dx, (stretch && self.stretch).then_some((b[0] + b[1]) / 2));
                }
                // A new element (no groups for it yet): beside a piece moved
                // earlier in this picture, with the biggest one (a bar's icon
                // drawn the first time with it), unless they move both ways.
                let near = |g: &[i32; 4]| b[0] <= g[1] + BESIDE && g[0] <= b[1] + BESIDE && b[2] <= g[3] + BESIDE && g[2] <= b[3] + BESIDE;
                let moved: Vec<&([i32; 4], i32)> = self.drawn.iter().filter(|(g, d)| *d != 0 && near(g)).collect();
                let both_ways = moved.iter().any(|m| m.1 < 0) && moved.iter().any(|m| m.1 > 0);
                let area = |g: &[i32; 4]| (g[1] - g[0] + 1) as i64 * (g[3] - g[2] + 1) as i64;
                let dx = if both_ways { 0 } else { moved.iter().max_by_key(|m| area(&m.0)).map_or(0, |m| m.1) };
                (dx, None)
            });
        self.drawn.push((b, dx));
        self.last_split = split;
        match split {
            Some(at) if !semi && !small(b) => {
                let side = if b[0] < at { -m } else { m };
                [Some((side, None)), Some((0, Some((at - m, at + m - 1))))]
            }
            _ => [Some((dx, None)), None],
        }
    }

    /// How far a piece of a window's frame moves (`b`: a line, or a small
    /// unshaded piece that is not UI): with the window it lies on or hugs,
    /// the latest untextured UI piece of at least 16×16 drawn in this picture
    /// that does (pieces drawn on the window since, like its text, icons and
    /// cursor bar, don't count), when the last UI piece was drawn at most
    /// `FRAME_RUN` primitives before. Digimon World 1 draws a window as an
    /// untextured rectangle, then its border in lines, its corners in small
    /// pieces, its contents, and lines in it (a scroll bar, the shop's amount
    /// box's rules); effects in the scene that pass over the HUD are drawn
    /// apart from it and stay. So does the enemy HP readout of its battles
    /// (lines and a digit, drawn right after the command icons): it floats in
    /// the scene, and with the textured icons as a window it came apart when
    /// it lay within `FRAME` of them.
    fn frame_shift(&self, b: [i32; 4]) -> i32 {
        if self.since_ui > FRAME_RUN {
            return 0;
        }
        let window = |g: &[i32; 4]| g[1] - g[0] >= 15 && g[3] - g[2] >= 15;
        let on = |g: &[i32; 4]| b[0] >= g[0] - FRAME && b[1] <= g[1] + FRAME && b[2] >= g[2] - FRAME && b[3] <= g[3] + FRAME;
        self.fills.iter().rev().find(|(g, _)| window(g) && on(g)).map_or(0, |&(_, dx)| dx)
    }

    /// Vblank: the groups are made again from the recent pieces.
    fn regroup(&mut self, seen: &mut Remembered) {
        if !self.boxes.iter().any(|(_, age, _)| *age == 0) {
            return;
        }
        // Remember how the pieces of the last picture moved (unless stretched).
        if seen.len() > REMEMBER {
            seen.clear();
        }
        let size = (self.width(), self.y2 - self.y1 + 1);
        for (b, age, _) in &self.boxes {
            if *age == 0 {
                let holder = || self.groups.iter().find(|(g, _, _)| b[0] >= g[0] && b[1] <= g[1] && b[2] >= g[2] && b[3] <= g[3]).map(|&(_, dx, s)| (dx, s));
                if let Some((dx, None)) = self.homes.get(b).copied().or_else(holder) {
                    seen.insert((size.0, size.1, *b), dx.signum() as i8);
                }
            }
        }
        self.drawn.clear();
        self.fills.clear();
        // A piece of an earlier picture that this one drew something else over
        // is gone (a menu page switched to another: its text would join the new
        // page's for a few pictures). Drawn again, it finds its move in `seen`.
        let new: Vec<[i32; 4]> = self.boxes.iter().filter(|(_, age, _)| *age == 0).map(|(b, _, _)| *b).collect();
        let overlaps = |a: &[i32; 4], b: &[i32; 4]| a[0] <= b[1] && b[0] <= a[1] && a[2] <= b[3] && b[2] <= a[3];
        // The columns of a backdrop are gone together (text drawn over some of
        // them while a menu loads would leave the others at one edge).
        let covered = |b: &[i32; 4]| new.iter().any(|n| overlaps(n, b));
        let no_columns = self.boxes.iter().any(|(b, age, _)| *age > 0 && column(*b, size.1) && covered(b));
        self.boxes.retain(|(b, age, _)| *age == 0 || !(covered(b) || no_columns && column(*b, size.1)));
        for (_, age, _) in &mut self.boxes {
            *age += 1;
        }
        self.boxes.retain(|(_, age, _)| *age <= WINDOW);
        let boxes: Vec<([i32; 4], u64)> = self.boxes.iter().map(|(b, _, s)| (*b, *s)).collect();
        let (made, of) = group_members(&boxes, self.width());
        let groups = anchored_groups(&made, self.width(), self.margin);
        // A stretched group splits at the first of its pieces that starts at
        // or after its middle, so the gap between its halves is exactly the
        // width the in-place copy fills.
        let split = |span: [i32; 2]| -> i32 {
            let mid = (span[0] + span[1]) / 2;
            let g = groups.iter().find(|(g, _, _)| [g[0], g[1]] == span).map(|(g, _, _)| *g).unwrap_or([span[0], span[1], i32::MIN, i32::MAX]);
            boxes
                .iter()
                .map(|(b, _)| *b)
                .filter(|b| !small(*b) && b[0] >= g[0] && b[1] <= g[1] && b[2] >= g[2] && b[3] <= g[3] && b[0] >= mid)
                .map(|b| b[0])
                .min()
                .unwrap_or(mid)
        };
        let ok = self.stretch;
        self.groups = groups.iter().map(|&(g, dx, span)| (g, dx, span.filter(|_| ok).map(split))).collect();
        let homes = boxes.iter().zip(of).filter_map(|((b, _), k)| self.groups.iter().find(|(g, _, _)| *g == made[k].0).map(|&(_, dx, s)| (*b, (dx, s))));
        self.homes = homes.collect();
    }
}

/// Whether box `p` lies mostly on box `q`, which is bigger: three quarters
/// of its area (a text strip drawn on a panel and reaching past its end,
/// where the strip is transparent: Digimon World 1's save slots).
fn on(p: [i32; 4], q: [i32; 4]) -> bool {
    let area = |b: [i32; 4]| (b[1] - b[0] + 1) as i64 * (b[3] - b[2] + 1) as i64;
    let common = (p[1].min(q[1]) - p[0].max(q[0]) + 1).max(0) as i64 * (p[3].min(q[3]) - p[2].max(q[2]) + 1).max(0) as i64;
    area(q) > area(p) && 4 * common >= 3 * area(p)
}

/// Whether `p` starts inside window `w` (at least 16×16, and at least half as
/// wide and as high as `p`; its top-left corner inside) and reaches past its
/// right or bottom side: a text strip laid out from where its text starts on
/// the window, wider than the window (not a window drawn over a HUD icon).
fn starts_in(p: [i32; 4], w: [i32; 4]) -> bool {
    let big = w[1] - w[0] >= 15 && w[3] - w[2] >= 15 && 2 * (w[1] - w[0] + 1) >= p[1] - p[0] + 1 && 2 * (w[3] - w[2] + 1) >= p[3] - p[2] + 1;
    big && p != w && p[0] > w[0] && p[0] < w[1] && p[2] > w[2] && p[2] < w[3] && (p[1] > w[1] || p[3] > w[3])
}

/// A window in the middle of the screen: at least 64×32, centred, and near
/// neither edge. It has its own place, whatever HUD it is drawn over.
fn middle_window(b: [i32; 4], width: i32) -> bool {
    b[1] - b[0] >= 63 && b[3] - b[2] >= 31 && (b[0] + b[1] - (width - 1)).abs() <= CENTRED && b[0] > EDGE && b[1] < width - 1 - EDGE
}

/// Near both edges: a window across the screen.
fn spans(b: [i32; 4], width: i32) -> bool {
    b[0] <= EDGE && b[1] >= width - 1 - EDGE
}

/// A column of a backdrop: as tall as the screen and at least 32 wide. It
/// stays in place (Digimon World 2's menus start with five side by side).
fn column(b: [i32; 4], height: i32) -> bool {
    b[2] <= 0 && b[3] >= height - 1 && b[1] - b[0] >= 31
}

/// A letter or an icon: at most 12×16.
fn small(q: [i32; 4]) -> bool {
    q[1] - q[0] < 12 && q[3] - q[2] < 16
}

/// How far UI with bounds `b` moves: to the left edge's side when it is near
/// the left edge, to the right's when near the right, else not at all; and
/// whether it is stretched (held at one edge, reaching well past the middle).
fn anchor(b: [i32; 4], width: i32, margin: i32) -> (i32, bool) {
    // Clearly on one side: near that edge, and its gap there at least EDGE
    // smaller than on the other side (a nearly centred box stays).
    // Near both edges (a panel across the screen, maybe drawn on past one edge) stays.
    let (gl, gr) = (b[0], width - 1 - b[1]);
    if gl <= EDGE && gr <= EDGE {
        return (0, false);
    }
    let (left, right) = (b[0] <= EDGE && gr - gl >= EDGE, b[1] >= width - 1 - EDGE && gl - gr >= EDGE);
    match (left, right) {
        (true, false) => (-margin, b[1] > width / 2 + EDGE),
        (false, true) => (margin, b[0] < width / 2 - EDGE),
        _ => (0, false),
    }
}

/// Whether boxes `a` and `b` touch or lie within 2 pixels of each other.
fn against(a: &[i32; 4], b: &[i32; 4]) -> bool {
    a[0] <= b[1] + 2 && b[0] <= a[1] + 2 && a[2] <= b[3] + 2 && b[2] <= a[3] + 2
}

/// Whether `g`, which would move by `dx`, lines up with window `h`: just
/// above or below it (within EDGE), inside its span, with the side it would
/// move to level with the window's.
fn lined_up(h: &[i32; 4], g: &[i32; 4], dx: i32) -> bool {
    let gap = (g[2] - h[3]).max(h[2] - g[3]);
    let side = if dx < 0 { (h[0] - g[0]).abs() } else { (h[1] - g[1]).abs() };
    (0..=EDGE).contains(&gap) && g[0] >= h[0] - 2 && g[1] <= h[1] + 2 && side <= 2
}

/// Groups (bounds, first drawn) with their moves: a group inside another
/// one's bounds moves with it; the others by their own edges. A window
/// across the screen holds only what is drawn after it (on top of it), so
/// HUD it is drawn over (Digimon World 1's battle command window) keeps its
/// own place, and that HUD doesn't hold what is drawn on the window.
fn anchored_groups(items: &[([i32; 4], u64)], width: i32, margin: i32) -> Vec<([i32; 4], i32, Option<[i32; 2]>)> {
    let groups: Vec<[i32; 4]> = items.iter().map(|(g, _)| *g).collect();
    let first: std::collections::HashMap<[i32; 4], u64> = items.iter().copied().collect();
    let mut order: Vec<usize> = (0..groups.len()).collect();
    let size = |g: &[i32; 4]| (g[1] - g[0] + 1) as i64 * (g[3] - g[2] + 1) as i64;
    // A window across the screen (near both edges) only holds what is drawn
    // on top of it; a smaller panel holds its contents whatever the order
    // (Digimon World 2 draws some text before the panel behind it).
    let spans = |g: &[i32; 4]| spans(*g, width);
    order.sort_by_key(|&i| std::cmp::Reverse(size(&groups[i])));
    let mut out: Vec<([i32; 4], i32, Option<[i32; 2]>)> = Vec::with_capacity(groups.len());
    // For each placed group, the index of the group holding it.
    let mut held: Vec<Option<usize>> = Vec::with_capacity(groups.len());
    // Inside another group (2 pixels' leeway), or mostly (see `on`).
    let holds = |h: &[i32; 4], g: &[i32; 4]| (h[0] - 2 <= g[0] && g[1] <= h[1] + 2 && h[2] - 2 <= g[2] && g[3] <= h[3] + 2) || on(*g, *h);
    for i in order {
        let g = groups[i];
        // Drawn on a window across the screen that was drawn over `h`: not
        // inside `h`, whatever its bounds (the first item's icon in Digimon
        // World 1's battle item menu, over the command icons).
        let over = |h: &[i32; 4]| out.iter().any(|(w, _, _)| spans(w) && first[h] < first[w] && first[w] < first[&g] && !spans(h) && holds(w, &g));
        // Under a window across the screen that `h` is drawn on: held by `h`
        // only when nothing else holds it (Digimon World 1's MP bar lies in
        // its frame and, with the battle item menu open, within a line of it,
        // which is the smaller one while the HUD's group has finisher letters).
        let under = |h: &[i32; 4]| out.iter().any(|(w, _, _)| spans(w) && first[&g] < first[w] && first[w] < first[h] && !spans(h) && holds(w, h));
        // Drawn over this one later and sticking out of a group that held it
        // before (all groups bigger than this one are placed): a box opened
        // over a window's contents, not their panel (Digimon World 1's item
        // description over the shop list: the cursor bar and the icons under
        // it went with the description, which stays, and left the list).
        let popup = |h: &[i32; 4]| first[h] > first[&g] && out.iter().any(|(e, _, _)| e != h && first[e] < first[&g] && holds(e, &g) && !holds(e, h));
        // The smallest group already placed that holds this one.
        let holder = out
            .iter()
            .enumerate()
            .filter(|(_, (h, _, _))| holds(h, &g) && (!spans(h) || first[h] <= first[&g]) && !over(h) && !popup(h))
            .min_by_key(|(_, (h, _, _))| (under(h), size(h)))
            .map(|(j, _)| j);
        let (dx, span) = match holder {
            Some(j) => (out[j].1, out[j].2),
            None => {
                let (dx, stretch) = anchor(g, width, margin);
                (dx, stretch.then_some([g[0], g[1]]))
            }
        };
        out.push((g, dx, span));
        held.push(holder);
    }
    // A group that would go to an edge but sits against a window across the
    // screen drawn before it (a tab on top of a menu window, a label on its
    // edge), or lines up with that window's side (Digimon World 1's name box
    // under its letter window), stays with the window. HUD the window is
    // drawn over keeps its own place.
    for i in 0..out.len() {
        let (g, dx, _) = out[i];
        if dx == 0 || held[i].is_some() {
            continue;
        }
        let window = out.iter().enumerate().filter(|&(j, (h, _, _))| j != i && spans(h) && first[h] < first[&g] && (against(h, &g) || lined_up(h, &g, dx))).max_by_key(|(_, (h, _, _))| size(h));
        if let Some((_, &(_, hdx, hs))) = window {
            out[i].1 = hdx;
            out[i].2 = hs;
        }
    }
    // A group near neither edge that overlaps or sits beside a group being
    // moved (an icon sticking out of its bar, the HP box beside a name, a
    // count box beside its list) goes with the biggest such group, unless
    // neighbours move both ways (the middle one of a row of panels stays).
    let near_edge = |g: &[i32; 4]| g[0] <= EDGE || g[1] >= width - 1 - EDGE;
    let near = |a: &[i32; 4], b: &[i32; 4]| a[0] <= b[1] + BESIDE && b[0] <= a[1] + BESIDE && a[2] <= b[3] + BESIDE && b[2] <= a[3] + BESIDE;
    for i in 0..out.len() {
        let (g, dx, _) = out[i];
        // Contents follow their holder (below), not its neighbours; a group
        // centred on the screen keeps its place (the middle slot of a row,
        // like Digimon World 2's middle enemy or party panel).
        let centred = (g[0] + g[1] - (width - 1)).abs() <= CENTRED;
        if dx != 0 || near_edge(&g) || held[i].is_some() || centred {
            continue;
        }
        let near_moved: Vec<(i64, i32, Option<[i32; 2]>)> = out.iter().enumerate().filter(|&(j, (h, hdx, _))| j != i && *hdx != 0 && near(h, &g)).map(|(_, &(h, hdx, hs))| (size(&h), hdx, hs)).collect();
        let both_ways = near_moved.iter().any(|m| m.1 < 0) && near_moved.iter().any(|m| m.1 > 0);
        let follow = if both_ways { None } else { near_moved.iter().max_by_key(|m| m.0).map(|m| (m.1, m.2)) };
        if let Some((hdx, hs)) = follow {
            out[i].1 = hdx;
            out[i].2 = hs;
        }
    }
    // Contents take their holder's final move (holders come first: biggest first).
    for i in 0..out.len() {
        if let Some(j) = held[i] {
            out[i].1 = out[j].1;
            out[i].2 = out[j].2;
        }
    }
    // Smallest first, so a piece finds the innermost group holding it.
    out.reverse();
    out
}

/// Bounds of the groups of boxes that belong together (box, drawing order;
/// x0, x1, y0, y1 inclusive): touching, and drawn close together or
/// overlapping by no more than a sliver.
#[cfg(test)]
fn group_boxes(items: &[([i32; 4], u64)], width: i32) -> Vec<([i32; 4], u64)> {
    group_members(items, width).0
}

/// The groups (see `group_boxes`), and for each box which one it is in.
fn group_members(items: &[([i32; 4], u64)], width: i32) -> (Vec<([i32; 4], u64)>, Vec<usize>) {
    let n = items.len();
    // A piece drawn right after a window, starting in it and reaching past it,
    // counts as the part of it on the window, which then holds it: Digimon
    // World 1 lays text out in strips 240 wide from where it starts, and the
    // training results' message box (76..243) is narrower, so its strip
    // (82..322) took the box to the right edge with it.
    let boxes: Vec<[i32; 4]> = (0..n)
        .map(|i| {
            let p = items[i].0;
            let window = (0..n).filter(|&w| items[w].1 < items[i].1 && items[i].1 - items[w].1 <= RUN && starts_in(p, items[w].0)).max_by_key(|&w| items[w].1);
            window.map_or(p, |w| {
                let q = items[w].0;
                [p[0], p[1].min(q[1]), p[2], p[3].min(q[3])]
            })
        })
        .collect();
    // Boxes that can hold others (windows, panels), for `covered` below.
    let holders: Vec<usize> = (0..n).filter(|&i| boxes[i][1] - boxes[i][0] >= 15 && boxes[i][3] - boxes[i][2] >= 15).collect();
    // Windows in the middle of the screen drawn over part of a smaller piece
    // drawn before them join nothing drawn before them (Digimon World 1's
    // battle results, drawn right after the command icons and over the last
    // ones, would go to the left edge with them).
    let over: Vec<bool> = (0..n)
        .map(|i| {
            let w = boxes[i];
            let area = |b: [i32; 4]| (b[1] - b[0] + 1) as i64 * (b[3] - b[2] + 1) as i64;
            let common = |b: [i32; 4]| (w[1].min(b[1]) - w[0].max(b[0]) + 1).max(0) as i64 * (w[3].min(b[3]) - w[2].max(b[2]) + 1).max(0) as i64;
            let partly = |b: [i32; 4]| common(b) > SLIVER && common(b) < area(b) && 4 * area(b) <= area(w);
            middle_window(w, width) && (0..n).any(|j| items[j].1 < items[i].1 && partly(boxes[j]))
        })
        .collect();
    let mut parent: Vec<usize> = (0..n).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (boxes[i], boxes[j]);
            // Touching (overlapping or side by side).
            if !(a[0] <= b[1] + 1 && b[0] <= a[1] + 1 && a[2] <= b[3] + 1 && b[2] <= a[3] + 1) {
                continue;
            }
            let overlap = (a[1].min(b[1]) - a[0].max(b[0]) + 1).max(0) as i64 * (a[3].min(b[3]) - a[2].max(b[2]) + 1).max(0) as i64;
            // One inside the other is left to the holder rule (a window
            // drawn right after the HUD it covers is not part of it).
            let inside = |p: [i32; 4], q: [i32; 4]| (p[0] >= q[0] && p[1] <= q[1] && p[2] >= q[2] && p[3] <= q[3]) || on(p, q);
            let nested = inside(a, b) || inside(b, a);
            // A piece drawn on a window doesn't join one drawn before the
            // window, under it (Digimon World 1's battle item menu: its cursor
            // bar and first item names, drawn on the window beside the HUD
            // icons the window covers, would take the HUD's move).
            let (early, late) = if items[i].1 < items[j].1 { (i, j) } else { (j, i) };
            let covered = || holders.iter().any(|&w| items[w].1 > items[early].1 && items[w].1 < items[late].1 && boxes[w] != boxes[late] && inside(boxes[late], boxes[w]));
            // A window drawn later over the contents of another window drawn
            // before them, and sticking out of it, doesn't join them (Digimon
            // World 1's item description over the shop list touches the text
            // of the row under it).
            let window = |k: usize| boxes[k][1] - boxes[k][0] >= 15 && boxes[k][3] - boxes[k][2] >= 15;
            let popup = || window(late) && holders.iter().any(|&w| items[w].1 < items[early].1 && boxes[w] != boxes[early] && boxes[w] != boxes[late] && inside(boxes[early], boxes[w]) && !inside(boxes[late], boxes[w]));
            if ((items[i].1.abs_diff(items[j].1) <= RUN && !nested) || (overlap <= SLIVER && !small(a) && !small(b))) && !over[late] && !covered() && !popup() {
                let (ri, rj) = (root(&mut parent, i), root(&mut parent, j));
                parent[ri] = rj;
            }
        }
    }
    let mut out: Vec<(usize, [i32; 4], u64)> = Vec::new();
    let mut of = Vec::with_capacity(n);
    for (i, b) in boxes.iter().enumerate() {
        let r = root(&mut parent, i);
        match out.iter().position(|(k, _, _)| *k == r) {
            Some(k) => {
                of.push(k);
                let (_, g, f) = &mut out[k];
                *g = [g[0].min(b[0]), g[1].max(b[1]), g[2].min(b[2]), g[3].max(b[3])];
                *f = (*f).min(items[i].1);
            }
            None => {
                of.push(out.len());
                out.push((r, *b, items[i].1));
            }
        }
    }
    (out.into_iter().map(|(_, g, f)| (g, f)).collect(), of)
}

/// Where the second pass of a primitive goes.
pub(super) struct Side {
    canvas: Canvas,
    /// Columns (VRAM coordinates) of the canvas `lo..=hi` and of the area `x1..=x2`.
    pub(super) lo: i32,
    pub(super) hi: i32,
    pub(super) x1: i32,
    pub(super) x2: i32,
    /// Draw across the whole canvas (Widescreen UI), not only the strips.
    pub(super) full: bool,
    /// `lo` and `hi` without a draw's own clip.
    lo0: i32,
    hi0: i32,
}

#[derive(Default)]
pub(super) struct Wide {
    /// The picture's width over a 4:3 picture's: num / den (4/3 for 16:9).
    num: u32,
    den: u32,
    /// Widescreen UI: how this game draws its UI.
    ui: Option<UiRules>,
    canvases: Vec<Canvas>,
    clock: u64,
    seen: Remembered,
    /// Pictures to draw beside primitives not drawn yet, by DMA packet
    /// address, with the vblanks since each was given.
    beside: Vec<(u32, u32, Beside)>,
    /// Primitives that are part of the scene whatever their texture, by DMA
    /// packet address, with the vblanks since each was given.
    scene: Vec<(u32, u32)>,
}

/// A picture beside a primitive, in the margins only: the primitive drawn
/// again moved `dx` columns, with VRAM `rect` (x, y, width, height in
/// halfwords) holding `texels` while it is drawn. For a game that keeps only
/// part of a big picture in VRAM, drawing what lies past the part it shows
/// (Digimon World 1's field backgrounds: four columns of tiles in VRAM, the
/// whole map in RAM). VRAM is put back right after; the console never sees it.
#[derive(Debug, Clone)]
pub struct Beside {
    pub dx: i32,
    pub rect: [u32; 4],
    pub texels: Vec<u16>,
}

/// A backdrop a game tiles behind a screen, repeating every `period` pixels
/// across: sprites, or screen-aligned quads, of exactly `size` (width,
/// height) on texture page `page` with a CLUT row in `rows`. The game draws
/// only as many tiles as its 4:3 screen needs (Digimon World 2003's item
/// screens: nine columns of 48×48 tiles that scroll, so the left or right
/// strip is bare half the time; Digimon World 1's fog: two layers of 2×2
/// screen-sized quads, each scrolling its own way; its ice attacks: a grid of
/// 32×32 quads). With widescreen on, each tile is drawn again a period (and
/// more) to each side, into the strips only: the picture between them stays
/// the console's. A copy that would reach into the area is left out, and so
/// are the ones beyond it: the game draws a tile there itself, and a
/// semi-transparent one (fog, ice) must not be blended twice in a strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backdrop {
    pub page: u8,
    pub rows: (u16, u16),
    pub size: (i32, i32),
    pub period: i32,
}

/// Vblanks a picture given for a primitive waits for it to be drawn.
const BESIDE_WAIT: u32 = 8;
/// Vblanks a scene mark waits for its primitive (shorter: the packet's
/// address soon holds another primitive).
const SCENE_WAIT: u32 = 4;

/// How to draw a piece in the second pass: up to two (move, clip) pairs;
/// the clip is a column range, in area coordinates or (from `side_begin`)
/// VRAM coordinates.
pub(super) type Draws = [Option<(i32, Option<(i32, i32)>)>; 2];

/// Columns added on each side of a picture `width` pixels wide.
pub fn margin(width: u32, num: u32, den: u32) -> u32 {
    if num <= den {
        return 0;
    }
    (width * (num - den) + den) / (2 * den)
}

impl Gpu {
    /// Switches the side strips on with the picture `num / den` times as
    /// wide as 4:3 (4/3 for 16:9), or off with `None`.
    pub fn set_widescreen(&mut self, ratio: Option<(u32, u32)>) {
        let ui = self.widescreen_ui();
        self.wide = match ratio {
            Some((num, den)) if num > den => Some(Box::new(Wide { num, den, ui, ..Default::default() })),
            _ => None,
        };
    }

    /// How much wider than 4:3 the pictures are (`None`: off).
    pub fn widescreen(&self) -> Option<(u32, u32)> {
        self.wide.as_ref().map(|w| (w.num, w.den))
    }

    /// Widescreen UI on (with how the game draws its UI) or off. Takes
    /// effect while widescreen is on.
    pub fn set_widescreen_ui(&mut self, rules: Option<UiRules>) {
        if let Some(w) = &mut self.wide {
            if w.ui != rules {
                w.ui = rules;
                w.canvases.clear();
                w.seen.clear();
            }
        } else if let Some(r) = rules {
            // Kept for when widescreen comes on.
            self.wide = None;
            self.pending_ui = Some(r);
        } else {
            self.pending_ui = None;
        }
    }

    pub fn widescreen_ui(&self) -> Option<UiRules> {
        match &self.wide {
            Some(w) => w.ui.clone(),
            None => self.pending_ui.clone(),
        }
    }

    /// Sets the game's repeating backdrops (see `Backdrop`); kept while
    /// widescreen is off.
    pub fn set_widescreen_backdrops(&mut self, backdrops: Vec<Backdrop>) {
        self.backdrops = backdrops;
    }

    pub fn widescreen_backdrops(&self) -> Vec<Backdrop> {
        self.backdrops.clone()
    }

    /// How far to draw a tile covering columns `x0..=x1` (VRAM) again beside
    /// itself, if it is a tile of a backdrop (see `Backdrop`): ± one period,
    /// and more when the strips are wider than a period; never onto the area,
    /// and on each side only up to the first copy that would reach it (the
    /// tile the game drew there gives the copies beyond: with a period smaller
    /// than the grid, as Digimon World 1's ice, the tile a column in would
    /// otherwise land a second copy on the edge tile's own).
    pub(super) fn backdrop_copies(&self, clut: u32, size: (i32, i32), x0: i32, x1: i32) -> Vec<i32> {
        let Some(w) = self.wide.as_ref() else { return Vec::new() };
        let (page, row) = ((self.texpage & 0x1F) as u8, ((clut >> 6) & 0x1FF) as u16);
        let Some(b) = self.backdrops.iter().find(|b| b.page == page && row >= b.rows.0 && row <= b.rows.1 && b.size == size) else { return Vec::new() };
        let m = margin((self.draw_x2 - self.draw_x1 + 1).max(0) as u32, w.num, w.den) as i32;
        let reps = ((m + b.period - 1) / b.period.max(1)).max(1);
        let clear = |d: &i32| x1 + d < self.draw_x1 || x0 + d > self.draw_x2;
        let left = (1..=reps).map(|k| -k * b.period).take_while(clear);
        let right = (1..=reps).map(|k| k * b.period).take_while(clear);
        left.chain(right).collect()
    }

    /// Forgets what the canvases hold (after a save state load or a reset).
    /// A save state was loaded: the side strips (and the shown VRAM of
    /// texture replacement) start again from the console's VRAM.
    pub fn after_state_load(&mut self) {
        self.clear_widescreen();
        self.replace_resync();
    }

    pub fn clear_widescreen(&mut self) {
        if let Some(w) = &mut self.wide {
            w.canvases.clear();
            w.beside.clear();
            w.scene.clear();
        }
    }

    /// Tells Widescreen UI that the primitive in the DMA packet at `packet`
    /// (a RAM address) belongs to the scene, though drawn with a texture of the
    /// UI: Digimon World 1 draws items lying in the field with its menus' item
    /// icons, scaled and sorted among the scene's models. Without this, one
    /// near an edge would be moved off its shadow with the HUD.
    pub fn add_wide_scene(&mut self, packet: u32) {
        let Some(w) = self.wide.as_mut().filter(|w| w.ui.is_some()) else { return };
        let packet = 0x8000_0000 | (packet & 0x7F_FFFC);
        if !w.scene.iter().any(|(p, _)| *p == packet) && w.scene.len() < 64 {
            w.scene.push((packet, 0));
        }
    }

    /// Whether the primitive being drawn was given by `add_wide_scene` (once).
    pub(super) fn take_wide_scene(&mut self) -> bool {
        let packet = self.packet_addr;
        match &mut self.wide {
            Some(w) if packet != 0 => match w.scene.iter().position(|(p, _)| *p == packet) {
                Some(i) => {
                    w.scene.swap_remove(i);
                    true
                }
                None => false,
            },
            _ => false,
        }
    }

    /// Draws `b` beside the primitive in the DMA packet at `packet` (a RAM
    /// address) when the game draws it, if widescreen is on (see `Beside`).
    pub fn add_wide_beside(&mut self, packet: u32, b: Beside) {
        let Some(w) = &mut self.wide else { return };
        let packet = 0x8000_0000 | (packet & 0x7F_FFFC);
        let [x, y, bw, bh] = b.rect;
        if b.texels.len() != (bw * bh) as usize || x + bw > VRAM_W as u32 || y + bh > VRAM_H as u32 {
            return;
        }
        w.beside.retain(|(p, _, o)| !(*p == packet && o.dx == b.dx));
        if w.beside.len() < 64 {
            w.beside.push((packet, 0, b));
        }
    }

    /// The pictures to draw beside the primitive being drawn (from its packet).
    pub(super) fn take_beside(&mut self) -> Vec<Beside> {
        let packet = self.packet_addr;
        match &mut self.wide {
            Some(w) if packet != 0 && w.beside.iter().any(|(p, _, _)| *p == packet) => {
                let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut w.beside).into_iter().partition(|(p, _, _)| *p == packet);
                w.beside = rest;
                mine.into_iter().map(|(_, _, b)| b).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Swaps VRAM `rect` with `texels` (twice puts it back).
    pub(super) fn swap_vram(&mut self, rect: [u32; 4], texels: &mut [u16]) {
        let [x, y, w, _] = rect;
        for (r, row) in texels.chunks_exact_mut(w as usize).enumerate() {
            let at = (y as usize + r) * VRAM_W + x as usize;
            self.vram[at..at + w as usize].swap_with_slice(row);
        }
    }

    /// Whether a primitive is part of the game's UI (Widescreen UI on).
    pub(super) fn is_ui(&self, textured: bool, shaded: bool, polygon: bool, semi: bool, layer: bool, clut: u32, size: (i32, i32), floats: bool) -> bool {
        if floats {
            return false;
        }
        match self.wide.as_ref().and_then(|w| w.ui.as_ref()) {
            None => false,
            Some(_) if layer => false,
            Some(r) if textured => {
                let (page, row) = ((self.texpage & 0x1F) as u8, ((clut >> 6) & 0x1FF) as u16);
                if semi && r.opaque.iter().any(|&(p, a, b)| p == page && row >= a && row <= b) {
                    return false;
                }
                let fits = |m: u16| m == 0 || (size.0 <= m as i32 && size.1 <= m as i32);
                r.pages.iter().any(|&(p, a, b, m, flat, min)| p.is_none_or(|p| p == page) && row >= a && row <= b && fits(m) && !(flat && shaded) && (size.0 > min as i32 || size.1 > min as i32))
            }
            Some(r) => r.untextured && !layer && (r.flat_polygons || shaded || !polygon),
        }
    }

    /// Whether a textured primitive with these bounds (VRAM coordinates) has a
    /// texture that is UI in some places only, and is elsewhere (`UiRules::placed`).
    pub(super) fn floats(&self, clut: u32, xmin: i32, xmax: i32, ymin: i32, ymax: i32) -> bool {
        let Some(r) = self.wide.as_ref().and_then(|w| w.ui.as_ref()) else { return false };
        let (page, row) = ((self.texpage & 0x1F) as u8, ((clut >> 6) & 0x1FF) as u16);
        let b = [xmin - self.draw_x1, xmax - self.draw_x1, ymin - self.draw_y1, ymax - self.draw_y1];
        r.placed.iter().any(|(p, first, last, at)| *p == page && (*first..=*last).contains(&row) && !at.contains(&b))
    }

    /// Starts the second pass of a primitive spanning `xmin..=xmax`,
    /// `ymin..=ymax` (VRAM coordinates). Strips only: when it reaches past the
    /// drawing area's sides. Widescreen UI: always. Returns where to draw it
    /// (see `Draws`; set each one's clip with `side_clip`), or `None` when
    /// there is no second pass. `fill`: an untextured UI piece (a window's
    /// fill, which its frame goes with); `frame`: a piece of a frame.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn side_begin(&mut self, xmin: i32, xmax: i32, ymin: i32, ymax: i32, ui: bool, fill: bool, frame: bool, semi: bool) -> Option<Draws> {
        let (x1, y1, x2, y2) = (self.draw_x1, self.draw_y1, self.draw_x2, self.draw_y2);
        if y2 >= VRAM_H as i32 || x2 < x1 || y2 < y1 {
            return None;
        }
        let w = self.wide.as_mut()?;
        let full = w.ui.is_some();
        let stretch = w.ui.as_ref().is_some_and(|r| r.stretch);
        if x2 - x1 + 1 < MIN_W || y2 - y1 + 1 < MIN_H {
            // An inset: a smaller area inside a picture, drawn with it (moved as UI).
            if !w.ui.as_ref().is_some_and(|r| r.insets) {
                return None;
            }
            let i = (0..w.canvases.len()).filter(|&i| { let c = &w.canvases[i]; c.full && x1 >= c.x1 && x2 <= c.x2 && y1 >= c.y1 && y2 <= c.y2 }).max_by_key(|&i| w.canvases[i].used)?;
            let mut canvas = w.canvases.swap_remove(i);
            let dx = canvas.ui_shift([x1 - canvas.x1, x2 - canvas.x1, y1 - canvas.y1, y2 - canvas.y1], true, &w.seen)[0].map_or(0, |d| d.0);
            self.side = Some(Side { canvas, lo: x1 + dx, hi: x2 + dx, x1: x1 + dx, x2: x2 + dx, full: true, lo0: x1 + dx, hi0: x2 + dx });
            if let Some(p) = self.trace.as_mut().and_then(|t| t.last_mut()) {
                p.shift = Some(dx);
            }
            return Some([Some((dx, None)), None]);
        }
        if !full && xmin >= x1 && xmax <= x2 {
            return None;
        }
        if xmax < x1 - (x2 - x1) || xmin > x2 + (x2 - x1) {
            return None;
        }
        w.clock += 1;
        let i = match w.canvases.iter().position(|c| (c.x1, c.y1, c.x2, c.y2) == (x1, y1, x2, y2)) {
            Some(i) => i,
            None => {
                if w.canvases.len() >= MAX_CANVASES {
                    let old = (0..w.canvases.len()).min_by_key(|&i| w.canvases[i].used).unwrap();
                    w.canvases.swap_remove(old);
                }
                let margin = margin((x2 - x1 + 1) as u32, w.num, w.den) as i32;
                let stride = (x2 - x1 + 1 + 2 * margin) as usize;
                let mut c = Canvas {
                    x1,
                    y1,
                    x2,
                    y2,
                    margin,
                    px: vec![0; stride * (y2 - y1 + 1) as usize],
                    used: 0,
                    full,
                    stretch,
                    boxes: Vec::new(),
                    seq: 0,
                    groups: Vec::new(),
                    homes: Default::default(),
                    drawn: Vec::new(),
                    fills: Vec::new(),
                    last_split: None,
                    since_ui: 0,
                };
                if full {
                    // The picture drawn so far.
                    c.mirror(&self.vram, x1, y1, x2 - x1 + 1, y2 - y1 + 1, 0);
                }
                w.canvases.push(c);
                w.canvases.len() - 1
            }
        };
        let mut canvas = w.canvases.swap_remove(i);
        canvas.used = w.clock;
        let b = [xmin - x1, xmax - x1, ymin - y1, ymax - y1];
        canvas.since_ui = if ui { 0 } else { canvas.since_ui.saturating_add(1) };
        let mut draws = if ui {
            let d = canvas.ui_shift(b, semi, &w.seen);
            if fill {
                canvas.fills.extend(canvas.drawn.last().copied());
            }
            d
        } else if frame && full {
            [Some((canvas.frame_shift(b), None)), None]
        } else {
            [Some((0, None)), None]
        };
        for (_, clip) in draws.iter_mut().flatten() {
            if let Some((a, b)) = clip {
                *clip = Some((*a + x1, *b + x1));
            }
        }
        let m = canvas.margin;
        self.side = Some(Side { canvas, lo: x1 - m, hi: x2 + m, x1, x2, full, lo0: x1 - m, hi0: x2 + m });
        if let Some(p) = self.trace.as_mut().and_then(|t| t.last_mut()) {
            p.shift = draws[0].map(|d| d.0);
            p.ui = ui;
        }
        Some(draws)
    }

    /// Clips the second pass to columns `clip` (VRAM), or back to the canvas.
    pub(super) fn side_clip(&mut self, clip: Option<(i32, i32)>) {
        if let Some(s) = &mut self.side {
            (s.lo, s.hi) = match clip {
                Some((a, b)) => (a.max(s.lo0), b.min(s.hi0)),
                None => (s.lo0, s.hi0),
            };
        }
    }

    pub(super) fn side_end(&mut self) {
        if let (Some(s), Some(w)) = (self.side.take(), self.wide.as_mut()) {
            w.canvases.push(s.canvas);
        }
    }

    /// Writes a pixel of the second pass (`x` in the canvas, `y` in the area).
    #[inline]
    pub(super) fn plot_side(&mut self, x: i32, y: usize, mut pix: u16, semi: bool, blend: u32) {
        let (mask_check, mask_set) = (self.mask_check, self.mask_set);
        let Some(s) = self.side.as_mut() else { return };
        let c = &mut s.canvas;
        let idx = (y as i32 - c.y1) as usize * c.stride() + (x - (c.x1 - c.margin)) as usize;
        let Some(bg) = c.px.get(idx).copied() else { return };
        if mask_check && bg & 0x8000 != 0 {
            return;
        }
        if semi {
            pix = (pix & 0x8000) | super::raster::blend_pixels(bg, pix, blend);
        }
        c.px[idx] = pix | ((mask_set as u16) << 15);
    }

    /// The display moved to (x, y): the other buffers start a new picture.
    pub(super) fn wide_display_moved(&mut self, x: u32, y: u32) {
        let Some(w) = self.wide.as_mut() else { return };
        let (x, y) = (x as i32, y as i32);
        for c in &mut w.canvases {
            if !(x >= c.x1 && x <= c.x2 && y >= c.y1 && y <= c.y2) {
                let (y1, y2) = (c.y1, c.y2);
                c.clear_rows(y1, y2, true, true, 0);
            }
        }
    }

    /// Vblank: the UI groups are made again from the recent pieces.
    pub(super) fn wide_vblank(&mut self) {
        if let Some(w) = &mut self.wide {
            for c in w.canvases.iter_mut().filter(|c| c.full) {
                c.regroup(&mut w.seen);
            }
            for (_, age, _) in &mut w.beside {
                *age += 1;
            }
            w.beside.retain(|(_, age, _)| *age <= BESIDE_WAIT);
            for (_, age) in &mut w.scene {
                *age += 1;
            }
            w.scene.retain(|(_, age)| *age <= SCENE_WAIT);
        }
    }

    /// A fill of VRAM (already done there): one covering an area's whole
    /// width fills its margins too; Widescreen UI copies it into the canvas.
    pub(super) fn wide_fill(&mut self, x: u32, y: u32, w: u32, h: u32, color: u16) {
        let Some(wd) = self.wide.as_mut() else { return };
        let (x0, x1, y0, y1) = (x as i32, (x + w) as i32 - 1, y as i32, (y + h) as i32 - 1);
        for c in &mut wd.canvases {
            if c.full {
                c.mirror(&self.vram, x0, y0, w as i32, h as i32, 0);
            }
            if x0 <= c.x1 && x1 >= c.x2 {
                c.clear_rows(y0, y1, true, true, color);
            }
        }
    }

    /// An upload or copy into VRAM is starting: the margin beside any edge
    /// column it writes is cleared. Small ones (under 8×8) are not a new picture.
    pub(super) fn wide_write(&mut self, x: u32, y: u32, w: u32, h: u32) {
        let Some(wd) = self.wide.as_mut() else { return };
        if w < 8 || h < 8 {
            return;
        }
        let (x0, x1, y0, y1) = (x as i32, (x + w) as i32 - 1, y as i32, (y + h) as i32 - 1);
        for c in &mut wd.canvases {
            let (left, right) = (x0 <= c.x1 && x1 >= c.x1, x0 <= c.x2 && x1 >= c.x2);
            if left || right {
                c.clear_rows(y0, y1, left, right, 0);
            }
        }
    }

    /// An upload or copy into VRAM is done. A copy from a picture (to
    /// another one: a game drawing in a back buffer and copying the result to
    /// the one it shows; or within one) copies the canvas too, strips
    /// included when it is the whole width, so moved UI stays moved. Otherwise Widescreen UI copies VRAM into the canvas; a
    /// copy from outside the area into it is UI when the game's rules say so.
    pub(super) fn wide_written(&mut self, x: u32, y: u32, w: u32, h: u32, from: Option<(u32, u32)>) {
        let Some(wd) = self.wide.as_mut() else { return };
        let copies_ui = wd.ui.as_ref().is_some_and(|r| r.insets);
        let (x, y, w, h) = (x as i32, y as i32, w as i32, h as i32);
        // Canvas to canvas.
        let mut done: Vec<usize> = Vec::new();
        if let Some((sx, sy)) = from {
            let (sx, sy) = (sx as i32, sy as i32);
            let src = (0..wd.canvases.len()).filter(|&i| { let c = &wd.canvases[i]; sx >= c.x1 && sx + w - 1 <= c.x2 && sy >= c.y1 && sy + h - 1 <= c.y2 }).max_by_key(|&i| wd.canvases[i].used);
            if let Some(si) = src {
                let s = &wd.canvases[si];
                let whole = sx == s.x1 && w == s.width();
                let (stride, m) = (s.stride(), s.margin);
                let rows: Vec<Vec<u16>> = (0..h)
                    .map(|r| {
                        let line = &s.px[(sy + r - s.y1) as usize * stride..][..stride];
                        if whole { line.to_vec() } else { line[(sx - s.x1 + m) as usize..][..w as usize].to_vec() }
                    })
                    .collect();
                for (ci, c) in wd.canvases.iter_mut().enumerate() {
                    if x < c.x1 || x + w - 1 > c.x2 || y < c.y1 || y + h - 1 > c.y2 {
                        continue;
                    }
                    if whole && !(x == c.x1 && c.stride() == stride) {
                        continue;
                    }
                    let (cs, cm) = (c.stride(), c.margin);
                    for (r, row) in rows.iter().enumerate() {
                        let line = &mut c.px[(y + r as i32 - c.y1) as usize * cs..][..cs];
                        let at = if whole { 0 } else { (x - c.x1 + cm) as usize };
                        line[at..at + row.len()].copy_from_slice(row);
                    }
                    done.push(ci);
                }
            }
        }
        for (_, c) in wd.canvases.iter_mut().enumerate().filter(|(ci, c)| c.full && !done.contains(ci)) {
            if x > c.x2 || x + w <= c.x1 || y > c.y2 || y + h <= c.y1 {
                continue;
            }
            let outside = from.is_some_and(|(sx, sy)| {
                let (sx, sy) = (sx as i32, sy as i32);
                sx + w <= c.x1 || sx > c.x2 || sy + h <= c.y1 || sy > c.y2
            });
            let dx = if copies_ui && outside { c.ui_shift([x - c.x1, x + w - 1 - c.x1, y - c.y1, y + h - 1 - c.y1], true, &wd.seen)[0].map_or(0, |d| d.0) } else { 0 };
            c.mirror(&self.vram, x, y, w, h, dx);
        }
    }

    /// Widescreen UI: where the game put what is shown at `x, y` (display
    /// pixels from the top left of the console's own picture; the margins lie
    /// outside it), its column: UI moved out towards an edge is moved back.
    /// For mouse support, so that a click on a moved menu reaches the menu
    /// where the game has it. Without Widescreen UI, `x` itself.
    pub fn ui_origin(&self, x: i32, y: i32) -> i32 {
        let d = self.latched;
        let Some(w) = self.wide.as_ref().filter(|w| w.ui.is_some()) else { return x };
        let Some(c) = w.canvases.iter().filter(|c| c.full && c.x1 == d.x as i32 && c.y1 <= d.y as i32 && d.y as i32 <= c.y2).max_by_key(|c| c.used) else { return x };
        let (m, ay) = (c.margin, y + d.y as i32 - c.y1);
        let at = |g: &[i32; 4], dx: i32| x >= g[0] + dx && x <= g[1] + dx && ay >= g[2] && ay <= g[3];
        for (g, dx, split) in &c.groups {
            match split {
                // A stretched group: its halves moved to the edges, its middle in place.
                Some(s) if at(&[g[0], s - 1, g[2], g[3]], -m) => return x + m,
                Some(s) if at(&[*s, g[1], g[2], g[3]], m) => return x - m,
                None if *dx != 0 && at(g, *dx) => return x - dx,
                _ => {}
            }
        }
        x
    }

    /// The canvas row beside (and, with Widescreen UI, under) the display at
    /// `x, y`, `width` wide with `margin` columns each side: (row pixels,
    /// whole row) per row, `None` without a matching canvas. Of several, the
    /// one drawn in last: an area of another size left behind lies under the
    /// display too (Digimon World 2's title is drawn in a 480-line area, its
    /// game in 240-line ones; the title's canvas, black once the game cleared
    /// VRAM, hid the whole picture with Widescreen UI).
    pub(super) fn wide_row<'a>(&'a self, x: u32, y: u32, width: u32, margin: u32) -> Option<(bool, impl Fn(u32) -> &'a [u16] + 'a)> {
        let w = self.wide.as_ref()?;
        let c = w.canvases.iter().filter(|c| c.x1 == x as i32 && c.width() == width as i32 && c.margin == margin as i32 && c.y1 <= y as i32 && y as i32 <= c.y2).max_by_key(|c| c.used)?;
        let stride = c.stride();
        Some((c.full, move |row: u32| -> &'a [u16] {
            let r = (y + row) as i32 - c.y1;
            if r < 0 || r > c.y2 - c.y1 {
                return &[];
            }
            &c.px[r as usize * stride..][..stride]
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn margins() {
        assert_eq!(margin(320, 4, 3), 53);
        assert_eq!(margin(320, 6, 5), 32);
        assert_eq!(margin(320, 7, 4), 120);
        assert_eq!(margin(320, 1, 1), 0);
    }

    #[test]
    fn anchors() {
        // Near the left edge, near the right, across both, in the middle.
        assert_eq!(anchor([10, 100, 0, 20], 320, 53), (-53, false));
        assert_eq!(anchor([200, 310, 0, 20], 320, 53), (53, false));
        assert_eq!(anchor([0, 319, 200, 239], 320, 53), (0, false));
        // Across the screen and drawn on past the right edge (Digimon World 2003's item screen).
        assert_eq!(anchor([15, 361, 165, 192], 320, 53), (0, false));
        // A nearly centred box reaching close to one edge stays.
        assert_eq!(anchor([37, 296, 160, 220], 320, 53), (0, false));
        assert_eq!(anchor([100, 200, 0, 20], 320, 53), (0, false));
        // A banner from the left half to the right edge: stretched.
        assert_eq!(anchor([34, 321, 13, 37], 320, 53), (53, true));
    }

    #[test]
    fn groups() {
        // A box of three touching pieces spanning the screen stays one group.
        let g = group_boxes(&[([0, 99, 0, 10], 1), ([100, 219, 0, 10], 2), ([220, 319, 0, 10], 3), ([10, 50, 100, 120], 4)], 320);
        assert_eq!(g.len(), 2);
        assert!(g.iter().any(|(b, _)| *b == [0, 319, 0, 10]));
        // Side by side but drawn far apart: still one (a border's pieces).
        assert_eq!(group_boxes(&[([0, 99, 0, 10], 1), ([100, 219, 0, 10], 50)], 320).len(), 1);
        // One laid widely over another, drawn far apart: two elements.
        assert_eq!(group_boxes(&[([66, 161, 13, 37], 1), ([76, 116, 17, 58], 30)], 320).len(), 2);
    }

    #[test]
    fn letters_on_an_edge_stay_with_their_panel() {
        // A banner (drawn first) and a row of letters sitting on its bottom edge, drawn much later.
        let g = group_boxes(&[([34, 321, 13, 37], 1), ([61, 68, 37, 44], 40)], 320);
        assert_eq!(g.len(), 2);
    }

    #[test]
    fn an_icon_sticking_out_of_a_bar_follows_it() {
        // A bar at the right edge and an icon (taller than the bar) overlapping its left end.
        let g = anchored_groups(&[([235, 310, 205, 213], 1), ([238, 249, 203, 226], 2)], 320, 53);
        assert!(g.iter().all(|(_, dx, _)| *dx == 53), "{g:?}");
    }

    #[test]
    fn a_box_beside_a_moved_one_follows_it() {
        // Name tags at the left edge, HP boxes 3 pixels to their right.
        let g = anchored_groups(&[([16, 100, 76, 92], 1), ([103, 197, 76, 108], 2)], 320, 53);
        assert!(g.iter().all(|(_, dx, _)| *dx == -53), "{g:?}");
    }

    #[test]
    fn a_cursor_on_a_window_does_not_join_the_hud_under_it() {
        // Digimon World 1's battle item menu: the command icons at the left
        // edge, the window across the screen over them, then the cursor bar
        // on the window touching the icons, all within a few pieces.
        // The first item's icon and name, drawn later, beside an icon.
        let items = [([17, 35, 20, 42], 1), ([12, 307, 19, 125], 2), ([16, 152, 24, 40], 3), ([18, 34, 60, 76], 20), ([36, 133, 26, 38], 40)];
        let g = anchored_groups(&group_boxes(&items, 320), 320, 53);
        let dx = |x: i32| g.iter().find(|(b, _, _)| b[0] == x).unwrap().1;
        assert_eq!((dx(17), dx(16), dx(18), dx(36)), (-53, 0, 0, 0), "{g:?}");
    }

    #[test]
    fn an_icon_on_a_window_is_not_held_by_the_hud_under_it() {
        // Digimon World 1's battle item menu: the first item's icon lies
        // inside the bounds of the three command icons the window covers.
        let hud = [[56, 67, 20, 52], [42, 56, 20, 52], [28, 42, 20, 52], [17, 28, 20, 52], [17, 39, 20, 42], [20, 164, 54, 66]];
        let menu = [[12, 307, 19, 125], [16, 152, 24, 40], [38, 134, 81, 93], [18, 34, 78, 94], [162, 178, 24, 40], [38, 134, 27, 39], [18, 34, 24, 40]];
        let mut c = canvas_for_tests(Vec::new());
        let mut seen = Remembered::new();
        for _ in 0..3 {
            for b in hud {
                c.ui_shift(b, false, &seen);
            }
            c.regroup(&mut seen);
        }
        // From the picture it opens in on.
        c.drawn.push(([206, 310, 20, 28], 53));
        c.groups.push(([206, 310, 17, 40], 53, None));
        for _ in 0..3 {
            assert!(hud.iter().all(|b| c.ui_shift(*b, false, &seen)[0].unwrap().0 == -53));
            let moves: Vec<i32> = menu.iter().map(|b| c.ui_shift(*b, false, &seen)[0].unwrap().0).collect();
            assert!(moves.iter().all(|&d| d == 0), "{moves:?}");
            c.regroup(&mut seen);
        }
    }

    #[test]
    fn a_bar_under_a_windows_text_stays_with_its_panel() {
        // Digimon World 1's battle item menu: the MP bar's fill lies inside
        // the line of text "sm.recovery" on the window drawn over the HUD.
        let hud = [[206, 310, 32, 40], [209, 220, 30, 41], [224, 253, 35, 37], [300, 307, 29, 40], [293, 300, 29, 40], [206, 310, 20, 28], [209, 220, 18, 29], [224, 241, 23, 25]];
        let menu = [[12, 307, 19, 125], [16, 152, 24, 40], [182, 278, 27, 39], [181, 277, 26, 38], [162, 178, 24, 40]];
        let mut c = canvas_for_tests(Vec::new());
        let mut seen = Remembered::new();
        for _ in 0..3 {
            for b in hud {
                c.ui_shift(b, false, &seen);
            }
            c.regroup(&mut seen);
        }
        for _ in 0..3 {
            let moves: Vec<i32> = hud.iter().map(|b| c.ui_shift(*b, false, &seen)[0].unwrap().0).collect();
            assert!(moves.iter().all(|&d| d == 53), "{moves:?}");
            assert!(menu.iter().all(|b| c.ui_shift(*b, false, &seen)[0].unwrap().0 == 0));
            c.regroup(&mut seen);
        }
    }

    #[test]
    fn the_mp_bar_stays_in_its_frame_under_a_menu_line() {
        // Digimon World 1's battle item menu (traced): the MP bar's fill lies
        // inside its frame and, drawn over both, the line "MP Floppy". It joins
        // neither, and the line is smaller than the HUD (with its finisher letters).
        let hud = [[221, 225, 41, 56], [215, 221, 41, 56], [206, 310, 32, 40], [209, 220, 30, 41], [224, 250, 35, 37], [300, 307, 29, 40], [293, 300, 29, 40], [286, 293, 29, 40], [206, 310, 20, 28], [209, 220, 18, 29], [224, 264, 23, 25], [300, 307, 17, 28], [293, 300, 17, 28], [286, 293, 17, 28], [279, 286, 17, 28], [56, 67, 20, 52], [42, 56, 20, 52], [28, 42, 20, 52], [17, 28, 20, 52], [20, 36, 23, 39], [34, 50, 33, 49], [48, 64, 23, 39], [17, 39, 20, 42], [21, 165, 55, 67], [20, 164, 54, 66]];
        let menu = [[12, 307, 19, 125], [16, 152, 24, 40], [182, 278, 63, 75], [181, 277, 62, 74], [162, 178, 60, 76], [38, 134, 63, 75], [37, 133, 62, 74], [18, 34, 60, 76], [182, 278, 45, 57], [181, 277, 44, 56], [162, 178, 42, 58], [38, 134, 45, 57], [37, 133, 44, 56], [18, 34, 42, 58], [182, 278, 27, 39], [181, 277, 26, 38], [162, 178, 24, 40], [38, 134, 27, 39], [37, 133, 26, 38], [18, 34, 24, 40], [12, 307, 200, 224], [35, 287, 206, 218], [34, 286, 205, 217]];
        // From the HUD on, opening the menu, and from the first picture on (a
        // save state made in the menu).
        for before in [3, 0] {
            let mut c = canvas_for_tests(Vec::new());
            let mut seen = Remembered::new();
            for _ in 0..before {
                for b in hud {
                    c.ui_shift(b, false, &seen);
                }
                c.regroup(&mut seen);
            }
            for n in 0..12 {
                // MP goes up with the menu open: a fill of a width not drawn before.
                let hud = hud.map(|b| if b == [224, 250, 35, 37] && n > 6 { [224, 244 + n, 35, 37] } else { b });
                let moves: Vec<([i32; 4], i32)> = hud.iter().map(|b| (*b, c.ui_shift(*b, false, &seen)[0].unwrap().0)).collect();
                let all: Vec<i32> = menu.iter().map(|b| c.ui_shift(*b, false, &seen)[0].unwrap().0).collect();
                if before > 0 || n > 1 {
                    assert!(moves.iter().all(|&(b, d)| d == if b[0] > 190 { 53 } else { -53 }), "{before} {n} {moves:?}");
                    assert!(all.iter().all(|&d| d == 0), "{before} {n} {all:?}");
                }
                c.regroup(&mut seen);
            }
        }
    }

    #[test]
    fn a_semi_transparent_effect_on_a_ui_palette_is_not_ui() {
        // Digimon World 1: the "PUSH" sign and a stunned Digimon's rings
        // share page 30's CLUT row 482; only the rings are semi-transparent.
        let mut gpu = Gpu::new(crate::VideoStandard::Ntsc);
        gpu.set_widescreen(Some((4, 3)));
        gpu.set_widescreen_ui(Some(UiRules { pages: vec![(Some(30), 482, 482, 0, true, 0)], opaque: vec![(30, 482, 482)], ..Default::default() }));
        gpu.texpage = 30;
        let clut = 0x7890;
        assert!(gpu.is_ui(true, false, true, false, false, clut, (37, 9), false));
        assert!(!gpu.is_ui(true, false, true, true, false, clut, (32, 21), false));
    }

    #[test]
    fn a_picture_that_is_ui_in_one_place_only() {
        // Digimon World 1's finisher charge-up meter: in the HUD in
        // tournaments, over the partner (traced boxes) in other battles, where
        // it must not join the HUD it touches.
        let mut gpu = Gpu::new(crate::VideoStandard::Ntsc);
        gpu.set_widescreen(Some((4, 3)));
        gpu.set_widescreen_ui(Some(UiRules { pages: vec![(Some(31), 496, 498, 0, false, 0)], placed: vec![(31, 498, 498, vec![[20, 66, 46, 58], [23, 27, 49, 55]])], ..Default::default() }));
        gpu.texpage = 31;
        // The second buffer of the two.
        (gpu.draw_x1, gpu.draw_x2, gpu.draw_y1, gpu.draw_y2) = (0, 319, 240, 479);
        let ui = |clut, b: [i32; 4]| gpu.is_ui(true, false, true, false, false, clut, (b[1] - b[0] + 1, b[3] - b[2] + 1), gpu.floats(clut, b[0], b[1], b[2], b[3]));
        assert!(ui(0x7c91, [20, 66, 286, 298]) && ui(0x7c91, [23, 27, 289, 295]));
        assert!(!ui(0x7c91, [213, 259, 260, 272]) && !ui(0x7c91, [216, 220, 263, 269]));
        // The command icons on the rows beside it are UI anywhere.
        assert!(ui(0x7c51, [213, 259, 260, 272]));
    }

    #[test]
    fn a_backdrop_in_columns_holds_the_menu_on_it() {
        // Digimon World 2's Status screen, from the picture it opens in on:
        // the backdrop's columns, then labels near both edges (their panels
        // are not UI there).
        let mut c = canvas_for_tests(Vec::new());
        let mut seen = Remembered::new();
        for _ in 0..3 {
            let picture = [[256, 319, 0, 239], [192, 255, 0, 239], [128, 191, 0, 239], [64, 127, 0, 239], [0, 63, 0, 239], [17, 24, 22, 32], [24, 31, 22, 32], [300, 307, 22, 32]];
            let moves: Vec<i32> = picture.iter().map(|b| c.ui_shift(*b, false, &seen)[0].unwrap().0).collect();
            assert!(moves.iter().all(|&d| d == 0), "{moves:?}");
            c.regroup(&mut seen);
        }
    }

    #[test]
    fn a_window_drawn_right_after_the_hud_is_its_own_group() {
        let g = group_boxes(&[([17, 53, 20, 52], 1), ([12, 307, 19, 125], 2)], 320);
        assert_eq!(g.len(), 2);
    }

    /// Digimon World 1's battle results: the command icons at the left edge,
    /// then the window drawn over the last ones (traced pieces), and its contents.
    #[test]
    fn a_window_in_the_middle_drawn_over_the_hud_stays() {
        let window = [76, 243, 45, 137];
        let items = [([17, 28, 20, 52], 1), ([28, 42, 20, 52], 2), ([42, 56, 20, 52], 3), ([56, 70, 20, 52], 4), ([70, 84, 20, 52], 5), ([84, 98, 20, 52], 6), ([98, 109, 20, 52], 7),
            ([20, 36, 23, 39], 8), ([34, 50, 33, 49], 9), ([48, 64, 23, 39], 10), ([62, 78, 33, 49], 11), ([76, 92, 23, 39], 12), ([90, 106, 33, 49], 13),
            (window, 14), ([138, 187, 125, 126], 15), ([82, 130, 51, 63], 16)];
        let groups = anchored_groups(&group_boxes(&items, 320), 320, 53);
        // The innermost group holding the box, as a piece looks it up.
        let dx = |b: [i32; 4]| groups.iter().find(|(g, _, _)| b[0] >= g[0] && b[1] <= g[1] && b[2] >= g[2] && b[3] <= g[3]).map(|g| g.1);
        for (b, seq) in items {
            assert_eq!(dx(b), Some(if seq < 14 { -53 } else { 0 }), "{b:?}");
        }
        // Opening (no groups for it yet), it doesn't follow the icons it touches.
        let mut c = canvas_for_tests(groups.into_iter().filter(|g| g.1 != 0).map(|(g, dx, _)| (g, dx, None)).collect());
        assert_eq!(c.ui_shift(window, true, &Remembered::default())[0], Some((0, None)));
        assert_eq!(c.ui_shift([100, 116, 23, 39], false, &Remembered::default())[0], Some((-53, None)));
    }

    fn canvas_for_tests(groups: Vec<([i32; 4], i32, Option<i32>)>) -> Canvas {
        Canvas { x1: 0, y1: 0, x2: 319, y2: 239, margin: 53, px: Vec::new(), used: 0, full: true, stretch: false, boxes: Vec::new(), seq: 0, groups, homes: Default::default(), drawn: Vec::new(), fills: Vec::new(), last_split: None, since_ui: 0 }
    }

    #[test]
    fn a_centred_window_does_not_hold_the_hud_it_covers() {
        // A window across the screen, and a HUD icon at the left edge under it.
        // The HUD was drawn first, the window over it.
        let g = anchored_groups(&[([8, 311, 16, 125], 2), ([17, 53, 20, 52], 1)], 320, 53);
        let icon = g.iter().find(|(b, _, _)| b[0] == 17).unwrap();
        assert_eq!(icon.1, -53);
    }

    #[test]
    fn text_drawn_on_a_centred_box_stays_in_it() {
        // A message box across the screen, its text near the left edge, drawn after it.
        let g = anchored_groups(&[([12, 307, 190, 230], 1), ([20, 120, 196, 207], 2)], 320, 53);
        assert!(g.iter().all(|(_, dx, _)| *dx == 0), "{g:?}");
    }

    #[test]
    fn a_panel_holds_text_drawn_before_it() {
        let g = anchored_groups(&[([8, 115, 70, 130], 2), ([60, 110, 80, 92], 1)], 320, 53);
        assert!(g.iter().all(|(_, dx, _)| *dx == -53), "{g:?}");
    }

    #[test]
    fn the_middle_of_a_row_of_panels_stays() {
        let g = anchored_groups(&[([13, 109, 362, 460], 1), ([112, 208, 362, 460], 2), ([211, 307, 362, 460], 3)], 320, 53);
        let dx: Vec<i32> = [13, 112, 211].iter().map(|x| g.iter().find(|(b, _, _)| b[0] == *x).unwrap().1).collect();
        assert_eq!(dx, vec![-53, 0, 53]);
    }

    #[test]
    fn the_middle_panels_contents_stay_with_it() {
        let g = anchored_groups(
            &[([13, 109, 362, 460], 1), ([112, 208, 362, 460], 2), ([211, 307, 362, 460], 3), ([114, 146, 404, 426], 4), ([162, 205, 374, 388], 5)],
            320,
            53,
        );
        let dx = |x: i32| g.iter().find(|(b, _, _)| b[0] == x).unwrap().1;
        assert_eq!((dx(13), dx(112), dx(211), dx(114), dx(162)), (-53, 0, 53, 0, 0));
    }

    #[test]
    fn a_centred_panel_stays_beside_a_moved_one() {
        // Two enemy panels in the left and middle slots of a three-slot row.
        let g = anchored_groups(&[([13, 109, 24, 82], 1), ([112, 208, 24, 82], 2)], 320, 53);
        let dx = |x: i32| g.iter().find(|(b, _, _)| b[0] == x).unwrap().1;
        assert_eq!((dx(13), dx(112)), (-53, 0));
    }

    #[test]
    fn a_text_strip_wider_than_its_box_stays_with_it() {
        // Digimon World 1's training results (traced): the message box in the
        // middle, and its text strip, 240 wide from the text's start, drawn
        // right after it, reaching past the box and the screen's right edge.
        let items = [([76, 243, 141, 185], 1), ([82, 322, 144, 192], 2)];
        let (groups, of) = group_members(&items, 320);
        let g = anchored_groups(&groups, 320, 53);
        let dx = |k: usize| g.iter().find(|(b, _, _)| *b == groups[of[k]].0).unwrap().1;
        assert_eq!((dx(0), dx(1)), (0, 0), "{g:?}");
    }

    #[test]
    fn a_strip_mostly_on_its_panel_stays_with_it() {
        // Digimon World 1's save slot: a panel in the middle, and a text strip
        // drawn on it that reaches past its right end, close to the screen's edge.
        let items = [([51, 269, 44, 74], 1), ([88, 312, 60, 72], 2)];
        assert_eq!(group_boxes(&items, 320).len(), 2);
        let g = anchored_groups(&items, 320, 53);
        assert!(g.iter().all(|(_, dx, _)| *dx == 0), "{g:?}");
    }

    #[test]
    fn a_tab_on_a_window_stays_with_it() {
        // Digimon World 1's Digimon menu: a window across the screen, then a tab
        // label above its top edge near the left (its tab is not UI) and a label
        // on that edge, drawn later and touching the tab label.
        let g = anchored_groups(&[([14, 305, 34, 220], 1), ([22, 83, 19, 32], 2), ([18, 79, 33, 46], 30)], 320, 53);
        assert!(g.iter().all(|(_, dx, _)| *dx == 0), "{g:?}");
        // HUD at the left edge that the window is drawn over still goes to the edge.
        let g = anchored_groups(&[([12, 307, 33, 125], 2), ([17, 53, 20, 34], 1)], 320, 53);
        assert_eq!(g.iter().find(|(b, _, _)| b[0] == 17).unwrap().1, -53);
    }

    #[test]
    fn a_tab_stays_with_its_window_before_there_are_groups() {
        // Digimon World 1's Player page in the first picture after a save
        // state load: the window across the screen, then the tab strip above
        // it right to left, then the "Player" label; no groups yet.
        let mut c = canvas_for_tests(Vec::new());
        let seen = Remembered::new();
        assert_eq!(c.ui_shift([14, 305, 34, 220], false, &seen)[0].unwrap().0, 0);
        for b in [[26, 30, 16, 32], [22, 26, 16, 32], [15, 22, 16, 32], [24, 84, 20, 32], [23, 83, 19, 31]] {
            assert_eq!(c.ui_shift(b, false, &seen)[0].unwrap().0, 0, "{b:?}");
        }
        // HUD at the left edge drawn before the window still goes to the edge.
        let mut c = canvas_for_tests(Vec::new());
        assert_eq!(c.ui_shift([17, 53, 20, 34], false, &seen)[0].unwrap().0, -53);
    }

    #[test]
    fn a_picture_beside_a_primitive_goes_in_the_margin() {
        let mut gpu = Gpu::new(crate::VideoStandard::Ntsc);
        gpu.set_widescreen(Some((4, 3)));
        for v in [0xE300_0000, 0xE400_0000 | 239 << 10 | 319, 0xE500_0000] {
            gpu.gp0(v);
        }
        // An 8-bit texture at VRAM x 768 (index 1, red), and its CLUT at row 480 (2: blue).
        for y in 0..128 {
            gpu.vram[y * VRAM_W + 768..][..64].fill(0x0101);
        }
        gpu.vram[480 * VRAM_W + 1] = 0x001F;
        gpu.vram[480 * VRAM_W + 2] = 0x7C00;
        // A quad 100 wide from x -20, and beside it to the left the same texture all index 2.
        gpu.add_wide_beside(0x1000, Beside { dx: -100, rect: [768, 0, 64, 128], texels: vec![0x0202; 64 * 128] });
        gpu.packet_addr = 0x8000_1000;
        let xy = |x: i32, y: i32| (y as u32) << 16 | (x as u32 & 0x7FF);
        for v in [0x2C80_8080, xy(-20, 10), 0x7800 << 16, xy(80, 10), 0x8C << 16 | 100, xy(-20, 110), 100 << 8, xy(80, 110), 100 << 8 | 100] {
            gpu.gp0(v);
        }
        gpu.packet_addr = 0;
        let (_, row) = gpu.wide_row(0, 0, 320, 53).unwrap();
        let r = row(20);
        // Margin columns: 0..=32 beside (x -120..-21, from x -53), 33..=52 the quad's own part.
        assert!(r[..33].iter().all(|&p| p & 0x7FFF == 0x7C00), "{:?}", &r[..53]);
        assert!(r[33..53].iter().all(|&p| p & 0x7FFF == 0x001F), "{:?}", &r[..53]);
        // VRAM is as the game left it, and the picture was used once.
        assert!(gpu.vram[768..832].iter().all(|&p| p == 0x0101));
        assert!(gpu.wide.as_ref().unwrap().beside.is_empty());
    }

    #[test]
    fn the_display_shows_the_area_drawn_in_last() {
        let mut gpu = Gpu::new(crate::VideoStandard::Ntsc);
        gpu.set_widescreen(Some((4, 3)));
        gpu.set_widescreen_ui(Some(UiRules::default()));
        // A red box in a 480-line area (a title screen), then a blue one in a 240-line area at the same place.
        for (bottom, colour) in [(479, 0x0000FF), (239, 0xFF0000)] {
            for v in [0xE300_0000, 0xE400_0000 | bottom << 10 | 319, 0xE500_0000, 0x6000_0000 | colour, 10 << 16 | 10, 20 << 16 | 20] {
                gpu.gp0(v);
            }
        }
        let (full, row) = gpu.wide_row(0, 0, 320, 53).unwrap();
        assert!(full);
        assert_eq!(row(20)[53 + 15] & 0x7FFF, 0x7C00);
    }

    #[test]
    fn a_backdrop_tile_is_repeated_into_the_strips() {
        let mut gpu = Gpu::new(crate::VideoStandard::Ntsc);
        gpu.set_widescreen(Some((4, 3)));
        gpu.set_widescreen_backdrops(vec![Backdrop { page: 16, rows: (480, 480), size: (16, 16), period: 32 }]);
        for v in [0xE100_0000, 0xE300_0000, 0xE400_0000 | 239 << 10 | 319, 0xE500_0000] {
            gpu.gp0(v);
        }
        // A 15-bit texture at VRAM (0, 256) of one colour; CLUT row 480 (unused at 15 bits, but it names the backdrop).
        for y in 256..272 {
            gpu.vram[y * VRAM_W..][..16].fill(0x001F);
        }
        gpu.gp0(0xE100_0000 | 2 << 7 | 1 << 4);
        // A 16×16 tile at x 4: drawn again a period and two to the left (x -28, -60: the strip is
        // wider than a period) and not to the right (x 36, 68: inside the area).
        for v in [0x6480_8080, 10 << 16 | 4, 480 << 22, 16 << 16 | 16] {
            gpu.gp0(v);
        }
        let (_, row) = gpu.wide_row(0, 0, 320, 53).unwrap();
        let r = row(12);
        // Margin column c is x c - 53: the copies cover x -60..-45 (columns 0..=8) and -28..-13 (25..=40).
        let tile = |c: &u16| c & 0x7FFF == 0x001F;
        assert!(r[..9].iter().all(tile) && r[25..41].iter().all(tile), "{:?}", &r[..53]);
        assert!(r[9..25].iter().all(|&p| p == 0) && r[41..53].iter().all(|&p| p == 0), "{:?}", &r[..53]);
        // The area itself is the console's: only the tile at x 4.
        assert!(gpu.vram[12 * VRAM_W + 36..][..16].iter().all(|&p| p == 0));
    }

    #[test]
    fn a_layer_of_quads_is_repeated_into_the_strips_once() {
        let mut gpu = Gpu::new(crate::VideoStandard::Ntsc);
        gpu.set_widescreen(Some((4, 3)));
        gpu.set_widescreen_backdrops(vec![Backdrop { page: 16, rows: (480, 480), size: (320, 240), period: 320 }]);
        for v in [0xE300_0000, 0xE400_0000 | 239 << 10 | 319, 0xE500_0000] {
            gpu.gp0(v);
        }
        // A 15-bit semi-transparent texture at VRAM (0, 256) of one colour, drawn additive (B+F)
        // in two screen-sized quads side by side from x -300 (as Digimon World 1's fog).
        for y in 256..512 {
            gpu.vram[y * VRAM_W..][..256].fill(0x8008);
        }
        let xy = |x: i32, y: i32| (y as u32) << 16 | (x as u32 & 0x7FF);
        for x in [-300, 20] {
            let tp = (2 << 7 | 1 << 5 | 1 << 4) << 16;
            for v in [0x2E80_8080, xy(x, 0), 480 << 22, xy(x + 320, 0), tp | 255, xy(x, 240), 239 << 8, xy(x + 320, 240), tp | 239 << 8 | 255] {
                gpu.gp0(v);
            }
        }
        let (_, row) = gpu.wide_row(0, 0, 320, 53).unwrap();
        let r = row(12);
        // The left strip is the first quad's own; the right one is the second quad's to x 339 and
        // its copy a period on from 340. Each blended once: the second quad's copy a period to the
        // left would land on the first quad, and the first's to the right on the second.
        assert!(r[..53].iter().all(|&p| p & 0x7FFF == 0x0008), "{:?}", &r[..53]);
        let right = &r[53 + 320..];
        assert!(right.iter().all(|&p| p & 0x7FFF == 0x0008), "{:?}", right);
    }

    #[test]
    fn a_grid_of_small_quads_is_repeated_from_its_edge_tiles_only() {
        let mut gpu = Gpu::new(crate::VideoStandard::Ntsc);
        gpu.set_widescreen(Some((4, 3)));
        gpu.set_widescreen_backdrops(vec![Backdrop { page: 16, rows: (480, 480), size: (32, 32), period: 32 }]);
        for v in [0xE300_0000, 0xE400_0000 | 239 << 10 | 319, 0xE500_0000] {
            gpu.gp0(v);
        }
        // Digimon World 1's ice: a row of eleven 32×32 additive quads from x -27 (to 325), one colour.
        for y in 256..512 {
            gpu.vram[y * VRAM_W..][..256].fill(0x8008);
        }
        let xy = |x: i32, y: i32| (y as u32) << 16 | (x as u32 & 0x7FF);
        let tp = (2 << 7 | 1 << 5 | 1 << 4) << 16;
        for i in 0..11 {
            let x = -27 + 32 * i;
            for v in [0x2E80_8080, xy(x, 0), 480 << 22, xy(x + 32, 0), tp | 31, xy(x, 32), 31 << 8, xy(x + 32, 32), tp | 31 << 8 | 31] {
                gpu.gp0(v);
            }
        }
        let (_, row) = gpu.wide_row(0, 0, 320, 53).unwrap();
        let r = row(12);
        // Both strips covered, each pixel blended once: only the edge tiles (-27..4, 293..324) are
        // copied, not the tile a column in, whose second copy would land on the edge tile's first.
        assert!(r[..53].iter().all(|&p| p & 0x7FFF == 0x0008), "{:?}", &r[..53]);
        let right = &r[53 + 320..];
        assert!(right.iter().all(|&p| p & 0x7FFF == 0x0008), "{:?}", right);
    }

    #[test]
    fn a_box_lined_up_under_a_window_stays_with_it() {
        // Digimon World 1's naming screen: the letter window across the screen,
        // and the name box under it, level with its left side.
        let g = anchored_groups(&[([19, 300, 32, 166], 1), ([19, 159, 183, 221], 2)], 320, 53);
        assert!(g.iter().all(|(_, dx, _)| *dx == 0), "{g:?}");
        // HUD at the edge far below a window, or not level with it, still moves.
        let g = anchored_groups(&[([19, 300, 32, 100], 1), ([19, 120, 183, 221], 2)], 320, 53);
        assert_eq!(g.iter().find(|(b, _, _)| b[2] == 183).unwrap().1, -53);
        let g = anchored_groups(&[([19, 300, 32, 166], 1), ([10, 120, 183, 221], 2)], 320, 53);
        assert_eq!(g.iter().find(|(b, _, _)| b[2] == 183).unwrap().1, -53);
    }

    #[test]
    fn a_window_frame_goes_with_its_fill() {
        let mut c = canvas_for_tests(Vec::new());
        // The fill moved left, then its border (a line just outside it) and a corner.
        c.fills.push(([19, 159, 183, 221], -53));
        c.since_ui = 1;
        assert_eq!(c.frame_shift([15, 15, 184, 219]), -53);
        c.since_ui = 16;
        assert_eq!(c.frame_shift([160, 164, 218, 222]), -53);
        // Something drawn long after, or away from it, stays.
        c.since_ui = 40;
        assert_eq!(c.frame_shift([20, 24, 190, 194]), 0);
        c.since_ui = 1;
        assert_eq!(c.frame_shift([200, 204, 190, 194]), 0);
        // After a small UI piece (a letter) on it, a line in it still follows the window.
        c.drawn.push(([30, 37, 190, 201], -53));
        assert_eq!(c.frame_shift([31, 36, 202, 202]), -53);
        // A line in a window under a later one (a scroll bar after the cursor bar and icons).
        c.drawn.push(([100, 279, 40, 56], 53));
        c.drawn.push(([113, 129, 58, 74], 53));
        assert_eq!(c.frame_shift([140, 140, 190, 210]), -53);
    }

    #[test]
    fn the_enemy_hp_readout_beside_the_command_icons_stays() {
        // Digimon World 1's battle: the command icons (textured) moved left, then
        // the enemy HP readout (a box of lines and a digit, its pointer line)
        // drawn right after them, a few pixels away: it floats in the scene.
        let mut c = canvas_for_tests(Vec::new());
        for b in [[17, 28, 20, 52], [28, 123, 20, 52], [20, 36, 23, 39], [21, 165, 55, 67]] {
            c.drawn.push((b, -53));
        }
        c.since_ui = 1;
        for b in [[111, 119, 34, 42], [57, 57, 44, 49], [57, 110, 49, 49], [57, 111, 43, 43], [111, 111, 43, 49], [37, 57, 49, 69]] {
            assert_eq!(c.frame_shift(b), 0, "{b:?}");
        }
    }

    #[test]
    fn text_and_its_shadow_move_together() {
        // Digimon World 1's finisher shout growing in: its shadow touches the
        // group of a smaller picture of it (which stays), the text, a pixel up
        // and left, doesn't (it would go to the edge).
        let mut c = canvas_for_tests(vec![([44, 116, 97, 105], 0, None)]);
        let seen = Remembered::default();
        assert_eq!(c.ui_shift([21, 140, 85, 96], false, &seen)[0], Some((0, None)));
        assert_eq!(c.ui_shift([20, 139, 84, 95], false, &seen)[0], Some((0, None)));
        // A box of another width, or further away, goes by its own rules.
        assert_eq!(c.ui_shift([20, 120, 70, 83], false, &seen)[0], Some((-53, None)));
    }

    #[test]
    fn pieces_drawn_over_are_forgotten() {
        let mut c = canvas_for_tests(Vec::new());
        let mut seen = Remembered::new();
        // A menu page: a window across the screen, a line of text in it near the left.
        c.ui_shift([14, 305, 34, 220], false, &seen);
        c.ui_shift([18, 120, 60, 72], false, &seen);
        c.regroup(&mut seen);
        // The next page: the window and other text, at the edge of the first's.
        c.ui_shift([14, 305, 34, 220], false, &seen);
        c.ui_shift([10, 60, 70, 82], false, &seen);
        c.regroup(&mut seen);
        assert!(!c.boxes.iter().any(|(b, _, _)| *b == [18, 120, 60, 72]));
        assert_eq!(c.boxes.len(), 2);
    }

    #[test]
    fn a_window_drawn_again_on_top_still_holds_its_contents() {
        // Digimon World 1's chart detail page: the menu window, its tabs on
        // top of it near the left edge, a panel near the left edge in it, a
        // frame in the panel, then the detail box with the window's bounds.
        let mut c = canvas_for_tests(Vec::new());
        let mut seen = Remembered::new();
        let picture = [[14, 305, 34, 220], [15, 266, 16, 32], [16, 39, 36, 215], [19, 36, 39, 56], [14, 305, 34, 220], [28, 105, 43, 212]];
        let mut moves = Vec::new();
        for _ in 0..3 {
            moves = picture.iter().map(|b| c.ui_shift(*b, false, &seen)[0].map_or(0, |d| d.0)).collect();
            c.regroup(&mut seen);
        }
        assert!(moves.iter().all(|&d| d == 0), "{moves:?}");
    }

    #[test]
    fn text_moves_with_its_panel() {
        // A panel near the left edge, and its text (not near the edge) inside it.
        let g = anchored_groups(&[([8, 156, 15, 58], 1), ([60, 120, 20, 32], 2)], 320, 53);
        assert!(g.iter().all(|(_, dx, _)| *dx == -53));
    }

    #[test]
    fn an_item_description_over_a_list_leaves_it_whole() {
        // Digimon World 1's shop with an item's description open (Start): the
        // list window near the right edge, its rows (text strips 256 wide from
        // where the text starts, shadow first; icons), the cursor bar, then the
        // description box over the list's last rows, centred, and its text.
        let list = [[109, 290, 25, 150], [132, 387, 132, 144], [131, 386, 131, 143], [132, 387, 114, 126], [131, 386, 113, 125], [132, 387, 96, 108], [131, 386, 95, 107],
            [132, 387, 78, 90], [131, 386, 77, 89], [132, 387, 60, 72], [131, 386, 59, 71], [132, 387, 42, 54], [131, 386, 41, 53],
            [113, 129, 130, 146], [113, 129, 112, 128], [113, 129, 94, 110], [113, 129, 76, 92], [113, 129, 58, 74], [113, 129, 40, 56], [111, 279, 112, 128], [233, 253, 27, 34], [113, 133, 27, 34]];
        let description = [[32, 287, 112, 130], [35, 287, 115, 127], [34, 286, 114, 126]];
        let mut c = canvas_for_tests(Vec::new());
        let mut seen = Remembered::new();
        for round in 0..3 {
            let moves: Vec<i32> = list.iter().chain(&description).map(|b| c.ui_shift(*b, false, &seen)[0].map_or(0, |d| d.0)).collect();
            c.regroup(&mut seen);
            if round > 0 {
                assert!(moves[..list.len()].iter().all(|&d| d == 53), "{moves:?}");
                assert!(moves[list.len()..].iter().all(|&d| d == 0), "{moves:?}");
            }
        }
    }
}
