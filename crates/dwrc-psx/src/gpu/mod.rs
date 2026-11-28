//! GPU: GP0/GP1 command processing, VRAM, video timing and display output.
//! Drawing primitives live in [`raster`].

mod raster;
mod replace;
mod wide;

pub use replace::{rgba_to_texels, upload_key, TextureDump, TextureImage, TexturePack};

pub use wide::margin as widescreen_margin;
pub use wide::{Backdrop, Beside, UiRules};

use crate::irq::{Interrupt, Irq};
use crate::timers::TimerGpuInfo;
use crate::VideoStandard;

pub const VRAM_W: usize = 1024;
pub const VRAM_H: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gp0State {
    /// Waiting for / collecting a command.
    Command,
    /// Receiving pixel data for a CPU->VRAM transfer.
    Upload { x: u32, y: u32, w: u32, h: u32, pos: u32 },
    /// Collecting polyline vertices until the terminator.
    Polyline { shaded: bool },
}

#[derive(Debug, Clone, Copy, Default)]
struct Download {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    pos: u32,
}

/// Information the frontend needs to present a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayInfo {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub bpp24: bool,
    pub interlaced: bool,
    pub enabled: bool,
    pub pal: bool,
}

pub struct Gpu {
    pub standard: VideoStandard,
    pub vram: Box<[u16]>,

    // GP0 state
    state: Gp0State,
    cmd: Vec<u32>,
    cmd_len: usize,
    download: Option<Download>,
    read_latch: u32,

    // Drawing environment
    pub texpage: u32,
    pub tex_window: u32,
    pub draw_x1: i32,
    pub draw_y1: i32,
    pub draw_x2: i32,
    pub draw_y2: i32,
    pub off_x: i32,
    pub off_y: i32,
    pub mask_set: bool,
    pub mask_check: bool,
    pub rect_flip_x: bool,
    pub rect_flip_y: bool,
    tex_disable_allowed: bool,
    // Raw E-register values for GP1(10h)
    e2: u32,
    e3: u32,
    e4: u32,
    e5: u32,

    // Display
    pub display_x: u32,
    pub display_y: u32,
    pub h_start: u32,
    pub h_end: u32,
    pub v_start: u32,
    pub v_end: u32,
    pub display_mode: u32,
    pub display_disabled: bool,
    dma_dir: u32,
    irq_flag: bool,

    // Timing
    video_clock: u64,
    line_len: u64,
    lines: u32,
    /// Position inside the current line in units of 1/CPU_CLOCK GPU cycles.
    pos: u64,
    last_sync: u64,
    pub line: u32,
    pub field: bool,
    in_vblank: bool,
    pub hblank_count: u64,
    pub frames: u64,
    /// Display parameters latched at the start of vblank (what was shown).
    pub latched: DisplayInfo,
    /// Widescreen side strips (host state, not part of the console or of
    /// save states; see `wide`).
    wide: Option<Box<wide::Wide>>,
    /// The second, side-strip pass of the primitive being drawn.
    side: Option<wide::Side>,
    /// Widescreen UI rules set while widescreen is off (used when it comes on).
    pending_ui: Option<wide::UiRules>,
    /// Widescreen: the game's repeating backdrops (host state; see `wide::Backdrop`).
    backdrops: Vec<wide::Backdrop>,
    /// Development: every primitive drawn while `Some` (see `TracedPrim`).
    pub trace: Option<Vec<TracedPrim>>,
    /// Development: RAM address of the linked-list packet being fed (0 otherwise).
    pub packet_addr: u32,
    /// Texture replacement (host state; see `replace`).
    replace: Option<Box<replace::Replace>>,
    /// Drawing into the shown VRAM (`replace`), not the console's.
    shadowing: bool,
}

/// A primitive as drawn (development tracing, `dwrc-cli --serve gpulog`).
#[derive(Debug, Clone, Copy)]
pub struct TracedPrim {
    /// RAM address of the DMA linked-list packet it came in (0: not by linked list).
    pub addr: u32,
    pub op: u32,
    /// Bounds in VRAM coordinates (drawing offset applied).
    pub x0: i32,
    pub x1: i32,
    pub y0: i32,
    pub y1: i32,
    /// The drawing area.
    pub area: [i32; 4],
    /// CLUT (high half) and texture page bits (low 9 bits).
    pub tex: u32,
    /// Widescreen: how far the second pass moved it (`None`: no second pass).
    pub shift: Option<i32>,
    /// Widescreen UI: whether it counted as a piece of the UI.
    pub ui: bool,
}

