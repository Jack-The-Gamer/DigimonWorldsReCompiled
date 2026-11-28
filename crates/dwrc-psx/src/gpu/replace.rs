//! Texture replacement: pictures from mods drawn instead of the game's own,
//! on the host only.
//!
//! The console's VRAM stays exactly the console's: the game reads it back,
//! and everything it draws there is drawn as on a PlayStation. Beside it,
//! the GPU keeps a second VRAM for the picture shown (`shadow`), where every
//! upload, fill, copy and primitive happens again, with one difference:
//! textures a mod replaces.
//!
//! A texture is known by what the game uploads: a hash of the VRAM
//! rectangle a CPU-to-VRAM transfer filled (its size and its 16-bit words,
//! [`upload_key`]). A replacement is a picture of that upload as the game
//! draws it:
//!
//! * 4 times as wide as the upload (in VRAM words): a 4-bit texture, one
//!   picture pixel per texel, in any colours (no palette);
//! * twice as wide: an 8-bit texture;
//! * as wide: a 16-bit picture (backgrounds, sprites, the screen itself).
//!
//! 16-bit pictures go into the shadow VRAM in the upload's place. For 4- and
//! 8-bit ones, the upload's rectangle becomes a region of the shadow VRAM
//! where a textured primitive of that depth samples the picture's colour
//! for each texel instead of looking it up in the palette. Pixels are
//! 15-bit colours as the console draws them (0 = transparent; bit 15 = the
//! semi-transparency bit). A region lasts until the game uploads, fills or
//! copies over it; a copy of a whole region takes the replacement along.
//!
//! For authors, `dump` writes each upload out the first time it is drawn
//! with, decoded with the depth and palette it was drawn with (alpha 0 for
//! transparent texels, 254 for semi-transparent ones), named as its
//! replacement must be.
//!
//! None of this is part of the console or of a save state; after a state is
//! loaded the shadow VRAM starts again from the console's, and the uploads
//! replaced before are checked and replaced again if their data is still
//! there. With Widescreen, the side strips sample the shadow VRAM too.

use super::{Gpu, VRAM_H, VRAM_W};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// A replacement picture, as 15-bit console colours, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureImage {
    pub width: u32,
    pub height: u32,
    pub texels: Vec<u16>,
}

/// Replacement pictures by upload key.
#[derive(Debug, Clone, Default)]
pub struct TexturePack {
    pub images: HashMap<u64, Arc<TextureImage>>,
}

/// An upload written out for authors (see `Gpu::set_texture_dump`).
#[derive(Debug, Clone)]
pub struct TextureDump {
    pub key: u64,
    pub width: u32,
    pub height: u32,
    /// RGBA, row by row.
    pub rgba: Vec<u8>,
}

impl TextureDump {
    /// The file name a replacement of it must have.
    pub fn file_name(&self) -> String {
        format!("{:016x}.png", self.key)
    }
}

/// The key of an upload: FNV-1a over its size and words.
pub fn upload_key(w: u32, h: u32, words: impl Iterator<Item = u16>) -> u64 {
    let mut k: u64 = 0xCBF2_9CE4_8422_2325;
    let mut eat = |b: u8| {
        k ^= b as u64;
        k = k.wrapping_mul(0x0000_0100_0000_01B3);
    };
    for b in w.to_le_bytes().into_iter().chain(h.to_le_bytes()) {
        eat(b);
    }
    for word in words {
        eat(word as u8);
        eat((word >> 8) as u8);
    }
    k
}

/// An upload whose texels are sampled from a picture (or, dumping, noted).
#[derive(Clone)]
struct Region {
    /// x, y, w, h in VRAM words.
    rect: [u32; 4],
    key: u64,
    /// The picture and its depth (0 = 4-bit, 1 = 8-bit); `None`: dumping only.
    image: Option<(Arc<TextureImage>, u32)>,
}

/// A replacement made, to make again after a state load.
#[derive(Clone)]
struct Applied {
    rect: [u32; 4],
    key: u64,
}

