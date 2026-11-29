//! The launcher's own two typefaces, drawn by this file instead of shipped as
//! font files (nothing here is taken from the games or from another font):
//!
//! * **Menu**: a light, squarish monoline face in the manner of Digimon
//!   World 3's menus. Every letter is a few pen strokes on a grid
//!   ([`MENU_GLYPHS`]); the strokes are given a width and rounded corners here.
//! * **Logo**: heavy block capitals with slit counters and cut corners, in the
//!   manner of the Digimon logo. Every letter is a handful of convex pieces
//!   ([`logo_pieces`]).
//!
//! [`ttf`] wraps a face in a minimal TrueType file for egui.

/// A closed outline, in grid units (y up, baseline at 0, capitals 10 tall).
pub type Contour = Vec<(f32, f32)>;

pub struct Glyph {
    pub ch: char,
    pub advance: f32,
    /// Filled with the non-zero rule: overlapping outlines are one shape, an
    /// outline wound the other way is a hole.
    pub contours: Vec<Contour>,
}

pub struct Face {
    pub glyphs: Vec<Glyph>,
}

/// Grid units above and below the baseline that a line of text takes.
pub const ASCENT: f32 = 12.4;
pub const DESCENT: f32 = -3.6;
/// Font units per grid unit (16 grid units to the em).
const UNIT: f32 = 64.0;

// ----------------------------------------------------------------------
// The menu face
// ----------------------------------------------------------------------

