//! The launcher's look. Everything is drawn here by the program: no image
//! or font is taken from the games.
//!
//! * Panels, lists and their lettering follow Digimon World 3's menus: deep
//!   navy boxes with a double periwinkle line and one large round corner, a
//!   light squarish typeface, orange figures, a white ▶ for the choice.
//! * The page behind them follows Digimon World 2's title screen: columns of
//!   binary digits and drifting program text on near black.
//! * Headings are lettered like the Digimon logo: block capitals in a
//!   yellow-to-orange blend with a blue edge.
//! * The Digi-Beetle (copper, blue band, teal arms) rides the progress bars
//!   and sits beside the name.
//!
//! The two typefaces come from `fontgen.rs`.

use crate::fontgen;
use eframe::egui::{self, epaint, Color32, CornerRadius, FontFamily, FontId, Mesh, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};
use std::sync::Arc;

/// Orange of the logo's letters, DW3's figures and the Digi-Beetle's shell.
pub(crate) const ACCENT: Color32 = Color32::from_rgb(255, 156, 32);
/// A fill for chosen rows and second-rank buttons.
pub(crate) const ACCENT_DIM: Color32 = Color32::from_rgb(150, 76, 14);
/// The Digi-Beetle's band; links and notes.
pub(crate) const BLUE: Color32 = Color32::from_rgb(84, 158, 255);
/// DW3's panels.
pub(crate) const CARD_BG: Color32 = Color32::from_rgb(11, 12, 58);
pub(crate) const CARD_HOVER: Color32 = Color32::from_rgb(18, 20, 82);
/// The bars along the top and bottom.
pub(crate) const PANEL_BG: Color32 = Color32::from_rgb(7, 7, 40);
/// The page, behind the backdrop's digits.
pub(crate) const PAGE_BG: Color32 = Color32::from_rgb(6, 4, 22);
/// Over the backdrop on the pages that are mostly text, to quieten it.
pub(crate) const PAGE_VEIL: Color32 = Color32::from_rgba_premultiplied(5, 4, 20, 214);
/// A box inside a panel (lists, notes).
pub(crate) const INSET_BG: Color32 = Color32::from_rgb(5, 5, 32);
/// The periwinkle of DW3's panel lines, and a quieter one.
pub(crate) const LINE: Color32 = Color32::from_rgb(98, 110, 232);
pub(crate) const LINE_DIM: Color32 = Color32::from_rgb(50, 56, 150);
pub(crate) const OK: Color32 = Color32::from_rgb(98, 216, 132);
pub(crate) const WARN: Color32 = Color32::from_rgb(246, 198, 74);
pub(crate) const BAD: Color32 = Color32::from_rgb(242, 96, 96);
pub(crate) const MUTED: Color32 = Color32::from_rgb(150, 158, 208);
pub(crate) const TEXT: Color32 = Color32::from_rgb(226, 230, 252);

/// The heavier weight of the menu typeface.
pub(crate) fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// The block capitals of headings.
fn logo() -> FontFamily {
    FontFamily::Name("logo".into())
}