const DITHER: [[i32; 4]; 4] = [[-4, 0, -3, 1], [2, -2, 3, -1], [-3, 1, -4, 0], [3, -1, 2, -2]];

impl Gpu {
    pub fn new(standard: VideoStandard) -> Self {
        let mut g = Self {
            standard,
            vram: vec![0u16; VRAM_W * VRAM_H].into_boxed_slice(),
            state: Gp0State::Command,
            cmd: Vec::with_capacity(16),
            cmd_len: 0,
            download: None,
            read_latch: 0,
            texpage: 0,
            tex_window: 0,
            draw_x1: 0,
            draw_y1: 0,
            draw_x2: 0,
            draw_y2: 0,
            off_x: 0,
            off_y: 0,
            mask_set: false,
            mask_check: false,
            rect_flip_x: false,
            rect_flip_y: false,
            tex_disable_allowed: false,
            e2: 0,
            e3: 0,
            e4: 0,
            e5: 0,
            display_x: 0,
            display_y: 0,
            h_start: 0x200,
            h_end: 0xC00,
            v_start: 0x10,
            v_end: 0x100,
            display_mode: 0,
            display_disabled: true,
            dma_dir: 0,
            irq_flag: false,
            video_clock: 0,
            line_len: 0,
            lines: 0,
            pos: 0,
            last_sync: 0,
            line: 0,
            field: false,
            in_vblank: false,
            hblank_count: 0,
            frames: 0,
            latched: DisplayInfo { x: 0, y: 0, width: 320, height: 240, bpp24: false, interlaced: false, enabled: false, pal: false },
            wide: None,
            side: None,
            pending_ui: None,
            backdrops: Vec::new(),
            trace: None,
            packet_addr: 0,
            replace: None,
            shadowing: false,
        };
        g.set_standard(standard);
        g.soft_reset();
        g
    }

    fn set_standard(&mut self, standard: VideoStandard) {
        self.standard = standard;
        let (clock, len, lines) = match standard {
            VideoStandard::Ntsc => (53_693_175u64, 3413u64, 263u32),
            VideoStandard::Pal => (53_203_425u64, 3406u64, 314u32),
        };
        self.video_clock = clock;
        self.line_len = len * crate::CPU_CLOCK;
        self.lines = lines;
        if standard == VideoStandard::Pal {
            self.display_mode |= 1 << 3;
        }
    }

    fn soft_reset(&mut self) {
        self.state = Gp0State::Command;
        self.cmd.clear();
        self.download = None;
        self.irq_flag = false;
        self.display_disabled = true;
        self.dma_dir = 0;
        self.display_x = 0;
        self.display_y = 0;
        self.h_start = 0x200;
        self.h_end = 0xC00;
        self.v_start = 0x10;
        self.v_end = 0x100;
        // GP1(08h) = 0, but keep the console's video standard.
        self.display_mode = if self.standard == VideoStandard::Pal { 1 << 3 } else { 0 };
        if self.standard == VideoStandard::Pal {
            self.v_start = 0x23;
            self.v_end = 0x123;
        }
        for c in 0xE1..=0xE6u32 {
            self.gp0_env(c << 24);
        }
    }

    // ------------------------------------------------------------------
    // Timing
    // ------------------------------------------------------------------

    pub fn is_pal_mode(&self) -> bool {
        self.display_mode & (1 << 3) != 0
    }

    fn interlaced(&self) -> bool {
        self.display_mode & (1 << 5) != 0
    }

    fn vres480(&self) -> bool {
        self.display_mode & (1 << 2) != 0 && self.interlaced()
    }

    pub fn dot_divider(&self) -> u64 {
        if self.display_mode & (1 << 6) != 0 {
            7
        } else {
            match self.display_mode & 3 {
                0 => 10,
                1 => 8,
                2 => 5,
                _ => 4,
            }
        }
    }

    pub fn in_vblank(&self) -> bool {
        self.in_vblank
    }

    pub fn timer_info(&self) -> TimerGpuInfo {
        TimerGpuInfo { video_clock: self.video_clock, dot_divider: self.dot_divider(), in_vblank: self.in_vblank }
    }