/// `(character, width, strokes)`. Strokes are separated by `|`; a stroke is a
/// list of `x,y` points, `~r` after a point rounds that corner, a final `z`
/// closes the stroke into a loop, and a stroke of one point is a dot.
const MENU_GLYPHS: &[(char, f32, &str)] = &[
    ('A', 6.0, "0,0 0,10~2.6 6,10~2.6 6,0|0,4.4 6,4.4"),
    ('B', 6.0, "0,0 0,10 4.8,10~2.2 4.8,5.4~2 0,5.4|3,5.4 6,5.4~2.3 6,0~2.3 0,0"),
    ('C', 6.0, "6,7.6 6,10~2.4 0,10~2.4 0,0~2.4 6,0~2.4 6,2.4"),
    ('D', 6.0, "0,0 0,10 6,10~3 6,0~3 0,0"),
    ('E', 5.6, "5.6,10 0,10 0,0 5.6,0|0,5.2 4.6,5.2"),
    ('F', 5.4, "5.4,10 0,10 0,0|0,5.2 4.4,5.2"),
    ('G', 6.0, "6,7.6 6,10~2.4 0,10~2.4 0,0~2.4 6,0~2.4 6,4.8 3.2,4.8"),
    ('H', 6.0, "0,0 0,10|6,0 6,10|0,5.2 6,5.2"),
    ('I', 0.0, "0,0 0,10"),
    ('J', 4.6, "4.6,10 4.6,0~2.3 0,0~2.3 0,2.6"),
    ('K', 5.8, "0,0 0,10|5.6,10 0,4|2.2,6.1 5.8,0"),
    ('L', 5.2, "0,10 0,0 5.2,0"),
    ('M', 7.4, "0,0 0,10 3.7,3.6 7.4,10 7.4,0"),
    ('N', 6.0, "0,0 0,10 6,0 6,10"),
    ('O', 6.0, "0,0~2.7 0,10~2.7 6,10~2.7 6,0~2.7 z"),
    ('P', 6.0, "0,0 0,10 6,10~2.3 6,4.6~2.3 0,4.6"),
    ('Q', 6.0, "0,0~2.7 0,10~2.7 6,10~2.7 6,0~2.7 z|3.6,2.6 6.6,-1.4"),
    ('R', 6.0, "0,0 0,10 6,10~2.3 6,4.8~2.3 0,4.8|3,4.8 6,0"),
    ('S', 6.0, "6,8 6,10~2.3 0,10~2.3 0,5.2~2.3 6,5.2~2.3 6,0~2.3 0,0~2.3 0,2"),
    ('T', 6.0, "0,10 6,10|3,10 3,0"),
    ('U', 6.0, "0,10 0,0~2.7 6,0~2.7 6,10"),
    ('V', 6.4, "0,10 3.2,0 6.4,10"),
    ('W', 9.0, "0,10 2.1,0 4.5,8 6.9,0 9,10"),
    ('X', 6.0, "0,0 6,10|0,10 6,0"),
    ('Y', 6.0, "0,10 3,4.8 6,10|3,4.8 3,0"),
    ('Z', 6.0, "0,10 6,10 0,0 6,0"),
    ('0', 5.6, "0,0~2.5 0,10~2.5 5.6,10~2.5 5.6,0~2.5 z"),
    ('1', 5.6, "1.2,7.8 3.4,10 3.4,0"),
    ('2', 5.6, "0,8 0,10~2.2 5.6,10~2.2 5.6,5.3~2.2 0,5.3~2.2 0,0 5.6,0"),
    ('3', 5.6, "0,8 0,10~2.2 5.6,10~2.2 5.6,0~2.2 0,0~2.2 0,2|1.8,5.3 5.6,5.3"),
    ('4', 5.6, "4.2,0 4.2,10 0,3 5.6,3"),
    ('5', 5.6, "5.4,10 0,10 0,5.7 5.6,5.7~2.3 5.6,0~2.3 0,0~2.3 0,2"),
    ('6', 5.6, "5.6,8 5.6,10~2.3 0,10~2.3 0,0~2.3 5.6,0~2.3 5.6,5.5~2.3 0,5.5"),
    ('7', 5.6, "0,10 5.6,10 2,0"),
    ('8', 5.6, "0.3,5.4~2 0.3,10~2 5.3,10~2 5.3,5.4~2 z|0,0~2.2 0,5.4~2.2 5.6,5.4~2.2 5.6,0~2.2 z"),
    ('9', 5.6, "0,2 0,0~2.3 5.6,0~2.3 5.6,10~2.3 0,10~2.3 0,4.5~2.3 5.6,4.5"),
    ('a', 5.0, "0.4,7 5,7~2.1 5,0|5,4.1 0,4.1~1.9 0,0~1.9 5,0"),
    ('b', 5.0, "0,10.4 0,0|0,7 5,7~2.2 5,0~2.2 0,0"),
    ('c', 4.8, "4.8,5.2 4.8,7~2 0,7~2 0,0~2 4.8,0~2 4.8,1.8"),
    ('d', 5.0, "5,10.4 5,0|5,7 0,7~2.2 0,0~2.2 5,0"),
    ('e', 5.0, "0,3.6 5,3.6~1.6 5,7~1.9 0,7~2 0,0~2 4.8,0"),
    ('f', 3.8, "3.8,10.4 1.4,10.4~1.9 1.4,0|0,7 3.6,7"),
    ('g', 5.0, "5,0 0,0~2.1 0,7~2.1 5,7|5,7 5,-3~2.2 0.4,-3"),
    ('h', 5.0, "0,10.4 0,0|0,7 5,7~2.2 5,0"),
    ('i', 0.0, "0,0 0,7|0,9.7"),
    ('j', 1.6, "1.6,7 1.6,-3~1.8 -0.6,-3|1.6,9.7"),
    ('k', 4.8, "0,10.4 0,0|4.6,7 0,2.6|1.9,4.4 4.8,0"),
    ('l', 1.5, "0,10.4 0,0~1.4 1.5,0"),
    ('m', 8.0, "0,0 0,7 4,7~2 4,0|2,7 8,7~2 8,0"),
    ('n', 5.0, "0,0 0,7 5,7~2.2 5,0"),
    ('o', 5.0, "0,0~2.3 0,7~2.3 5,7~2.3 5,0~2.3 z"),
    ('p', 5.0, "0,7 0,-3|0,7 5,7~2.2 5,0~2.2 0,0"),
    ('q', 5.0, "5,7 5,-3|5,7 0,7~2.2 0,0~2.2 5,0"),
    ('r', 3.6, "0,0 0,7|0,4.6 0,7~2.3 3.6,7"),
    ('s', 4.8, "4.8,5.6 4.8,7~1.7 0,7~1.7 0,3.6~1.7 4.8,3.6~1.7 4.8,0~1.7 0,0~1.7 0,1.4"),
    ('t', 4.0, "1.4,9.6 1.4,0~1.8 4,0|0,7 3.8,7"),
    ('u', 5.0, "0,7 0,0~2.2 5,0|5,7 5,0"),
    ('v', 5.0, "0,7 2.5,0 5,7"),
    ('w', 7.4, "0,7 1.7,0 3.7,5.6 5.7,0 7.4,7"),
    ('x', 4.8, "0,0 4.8,7|0,7 4.8,0"),
    ('y', 5.0, "0,7 0,0~2.2 5,0|5,7 5,-3~2.2 0.4,-3"),
    ('z', 4.8, "0,7 4.8,7 0,0 4.8,0"),
    (' ', 1.4, ""),
    ('\u{a0}', 1.4, ""),
    ('.', 0.0, "0,0.1"),
    (',', 0.8, "0.8,0.5 0,-1.7"),
    (':', 0.0, "0,0.3|0,5.4"),
    (';', 0.8, "0.8,5.4|0.8,0.5 0,-1.7"),
    ('!', 0.0, "0,10 0,3.2|0,0.1"),
    ('?', 5.0, "0,8 0,10~2.2 5,10~2.2 5,5.6~2.2 2.5,5.6~0.9 2.5,3.2|2.5,0.1"),
    ('\'', 0.0, "0,10.4 0,7.8"),
    ('\u{2019}', 0.0, "0,10.4 0,7.8"),
    ('\u{2018}', 0.0, "0,10.4 0,7.8"),
    ('"', 2.0, "0,10.4 0,7.8|2,10.4 2,7.8"),
    ('\u{201c}', 2.0, "0,10.4 0,7.8|2,10.4 2,7.8"),
    ('\u{201d}', 2.0, "0,10.4 0,7.8|2,10.4 2,7.8"),
    ('-', 4.0, "0,4.2 4,4.2"),
    ('\u{2013}', 6.0, "0,4.2 6,4.2"),
    ('\u{2014}', 9.0, "0,4.2 9,4.2"),
    ('_', 6.0, "0,-1.4 6,-1.4"),
    ('+', 5.0, "0,4.6 5,4.6|2.5,2.1 2.5,7.1"),
    ('=', 5.0, "0,3.2 5,3.2|0,6 5,6"),
    ('/', 4.4, "0,-1.2 4.4,10.8"),
    ('\\', 4.4, "0,10.8 4.4,-1.2"),
    ('(', 2.4, "2.4,11.4 0,8.4~3 0,1.2~3 2.4,-1.8"),
    (')', 2.4, "0,11.4 2.4,8.4~3 2.4,1.2~3 0,-1.8"),
    ('[', 2.2, "2.2,11.2 0,11.2 0,-1.6 2.2,-1.6"),
    (']', 2.2, "0,11.2 2.2,11.2 2.2,-1.6 0,-1.6"),
    ('{', 3.0, "3,11.2 1.5,11.2~1.3 1.5,5.7~0.9 0,4.8|0,4.8 1.5,3.9~0.9 1.5,-1.6~1.3 3,-1.6"),
    ('}', 3.0, "0,11.2 1.5,11.2~1.3 1.5,5.7~0.9 3,4.8|3,4.8 1.5,3.9~0.9 1.5,-1.6~1.3 0,-1.6"),
    ('<', 4.6, "4.6,8 0,4.6 4.6,1.2"),
    ('>', 4.6, "0,8 4.6,4.6 0,1.2"),
    ('*', 4.4, "2.2,5.6 2.2,9.8|0.3,6.6 4.1,8.8|0.3,8.8 4.1,6.6"),
    ('&', 6.0, "5.8,0 1.2,6.4~0.8 1.2,10~1.5 4.2,10~1.5 4.2,7.2~0.8 0,3.4~1 0,0~2 3.2,0~1 5.8,3.8"),
    ('%', 6.4, "0.2,0 6.2,10|0,7.2~1 0,10~1 2.2,10~1 2.2,7.2~1 z|4.2,0~1 4.2,2.8~1 6.4,2.8~1 6.4,0~1 z"),
    ('#', 6.8, "1.4,0 2.4,10|4.4,0 5.4,10|0,3.2 6.4,3.2|0.4,6.8 6.8,6.8"),
    ('@', 7.6, "2.4,2.2~1.3 2.4,6.4~1.3 5.2,6.4~1.3 5.2,2.2~1.3 z|5.2,5 5.2,2.2~1 7.6,2.2~1.2 7.6,9.4~2.8 0,9.4~2.8 0,-1.2~2.8 6.4,-1.2"),
    ('$', 5.6, "5.6,8 5.6,9.6~2.2 0,9.6~2.2 0,5~2.2 5.6,5~2.2 5.6,0.4~2.2 0,0.4~2.2 0,2|2.8,-1.2 2.8,11.2"),
    ('^', 5.0, "0,6.4 2.5,10 5,6.4"),
    ('~', 5.0, "0,4 1.5,5.4~0.9 3.5,3.8~0.9 5,5.2"),
    ('|', 0.0, "0,-2 0,11.4"),
    ('`', 1.4, "0,10.8 1.4,9"),
    ('\u{2026}', 7.2, "0,0.1|3.6,0.1|7.2,0.1"),
    ('\u{b7}', 0.0, "0,4.4"),
    ('\u{d7}', 4.6, "0,1.8 4.6,6.4|0,6.4 4.6,1.8"),
];