pub(super) struct Replace {
    pack: Arc<TexturePack>,
    /// The VRAM the picture is shown from.
    pub(super) shadow: Box<[u16]>,
    /// Region (id + 1) holding each VRAM word, 0 for none.
    map: Vec<u16>,
    regions: Vec<Option<Region>>,
    free: Vec<u16>,
    applied: Vec<Applied>,
    /// Uploads with a picture of the wrong size (reported once).
    misfit: HashSet<u64>,
    dump: bool,
    dumped: HashSet<u64>,
    dumps: Vec<TextureDump>,
}

impl Replace {
    /// Whether the shown VRAM is in use: while dumping, or while a
    /// replacement is in place. Otherwise it is the console's, and nothing
    /// is drawn twice.
    pub(super) fn active(&self) -> bool {
        self.dump || !self.applied.is_empty()
    }

    fn new(pack: Arc<TexturePack>, dump: bool, vram: &[u16]) -> Self {
        Self {
            pack,
            shadow: vram.to_vec().into_boxed_slice(),
            map: vec![0; VRAM_W * VRAM_H],
            regions: Vec::new(),
            free: Vec::new(),
            applied: Vec::new(),
            misfit: HashSet::new(),
            dump,
            dumped: HashSet::new(),
            dumps: Vec::new(),
        }
    }

    fn words(rect: [u32; 4]) -> impl Iterator<Item = usize> {
        let [x, y, w, h] = rect;
        (0..h).flat_map(move |r| (0..w).map(move |c| ((y + r) as usize & (VRAM_H - 1)) * VRAM_W + ((x + c) as usize & (VRAM_W - 1))))
    }

    fn overlaps(a: [u32; 4], b: [u32; 4]) -> bool {
        // Wrapping rectangles: compare on the 1024/512 torus by testing each axis.
        let axis = |a0: u32, aw: u32, b0: u32, bw: u32, m: u32| (b0.wrapping_sub(a0) & (m - 1)) < aw || (a0.wrapping_sub(b0) & (m - 1)) < bw;
        axis(a[0], a[2], b[0], b[2], VRAM_W as u32) && axis(a[1], a[3], b[1], b[3], VRAM_H as u32)
    }

    fn contains(outer: [u32; 4], inner: [u32; 4]) -> bool {
        let dx = inner[0].wrapping_sub(outer[0]) & (VRAM_W as u32 - 1);
        let dy = inner[1].wrapping_sub(outer[1]) & (VRAM_H as u32 - 1);
        dx + inner[2] <= outer[2] && dy + inner[3] <= outer[3]
    }

    fn drop_region(&mut self, id: u16) {
        if let Some(r) = self.regions[id as usize].take() {
            for i in Self::words(r.rect) {
                if self.map[i] == id + 1 {
                    self.map[i] = 0;
                }
            }
            self.free.push(id);
        }
    }

    fn add_region(&mut self, r: Region) {
        let id = match self.free.pop() {
            Some(id) => id,
            None if self.regions.len() < u16::MAX as usize - 1 => {
                self.regions.push(None);
                (self.regions.len() - 1) as u16
            }
            None => return,
        };
        for i in Self::words(r.rect) {
            self.map[i] = id + 1;
        }
        self.regions[id as usize] = Some(r);
    }

    /// Forgets regions and replacements over `rect` (written by the game).
    fn written(&mut self, rect: [u32; 4]) {
        let hit: Vec<u16> = self.regions.iter().enumerate().filter(|(_, r)| r.as_ref().is_some_and(|r| Self::overlaps(r.rect, rect))).map(|(i, _)| i as u16).collect();
        for id in hit {
            self.drop_region(id);
        }
        self.applied.retain(|a| !Self::overlaps(a.rect, rect));
    }

    /// An upload to `rect` (already in `vram` and `shadow`): replaced, noted.
    fn uploaded(&mut self, rect: [u32; 4], vram: &[u16]) {
        self.written(rect);
        let key = upload_key(rect[2], rect[3], Self::words(rect).map(|i| vram[i]));
        self.apply(rect, key, vram);
    }