/// Fonts, colours and spacing for the whole launcher.
pub(crate) fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, face) in [("menu", fontgen::menu_face(1.05)), ("menu-bold", fontgen::menu_face(1.75)), ("logo", fontgen::logo_face(0.78))] {
        fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(fontgen::ttf(&face))));
    }
    // egui's own fonts stay behind ours, for symbols and other alphabets.
    let rest = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let with = |first: &[&str]| first.iter().map(|s| s.to_string()).chain(rest.iter().cloned()).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Proportional, with(&["menu"]));
    fonts.families.insert(bold(), with(&["menu-bold"]));
    fonts.families.insert(logo(), with(&["logo", "menu-bold"]));
    ctx.set_fonts(fonts);

    // Always dark. egui otherwise follows the system theme, and with a light
    // Windows/macOS theme it drew dark text and light buttons on our dark
    // panels.
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut v = egui::Visuals::dark();
    v.panel_fill = PANEL_BG;
    v.window_fill = CARD_BG;
    v.window_stroke = Stroke::new(1.5_f32, LINE);
    v.window_corner_radius = CornerRadius { nw: 12, ne: 3, sw: 3, se: 3 };
    v.menu_corner_radius = CornerRadius::same(3);
    v.window_shadow = epaint::Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(150) };
    v.popup_shadow = epaint::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(140) };
    v.extreme_bg_color = INSET_BG;
    v.faint_bg_color = Color32::from_rgb(14, 15, 66);
    v.code_bg_color = INSET_BG;
    v.hyperlink_color = BLUE;
    v.warn_fg_color = WARN;
    v.error_fg_color = BAD;
    v.selection.bg_fill = Color32::from_rgb(58, 68, 190);
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.slider_trailing_fill = true;
    let w = &mut v.widgets;
    let radius = CornerRadius::same(3);
    w.noninteractive.bg_fill = CARD_BG;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE_DIM);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    w.noninteractive.corner_radius = radius;
    w.inactive.bg_fill = Color32::from_rgb(22, 24, 96);
    w.inactive.weak_bg_fill = Color32::from_rgb(22, 24, 96);
    w.inactive.bg_stroke = Stroke::new(1.0_f32, LINE_DIM);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    w.inactive.corner_radius = radius;
    w.hovered.bg_fill = Color32::from_rgb(36, 40, 132);
    w.hovered.weak_bg_fill = Color32::from_rgb(36, 40, 132);
    w.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(150, 160, 255));
    w.hovered.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
    w.hovered.corner_radius = radius;
    w.hovered.expansion = 0.0;
    w.active.bg_fill = Color32::from_rgb(52, 58, 170);
    w.active.weak_bg_fill = Color32::from_rgb(52, 58, 170);
    w.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    w.active.fg_stroke = Stroke::new(2.0_f32, Color32::WHITE);
    w.active.corner_radius = radius;
    w.active.expansion = 0.0;
    w.open.bg_fill = Color32::from_rgb(30, 34, 116);
    w.open.weak_bg_fill = Color32::from_rgb(30, 34, 116);
    w.open.bg_stroke = Stroke::new(1.0_f32, LINE);
    w.open.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    w.open.corner_radius = radius;
    ctx.set_visuals_of(egui::Theme::Light, v.clone());
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.all_styles_mut(|s| {
        s.spacing.button_padding = Vec2::new(10.0, 5.0);
        s.spacing.item_spacing = Vec2::new(8.0, 7.0);
        s.spacing.window_margin = egui::Margin::same(12);
        // The menu face is lighter and narrower than egui's own, so it is
        // set a little larger.
        for (style, size, family) in [
            (egui::TextStyle::Body, 14.5, FontFamily::Proportional),
            (egui::TextStyle::Button, 14.5, FontFamily::Proportional),
            (egui::TextStyle::Small, 11.5, FontFamily::Proportional),
            (egui::TextStyle::Heading, 20.0, bold()),
            (egui::TextStyle::Monospace, 13.0, FontFamily::Monospace),
        ] {
            s.text_styles.insert(style, FontId::new(size, family));
        }
    });
}

fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

// ----------------------------------------------------------------------
// Lettering in the manner of the logo
// ----------------------------------------------------------------------

/// How a line of block capitals is coloured.
#[derive(Clone, Copy)]
pub(crate) struct Lettering {
    top: Color32,
    bottom: Color32,
    /// The line around the letters, and a second one around that.
    edge: (Color32, f32),
    outer: (Color32, f32),
    /// Lean to the right, as a share of the height.
    lean: f32,
}

/// The logo's own colours: yellow to orange, edged blue.
pub(crate) const LOGO: Lettering = Lettering {
    top: Color32::from_rgb(255, 232, 96),
    bottom: Color32::from_rgb(246, 132, 22),
    edge: (Color32::from_rgb(30, 92, 214), 1.6),
    outer: (Color32::from_rgb(6, 12, 70), 1.4),
    lean: 0.12,
};
/// White to ice blue, as under the logo on Digimon World 2's title screen.
pub(crate) const ICE: Lettering = Lettering {
    top: Color32::WHITE,
    bottom: Color32::from_rgb(92, 196, 246),
    edge: (Color32::from_rgb(22, 70, 190), 1.4),
    outer: (Color32::from_rgb(6, 12, 70), 1.2),
    lean: 0.14,
};
/// DW3's figures: orange with a thin dark edge.
pub(crate) const FIGURES: Lettering = Lettering {
    top: Color32::from_rgb(255, 214, 84),
    bottom: Color32::from_rgb(240, 128, 20),
    edge: (Color32::from_rgb(70, 28, 0), 1.0),
    outer: (Color32::TRANSPARENT, 0.0),
    lean: 0.0,
};