/// The menu face with pen strokes `weight` grid units wide (1.05 is the
/// regular weight, about 1.7 a bold one).
pub fn menu_face(weight: f32) -> Face {
    let hw = weight / 2.0;
    // Room either side of a letter, measured from the middle of its strokes.
    let bearing = 0.72 + hw;
    let mut glyphs = Vec::new();
    for &(ch, width, strokes) in MENU_GLYPHS {
        let mut contours = Vec::new();
        for s in strokes.split('|').filter(|s| !s.trim().is_empty()) {
            stroke(&parse_stroke(s), hw, bearing, &mut contours);
        }
        glyphs.push(Glyph { ch, advance: width + bearing * 2.0, contours });
    }
    Face { glyphs }
}

struct Pen {
    points: Vec<(f32, f32, f32)>,
    closed: bool,
}

fn parse_stroke(s: &str) -> Pen {
    let mut pen = Pen { points: Vec::new(), closed: false };
    for tok in s.split_whitespace() {
        if tok == "z" {
            pen.closed = true;
            continue;
        }
        let (xy, r) = tok.split_once('~').unwrap_or((tok, "0"));
        let (x, y) = xy.split_once(',').expect("x,y");
        pen.points.push((x.parse().expect("x"), y.parse().expect("y"), r.parse().expect("r")));
    }
    pen
}

fn sub(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    (a.0 - b.0, a.1 - b.1)
}
fn len(v: (f32, f32)) -> f32 {
    v.0.hypot(v.1)
}
fn unit(v: (f32, f32)) -> (f32, f32) {
    let l = len(v).max(1e-6);
    (v.0 / l, v.1 / l)
}