    fn vblank_start_line(&self) -> u32 {
        self.v_end.min(self.lines).max(self.v_start.min(self.lines - 1) + 1)
    }

    /// Advances video timing to `now`. Returns true when a frame ended
    /// (vblank started).
    pub fn sync(&mut self, now: u64, irq: &mut Irq) -> bool {
        let elapsed = now.saturating_sub(self.last_sync);
        self.last_sync = now;
        self.pos += elapsed * self.video_clock;
        let mut frame_done = false;
        while self.pos >= self.line_len {
            self.pos -= self.line_len;
            self.line += 1;
            self.hblank_count += 1;
            if self.line >= self.lines {
                self.line = 0;
                if self.interlaced() {
                    self.field = !self.field;
                } else {
                    self.field = false;
                }
            }
            let vb_start = self.vblank_start_line();
            let vb_end = self.v_start.min(self.lines - 1);
            if self.line == vb_start {
                self.in_vblank = true;
                irq.raise(Interrupt::VBlank);
                self.latched = self.display_info();
                self.wide_vblank();
                self.frames += 1;
                frame_done = true;
            } else if self.line == vb_end {
                self.in_vblank = false;
            }
        }
        frame_done
    }

    /// CPU cycle of the next line boundary.
    pub fn next_event_cycle(&self, now: u64) -> u64 {
        let remaining = self.line_len - self.pos;
        now + remaining.div_ceil(self.video_clock).max(1)
    }

    fn odd_line_bit(&self) -> bool {
        if self.in_vblank {
            return false;
        }
        if self.vres480() {
            self.field
        } else {
            self.line & 1 != 0
        }
    }

    /// Lines of the currently displayed field are not drawn in 480i
    /// unless "draw to display area" is enabled.
    #[inline]
    fn skip_line(&self, y: i32) -> bool {
        self.vres480() && self.texpage & (1 << 10) == 0 && ((y & 1) != 0) == self.odd_line_bit()
    }

    // ------------------------------------------------------------------
    // Registers
    // ------------------------------------------------------------------

    pub fn status(&self) -> u32 {
        let mut s = self.texpage & 0x7FF;
        s |= (self.mask_set as u32) << 11;
        s |= (self.mask_check as u32) << 12;
        let field = if self.interlaced() { self.field } else { true };
        s |= (field as u32) << 13;
        s |= ((self.display_mode >> 7) & 1) << 14;
        s |= ((self.texpage >> 11) & 1) << 15;
        s |= ((self.display_mode >> 6) & 1) << 16;
        s |= (self.display_mode & 3) << 17;
        s |= ((self.display_mode >> 2) & 1) << 19;
        s |= ((self.display_mode >> 3) & 1) << 20;
        s |= ((self.display_mode >> 4) & 1) << 21;
        s |= ((self.display_mode >> 5) & 1) << 22;
        s |= (self.display_disabled as u32) << 23;
        s |= (self.irq_flag as u32) << 24;
        let idle = matches!(self.state, Gp0State::Command) && self.cmd.is_empty();
        let ready_cmd = idle;
        let ready_read = self.download.is_some();
        let ready_dma = idle || matches!(self.state, Gp0State::Upload { .. });
        s |= (ready_cmd as u32) << 26;
        s |= (ready_read as u32) << 27;
        s |= (ready_dma as u32) << 28;
        s |= self.dma_dir << 29;
        let req = match self.dma_dir {
            0 => false,
            1 => true,
            2 => ready_dma,
            _ => ready_read,
        };
        s |= (req as u32) << 25;
        s |= (self.odd_line_bit() as u32) << 31;
        s
    }

    pub fn read_data(&mut self) -> u32 {
        if let Some(mut d) = self.download {
            let mut v = 0u32;
            for i in 0..2 {
                let px = d.pos % d.w;
                let py = d.pos / d.w;
                let x = (d.x + px) as usize & (VRAM_W - 1);
                let y = (d.y + py) as usize & (VRAM_H - 1);
                v |= (self.vram[y * VRAM_W + x] as u32) << (16 * i);
                d.pos += 1;
                if d.pos >= d.w * d.h {
                    break;
                }
            }
            if d.pos >= d.w * d.h {
                self.download = None;
            } else {
                self.download = Some(d);
            }
            self.read_latch = v;
        }
        self.read_latch
    }