impl Lettering {
    /// The widths of the two lines around letters of `size` (the constants
    /// give them for letters 26 high).
    fn lines(&self, size: f32) -> (f32, f32) {
        let k = (size / 26.0).clamp(0.55, 1.6);
        (self.edge.1 * k, self.outer.1 * k)
    }

    fn pad(&self, size: f32) -> f32 {
        let (edge, outer) = self.lines(size);
        edge + outer
    }

    /// The space `text` takes at `size`.
    pub(crate) fn size(&self, p: &Painter, text: &str, size: f32) -> Vec2 {
        let g = p.layout_no_wrap(text.to_string(), FontId::new(size, logo()), Color32::WHITE);
        g.size() + Vec2::new(self.pad(size) * 2.0 + size * self.lean, self.pad(size) * 2.0)
    }

    /// Draws `text` with its top left corner at `pos`.
    pub(crate) fn paint(&self, p: &Painter, pos: Pos2, text: &str, size: f32) {
        let galley = p.layout_no_wrap(text.to_string(), FontId::new(size, logo()), Color32::WHITE);
        // On whole pixels, so the letters stay as sharp as other text.
        let ppp = p.pixels_per_point();
        let (edge, outer) = self.lines(size);
        let pos = pos + Vec2::splat(edge + outer) + Vec2::new(size * self.lean / 2.0, 0.0);
        let pos = Pos2::new((pos.x * ppp).round() / ppp, (pos.y * ppp).round() / ppp);
        for row in &galley.rows {
            let mesh = glyphs(p, &row.visuals.mesh);
            let (top, h) = (row.rect.top(), row.rect.height().max(1.0));
            // The capitals' own span within the line (see fontgen's grid).
            let (cap_top, cap_h) = (top + h * 0.15, h * 0.625);
            let place = |offset: Vec2, flat: Option<Color32>| {
                let mut m = mesh.clone();
                for v in &mut m.vertices {
                    let t = (v.pos.y - cap_top) / cap_h;
                    v.color = flat.unwrap_or_else(|| blend(self.top, self.bottom, t));
                    v.pos.x += (0.5 - t) * cap_h * self.lean;
                    v.pos += pos.to_vec2() + offset;
                }
                Shape::mesh(m)
            };
            let ring = |r: f32, n: usize, c: Color32, out: &mut Vec<Shape>| {
                for k in 0..n {
                    let a = k as f32 / n as f32 * std::f32::consts::TAU;
                    out.push(place(Vec2::new(a.cos(), a.sin()) * r, Some(c)));
                }
            };
            let mut shapes = Vec::new();
            if outer > 0.0 {
                shapes.push(place(Vec2::new(1.0, 2.0) * (size / 22.0), Some(Color32::from_black_alpha(130))));
                ring(edge + outer, 16, self.outer.0, &mut shapes);
            }
            if edge > 0.0 {
                ring(edge, 12, self.edge.0, &mut shapes);
            }
            shapes.push(place(Vec2::ZERO, None));
            p.extend(shapes);
        }
    }

    /// `text` as a widget.
    pub(crate) fn label(&self, ui: &mut Ui, text: &str, size: f32) -> Response {
        let (rect, resp) = ui.allocate_exact_size(self.size(ui.painter(), text, size), Sense::hover());
        if ui.is_rect_visible(rect) {
            self.paint(ui.painter(), rect.min, text, size);
        }
        resp
    }
}

// ----------------------------------------------------------------------
// Panels
// ----------------------------------------------------------------------

/// The corners of a DW3 box: one large, three small.
pub(crate) const BOX: CornerRadius = CornerRadius { nw: 14, ne: 3, sw: 3, se: 3 };