    fn apply(&mut self, rect: [u32; 4], key: u64, vram: &[u16]) {
        let [_, _, w, h] = rect;
        let image = self.pack.images.get(&key).cloned();
        let mut sampled = None;
        if let Some(img) = image {
            if !self.active() {
                // The first replacement: the shown VRAM wakes up as the console's.
                self.shadow.copy_from_slice(vram);
            }
            let depth = match img.width {
                x if img.height != h => u32::MAX - x,
                x if x == w * 4 => 0,
                x if x == w * 2 => 1,
                x if x == w => 2,
                _ => u32::MAX,
            };
            if depth == 2 {
                // A 16-bit picture: into the shown VRAM in its place.
                for (i, &t) in Self::words(rect).zip(img.texels.iter()) {
                    self.shadow[i] = t;
                }
            } else if depth < 2 {
                sampled = Some((img, depth));
            } else if self.misfit.insert(key) {
                log::warn!("texture {key:016x}: the game uploads {w}x{h} words; its replacement must be {}x{h} (4-bit), {}x{h} (8-bit) or {w}x{h} (16-bit), not {}x{}", w * 4, w * 2, img.width, img.height);
            }
            if depth <= 2 {
                log::debug!("texture {key:016x} replaced at {rect:?} ({} bits)", [4, 8, 16][depth as usize]);
                self.applied.push(Applied { rect, key });
            }
        }
        if sampled.is_some() || (self.dump && !self.dumped.contains(&key)) {
            self.add_region(Region { rect, key, image: sampled });
        }
    }

    /// A VRAM-to-VRAM copy from `src` to `dst` (already done in both VRAMs).
    fn copied(&mut self, src: [u32; 4], dst: [u32; 4]) {
        let moved: Vec<Region> = self.regions.iter().flatten().filter(|r| Self::contains(src, r.rect)).cloned().collect();
        self.written(dst);
        for mut r in moved {
            r.rect[0] = (r.rect[0] + dst[0]).wrapping_sub(src[0]) & (VRAM_W as u32 - 1);
            r.rect[1] = (r.rect[1] + dst[1]).wrapping_sub(src[1]) & (VRAM_H as u32 - 1);
            if r.image.is_some() {
                self.applied.push(Applied { rect: r.rect, key: r.key });
            }
            self.add_region(r);
        }
    }

    /// The shown VRAM starts again from the console's (a state was loaded):
    /// replacements whose upload is still there are made again.
    fn resync(&mut self, vram: &[u16]) {
        self.shadow.copy_from_slice(vram);
        self.map.fill(0);
        self.regions.clear();
        self.free.clear();
        let applied = std::mem::take(&mut self.applied);
        for a in applied {
            if upload_key(a.rect[2], a.rect[3], Self::words(a.rect).map(|i| vram[i])) == a.key {
                self.apply(a.rect, a.key, vram);
            }
        }
    }

    /// The texel at `u`, `v` (texture window applied) of `prim`'s texture,
    /// from `src`, or from a replacement over it.
    #[inline]
    pub(super) fn texel(&self, src: &[u16], u: u32, v: u32, prim: &super::raster::Prim) -> u16 {
        let ty = ((prim.tp_y + v) & 0x1FF) as usize;
        let (wx, per, sub) = match prim.depth {
            0 => ((prim.tp_x + u / 4) & 0x3FF, 4, u & 3),
            1 => ((prim.tp_x + u / 2) & 0x3FF, 2, u & 1),
            _ => ((prim.tp_x + u) & 0x3FF, 1, 0),
        };
        let word = ty * VRAM_W + wx as usize;
        let id = self.map[word];
        if id != 0 {
            if let Some(Region { rect, image: Some((img, depth)), .. }) = &self.regions[id as usize - 1] {
                if *depth == prim.depth {
                    let ix = ((wx.wrapping_sub(rect[0]) & 0x3FF) * per + sub) as usize;
                    let iy = (ty as u32).wrapping_sub(rect[1]) as usize & (VRAM_H - 1);
                    return img.texels.get(iy * img.width as usize + ix).copied().unwrap_or(0);
                }
            }
        }
        let w = src[word];
        match prim.depth {
            0 => src[prim.clut_y as usize * VRAM_W + ((prim.clut_x + ((w >> (sub * 4)) & 0xF) as u32) & 0x3FF) as usize],
            1 => src[prim.clut_y as usize * VRAM_W + ((prim.clut_x + ((w >> (sub * 8)) & 0xFF) as u32) & 0x3FF) as usize],
            _ => w,
        }
    }