    pub fn gp1(&mut self, v: u32, _irq: &mut Irq) {
        let op = v >> 24;
        match op {
            0x00 => self.soft_reset(),
            0x01 => {
                self.state = Gp0State::Command;
                self.cmd.clear();
            }
            0x02 => self.irq_flag = false,
            0x03 => self.display_disabled = v & 1 != 0,
            0x04 => self.dma_dir = v & 3,
            0x05 => {
                let (x, y) = (v & 0x3FE, (v >> 10) & 0x1FF);
                if (x, y) != (self.display_x, self.display_y) {
                    self.wide_display_moved(x, y);
                    if let Some(t) = &mut self.trace {
                        // The display moving, in drawing order (GP1 0x05, logged as op 105).
                        let area = [self.draw_x1, self.draw_y1, self.draw_x2, self.draw_y2];
                        t.push(TracedPrim { addr: 0, op: 0x105, x0: x as i32, x1: x as i32, y0: y as i32, y1: y as i32, area, tex: 0, shift: None, ui: false });
                    }
                }
                self.display_x = x;
                self.display_y = y;
            }
            0x06 => {
                self.h_start = v & 0xFFF;
                self.h_end = (v >> 12) & 0xFFF;
            }
            0x07 => {
                self.v_start = v & 0x3FF;
                self.v_end = (v >> 10) & 0x3FF;
            }
            0x08 => {
                self.display_mode = (v & 0x3F) | (((v >> 6) & 1) << 6) | (((v >> 7) & 1) << 7);
                let pal = self.display_mode & (1 << 3) != 0;
                let std = if pal { VideoStandard::Pal } else { VideoStandard::Ntsc };
                if std != self.standard {
                    let mode = self.display_mode;
                    self.set_standard(std);
                    self.display_mode = mode;
                    if self.line >= self.lines {
                        self.line = 0;
                    }
                }
            }
            0x09 => self.tex_disable_allowed = v & 1 != 0,
            0x10..=0x1F => {
                self.read_latch = match v & 7 {
                    2 => self.e2 & 0xFFFFF,
                    3 => self.e3 & 0x7FFFF,
                    4 => self.e4 & 0x7FFFF,
                    5 => self.e5 & 0x3FFFFF,
                    7 => 2,
                    _ => self.read_latch,
                };
            }
            _ => log::debug!("unhandled GP1 {v:08x}"),
        }
    }

    // ------------------------------------------------------------------
    // GP0
    // ------------------------------------------------------------------

    fn command_length(op: u32) -> usize {
        match op {
            0x02 => 3,
            0x20..=0x3F => {
                let quad = op & 0x08 != 0;
                let shaded = op & 0x10 != 0;
                let textured = op & 0x04 != 0;
                let n = if quad { 4 } else { 3 };
                let per = 1 + textured as usize + shaded as usize;
                1 + n * per - shaded as usize
            }
            0x40..=0x5F => {
                if op & 0x08 != 0 {
                    // Polyline: first segment, rest streamed.
                    if op & 0x10 != 0 {
                        4
                    } else {
                        3
                    }
                } else if op & 0x10 != 0 {
                    4
                } else {
                    3
                }
            }
            0x60..=0x7F => {
                let textured = op & 0x04 != 0;
                let variable = (op >> 3) & 3 == 0;
                2 + textured as usize + variable as usize
            }
            0x80..=0x9F => 4,
            0xA0..=0xBF => 3,
            0xC0..=0xDF => 3,
            _ => 1,
        }
    }

    pub fn gp0(&mut self, v: u32) {
        match self.state {
            Gp0State::Upload { x, y, w, h, pos } => {
                self.upload_pixels(v, x, y, w, h, pos);
                return;
            }
            Gp0State::Polyline { shaded } => {
                self.polyline_word(v, shaded);
                return;
            }
            Gp0State::Command => {}
        }
        if self.cmd.is_empty() {
            let op = v >> 24;
            self.cmd_len = Self::command_length(op);
        }
        self.cmd.push(v);
        if self.cmd.len() >= self.cmd_len {
            self.execute();
        }
    }