fn box_shapes(rect: Rect, fill: Color32, line: Color32) -> Shape {
    let inner = CornerRadius { nw: 10, ne: 1, sw: 1, se: 1 };
    Shape::Vec(vec![
        Shape::Rect(epaint::RectShape::new(rect, BOX, fill, Stroke::new(1.5_f32, line), StrokeKind::Inside)),
        Shape::Rect(epaint::RectShape::stroke(rect.shrink(4.0), inner, Stroke::new(1.0_f32, blend(line, fill, 0.55)), StrokeKind::Inside)),
    ])
}

/// A DW3 box to draw behind something already laid out.
pub(crate) fn boxed(rect: Rect) -> Shape {
    box_shapes(rect, CARD_BG, LINE)
}

/// A DW3 box around `add`: navy, a double line, the large corner top left.
pub(crate) fn panel<R>(ui: &mut Ui, margin: f32, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    panel_with(ui, margin, CARD_BG, LINE, add)
}

pub(crate) fn panel_with<R>(ui: &mut Ui, margin: f32, fill: Color32, line: Color32, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let bg = ui.painter().add(Shape::Noop);
    let r = egui::Frame::default().inner_margin(margin).show(ui, add);
    ui.painter().set(bg, box_shapes(r.response.rect, fill, line));
    r
}

/// A plain frame with a box's corners, for the rows of long lists (a single
/// line, so many of them stay quiet).
pub(crate) fn row_frame(fill: Color32, stroke: Stroke) -> egui::Frame {
    let stroke = if stroke == Stroke::NONE { Stroke::new(1.0_f32, LINE_DIM) } else { stroke };
    egui::Frame::default().fill(fill).stroke(stroke).corner_radius(CornerRadius { nw: 10, ne: 2, sw: 2, se: 2 }).inner_margin(10.0)
}

/// A box inside a panel.
pub(crate) fn inset_frame() -> egui::Frame {
    egui::Frame::default().fill(INSET_BG).stroke(Stroke::new(1.0_f32, LINE_DIM)).corner_radius(3.0).inner_margin(8.0)
}

/// The double line under the top bar and over the bottom one.
pub(crate) fn bar_line(p: &Painter, rect: Rect, at_bottom: bool) {
    let y = if at_bottom { rect.bottom() } else { rect.top() };
    let d = if at_bottom { -1.0 } else { 1.0 };
    p.hline(rect.x_range(), y + d * 0.75, Stroke::new(1.5_f32, LINE));
    p.hline(rect.x_range(), y + d * 4.0, Stroke::new(1.0_f32, LINE_DIM));
}

/// A heading inside a panel: orange capitals and a ruled line with DW3's
/// slanted tab at its end.
pub(crate) fn heading(ui: &mut Ui, text: &str) {
    let r = FIGURES.label(ui, text, 17.0);
    let y = r.rect.bottom() + 1.0;
    let (x0, x1) = (r.rect.left(), ui.max_rect().right());
    let p = ui.painter();
    let tab = r.rect.width() + 10.0;
    p.add(Shape::convex_polygon(
        vec![Pos2::new(x0, y), Pos2::new(x0 + tab, y), Pos2::new(x0 + tab + 5.0, y + 3.0), Pos2::new(x0, y + 3.0)],
        LINE,
        Stroke::NONE,
    ));
    p.hline(x0..=x1, y + 2.5, Stroke::new(1.0_f32, LINE_DIM));
    ui.add_space(6.0);
}

// ----------------------------------------------------------------------
// Buttons, tabs, bars
// ----------------------------------------------------------------------

/// A box with its corners cut, as the logo's letters are.
fn cut_box(rect: Rect, c: f32) -> Vec<Pos2> {
    let (l, t, r, b) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    vec![Pos2::new(l + c, t), Pos2::new(r - c, t), Pos2::new(r, t + c), Pos2::new(r, b - c), Pos2::new(r - c, b), Pos2::new(l + c, b), Pos2::new(l, b - c), Pos2::new(l, t + c)]
}

/// A shape filled with a blend from `top` to `bottom`.
fn blended(points: &[Pos2], top: Color32, bottom: Color32) -> Shape {
    let (y0, y1) = points.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
    let mut m = Mesh::default();
    for p in points {
        m.colored_vertex(*p, blend(top, bottom, (p.y - y0) / (y1 - y0).max(1.0)));
    }
    for i in 1..points.len() as u32 - 1 {
        m.add_triangle(0, i, i + 1);
    }
    Shape::mesh(m)
}