    /// Dumping: the uploads under a textured primitive's texels (`u`, `v`
    /// bounds), drawn with `prim`'s depth and palette, written out once.
    pub(super) fn note_use(&mut self, src: &[u16], u: (u32, u32), v: (u32, u32), prim: &super::raster::Prim) {
        if !self.dump || prim.depth > 2 {
            return;
        }
        let per = [4, 2, 1][prim.depth.min(2) as usize];
        let mut ids = Vec::new();
        // A grid over the texels (up to 17 x 17 points): text drawn from a
        // strip of glyphs uploaded one by one meets many uploads.
        let grid = |a: u32, b: u32| {
            let step = ((b - a) / 16).max(1);
            (a..=b).step_by(step as usize).chain(std::iter::once(b))
        };
        let points = grid(u.0, u.1).flat_map(|uu| grid(v.0, v.1).map(move |vv| (uu, vv)));
        for (uu, vv) in points {
            let word = (((prim.tp_y + vv) & 0x1FF) as usize) * VRAM_W + ((prim.tp_x + uu / per) & 0x3FF) as usize;
            let id = self.map[word];
            if id != 0 && !ids.contains(&id) {
                ids.push(id);
            }
        }
        for id in ids {
            let Some(r) = self.regions[id as usize - 1].clone() else { continue };
            if !self.dumped.insert(r.key) {
                continue;
            }
            let [_, _, w, h] = r.rect;
            let (width, height) = (w * per, h);
            let mut rgba = Vec::with_capacity((width * height * 4) as usize);
            let mut at = *prim;
            (at.tp_x, at.tp_y) = (r.rect[0], r.rect[1]);
            for y in 0..height {
                for x in 0..width {
                    // Sampled as the game samples it, with the region's own origin as the page.
                    let ty = ((at.tp_y + y) & 0x1FF) as usize;
                    let w = src[ty * VRAM_W + ((at.tp_x + x / per) & 0x3FF) as usize];
                    let c = match at.depth {
                        0 => src[at.clut_y as usize * VRAM_W + ((at.clut_x + ((w >> ((x & 3) * 4)) & 0xF) as u32) & 0x3FF) as usize],
                        1 => src[at.clut_y as usize * VRAM_W + ((at.clut_x + ((w >> ((x & 1) * 8)) & 0xFF) as u32) & 0x3FF) as usize],
                        _ => w,
                    };
                    let (r5, g5, b5) = (c & 0x1F, (c >> 5) & 0x1F, (c >> 10) & 0x1F);
                    let x8 = |v: u16| ((v << 3) | (v >> 2)) as u8;
                    let a = if c == 0 { 0 } else if c & 0x8000 != 0 { 254 } else { 255 };
                    rgba.extend_from_slice(&[x8(r5), x8(g5), x8(b5), a]);
                }
            }
            self.dumps.push(TextureDump { key: r.key, width, height, rgba });
        }
    }
}

/// RGBA pixels (a picture file) to console colours for a replacement:
/// alpha 0 is transparent, 1..254 sets the semi-transparency bit, 255 is
/// opaque. Opaque black can't be told from transparent on the console, so
/// it gets the semi-transparency bit, as the games' own black does.
pub fn rgba_to_texels(rgba: &[u8]) -> Vec<u16> {
    rgba.chunks_exact(4)
        .map(|p| {
            if p[3] == 0 {
                return 0;
            }
            let c = (p[0] >> 3) as u16 | ((p[1] >> 3) as u16) << 5 | ((p[2] >> 3) as u16) << 10;
            if p[3] < 255 || c == 0 {
                c | 0x8000
            } else {
                c
            }
        })
        .collect()
}