    fn execute(&mut self) {
        let op = self.cmd[0] >> 24;
        match op {
            0x00 | 0x03..=0x1E | 0xE0 | 0xE7..=0xFF => {}
            0x01 => {} // clear texture cache
            0x02 => {
                self.fill_rect();
                if self.replace.is_some() {
                    self.shadow_draw(|g| g.fill_rect());
                    let (x, y, w, h) = (self.cmd[1] & 0x3F0, (self.cmd[1] >> 16) & 0x1FF, ((self.cmd[2] & 0x3FF) + 0xF) & !0xF, (self.cmd[2] >> 16) & 0x1FF);
                    self.replace_written(x, y, w, h);
                }
            }
            0x1F => self.irq_flag = true,
            0x20..=0x3F => {
                self.draw_polygon_cmd();
                self.shadow_draw(|g| g.draw_polygon_cmd());
            }
            0x40..=0x5F => {
                let shaded = op & 0x10 != 0;
                if op & 0x08 != 0 {
                    // Polyline: draw the first segment, then stream.
                    self.draw_line_cmd();
                    self.shadow_draw(|g| g.draw_line_cmd());
                    self.state = Gp0State::Polyline { shaded };
                    // Keep the last vertex (and colour) for the next segment.
                    let last_color = if shaded { self.cmd[2] } else { self.cmd[0] };
                    let last_vtx = *self.cmd.last().unwrap();
                    self.cmd.clear();
                    self.cmd.push(self.cmd_header_op_color(op, last_color));
                    self.cmd.push(last_vtx);
                    return;
                }
                self.draw_line_cmd();
                self.shadow_draw(|g| g.draw_line_cmd());
            }
            0x60..=0x7F => {
                self.draw_rect_cmd();
                self.shadow_draw(|g| g.draw_rect_cmd());
            }
            0x80..=0x9F => {
                self.copy_vram();
                if self.replace.is_some() {
                    self.shadow_draw(|g| g.copy_vram());
                    let (sx, sy, dx, dy) = (self.cmd[1] & 0x3FF, (self.cmd[1] >> 16) & 0x1FF, self.cmd[2] & 0x3FF, (self.cmd[2] >> 16) & 0x1FF);
                    let w = ((self.cmd[3] & 0xFFFF).wrapping_sub(1) & 0x3FF) + 1;
                    let h = (((self.cmd[3] >> 16) & 0xFFFF).wrapping_sub(1) & 0x1FF) + 1;
                    if (sx, sy) != (dx, dy) {
                        self.replace_copied([sx, sy, w, h], [dx, dy, w, h]);
                    }
                }
            }
            0xA0..=0xBF => {
                let x = self.cmd[1] & 0x3FF;
                let y = (self.cmd[1] >> 16) & 0x1FF;
                let w = ((self.cmd[2] & 0xFFFF).wrapping_sub(1) & 0x3FF) + 1;
                let h = (((self.cmd[2] >> 16) & 0xFFFF).wrapping_sub(1) & 0x1FF) + 1;
                self.wide_write(x, y, w, h);
                if let Some(t) = &mut self.trace {
                    // Uploads too (logged as op a0): dest box.
                    let area = [self.draw_x1, self.draw_y1, self.draw_x2, self.draw_y2];
                    t.push(TracedPrim { addr: self.packet_addr, op: 0xA0, x0: x as i32, x1: (x + w) as i32 - 1, y0: y as i32, y1: (y + h) as i32 - 1, area, tex: 0, shift: None, ui: false });
                }
                self.state = Gp0State::Upload { x, y, w, h, pos: 0 };
            }
            0xC0..=0xDF => {
                let x = self.cmd[1] & 0x3FF;
                let y = (self.cmd[1] >> 16) & 0x1FF;
                let w = ((self.cmd[2] & 0xFFFF).wrapping_sub(1) & 0x3FF) + 1;
                let h = (((self.cmd[2] >> 16) & 0xFFFF).wrapping_sub(1) & 0x1FF) + 1;
                self.download = Some(Download { x, y, w, h, pos: 0 });
            }
            0xE1..=0xE6 => self.gp0_env(self.cmd[0]),
            _ => {}
        }
        self.cmd.clear();
    }

    fn cmd_header_op_color(&self, op: u32, color: u32) -> u32 {
        (op << 24) | (color & 0xFF_FFFF)
    }