/// The path of the pen with its corners rounded: points, and whether the
/// path turns sharply at each one.
fn flatten(pen: &Pen) -> Vec<(f32, f32)> {
    let p = &pen.points;
    let n = p.len();
    let at = |i: isize| p[i.rem_euclid(n as isize) as usize];
    let mut out = Vec::new();
    for i in 0..n {
        let (x, y, r) = p[i];
        let ends = !pen.closed && (i == 0 || i == n - 1);
        if r <= 0.0 || ends {
            out.push((x, y));
            continue;
        }
        let (a, b) = (at(i as isize - 1), at(i as isize + 1));
        // A corner can use half of a side shared with another rounded
        // corner, all of one that ends the stroke or meets a sharp corner.
        let share = |o: (f32, f32, f32), o_ends: bool| {
            let l = len(sub((o.0, o.1), (x, y)));
            if o.2 > 0.0 && !o_ends { l / 2.0 } else { l }
        };
        let t = r.min(share(a, !pen.closed && i == 1)).min(share(b, !pen.closed && i == n - 2));
        let u_in = unit(sub((a.0, a.1), (x, y)));
        let u_out = unit(sub((b.0, b.1), (x, y)));
        let (s, e) = ((x + u_in.0 * t, y + u_in.1 * t), (x + u_out.0 * t, y + u_out.1 * t));
        const STEPS: usize = 7;
        for k in 0..=STEPS {
            let f = k as f32 / STEPS as f32;
            let g = 1.0 - f;
            out.push((g * g * s.0 + 2.0 * g * f * x + f * f * e.0, g * g * s.1 + 2.0 * g * f * y + f * f * e.1));
        }
    }
    out.dedup_by(|a, b| len(sub(*a, *b)) < 1e-4);
    if pen.closed && out.len() > 1 && len(sub(out[0], *out.last().unwrap())) < 1e-4 {
        out.pop();
    }
    out
}

/// A disc as a polygon (clockwise, like every filled outline here).
fn disc(c: (f32, f32), r: f32, out: &mut Vec<Contour>) {
    const N: usize = 12;
    out.push((0..N).map(|k| {
        let a = -(k as f32) / N as f32 * std::f32::consts::TAU;
        (c.0 + r * a.cos(), c.1 + r * a.sin())
    }).collect());
}

/// Gives one pen stroke its width: outlines for the line with round ends,
/// moved right by `dx`.
fn stroke(pen: &Pen, hw: f32, dx: f32, out: &mut Vec<Contour>) {
    let first = out.len();
    if pen.points.len() == 1 {
        disc((pen.points[0].0, pen.points[0].1), hw.max(0.5) * 1.45, out);
    } else {
        let pts = flatten(pen);
        let sharp = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| {
            let (u, v) = (unit(sub(b, a)), unit(sub(c, b)));
            u.0 * v.0 + u.1 * v.1 < 0.62
        };
        let n = pts.len();
        if pen.closed && (0..n).all(|i| !sharp(pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n])) {
            // A smooth loop: its outer and inner edge.
            let (mut l, mut r) = (Vec::new(), Vec::new());
            for i in 0..n {
                let (a, b) = offset(pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n], hw);
                l.push(a);
                r.push(b);
            }
            let (outer, inner) = if area(&l).abs() > area(&r).abs() { (l, r) } else { (r, l) };
            out.push(wound(outer, true));
            out.push(wound(inner, false));
        } else {
            // Smooth runs between the sharp corners, each with round ends
            // (which also make the round joins at those corners).
            let mut pts = pts;
            if pen.closed {
                pts.push(pts[0]);
            }
            let mut start = 0;
            for i in 1..pts.len() {
                let last = i == pts.len() - 1;
                if last || sharp(pts[i - 1], pts[i], pts[i + 1]) {
                    run(&pts[start..=i], hw, out);
                    start = i;
                }
            }
        }
    }
    for c in &mut out[first..] {
        for p in c.iter_mut() {
            p.0 += dx;
        }
    }
}

/// The two points either side of `b` on a path through `a`, `b`, `c`.
fn offset(a: (f32, f32), b: (f32, f32), c: (f32, f32), hw: f32) -> ((f32, f32), (f32, f32)) {
    let (u, v) = (unit(sub(b, a)), unit(sub(c, b)));
    let (n1, n2) = ((-u.1, u.0), (-v.1, v.0));
    let m = unit((n1.0 + n2.0, n1.1 + n2.1));
    let k = hw / (m.0 * n1.0 + m.1 * n1.1).max(0.5);
    ((b.0 + m.0 * k, b.1 + m.1 * k), (b.0 - m.0 * k, b.1 - m.1 * k))
}

fn run(pts: &[(f32, f32)], hw: f32, out: &mut Vec<Contour>) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for i in 0..n {
        let a = if i == 0 { (2.0 * pts[0].0 - pts[1].0, 2.0 * pts[0].1 - pts[1].1) } else { pts[i - 1] };
        let c = if i == n - 1 { (2.0 * pts[n - 1].0 - pts[n - 2].0, 2.0 * pts[n - 1].1 - pts[n - 2].1) } else { pts[i + 1] };
        let (p, q) = offset(a, pts[i], c, hw);
        l.push(p);
        r.push(q);
    }
    let cap = |c: (f32, f32), from: (f32, f32), out: &mut Contour| {
        // Half a turn clockwise about `c`, starting at `from`.
        const N: usize = 6;
        let a0 = (from.1 - c.1).atan2(from.0 - c.0);
        for k in 1..N {
            let a = a0 - k as f32 / N as f32 * std::f32::consts::PI;
            out.push((c.0 + hw * a.cos(), c.1 + hw * a.sin()));
        }
    };
    let mut c: Contour = l.clone();
    cap(pts[n - 1], l[n - 1], &mut c);
    c.extend(r.iter().rev());
    cap(pts[0], r[0], &mut c);
    out.push(wound(c, true));
}