/// The main button of a page (Play, Install): the logo's orange with its
/// blue edge, dark lettering.
pub(crate) fn primary_button(ui: &mut Ui, text: &str, font_size: f32, min: Vec2) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::new(font_size, bold()), Color32::WHITE);
    let pad = ui.spacing().button_padding;
    let size = Vec2::new((galley.size().x + pad.x * 2.0 + 8.0).max(min.x), (galley.size().y + pad.y * 2.0).max(min.y));
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let on = ui.is_enabled();
        let (top, bottom, ink) = if !on {
            (Color32::from_rgb(70, 72, 110), Color32::from_rgb(48, 50, 86), Color32::from_rgb(140, 144, 180))
        } else if resp.is_pointer_button_down_on() {
            (Color32::from_rgb(240, 150, 30), Color32::from_rgb(214, 104, 14), Color32::from_rgb(40, 14, 0))
        } else if resp.hovered() {
            (Color32::from_rgb(255, 244, 150), Color32::from_rgb(255, 158, 40), Color32::from_rgb(40, 14, 0))
        } else {
            (Color32::from_rgb(255, 226, 92), Color32::from_rgb(246, 136, 24), Color32::from_rgb(40, 14, 0))
        };
        let shape = cut_box(rect.shrink(1.0), 5.0);
        p.add(blended(&shape, top, bottom));
        p.add(Shape::closed_line(shape, Stroke::new(1.5_f32, if on { Color32::from_rgb(30, 92, 214) } else { LINE_DIM })));
        p.galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, ink);
    }
    if ui.is_enabled() { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// A choice in a row of tabs, as DW3 lists its menu: capitals, a white ▶ by
/// the chosen one and an orange line under it.
pub(crate) fn tab(ui: &mut Ui, label: &str, chosen: bool, font_size: f32) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_uppercase(), FontId::new(font_size, bold()), Color32::WHITE);
    let arrow = font_size * 0.62;
    let size = Vec2::new(arrow + 6.0 + galley.size().x + 10.0, galley.size().y + 12.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let ink = if chosen || resp.hovered() { Color32::WHITE } else { MUTED };
        let (x, cy) = (rect.left() + 3.0, rect.center().y);
        if chosen || resp.hovered() {
            let c = if chosen { Color32::WHITE } else { LINE };
            p.add(Shape::convex_polygon(vec![Pos2::new(x, cy - arrow * 0.6), Pos2::new(x + arrow, cy), Pos2::new(x, cy + arrow * 0.6)], c, Stroke::NONE));
        }
        let at = Pos2::new(x + arrow + 6.0, cy - galley.size().y / 2.0);
        let w = galley.size().x;
        p.galley_with_override_text_color(at, galley, ink);
        let y = rect.bottom() - 2.0;
        p.hline(at.x..=at.x + w, y, if chosen { Stroke::new(2.0_f32, ACCENT) } else { Stroke::new(1.0_f32, LINE_DIM) });
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A progress bar with the Digi-Beetle driving along the top of it. `text`
/// is drawn in the bar's middle.
pub(crate) fn progress(ui: &mut Ui, fraction: f32, width: f32, text: Option<String>) -> Response {
    let h = 20.0;
    let beetle_h = 19.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, h + beetle_h), Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let f = fraction.clamp(0.0, 1.0);
        let track = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - h), rect.max);
        p.rect(track, 3.0, INSET_BG, Stroke::new(1.0_f32, LINE_DIM), StrokeKind::Inside);
        let beetle_w = beetle_h * 1.9;
        let x = track.left() + beetle_w / 2.0 + (track.width() - beetle_w) * f;
        if f > 0.0 {
            let fill = Rect::from_min_max(track.min + Vec2::splat(2.0), Pos2::new(x, track.bottom() - 2.0));
            p.add(blended(&[fill.left_top(), fill.right_top(), fill.right_bottom(), fill.left_bottom()], LOGO.top, LOGO.bottom));
        }
        if let Some(t) = text {
            let font = FontId::new(13.0, bold());
            let c = track.center();
            p.text(c + Vec2::new(1.0, 1.0), egui::Align2::CENTER_CENTER, &t, font.clone(), Color32::from_black_alpha(200));
            p.text(c, egui::Align2::CENTER_CENTER, &t, font, Color32::WHITE);
        }
        let time = ui.input(|i| i.time);
        digi_beetle(p, Pos2::new(x, track.top() - beetle_h * 0.5 + 1.0), beetle_h, time, true);
    }
    resp
}