    fn polyline_word(&mut self, v: u32, shaded: bool) {
        if v & 0xF000_F000 == 0x5000_5000 {
            self.state = Gp0State::Command;
            self.cmd.clear();
            return;
        }
        // cmd holds [op|color0, v0]; collect [color1,] v1
        self.cmd.push(v);
        let need = if shaded { 4 } else { 3 };
        if self.cmd.len() >= need {
            let op = self.cmd[0] >> 24;
            if shaded {
                // cmd = [c0, v0, c1, v1]
                let c0 = self.cmd[0] & 0xFF_FFFF;
                let p0 = self.cmd[1];
                let c1 = self.cmd[2] & 0xFF_FFFF;
                let p1 = self.cmd[3];
                self.draw_line(p0, p1, c0, c1, true, op & 0x02 != 0);
                self.shadow_draw(|g| g.draw_line(p0, p1, c0, c1, true, op & 0x02 != 0));
                self.cmd.clear();
                self.cmd.push((op << 24) | c1);
                self.cmd.push(p1);
            } else {
                let c0 = self.cmd[0] & 0xFF_FFFF;
                let p0 = self.cmd[1];
                let p1 = self.cmd[2];
                self.draw_line(p0, p1, c0, c0, false, op & 0x02 != 0);
                self.shadow_draw(|g| g.draw_line(p0, p1, c0, c0, false, op & 0x02 != 0));
                self.cmd.clear();
                self.cmd.push((op << 24) | c0);
                self.cmd.push(p1);
            }
        }
    }

    fn gp0_env(&mut self, v: u32) {
        match v >> 24 {
            0xE1 => {
                self.texpage = (self.texpage & !0x87FF) | (v & 0x7FF);
                if self.tex_disable_allowed {
                    self.texpage = (self.texpage & !(1 << 11)) | (v & (1 << 11));
                }
                self.rect_flip_x = v & (1 << 12) != 0;
                self.rect_flip_y = v & (1 << 13) != 0;
            }
            0xE2 => {
                self.tex_window = v & 0xFFFFF;
                self.e2 = v;
            }
            0xE3 => {
                self.draw_x1 = (v & 0x3FF) as i32;
                self.draw_y1 = ((v >> 10) & 0x1FF) as i32;
                self.e3 = v;
            }
            0xE4 => {
                self.draw_x2 = (v & 0x3FF) as i32;
                self.draw_y2 = ((v >> 10) & 0x1FF) as i32;
                self.e4 = v;
            }
            0xE5 => {
                self.off_x = sign_extend_11(v & 0x7FF);
                self.off_y = sign_extend_11((v >> 11) & 0x7FF);
                self.e5 = v;
            }
            0xE6 => {
                self.mask_set = v & 1 != 0;
                self.mask_check = v & 2 != 0;
            }
            _ => {}
        }
    }

    fn upload_pixels(&mut self, v: u32, x: u32, y: u32, w: u32, h: u32, mut pos: u32) {
        let total = w * h;
        for i in 0..2 {
            if pos >= total {
                break;
            }
            let px = (x + pos % w) as usize & (VRAM_W - 1);
            let py = (y + pos / w) as usize & (VRAM_H - 1);
            let pix = (v >> (16 * i)) as u16;
            let idx = py * VRAM_W + px;
            let wrote = !(self.mask_check && self.vram[idx] & 0x8000 != 0);
            if wrote {
                self.vram[idx] = pix | ((self.mask_set as u16) << 15);
            }
            self.replace_word(idx, wrote);
            pos += 1;
        }
        self.state = if pos >= total {
            self.wide_written(x, y, w, h, None);
            self.replace_uploaded(x, y, w, h);
            Gp0State::Command
        } else {
            Gp0State::Upload { x, y, w, h, pos }
        };
    }

    fn fill_rect(&mut self) {
        let c = self.cmd[0];
        let color = rgb24_to_15(c);
        let x0 = self.cmd[1] & 0x3F0;
        let y0 = (self.cmd[1] >> 16) & 0x1FF;
        let w = ((self.cmd[2] & 0x3FF) + 0xF) & !0xF;
        let h = (self.cmd[2] >> 16) & 0x1FF;
        for dy in 0..h {
            let y = ((y0 + dy) & 0x1FF) as i32;
            if self.skip_line(y) {
                continue;
            }
            for dx in 0..w {
                let x = ((x0 + dx) & 0x3FF) as usize;
                self.vram[y as usize * VRAM_W + x] = color;
            }
        }
        self.wide_fill(x0, y0, w, h, color);
    }