impl Gpu {
    /// Draws the textures in `pack` instead of the game's (none: off), and
    /// with `dump`, collects uploads as they are drawn (`take_texture_dumps`).
    /// Host only: the console's VRAM never changes.
    pub fn set_texture_replacement(&mut self, pack: Option<Arc<TexturePack>>, dump: bool) {
        let pack = pack.filter(|p| !p.images.is_empty());
        if pack.is_none() && !dump {
            self.replace = None;
            return;
        }
        let pack = pack.unwrap_or_default();
        match &mut self.replace {
            Some(r) => {
                r.pack = pack;
                r.dump = dump;
                let vram = self.vram.clone();
                r.resync(&vram);
            }
            None => self.replace = Some(Box::new(Replace::new(pack, dump, &self.vram))),
        }
    }

    /// The replacement pack and dumping, to carry over a reset.
    pub fn texture_replacement(&self) -> (Option<Arc<TexturePack>>, bool) {
        match &self.replace {
            Some(r) => (Some(r.pack.clone()), r.dump),
            None => (None, false),
        }
    }

    /// Uploads written out since the last call (dumping).
    pub fn take_texture_dumps(&mut self) -> Vec<TextureDump> {
        self.replace.as_mut().map(|r| std::mem::take(&mut r.dumps)).unwrap_or_default()
    }

    /// The VRAM the picture is shown from.
    pub(super) fn shown_vram(&self) -> &[u16] {
        match &self.replace {
            Some(r) if r.active() => &r.shadow,
            _ => &self.vram,
        }
    }

    /// Runs `draw` again on the shown VRAM, with the replacements (no
    /// widescreen passes, no tracing: those happened with the console's).
    pub(super) fn shadow_draw(&mut self, draw: impl FnOnce(&mut Self)) {
        let Some(r) = self.replace.as_mut().filter(|r| r.active()) else { return };
        std::mem::swap(&mut self.vram, &mut r.shadow);
        let (wide, trace, side) = (self.wide.take(), self.trace.take(), self.side.take());
        self.shadowing = true;
        draw(self);
        self.shadowing = false;
        (self.wide, self.trace, self.side) = (wide, trace, side);
        let r = self.replace.as_mut().unwrap();
        std::mem::swap(&mut self.vram, &mut r.shadow);
    }

    /// One word of an upload, written to the console's VRAM at `idx` (or
    /// not, `wrote`), into the shown VRAM too.
    #[inline]
    pub(super) fn replace_word(&mut self, idx: usize, wrote: bool) {
        if let (Some(r), true) = (&mut self.replace, wrote) {
            if r.active() {
                r.shadow[idx] = self.vram[idx];
            }
        }
    }

    pub(super) fn replace_uploaded(&mut self, x: u32, y: u32, w: u32, h: u32) {
        if let Some(r) = &mut self.replace {
            r.uploaded([x, y, w, h], &self.vram);
        }
    }

    /// A fill: the shown VRAM was filled by `shadow_draw`; regions under it go.
    pub(super) fn replace_written(&mut self, x: u32, y: u32, w: u32, h: u32) {
        if let Some(r) = &mut self.replace {
            r.written([x, y, w.max(1), h.max(1)]);
        }
    }

    pub(super) fn replace_copied(&mut self, src: [u32; 4], dst: [u32; 4]) {
        if let Some(r) = &mut self.replace {
            r.copied(src, dst);
        }
    }