// ----------------------------------------------------------------------
// The Digi-Beetle
// ----------------------------------------------------------------------

/// The Digi-Beetle seen from the front, `h` high about `c` (it is nearly
/// twice as wide). With `moving`, its wheels turn and it rocks a little.
pub(crate) fn digi_beetle(p: &Painter, c: Pos2, h: f32, time: f64, moving: bool) {
    let t = time as f32;
    let rock = if moving { (t * 9.0).sin() * 0.012 } else { 0.0 };
    let at = |x: f32, y: f32| Pos2::new(c.x + x * h, c.y + y * h);
    let body = |x: f32, y: f32| at(x, y + rock);
    let rgb = Color32::from_rgb;
    let poly = |pts: &[Pos2], fill: Color32| Shape::convex_polygon(pts.to_vec(), fill, Stroke::NONE);
    let mut s: Vec<Shape> = Vec::new();
    // Ground shadow.
    s.push(Shape::ellipse_filled(at(0.0, 0.56), Vec2::new(0.9, 0.05) * h, Color32::from_black_alpha(90)));
    for side in [-1.0f32, 1.0] {
        // The far wheel, the arm, the near wheel with its hub.
        s.push(Shape::ellipse_filled(at(side * 0.58, 0.1), Vec2::new(0.15, 0.2) * h, rgb(44, 37, 42)));
        s.push(poly(&[body(side * 0.28, 0.02), at(side * 0.66, 0.1), at(side * 0.7, 0.34), body(side * 0.28, 0.27)], rgb(86, 198, 190)));
        s.push(poly(&[body(side * 0.28, 0.2), at(side * 0.7, 0.28), at(side * 0.7, 0.34), body(side * 0.28, 0.27)], rgb(52, 150, 150)));
        let w = at(side * 0.72, 0.27);
        s.push(Shape::ellipse_filled(w, Vec2::new(0.22, 0.28) * h, rgb(58, 49, 55)));
        s.push(Shape::ellipse_filled(w, Vec2::new(0.22, 0.28) * h * 0.82, rgb(82, 70, 76)));
        let hub = at(side * 0.76, 0.28);
        s.push(Shape::ellipse_filled(hub, Vec2::new(0.115, 0.16) * h, rgb(206, 210, 220)));
        for k in 0..3 {
            let a = k as f32 * std::f32::consts::TAU / 3.0 + if moving { t * 7.0 * side } else { 0.4 };
            s.push(Shape::ellipse_filled(hub + Vec2::new(a.cos() * 0.055, a.sin() * 0.08) * h, Vec2::new(0.028, 0.038) * h, rgb(128, 132, 146)));
        }
    }
    // The shell: copper, darker below, a light patch above.
    for side in [-1.0f32, 1.0] {
        s.push(Shape::Rect(epaint::RectShape::filled(Rect::from_center_size(body(side * 0.2, -0.43), Vec2::new(0.17, 0.12) * h), 0.03 * h, rgb(196, 104, 30))));
        s.push(Shape::circle_filled(body(side * 0.2, -0.45), 0.028 * h, rgb(150, 156, 170)));
    }
    s.push(Shape::circle_filled(body(0.0, 0.0), 0.45 * h, rgb(138, 66, 14)));
    s.push(Shape::circle_filled(body(-0.02, -0.04), 0.4 * h, rgb(198, 104, 28)));
    s.push(Shape::circle_filled(body(-0.07, -0.1), 0.3 * h, rgb(216, 126, 42)));
    s.push(Shape::ellipse_filled(body(-0.16, -0.3), Vec2::new(0.13, 0.06) * h, rgb(244, 176, 96)));
    for x in [-0.2, 0.0, 0.2f32] {
        s.push(Shape::circle_filled(body(x, 0.22 + 0.06 * (1.0 - (x * 5.0).abs())), 0.02 * h, rgb(120, 56, 12)));
    }
    // The band with its eye and vents, then the pipes in front of it.
    let band = Rect::from_min_max(body(-0.5, -0.21), body(0.5, 0.04));
    s.push(Shape::Rect(epaint::RectShape::filled(band, 0.07 * h, rgb(40, 104, 214))));
    s.push(Shape::Rect(epaint::RectShape::filled(Rect::from_min_max(body(-0.47, -0.2), body(0.47, -0.13)), 0.035 * h, rgb(98, 166, 255))));
    s.push(Shape::Rect(epaint::RectShape::filled(Rect::from_min_max(body(-0.16, -0.16), body(0.07, -0.01)), 0.03 * h, rgb(16, 22, 60))));
    s.push(Shape::circle_filled(body(-0.045, -0.085), 0.055 * h, rgb(232, 40, 44)));
    s.push(Shape::circle_filled(body(-0.062, -0.102), 0.018 * h, Color32::WHITE));
    for x in [0.15, 0.22, 0.29f32] {
        s.push(Shape::Rect(epaint::RectShape::filled(Rect::from_min_max(body(x, -0.14), body(x + 0.035, -0.02)), 0.0, rgb(150, 226, 255))));
    }
    for x in [0.36, 0.43f32] {
        s.push(Shape::Rect(epaint::RectShape::filled(Rect::from_min_max(body(x, -0.55), body(x + 0.05, -0.12)), 0.025 * h, rgb(196, 202, 214))));
    }
    p.extend(s);
}