    fn copy_vram(&mut self) {
        let sx = self.cmd[1] & 0x3FF;
        let sy = (self.cmd[1] >> 16) & 0x1FF;
        let dx = self.cmd[2] & 0x3FF;
        let dy = (self.cmd[2] >> 16) & 0x1FF;
        let w = ((self.cmd[3] & 0xFFFF).wrapping_sub(1) & 0x3FF) + 1;
        let h = (((self.cmd[3] >> 16) & 0xFFFF).wrapping_sub(1) & 0x1FF) + 1;
        // A copy onto itself changes no picture (Digimon World 1 copies a
        // column onto itself every frame).
        let moves = (sx, sy) != (dx, dy);
        if moves {
            self.wide_write(dx, dy, w, h);
        }
        let mut line = vec![0u16; w as usize];
        for y in 0..h {
            let srow = ((sy + y) & 0x1FF) as usize * VRAM_W;
            for x in 0..w {
                line[x as usize] = self.vram[srow + ((sx + x) & 0x3FF) as usize];
            }
            let drow = ((dy + y) & 0x1FF) as usize * VRAM_W;
            for x in 0..w {
                let idx = drow + ((dx + x) & 0x3FF) as usize;
                if self.mask_check && self.vram[idx] & 0x8000 != 0 {
                    continue;
                }
                self.vram[idx] = line[x as usize] | ((self.mask_set as u16) << 15);
            }
        }
        if moves {
            self.wide_written(dx, dy, w, h, Some((sx, sy)));
        }
        if let Some(t) = &mut self.trace {
            // Copies too: dest box, source in `tex`.
            let area = [self.draw_x1, self.draw_y1, self.draw_x2, self.draw_y2];
            let (x0, y0) = (dx as i32, dy as i32);
            t.push(TracedPrim { addr: self.packet_addr, op: 0x80, x0, x1: x0 + w as i32 - 1, y0, y1: y0 + h as i32 - 1, area, tex: sy << 16 | sx, shift: None, ui: false });
        }
    }

    // ------------------------------------------------------------------
    // Display output
    // ------------------------------------------------------------------

    pub fn display_info(&self) -> DisplayInfo {
        let div = self.dot_divider() as u32;
        let hw = self.h_end.saturating_sub(self.h_start);
        let mut width = ((hw / div) + 2) & !3;
        let hres = match (self.display_mode >> 6) & 1 {
            1 => 368,
            _ => [256, 320, 512, 640][(self.display_mode & 3) as usize],
        };
        if width == 0 || width > hres {
            width = hres;
        }
        let mut height = self.v_end.saturating_sub(self.v_start).min(if self.is_pal_mode() { 288 } else { 240 });
        if height == 0 {
            height = if self.is_pal_mode() { 256 } else { 240 };
        }
        if self.vres480() {
            height *= 2;
        }
        DisplayInfo {
            x: self.display_x,
            y: self.display_y,
            width,
            height,
            bpp24: self.display_mode & (1 << 4) != 0,
            interlaced: self.vres480(),
            enabled: !self.display_disabled,
            pal: self.is_pal_mode(),
        }
    }