fn area(c: &[(f32, f32)]) -> f32 {
    let n = c.len();
    (0..n).map(|i| c[i].0 * c[(i + 1) % n].1 - c[(i + 1) % n].0 * c[i].1).sum::<f32>() / 2.0
}

/// The outline wound clockwise (filled) or anticlockwise (a hole).
fn wound(mut c: Contour, clockwise: bool) -> Contour {
    if (area(&c) < 0.0) != clockwise {
        c.reverse();
    }
    c
}

// ----------------------------------------------------------------------
// The logo face
// ----------------------------------------------------------------------

const TL: u8 = 1;
const TR: u8 = 2;
const BL: u8 = 4;
const BR: u8 = 8;

/// A rectangle, with the named corners cut off by `c`.
fn rc(x0: f32, y0: f32, x1: f32, y1: f32, c: f32, corners: u8) -> Contour {
    let mut p = Vec::new();
    let mut corner = |on: bool, a: (f32, f32), b: (f32, f32), at: (f32, f32)| {
        if on {
            p.push(a);
            p.push(b);
        } else {
            p.push(at);
        }
    };
    corner(corners & TL != 0, (x0, y1 - c), (x0 + c, y1), (x0, y1));
    corner(corners & TR != 0, (x1 - c, y1), (x1, y1 - c), (x1, y1));
    corner(corners & BR != 0, (x1, y0 + c), (x1 - c, y0), (x1, y0));
    corner(corners & BL != 0, (x0 + c, y0), (x0, y0 + c), (x0, y0));
    p
}

fn r(x0: f32, y0: f32, x1: f32, y1: f32) -> Contour {
    rc(x0, y0, x1, y1, 0.0, 0)
}

/// A slanted bar: from `bottom` (its x range at `y0`) to `top` (at `y1`),
/// kept between `clip.0` and `clip.1`.
fn t(y0: f32, y1: f32, bottom: (f32, f32), top: (f32, f32), clip: (f32, f32)) -> Contour {
    let mut p = vec![(top.0, y1), (top.1, y1), (bottom.1, y0), (bottom.0, y0)];
    for (edge, keep_below) in [(clip.0, false), (clip.1, true)] {
        // Sutherland-Hodgman against one vertical line.
        let inside = |q: (f32, f32)| if keep_below { q.0 <= edge } else { q.0 >= edge };
        let mut q = Vec::new();
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            if inside(a) {
                q.push(a);
            }
            if inside(a) != inside(b) {
                let f = (edge - a.0) / (b.0 - a.0);
                q.push((edge, a.1 + (b.1 - a.1) * f));
            }
        }
        p = q;
    }
    p
}

const FAR: (f32, f32) = (-100.0, 100.0);