// ----------------------------------------------------------------------
// The backdrop
// ----------------------------------------------------------------------

/// Program text that drifts up the page. (Written for this; the style is a
/// 1990s game's source listing.)
const LISTING: &str = "switch (block->kind) {\ncase NATIVE:\n    pc = block->run(ctx);\n    break;\ncase PENDING:\n    pc = Interpret(block);\n    break;\ndefault:\n    Translate(pc);\n}\n\nreturn (TRUE);\n\n/* one frame of the console */\nstatic int RunFrame(CONSOLE *c)\n{\n    while (!c->vblank) {\n        RunUntil(c, c->next_event);\n        ServiceEvents(c);\n    }\n    return (c->cycles);\n}\n\nint _Partner, _Tamer, _Target;\n\n_Partner = GetDigimon(c);\n_Tamer   = GetTamer(c);\n_Target  = ReadDisc(c, sector);\n";

/// A stream of digits that looks random and never changes.
fn bits(seed: u32, n: usize) -> String {
    let mut x = seed.wrapping_mul(2654435761).wrapping_add(0x9E37_79B9);
    (0..n).map(|_| {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        if x & 0x30 == 0 { '0' } else if x & 1 == 0 { '1' } else { '0' }
    }).collect()
}

/// A row of laid-out text as a mesh of its own, which can then be coloured,
/// leaned or turned. (egui keeps a row's texture coordinates in texels until
/// it draws; a free-standing mesh needs them as fractions of the font
/// texture.)
fn glyphs(p: &Painter, row: &Mesh) -> Mesh {
    let size = p.ctx().fonts(|f| f.font_image_size());
    // The texture grows when new letters are first drawn, which moves every
    // fraction: draw again once it has.
    let id = egui::Id::new("theme-font-texture");
    let before = p.ctx().data_mut(|d| {
        let before = d.get_temp::<[usize; 2]>(id);
        d.insert_temp(id, size);
        before
    });
    if before != Some(size) {
        p.ctx().request_repaint();
    }
    let mut m = row.clone();
    for v in &mut m.vertices {
        v.uv = Pos2::new(v.uv.x / size[0] as f32, v.uv.y / size[1] as f32);
    }
    m
}

/// Text laid out once, as a mesh that can be turned and moved.
fn text_mesh(p: &Painter, text: String, font: FontId, color: Color32) -> (Mesh, Vec2) {
    let g = p.layout_no_wrap(text, font, color);
    let mut m = Mesh::default();
    for row in &g.rows {
        m.append_ref(&glyphs(p, &row.visuals.mesh));
    }
    (m, g.size())
}