    /// Renders the latched display area as 0xAARRGGBB pixels. With
    /// widescreen on, the picture is wider by the side strips (black where
    /// there is nothing to show).
    pub fn render_display(&self, out: &mut Vec<u32>) -> (u32, u32) {
        let d = self.latched;
        let m = self.widescreen().map_or(0, |(num, den)| wide::margin(d.width, num, den));
        let full = d.width + 2 * m;
        out.clear();
        out.resize((full * d.height) as usize, 0xFF00_0000);
        if !d.enabled {
            return (full, d.height);
        }
        let sides = if m > 0 && !d.bpp24 { self.wide_row(d.x, d.y, d.width, m) } else { None };
        let vram = self.shown_vram();
        for row in 0..d.height {
            let vy = ((d.y + row) & 0x1FF) as usize;
            let line = &vram[vy * VRAM_W..vy * VRAM_W + VRAM_W];
            let o = &mut out[(row * full) as usize..((row + 1) * full) as usize];
            if let Some((whole, f)) = &sides {
                let cl = f(row);
                if *whole && cl.len() == o.len() {
                    // Widescreen UI: the whole row is the canvas's.
                    for (px, &c) in o.iter_mut().zip(cl) {
                        *px = rgb15_to_argb(c);
                    }
                    continue;
                }
                let (mm, w) = (m as usize, d.width as usize);
                for (px, &c) in o[..mm].iter_mut().zip(cl.get(..mm).unwrap_or(&[])) {
                    *px = rgb15_to_argb(c);
                }
                for (px, &c) in o[mm + w..].iter_mut().zip(cl.get(mm + w..).unwrap_or(&[])) {
                    *px = rgb15_to_argb(c);
                }
            }
            let o = &mut o[m as usize..(m + d.width) as usize];
            if d.bpp24 {
                let base = (d.x as usize) * 2;
                for (col, px) in o.iter_mut().enumerate() {
                    let b0 = base + col * 3;
                    let byte = |i: usize| {
                        let w = line[(i / 2) & (VRAM_W - 1)];
                        if i & 1 == 0 {
                            (w & 0xFF) as u32
                        } else {
                            (w >> 8) as u32
                        }
                    };
                    let (r, g, b) = (byte(b0), byte(b0 + 1), byte(b0 + 2));
                    *px = 0xFF00_0000 | (r << 16) | (g << 8) | b;
                }
            } else {
                for (col, px) in o.iter_mut().enumerate() {
                    let c = line[(d.x as usize + col) & (VRAM_W - 1)];
                    *px = rgb15_to_argb(c);
                }
            }
        }
        (full, d.height)
    }
}

#[inline]
pub fn sign_extend_11(v: u32) -> i32 {
    ((v << 21) as i32) >> 21
}

#[inline]
pub fn rgb24_to_15(c: u32) -> u16 {
    let r = (c >> 3) & 0x1F;
    let g = (c >> 11) & 0x1F;
    let b = (c >> 19) & 0x1F;
    (r | (g << 5) | (b << 10)) as u16
}

#[inline]
pub fn rgb15_to_argb(c: u16) -> u32 {
    let r = (c & 0x1F) as u32;
    let g = ((c >> 5) & 0x1F) as u32;
    let b = ((c >> 10) & 0x1F) as u32;
    // Expand 5-bit to 8-bit the way a DAC would (replicate high bits).
    let x = |v: u32| (v << 3) | (v >> 2);
    0xFF00_0000 | (x(r) << 16) | (x(g) << 8) | x(b)
}

impl crate::state::Field for Gp0State {
    fn sync(&mut self, s: &mut crate::state::Sync) {
        let (mut tag, mut r) = match *self {
            Gp0State::Command => (0u8, [0u32; 5]),
            Gp0State::Upload { x, y, w, h, pos } => (1, [x, y, w, h, pos]),
            Gp0State::Polyline { shaded } => (2, [shaded as u32, 0, 0, 0, 0]),
        };
        tag.sync(s);
        r.sync(s);
        if s.loading() {
            *self = match tag {
                1 => Gp0State::Upload { x: r[0], y: r[1], w: r[2], h: r[3], pos: r[4] },
                2 => Gp0State::Polyline { shaded: r[0] != 0 },
                _ => Gp0State::Command,
            };
        }
    }
}

impl crate::state::Field for Download {
    fn sync(&mut self, s: &mut crate::state::Sync) {
        crate::sync_fields!(self, s; x, y, w, h, pos);
    }
}

impl crate::state::Field for DisplayInfo {
    fn sync(&mut self, s: &mut crate::state::Sync) {
        crate::sync_fields!(self, s; x, y, width, height, bpp24, interlaced, enabled, pal);
    }
}

impl crate::state::Field for Gpu {
    fn sync(&mut self, s: &mut crate::state::Sync) {
        crate::sync_fields!(
            self, s; standard, vram, state, cmd, cmd_len, download, read_latch, texpage, tex_window, draw_x1, draw_y1, draw_x2, draw_y2, off_x,
            off_y, mask_set, mask_check, rect_flip_x, rect_flip_y, tex_disable_allowed, e2, e3, e4, e5, display_x, display_y, h_start, h_end,
            v_start, v_end, display_mode, display_disabled, dma_dir, irq_flag, video_clock, line_len, lines, pos, last_sync, line, field,
            in_vblank, hblank_count, frames, latched
        );
    }
}