    /// After a state load.
    pub(super) fn replace_resync(&mut self) {
        if let Some(r) = &mut self.replace {
            r.resync(&self.vram);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VideoStandard;

    /// Uploads a 4-bit texture (4x4 words = 16x4 texels, texel n = n % 16)
    /// to (512, 0) and a palette (colour i = i * 0x421, 0 transparent) to
    /// (0, 480), then draws it as a 16x4 rectangle at (0, 0), and again
    /// after copying the texture to (576, 0).
    fn scene(g: &mut Gpu) {
        g.gp0(0xE300_0000); // drawing area from (0, 0)
        g.gp0(0xE400_0000 | (511 << 10) | 1023);
        let upload = |g: &mut Gpu, x: u32, y: u32, w: u32, h: u32, words: &[u16]| {
            g.gp0(0xA000_0000);
            g.gp0(y << 16 | x);
            g.gp0(h << 16 | w);
            for p in words.chunks(2) {
                g.gp0(p[0] as u32 | (*p.get(1).unwrap_or(&0) as u32) << 16);
            }
        };
        let texels: Vec<u16> = (0..16).map(|w: u16| (w % 4) * 4 * 0x1111 + 0x3210).collect();
        upload(g, 512, 0, 4, 4, &texels);
        let clut: Vec<u16> = (0..16u16).map(|i| i * 0x421).collect();
        upload(g, 0, 480, 16, 1, &clut);
        let rect = |g: &mut Gpu, x: u32, page: u32| {
            g.gp0(0xE100_0000 | page); // 4-bit page
            g.gp0(0x6480_8080); // textured rectangle, raw = no, colour 0x808080
            g.gp0(x);
            g.gp0((480 << 6) << 16); // clut (0, 480), uv (0, 0)
            g.gp0(4 << 16 | 16);
        };
        rect(g, 0, 8); // page x 512
        g.gp0(0x8000_0000); // copy (512, 0) 4x4 to (576, 0)
        g.gp0(512);
        g.gp0(576);
        g.gp0(4 << 16 | 4);
        rect(g, 100, 9); // page x 576
    }

    fn key() -> u64 {
        let texels: Vec<u16> = (0..16).map(|w: u16| (w % 4) * 4 * 0x1111 + 0x3210).collect();
        upload_key(4, 4, texels.into_iter())
    }

    #[test]
    fn replacements_change_the_picture_not_the_console() {
        let mut plain = Gpu::new(VideoStandard::Ntsc);
        scene(&mut plain);
        let mut img = TextureImage { width: 16, height: 4, texels: vec![0x001F; 64] };
        img.texels[0] = 0; // one transparent texel
        let mut pack = TexturePack::default();
        pack.images.insert(key(), Arc::new(img));
        let mut g = Gpu::new(VideoStandard::Ntsc);
        g.set_texture_replacement(Some(Arc::new(pack)), false);
        scene(&mut g);
        assert!(g.vram == plain.vram, "the console's VRAM changed");
        let shown = g.shown_vram();
        // The plain picture is the palette's colours; the shown one is red,
        // where the copy was drawn too, and texel 0 is left transparent.
        assert_ne!(plain.vram[1], 0x001F);
        for x0 in [0usize, 100] {
            assert_eq!(shown[x0], 0, "x {x0}");
            assert!((1..16).all(|x| shown[x0 + x] == 0x001F), "x {x0}: {:04x?}", &shown[x0..x0 + 16]);
        }
        // Overwriting the texture ends its replacement.
        g.gp0(0x0200_0000); // fill (512, 0) 16x4 black
        g.gp0(512);
        g.gp0(4 << 16 | 16);
        plain.gp0(0x0200_0000);
        plain.gp0(512);
        plain.gp0(4 << 16 | 16);
        for gg in [&mut g, &mut plain] {
            gg.gp0(0xE100_0008);
            gg.gp0(0x6480_8080);
            gg.gp0(200);
            gg.gp0((480 << 6) << 16);
            gg.gp0(4 << 16 | 16);
        }
        assert!(g.vram == plain.vram);
        assert_eq!(&g.shown_vram()[200..216], &plain.vram[200..216]);
    }

    #[test]
    fn uploads_are_dumped_as_drawn() {
        let mut g = Gpu::new(VideoStandard::Ntsc);
        g.set_texture_replacement(None, true);
        scene(&mut g);
        let dumps = g.take_texture_dumps();
        // The texture once (its copy has the same key), as 16x4 texels with the palette's colours.
        let t: Vec<_> = dumps.iter().filter(|d| d.key == key()).collect();
        assert_eq!(t.len(), 1, "{:?}", dumps.iter().map(|d| (d.key, d.width, d.height)).collect::<Vec<_>>());
        assert_eq!((t[0].width, t[0].height), (16, 4));
        // Texel 0 of word 0 (0x3210 & 0xF = 0) is transparent, texel 1 is palette colour 1.
        assert_eq!(&t[0].rgba[0..8], &[0, 0, 0, 0, 8, 8, 8, 255]);
        assert_eq!(t[0].file_name(), format!("{:016x}.png", key()));
    }
}