/// The page behind the launcher's panels: Digimon World 2's title screen,
/// from memory: columns of binary digits and a program listing, drifting.
/// `time` is in seconds (hold it still for a picture that doesn't move).
pub(crate) fn backdrop(p: &Painter, rect: Rect, time: f64) {
    // Near black, a little violet towards the top.
    let mut m = Mesh::default();
    for (pos, c) in [(rect.left_top(), Color32::from_rgb(16, 8, 44)), (rect.right_top(), Color32::from_rgb(10, 6, 34)), (rect.right_bottom(), PAGE_BG), (rect.left_bottom(), Color32::from_rgb(4, 3, 16))] {
        m.colored_vertex(pos, c);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(Shape::mesh(m));
    let p = p.with_clip_rect(rect.intersect(p.clip_rect()));
    let t = time as f32;

    // Digits in columns, read downwards, each column drifting its own way.
    let font = FontId::new(17.0, FontFamily::Monospace);
    let pitch = 34.0;
    let columns = (rect.width() / pitch).ceil() as usize + 1;
    for i in 0..columns {
        let (mesh, size) = text_mesh(&p, bits(i as u32 % 12, 40), font.clone(), Color32::from_rgb(62, 34, 120));
        let speed = [9.0, -6.0, 13.0, -10.0, 5.0, -14.0, 7.0][i % 7];
        let x = rect.left() + i as f32 * pitch + 22.0;
        // Shades step across the page as on the title screen.
        let fade = 0.45 + 0.55 * (0.5 + 0.5 * ((i as f32) * 0.9 + t * 0.15).sin());
        let offset = (t * speed + i as f32 * 53.0).rem_euclid(size.x);
        let mut y = rect.top() - offset;
        while y < rect.bottom() {
            let mut m = mesh.clone();
            for v in &mut m.vertices {
                // A quarter turn: along the text becomes down the page.
                v.pos = Pos2::new(x - v.pos.y, y + v.pos.x);
                v.color = v.color.gamma_multiply(fade);
            }
            p.add(Shape::mesh(m));
            y += size.x;
        }
    }

    // The listing, twice: up the left side, and up the right more slowly.
    let font = FontId::new(15.0, FontFamily::Monospace);
    let (mesh, size) = {
        let g = p.layout(LISTING.to_string(), font, Color32::from_rgb(34, 150, 60), f32::INFINITY);
        let mut m = Mesh::default();
        for row in &g.rows {
            m.append_ref(&glyphs(&p, &row.visuals.mesh));
        }
        (m, g.size())
    };
    for (x, speed, phase, strength) in [(rect.left() + 44.0, 16.0, 0.0, 0.42), (rect.right() - size.x - 30.0, 11.0, 260.0, 0.3), (rect.center().x - size.x / 2.0 + 60.0, 7.0, 520.0, 0.16)] {
        let offset = (t * speed + phase).rem_euclid(size.y);
        let mut y = rect.top() - offset;
        while y < rect.bottom() {
            let mut m = mesh.clone();
            for v in &mut m.vertices {
                v.pos += Vec2::new(x, y);
                v.color = v.color.gamma_multiply(strength);
            }
            p.add(Shape::mesh(m));
            y += size.y;
        }
    }
}

/// A still piece of the backdrop's digits with `text` over it in the logo's
/// colours: the picture on a game's card before it has been played.
pub(crate) fn placeholder(p: &Painter, rect: Rect, text: &str) {
    p.rect_filled(rect, 3.0, PAGE_BG);
    let clip = p.with_clip_rect(rect.intersect(p.clip_rect()));
    let font = FontId::new(15.0, FontFamily::Monospace);
    let mut x = rect.left() + 18.0;
    let mut i = 0u32;
    while x < rect.right() + 16.0 {
        let (mut m, _) = text_mesh(&clip, bits(i + 20, (rect.height() / 9.0) as usize + 2), font.clone(), Color32::from_rgb(52, 30, 104));
        for v in &mut m.vertices {
            v.pos = Pos2::new(x - v.pos.y, rect.top() - 4.0 + v.pos.x);
        }
        clip.add(Shape::mesh(m));
        x += 28.0;
        i += 1;
    }
    let size = rect.height() * 0.5;
    let s = LOGO.size(&clip, text, size);
    LOGO.paint(&clip, rect.center() - s / 2.0 - Vec2::new(0.0, rect.height() * 0.04), text, size);
    p.rect_stroke(rect, 3.0, Stroke::new(1.0_f32, LINE_DIM), StrokeKind::Inside);
}