/// A capital's width and pieces. Stems are 3 wide, bars about 2.5 thick.
fn logo_pieces(ch: char) -> Option<(f32, Vec<Contour>)> {
    const C: f32 = 1.3;
    let o = |w: f32| vec![rc(0.0, 0.0, 3.0, 10.0, C, TL | BL), r(3.0, 7.5, w - 3.0, 10.0), r(3.0, 0.0, w - 3.0, 2.5), rc(w - 3.0, 0.0, w, 10.0, C, TR | BR)];
    let p = || vec![r(0.0, 0.0, 3.0, 10.0), r(3.0, 7.6, 5.0, 10.0), r(3.0, 3.6, 5.0, 5.8), rc(5.0, 3.6, 8.0, 10.0, C, TR | BR)];
    // The seven bars of a calculator digit, which the digits and S share.
    let seg = |which: &str, w: f32| -> Vec<Contour> {
        let mut v = Vec::new();
        for s in which.chars() {
            v.push(match s {
                'a' => rc(0.0, 7.6, w, 10.0, C, TL | TR),
                'A' => r(0.0, 7.6, w, 10.0),
                'f' => r(0.0, 6.1, 3.0, 7.6),
                'b' => r(w - 3.0, 6.1, w, 7.6),
                'g' => r(0.0, 3.9, w, 6.1),
                'e' => r(0.0, 2.4, 3.0, 3.9),
                'c' => r(w - 3.0, 2.4, w, 3.9),
                'd' => rc(0.0, 0.0, w, 2.4, C, BL | BR),
                _ => r(0.0, 0.0, w, 2.4),
            });
        }
        v
    };
    Some(match ch {
        'A' => (8.0, vec![rc(0.0, 0.0, 3.0, 10.0, 1.9, TL), rc(5.0, 0.0, 8.0, 10.0, 1.9, TR), r(3.0, 7.5, 5.0, 10.0), r(3.0, 3.2, 5.0, 5.5)]),
        'B' => (8.0, vec![r(0.0, 0.0, 3.0, 10.0), r(3.0, 7.6, 5.0, 10.0), r(3.0, 4.0, 5.0, 6.0), r(3.0, 0.0, 5.0, 2.4), rc(5.0, 5.0, 8.0, 10.0, C, TR | BR), rc(5.0, 0.0, 8.0, 5.0, C, TR | BR)]),
        'C' => (7.6, vec![rc(0.0, 0.0, 3.0, 10.0, C, TL | BL), r(3.0, 7.5, 4.6, 10.0), r(3.0, 0.0, 4.6, 2.5), rc(4.6, 6.4, 7.6, 10.0, C, TR), rc(4.6, 0.0, 7.6, 3.6, C, BR)]),
        'D' => (8.0, vec![r(0.0, 0.0, 3.0, 10.0), r(3.0, 7.5, 5.0, 10.0), r(3.0, 0.0, 5.0, 2.5), rc(5.0, 0.0, 8.0, 10.0, 2.0, TR | BR)]),
        'E' => (6.8, vec![r(0.0, 0.0, 3.0, 10.0), r(3.0, 7.6, 6.8, 10.0), r(3.0, 3.9, 6.0, 6.1), r(3.0, 0.0, 6.8, 2.4)]),
        'F' => (6.6, vec![r(0.0, 0.0, 3.0, 10.0), r(3.0, 7.6, 6.6, 10.0), r(3.0, 3.7, 5.8, 5.9)]),
        'G' => (7.8, vec![rc(0.0, 0.0, 3.0, 10.0, C, TL | BL), r(3.0, 7.5, 4.8, 10.0), r(3.0, 0.0, 4.8, 2.5), rc(4.8, 6.7, 7.8, 10.0, C, TR), rc(4.8, 0.0, 7.8, 5.3, C, BR)]),
        'H' => (8.0, vec![r(0.0, 0.0, 3.0, 10.0), r(5.0, 0.0, 8.0, 10.0), r(3.0, 3.8, 5.0, 6.2)]),
        'I' => (3.0, vec![r(0.0, 0.0, 3.0, 10.0)]),
        'J' => (6.6, vec![rc(3.6, 0.0, 6.6, 10.0, C, BR), r(3.0, 0.0, 3.6, 2.5), rc(0.0, 0.0, 3.0, 4.2, C, BL)]),
        'K' => (8.4, vec![r(0.0, 0.0, 3.0, 10.0), t(4.6, 10.0, (3.0, 6.0), (5.2, 8.4), (3.0, 100.0)), t(0.0, 5.6, (5.2, 8.4), (3.0, 6.2), (3.0, 100.0))]),
        'L' => (6.6, vec![r(0.0, 0.0, 3.0, 10.0), r(3.0, 0.0, 6.6, 2.5)]),
        'M' => (11.0, vec![r(0.0, 0.0, 3.0, 10.0), r(8.0, 0.0, 11.0, 10.0), t(3.8, 10.0, (4.3, 6.7), (2.7, 5.1), (3.0, 5.5)), t(3.8, 10.0, (4.3, 6.7), (5.9, 8.3), (5.5, 8.0))]),
        'N' => (9.4, vec![r(0.0, 0.0, 3.0, 10.0), r(6.4, 0.0, 9.4, 10.0), t(0.0, 10.0, (4.6, 8.0), (1.4, 4.8), (3.0, 6.4))]),
        'O' => (8.0, o(8.0)),
        'P' => (8.0, p()),
        'Q' => (8.0, {
            let mut v = o(8.0);
            v.push(t(-1.7, 0.0, (5.4, 8.2), (4.2, 7.0), FAR));
            v
        }),
        'R' => (8.2, {
            let mut v = p();
            v.push(t(0.0, 3.6, (5.2, 8.2), (3.4, 6.4), (3.0, 100.0)));
            v
        }),
        'S' => (7.6, seg("afgcd", 7.6)),
        'T' => (7.6, vec![r(0.0, 7.5, 7.6, 10.0), r(2.3, 0.0, 5.3, 7.5)]),
        'U' => (8.0, vec![rc(0.0, 0.0, 3.0, 10.0, C, BL), r(3.0, 0.0, 5.0, 2.5), rc(5.0, 0.0, 8.0, 10.0, C, BR)]),
        'V' => (8.6, vec![t(0.0, 10.0, (2.8, 5.8), (0.0, 3.2), (-100.0, 4.3)), t(0.0, 10.0, (2.8, 5.8), (5.4, 8.6), (4.3, 100.0))]),
        'W' => (12.4, vec![
            t(0.0, 10.0, (2.1, 5.0), (0.0, 3.0), (-100.0, 3.55)),
            t(0.0, 10.0, (2.1, 5.0), (4.7, 7.7), (3.55, 6.2)),
            t(0.0, 10.0, (7.4, 10.3), (4.7, 7.7), (6.2, 8.85)),
            t(0.0, 10.0, (7.4, 10.3), (9.4, 12.4), (8.85, 100.0)),
        ]),
        'X' => (8.4, vec![t(0.0, 10.0, (0.0, 3.2), (5.2, 8.4), FAR), t(0.0, 10.0, (5.2, 8.4), (0.0, 3.2), FAR)]),
        'Y' => (8.4, vec![t(4.4, 10.0, (2.7, 5.7), (0.0, 3.2), (-100.0, 4.2)), t(4.4, 10.0, (2.7, 5.7), (5.2, 8.4), (4.2, 100.0)), r(2.7, 0.0, 5.7, 4.4)]),
        'Z' => (7.6, vec![r(0.0, 7.6, 7.6, 10.0), r(0.0, 0.0, 7.6, 2.4), t(2.4, 7.6, (0.0, 3.4), (4.2, 7.6), FAR)]),
        '0' => (7.6, o(7.6)),
        '1' => (7.6, vec![r(2.9, 0.0, 5.9, 10.0), rc(1.1, 7.5, 2.9, 10.0, 1.3, BL)]),
        '2' => (7.6, seg("abged", 7.6)),
        '3' => (7.6, seg("abgcd", 7.6)),
        '4' => (7.6, vec![r(0.0, 3.9, 3.0, 10.0), r(3.0, 3.9, 4.6, 6.1), r(4.6, 0.0, 7.6, 10.0)]),
        '5' => (7.6, seg("Afgcd", 7.6)),
        '6' => (7.6, seg("afgecd", 7.6)),
        '7' => (7.6, vec![r(0.0, 7.6, 7.6, 10.0), t(0.0, 7.6, (2.0, 5.2), (4.4, 7.6), FAR)]),
        '8' => (7.6, seg("afbgecd", 7.6)),
        '9' => (7.6, seg("afbgcd", 7.6)),
        '.' => (3.0, vec![r(0.0, 0.0, 3.0, 2.6)]),
        ',' => (3.0, vec![r(0.0, 0.0, 3.0, 2.6), t(-1.8, 0.0, (0.2, 1.8), (1.2, 3.0), FAR)]),
        ':' => (3.0, vec![r(0.0, 0.2, 3.0, 2.8), r(0.0, 5.0, 3.0, 7.6)]),
        '-' | '\u{2013}' => (5.0, vec![r(0.0, 3.8, 5.0, 6.2)]),
        '!' => (3.0, vec![r(0.0, 3.8, 3.0, 10.0), r(0.0, 0.0, 3.0, 2.6)]),
        '?' => (7.2, vec![rc(0.0, 7.6, 7.2, 10.0, C, TL | TR), r(4.2, 5.6, 7.2, 7.6), rc(2.2, 3.6, 7.2, 5.6, C, BR), r(2.2, 0.0, 5.2, 2.4)]),
        '/' => (6.4, vec![t(0.0, 10.0, (0.0, 3.0), (3.4, 6.4), FAR)]),
        '\'' | '\u{2019}' => (2.6, vec![r(0.0, 6.6, 2.6, 10.0)]),
        '+' => (7.0, vec![r(0.0, 3.8, 7.0, 6.2), r(2.3, 6.2, 4.7, 8.5), r(2.3, 1.5, 4.7, 3.8)]),
        ' ' | '\u{a0}' => (3.4, vec![]),
        _ => return None,
    })
}

/// The logo face. Small letters are the capitals at `small` of their size
/// (small capitals), so a heading can be written in ordinary case.
pub fn logo_face(small: f32) -> Face {
    const GAP: f32 = 1.3;
    let mut glyphs = Vec::new();
    for code in 0x20u32..0x2020 {
        let Some(ch) = char::from_u32(code) else { continue };
        let (base, k) = if ch.is_ascii_lowercase() { (ch.to_ascii_uppercase(), small) } else { (ch, 1.0) };
        let Some((w, pieces)) = logo_pieces(base) else { continue };
        let contours = pieces.into_iter().map(|c| wound(c.into_iter().map(|(x, y)| (x * k + GAP / 2.0, y * k)).collect(), true)).collect();
        glyphs.push(Glyph { ch, advance: w * k + GAP, contours });
    }
    Face { glyphs }
}

// ----------------------------------------------------------------------
// TrueType
// ----------------------------------------------------------------------

/// The face as a TrueType font file: the tables a reader needs to draw text
/// (`head hhea maxp hmtx cmap loca glyf`), straight-edged outlines only.
pub fn ttf(face: &Face) -> Vec<u8> {
    let mut glyphs: Vec<&Glyph> = face.glyphs.iter().collect();
    glyphs.sort_by_key(|g| g.ch as u32);
    let fu = |v: f32| (v * UNIT).round() as i16;
    // Glyph 0 is the "missing" glyph, left empty: egui falls back to its
    // other fonts for characters this face lacks.
    let mut glyf: Vec<u8> = Vec::new();
    let mut loca: Vec<u32> = vec![0, 0];
    let mut hmtx: Vec<u8> = vec![0, 0, 0, 0];
    let (mut max_points, mut max_contours, mut max_advance) = (0u16, 0u16, 0u16);
    let mut bounds = (i16::MAX, i16::MAX, i16::MIN, i16::MIN);
    for g in &glyphs {
        let cs: Vec<Vec<(i16, i16)>> = g
            .contours
            .iter()
            .map(|c| {
                let mut v: Vec<(i16, i16)> = c.iter().map(|&(x, y)| (fu(x), fu(y))).collect();
                v.dedup();
                v
            })
            .filter(|c| c.len() >= 3)
            .collect();
        let advance = (g.advance * UNIT).round() as u16;
        max_advance = max_advance.max(advance);
        let mut lsb = 0i16;
        if !cs.is_empty() {
            let all = || cs.iter().flatten();
            let b = (all().map(|p| p.0).min().unwrap(), all().map(|p| p.1).min().unwrap(), all().map(|p| p.0).max().unwrap(), all().map(|p| p.1).max().unwrap());
            bounds = (bounds.0.min(b.0), bounds.1.min(b.1), bounds.2.max(b.2), bounds.3.max(b.3));
            lsb = b.0;
            glyf.extend((cs.len() as i16).to_be_bytes());
            for v in [b.0, b.1, b.2, b.3] {
                glyf.extend(v.to_be_bytes());
            }
            let mut end = 0u16;
            for c in &cs {
                end += c.len() as u16;
                glyf.extend((end - 1).to_be_bytes());
            }
            glyf.extend(0u16.to_be_bytes()); // no instructions
            glyf.extend(std::iter::repeat_n(1u8, end as usize)); // every point is on the curve
            for axis in 0..2 {
                let mut prev = 0i16;
                for p in cs.iter().flatten() {
                    let v = if axis == 0 { p.0 } else { p.1 };
                    glyf.extend((v - prev).to_be_bytes());
                    prev = v;
                }
            }
            while glyf.len() % 4 != 0 {
                glyf.push(0);
            }
            max_points = max_points.max(end);
            max_contours = max_contours.max(cs.len() as u16);
        }
        loca.push(glyf.len() as u32);
        hmtx.extend(advance.to_be_bytes());
        hmtx.extend(lsb.to_be_bytes());
    }
    let count = glyphs.len() as u16 + 1;

    // cmap: one format 4 segment for each run of consecutive characters
    // (glyphs are numbered in character order, so a run is one id delta).
    let mut segs: Vec<(u16, u16, u16)> = Vec::new(); // start, end, first glyph
    for (i, g) in glyphs.iter().enumerate() {
        let (code, id) = (g.ch as u32 as u16, i as u16 + 1);
        match segs.last_mut() {
            Some(s) if s.1 + 1 == code => s.1 = code,
            _ => segs.push((code, code, id)),
        }
    }
    segs.push((0xFFFF, 0xFFFF, 0));
    let n = segs.len() as u16;
    let pow = 1u16 << (15 - n.leading_zeros() as u16);
    let mut sub4: Vec<u8> = Vec::new();
    for v in [4u16, 16 + n * 8, 0, n * 2, pow * 2, pow.trailing_zeros() as u16, n * 2 - pow * 2] {
        sub4.extend(v.to_be_bytes());
    }
    for s in &segs {
        sub4.extend(s.1.to_be_bytes());
    }
    sub4.extend(0u16.to_be_bytes());
    for s in &segs {
        sub4.extend(s.0.to_be_bytes());
    }
    for s in &segs {
        sub4.extend(if s.0 == 0xFFFF { 1u16 } else { s.2.wrapping_sub(s.0) }.to_be_bytes());
    }
    sub4.extend(std::iter::repeat_n(0u8, n as usize * 2));
    let mut cmap: Vec<u8> = Vec::new();
    for v in [0u16, 1, 3, 1] {
        cmap.extend(v.to_be_bytes());
    }
    cmap.extend(12u32.to_be_bytes());
    cmap.extend(sub4);

    let mut head: Vec<u8> = Vec::new();
    head.extend(0x0001_0000u32.to_be_bytes());
    head.extend(0x0001_0000u32.to_be_bytes());
    head.extend(0u32.to_be_bytes());
    head.extend(0x5F0F_3CF5u32.to_be_bytes());
    head.extend(0x000Bu16.to_be_bytes());
    head.extend((((ASCENT - DESCENT) * UNIT).round() as u16).to_be_bytes()); // units per em
    head.extend([0u8; 16]); // created, modified
    for v in [bounds.0, bounds.1, bounds.2, bounds.3] {
        head.extend(v.to_be_bytes());
    }
    for v in [0u16, 6, 2, 1, 0] {
        // style, smallest size, direction, long loca offsets, glyph format
        head.extend(v.to_be_bytes());
    }

    let mut hhea: Vec<u8> = Vec::new();
    hhea.extend(0x0001_0000u32.to_be_bytes());
    for v in [fu(ASCENT), fu(DESCENT), 0] {
        hhea.extend(v.to_be_bytes());
    }
    hhea.extend(max_advance.to_be_bytes());
    for v in [0i16, 0, bounds.2, 1, 0, 0, 0, 0, 0, 0, 0] {
        hhea.extend(v.to_be_bytes());
    }
    hhea.extend(count.to_be_bytes());

    let mut maxp: Vec<u8> = Vec::new();
    maxp.extend(0x0001_0000u32.to_be_bytes());
    for v in [count, max_points, max_contours, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0] {
        maxp.extend(v.to_be_bytes());
    }

    let loca: Vec<u8> = loca.iter().flat_map(|o| o.to_be_bytes()).collect();
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![(b"cmap", cmap), (b"glyf", glyf), (b"head", head), (b"hhea", hhea), (b"hmtx", hmtx), (b"loca", loca), (b"maxp", maxp)];
    let n = tables.len() as u16;
    let pow = 1u16 << (15 - n.leading_zeros() as u16);
    let mut file: Vec<u8> = Vec::new();
    file.extend(0x0001_0000u32.to_be_bytes());
    for v in [n, pow * 16, pow.trailing_zeros() as u16, n * 16 - pow * 16] {
        file.extend(v.to_be_bytes());
    }
    let mut at = 12 + tables.len() * 16;
    for (tag, data) in &mut tables {
        let length = data.len();
        while data.len() % 4 != 0 {
            data.push(0);
        }
        let sum = data.chunks(4).fold(0u32, |s, c| s.wrapping_add(u32::from_be_bytes([c[0], c[1], c[2], c[3]])));
        file.extend(*tag);
        file.extend(sum.to_be_bytes());
        file.extend((at as u32).to_be_bytes());
        file.extend((length as u32).to_be_bytes());
        at += data.len();
    }
    for (_, data) in tables {
        file.extend(data);
    }
    file
}
