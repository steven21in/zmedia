//! Drawing into a picture of 0x00RRGGBB pixels: smooth rounded boxes, text (Inter,
//! or the theme's font), line icons and frosted glass. Everything is clipped to `clip`.

use crate::look;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicPtr, Ordering::Relaxed};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub const fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn inset(&self, d: i32) -> Rect {
        rect(self.x + d, self.y + d, self.w - 2 * d, self.h - 2 * d)
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    /// The smallest one around both (one that is empty doesn't count).
    pub fn with(&self, o: Rect) -> Rect {
        if self.w <= 0 || o.w <= 0 {
            return if self.w <= 0 { o } else { *self };
        }
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        rect(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
    pub fn and(&self, o: Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        rect(x, y, (self.right().min(o.right()) - x).max(0), (self.bottom().min(o.bottom()) - y).max(0))
    }
}

/// Square root without a C library (SSE is always there on x86-64).
pub fn sqrt(v: f32) -> f32 {
    use core::arch::x86_64::{_mm_cvtss_f32, _mm_set_ss, _mm_sqrt_ss};
    // SAFETY: SSE is part of x86-64.
    unsafe { _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(v.max(0.0)))) }
}

/// `a` parts of 256 of `top` over `under`.
pub fn mix(under: u32, top: u32, a: u32) -> u32 {
    let f = |s: u32| (((under >> s & 0xFF) * (256 - a) + (top >> s & 0xFF) * a) >> 8) << s;
    f(0) | f(8) | f(16)
}

struct Glyph {
    x: i32,
    y: i32,
    w: usize,
    adv: f32,
    alpha: Vec<u8>,
}

/// The theme's font as LzGuiFont lent it (null: Inter).
static LENT: AtomicPtr<u8> = AtomicPtr::new(null_mut());

/// Draw text with the font that LzGuiFont returned, from now on. True: it is another one.
///
/// # Safety
/// `font` is 0 or what LzGuiFont returned (src/user/gui.rs).
pub unsafe fn lend_font(font: *const u8) -> bool {
    LENT.swap(font as *mut u8, Relaxed) != font as *mut u8
}

/// Both weights of the theme's font, and how large its letters are drawn beside Inter's.
fn lent_faces(font: *const u8) -> Option<([fontdue::Font; 2], f32)> {
    if font.is_null() {
        return None;
    }
    // SAFETY: `lend_font`: a length, that many bytes, then the outlines as
    // tools/mkthemefonts.py writes them. They stay mapped until the program ends.
    unsafe {
        let head = font.add(8 + (font as *const u64).read() as usize) as *const u32;
        let scale = head.read_unaligned();
        if scale == 0 {
            return None;
        }
        let (a, b) = (head.add(1).read_unaligned() as usize, head.add(2).read_unaligned() as usize);
        let at = head.add(3) as *const u8;
        let face = |at, len| fontdue::Font::from_bytes(core::slice::from_raw_parts(at, len), fontdue::FontSettings::default()).ok();
        Some(([face(at, a)?, face(at.add(a), b)?], scale as f32 / 1000.0))
    }
}

/// The letters drawn so far. An empty one costs nothing: the fonts are read when the
/// first letter is wanted.
#[derive(Default)]
pub struct Fonts {
    inter: Option<[fontdue::Font; 2]>,
    /// The theme's font, and what it was made from.
    theme: Option<([fontdue::Font; 2], f32)>,
    from: usize,
    made: BTreeMap<(char, u16, bool), Glyph>,
}

impl Fonts {
    pub fn new() -> Fonts {
        Fonts::default()
    }

    fn glyph(&mut self, c: char, size: u16, bold: bool) -> &Glyph {
        let lent = LENT.load(Relaxed);
        if self.from != lent as usize {
            (self.from, self.theme) = (lent as usize, lent_faces(lent));
            self.made.clear();
        }
        self.made.entry((c, size, bold)).or_insert_with(|| {
            let theme = self.theme.as_ref().map(|(f, scale)| (&f[bold as usize], size as f32 * scale)).filter(|(f, _)| f.lookup_glyph_index(c) != 0);
            let (face, size) = theme.unwrap_or_else(|| {
                let load = |b: &[u8]| fontdue::Font::from_bytes(b, fontdue::FontSettings::default()).expect("our own font file");
                let inter = self.inter.get_or_insert_with(|| [load(include_bytes!("../fonts/inter-regular.otf")), load(include_bytes!("../fonts/inter-semibold.otf"))]);
                (&inter[bold as usize], size as f32)
            });
            let c = if face.lookup_glyph_index(c) == 0 { '?' } else { c };
            let (m, alpha) = face.rasterize(c, size);
            Glyph { x: m.xmin, y: -(m.height as i32) - m.ymin, w: m.width, adv: m.advance_width, alpha }
        })
    }

    pub fn width(&mut self, t: &str, size: i32, bold: bool) -> i32 {
        let w: f32 = t.chars().map(|c| self.glyph(c, size as u16, bold).adv).sum();
        w as i32 + 1
    }

    /// `t` cut with "…" to fit `w` pixels.
    pub fn fit(&mut self, t: &str, size: i32, bold: bool, w: i32) -> String {
        if self.width(t, size, bold) <= w {
            return String::from(t);
        }
        let room = w as f32 - self.glyph('…', size as u16, bold).adv;
        let (mut used, mut out) = (0.0, String::new());
        for c in t.chars() {
            used += self.glyph(c, size as u16, bold).adv;
            if used > room {
                break;
            }
            out.push(c);
        }
        while out.ends_with(' ') {
            out.pop();
        }
        out.push('…');
        out
    }

    /// `t` broken into lines of at most `w` pixels.
    pub fn wrap(&mut self, t: &str, size: i32, bold: bool, w: i32) -> Vec<String> {
        let (mut lines, mut line) = (Vec::new(), String::new());
        for word in t.split(' ') {
            let mut next = line.clone();
            if !next.is_empty() {
                next.push(' ');
            }
            next.push_str(word);
            if !line.is_empty() && self.width(&next, size, bold) > w {
                lines.push(core::mem::replace(&mut line, String::from(word)));
            } else {
                line = next;
            }
        }
        lines.push(line);
        lines
    }
}

pub struct Canvas<'a> {
    pub px: &'a mut [u32],
    pub w: i32,
    pub h: i32,
    pub clip: Rect,
    pub fonts: &'a mut Fonts,
}

impl Canvas<'_> {
    fn put(&mut self, x: i32, y: i32, c: u32, a: u32) {
        if a == 0 || !self.clip.has(x, y) {
            return;
        }
        let p = &mut self.px[(y * self.w + x) as usize];
        *p = if a >= 256 { c } else { mix(*p, c, a) };
    }

    pub fn fill(&mut self, r: Rect, c: u32) {
        self.wash(r, look::paper(c), 256);
    }

    /// What is drawn at (x, y), or as near to it as `clip` allows.
    pub fn under(&self, x: i32, y: i32) -> u32 {
        let (x, y) = (x.min(self.clip.right() - 1).max(self.clip.x), y.min(self.clip.bottom() - 1).max(self.clip.y));
        self.px.get((y * self.w + x) as usize).copied().unwrap_or(0)
    }

    /// A flat box at `a`/256 strength.
    pub fn wash(&mut self, r: Rect, c: u32, a: u32) {
        let r = r.and(self.clip);
        for y in r.y..r.bottom() {
            let row = &mut self.px[(y * self.w + r.x) as usize..(y * self.w + r.x + r.w) as usize];
            if a >= 256 {
                row.fill(c);
            } else {
                row.iter_mut().for_each(|p| *p = mix(*p, c, a));
            }
        }
    }

    pub fn round(&mut self, r: Rect, rad: i32, c: u32) {
        if c == 0xFFFFFF && look::is_light() && r.w == r.h && rad * 2 >= r.w - 1 {
            // A white knob on white: a grey edge.
            self.round_a(r.inset(-1), rad + 1, 0xBCC2CE, 256);
        }
        self.round_a(r, rad, look::paper(c), 256);
    }

    /// A box with round corners at `a`/256 strength.
    pub fn round_a(&mut self, r: Rect, rad: i32, c: u32, a: u32) {
        let rad = rad.min(r.w / 2).min(r.h / 2).max(0);
        self.wash(rect(r.x, r.y + rad, r.w, r.h - 2 * rad), c, a);
        self.wash(rect(r.x + rad, r.y, r.w - 2 * rad, rad), c, a);
        self.wash(rect(r.x + rad, r.bottom() - rad, r.w - 2 * rad, rad), c, a);
        for j in 0..rad {
            for i in 0..rad {
                let (dx, dy) = (rad as f32 - i as f32 - 0.5, rad as f32 - j as f32 - 0.5);
                let cover = (rad as f32 - sqrt(dx * dx + dy * dy) + 0.5).clamp(0.0, 1.0);
                let k = (cover * a as f32) as u32;
                for (x, y) in [(r.x + i, r.y + j), (r.right() - 1 - i, r.y + j), (r.x + i, r.bottom() - 1 - j), (r.right() - 1 - i, r.bottom() - 1 - j)] {
                    self.put(x, y, c, k);
                }
            }
        }
    }

    /// Round off the corners of a picture already drawn in `r`, with what is around it.
    pub fn trim(&mut self, r: Rect, rad: i32, around: u32) {
        let around = look::paper(around);
        for j in 0..rad {
            for i in 0..rad {
                let (dx, dy) = (rad as f32 - i as f32 - 0.5, rad as f32 - j as f32 - 0.5);
                let k = ((sqrt(dx * dx + dy * dy) - rad as f32 + 0.5).clamp(0.0, 1.0) * 256.0) as u32;
                for (x, y) in [(r.x + i, r.y + j), (r.right() - 1 - i, r.y + j), (r.x + i, r.bottom() - 1 - j), (r.right() - 1 - i, r.bottom() - 1 - j)] {
                    self.put(x, y, around, k);
                }
            }
        }
    }

    /// An outline `t` pixels thick just inside `r`, drawn as `ring` around `inner`.
    pub fn ring(&mut self, r: Rect, rad: i32, t: i32, ring: u32, inner: u32) {
        self.round(r, rad, ring);
        self.round(r.inset(t), rad - t, inner);
    }

    /// Slanted two-colour background.
    pub fn slope(&mut self, r: Rect, from: u32, to: u32) {
        let all = (r.w / 2 + r.h).max(1);
        let c = r.and(self.clip);
        for y in c.y..c.bottom() {
            for x in c.x..c.right() {
                let k = ((x - r.x) / 2 + (y - r.y)) * 256 / all;
                self.px[(y * self.w + x) as usize] = mix(from, to, k as u32);
            }
        }
    }

    /// Text whose line box is `size` * 1.2 high from `y`. Returns where it ends.
    pub fn text(&mut self, x: i32, y: i32, t: &str, size: i32, bold: bool, c: u32) -> i32 {
        // Capitals end up in the middle of the line box.
        let base = y + size * 97 / 100;
        let c = look::pen(c, self.under(x, y + size * 3 / 5));
        let mut at = x as f32;
        for ch in t.chars() {
            let g = self.fonts.glyph(ch, size as u16, bold);
            let (gx, gy) = (at as i32 + g.x, base + g.y);
            at += g.adv;
            if g.w == 0 {
                continue;
            }
            for (i, &a) in g.alpha.iter().enumerate() {
                let (px, py) = (gx + (i % g.w) as i32, gy + (i / g.w) as i32);
                if a != 0 && self.clip.has(px, py) {
                    let p = &mut self.px[(py * self.w + px) as usize];
                    *p = mix(*p, c, a as u32 + (a >> 7) as u32);
                }
            }
        }
        at as i32
    }

    /// Text on one line, in the middle of `r`'s height, from its left edge, cut to fit.
    pub fn line(&mut self, r: Rect, t: &str, size: i32, bold: bool, c: u32) {
        let t = self.fonts.fit(t, size, bold, r.w);
        self.text(r.x, r.y + (r.h - size * 6 / 5) / 2, &t, size, bold, c);
    }

    pub fn centred(&mut self, r: Rect, t: &str, size: i32, bold: bool, c: u32) {
        let t = self.fonts.fit(t, size, bold, r.w);
        let w = self.fonts.width(&t, size, bold);
        self.text(r.x + (r.w - w) / 2, r.y + (r.h - size * 6 / 5) / 2, &t, size, bold, c);
    }

    pub fn right_text(&mut self, r: Rect, t: &str, size: i32, bold: bool, c: u32) {
        let w = self.fonts.width(t, size, bold);
        self.text(r.right() - w, r.y + (r.h - size * 6 / 5) / 2, t, size, bold, c);
    }

    /// A line icon in the middle of `r`, `size` pixels wide.
    pub fn icon(&mut self, r: Rect, i: Icon, size: i32, c: u32) {
        let (segs, circle) = i.shape();
        let c = look::pen(c, self.under(r.x + r.w / 2, r.y + r.h / 2));
        self.strokes(r, segs, circle, size, c);
    }

    /// Lines and a circle, as in `Icon::shape`, in the middle of `r`.
    pub fn strokes(&mut self, r: Rect, segs: &[Seg], circle: Option<(f32, f32, f32, bool)>, size: i32, c: u32) {
        let (x0, y0) = (r.x + (r.w - size) / 2, r.y + (r.h - size) / 2);
        let k = 24.0 / size as f32;
        for y in 0..size {
            for x in 0..size {
                let (px, py) = ((x as f32 + 0.5) * k, (y as f32 + 0.5) * k);
                let mut d = 99.0f32;
                for s in segs {
                    let (bx, by) = (s.2 - s.0, s.3 - s.1);
                    let (qx, qy) = (px - s.0, py - s.1);
                    let t = ((qx * bx + qy * by) / (bx * bx + by * by).max(0.001)).clamp(0.0, 1.0);
                    let (ex, ey) = (qx - bx * t, qy - by * t);
                    d = d.min(sqrt(ex * ex + ey * ey));
                }
                if let Some((cx, cy, cr, open)) = circle {
                    let (ex, ey) = (px - cx, py - cy);
                    // The reload arrow's circle is open at the top right.
                    if !(open && ex > 0.0 && ey < 0.0 && ey > -ex * 1.2) {
                        let e = sqrt(ex * ex + ey * ey) - cr;
                        d = d.min(if e < 0.0 { -e } else { e });
                    }
                }
                let a = ((1.0 - d) / k + 0.5).clamp(0.0, 1.0);
                self.put(x0 + x, y0 + y, c, (a * 256.0) as u32);
            }
        }
    }

    /// Frosted glass: what is in `r` blurred, under `tint` at `a`/256.
    pub fn glass(&mut self, r: Rect, tint: u32, a: u32) {
        const Q: i32 = 8;
        let r = r.and(self.clip);
        if r.w < Q || r.h < Q {
            return self.wash(r, tint, a);
        }
        // One average per 8 x 8 block, smoothed, then stretched back.
        let (cw, ch) = ((r.w + Q - 1) / Q, (r.h + Q - 1) / Q);
        let mut small = Vec::with_capacity((cw * ch) as usize);
        for j in 0..ch {
            for i in 0..cw {
                let mut s = [0u32; 4];
                for y in (0..Q).step_by(2) {
                    for x in (0..Q).step_by(2) {
                        let (px, py) = ((r.x + i * Q + x).min(r.right() - 1), (r.y + j * Q + y).min(r.bottom() - 1));
                        let p = self.px[(py * self.w + px) as usize];
                        s[0] += p >> 16 & 0xFF;
                        s[1] += p >> 8 & 0xFF;
                        s[2] += p & 0xFF;
                    }
                }
                small.push([s[0] / 16, s[1] / 16, s[2] / 16]);
            }
        }
        for (dx, dy) in [(1, 0), (0, 1), (1, 0), (0, 1)] {
            let from = small.clone();
            for j in 0..ch {
                for i in 0..cw {
                    let mut s = [0u32; 3];
                    for k in -3..=3 {
                        let q = from[((j + k * dy).clamp(0, ch - 1) * cw + (i + k * dx).clamp(0, cw - 1)) as usize];
                        (0..3).for_each(|n| s[n] += q[n]);
                    }
                    small[(j * cw + i) as usize] = [s[0] / 7, s[1] / 7, s[2] / 7];
                }
            }
        }
        for y in 0..r.h {
            let fy = (y - Q / 2).max(0);
            let (j, ty) = (fy / Q, (fy % Q) as u32);
            let j1 = (j + 1).min(ch - 1);
            for x in 0..r.w {
                let fx = (x - Q / 2).max(0);
                let (i, tx) = (fx / Q, (fx % Q) as u32);
                let i1 = (i + 1).min(cw - 1);
                let q = Q as u32;
                let at = |j: i32, i: i32, n: usize| small[(j * cw + i) as usize][n];
                let c = |n: usize| ((at(j, i, n) * (q - tx) + at(j, i1, n) * tx) * (q - ty) + (at(j1, i, n) * (q - tx) + at(j1, i1, n) * tx) * ty) / (q * q);
                let p = c(0) << 16 | c(1) << 8 | c(2);
                self.px[((r.y + y) * self.w + r.x + x) as usize] = mix(p, tint, a);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Back,
    Forward,
    Reload,
    Lock,
    Shield,
    Plus,
    Star,
    Split,
    Reader,
    Tune,
    Find,
    Close,
    Chevron,
    Globe,
    Shift,
    Delete,
    Hide,
    // Those the Text Editor needs too (apps/editor builds this file).
    Up,
    Undo,
    Redo,
    Side,
    Page,
    Folder,
    FindFiles,
    Drive,
    Check,
    Enter,
    Tab,
    Save,
    /// Three dots: a menu.
    More,
    /// A hat and glasses: nobody knows who it is.
    Mask,
    Clock,
    ToTray,
    Pause,
    Play,
    Copy,
    Cut,
    Picture,
    Key,
    Eye,
}

/// A line from (x, y) to (x, y).
pub type Seg = (f32, f32, f32, f32);

impl Icon {
    /// Line pieces in a 24 x 24 box, and a circle (x, y, radius, open at the top right).
    #[allow(clippy::type_complexity)]
    fn shape(self) -> (&'static [Seg], Option<(f32, f32, f32, bool)>) {
        match self {
            Icon::Back => (&[(15., 5., 8., 12.), (8., 12., 15., 19.)], None),
            Icon::Forward => (&[(9., 5., 16., 12.), (16., 12., 9., 19.)], None),
            Icon::Chevron => (&[(10., 7., 15., 12.), (15., 12., 10., 17.)], None),
            Icon::Reload => (&[(19.5, 3.5, 19.5, 8.5), (19.5, 8.5, 14.5, 8.5)], Some((12., 12.5, 7.8, true))),
            Icon::Lock => (&[(6., 11., 18., 11.), (18., 11., 18., 20.), (18., 20., 6., 20.), (6., 20., 6., 11.), (8.5, 11., 8.5, 7.5), (8.5, 7.5, 10., 5.2), (10., 5.2, 14., 5.2), (14., 5.2, 15.5, 7.5), (15.5, 7.5, 15.5, 11.)], None),
            Icon::Shield => (&[(12., 3., 19., 6.), (19., 6., 19., 11.), (19., 11., 17., 16.5), (17., 16.5, 12., 21.), (12., 21., 7., 16.5), (7., 16.5, 5., 11.), (5., 11., 5., 6.), (5., 6., 12., 3.)], None),
            Icon::Plus => (&[(12., 5., 12., 19.), (5., 12., 19., 12.)], None),
            Icon::Star => (&[(12., 3.5, 14.5, 9.), (14.5, 9., 20.5, 9.7), (20.5, 9.7, 16., 13.8), (16., 13.8, 17.2, 19.8), (17.2, 19.8, 12., 16.8), (12., 16.8, 6.8, 19.8), (6.8, 19.8, 8., 13.8), (8., 13.8, 3.5, 9.7), (3.5, 9.7, 9.5, 9.), (9.5, 9., 12., 3.5)], None),
            Icon::Save => (
                &[
                    (4., 4., 16., 4.), (16., 4., 20., 8.), (20., 8., 20., 20.), (20., 20., 4., 20.), (4., 20., 4., 4.),
                    (8., 4., 8., 9.), (8., 9., 15., 9.), (15., 9., 15., 4.), (7., 20., 7., 13.), (7., 13., 17., 13.), (17., 13., 17., 20.),
                ],
                None,
            ),
            Icon::Split => (&[(4., 5., 20., 5.), (20., 5., 20., 19.), (20., 19., 4., 19.), (4., 19., 4., 5.), (12., 5., 12., 19.)], None),
            Icon::Reader => (&[(4., 6., 20., 6.), (4., 11., 20., 11.), (4., 16., 14., 16.)], None),
            Icon::Tune => (&[(4., 8., 20., 8.), (4., 16., 20., 16.), (15., 5., 15., 11.), (9., 13., 9., 19.)], None),
            Icon::Find => (&[(15.5, 15.5, 20.5, 20.5)], Some((10.5, 10.5, 6.5, false))),
            Icon::Close => (&[(7., 7., 17., 17.), (17., 7., 7., 17.)], None),
            Icon::Globe => (&[(3.5, 12., 20.5, 12.), (12., 3.5, 8.5, 8.), (8.5, 8., 8.5, 16.), (8.5, 16., 12., 20.5), (12., 3.5, 15.5, 8.), (15.5, 8., 15.5, 16.), (15.5, 16., 12., 20.5)], Some((12., 12., 8.5, false))),
            Icon::Shift => (&[(12., 4., 4.5, 12.), (12., 4., 19.5, 12.), (4.5, 12., 9., 12.), (19.5, 12., 15., 12.), (9., 12., 9., 19.), (15., 12., 15., 19.), (9., 19., 15., 19.)], None),
            Icon::Delete => (&[(9., 6., 21., 6.), (21., 6., 21., 18.), (21., 18., 9., 18.), (9., 18., 3., 12.), (3., 12., 9., 6.), (12., 9.5, 17., 14.5), (17., 9.5, 12., 14.5)], None),
            Icon::Hide => (&[(5., 9., 12., 16.), (12., 16., 19., 9.)], None),
            Icon::Up => (&[(5., 15., 12., 8.), (12., 8., 19., 15.)], None),
            Icon::Undo => (&[(5., 9., 9.5, 4.5), (5., 9., 9.5, 13.5), (5., 9., 15., 9.), (15., 9., 18.5, 10.8), (18.5, 10.8, 19.8, 14.), (19.8, 14., 18.5, 17.2), (18.5, 17.2, 15., 19.), (15., 19., 11., 19.)], None),
            Icon::Redo => (&[(19., 9., 14.5, 4.5), (19., 9., 14.5, 13.5), (19., 9., 9., 9.), (9., 9., 5.5, 10.8), (5.5, 10.8, 4.2, 14.), (4.2, 14., 5.5, 17.2), (5.5, 17.2, 9., 19.), (9., 19., 13., 19.)], None),
            Icon::Side => (&[(4., 5., 20., 5.), (20., 5., 20., 19.), (20., 19., 4., 19.), (4., 19., 4., 5.), (9.5, 5., 9.5, 19.)], None),
            Icon::Page => (&[(6., 3.5, 14., 3.5), (14., 3.5, 18., 7.5), (18., 7.5, 18., 20.5), (18., 20.5, 6., 20.5), (6., 20.5, 6., 3.5), (13.5, 3.5, 13.5, 8.), (13.5, 8., 18., 8.)], None),
            Icon::Folder => (&[(3.5, 6., 9., 6.), (9., 6., 11., 8.), (11., 8., 20.5, 8.), (20.5, 8., 20.5, 18.5), (20.5, 18.5, 3.5, 18.5), (3.5, 18.5, 3.5, 6.)], None),
            Icon::FindFiles => (&[(3.5, 6., 9., 6.), (9., 6., 11., 8.), (11., 8., 20.5, 8.), (20.5, 8., 20.5, 11.5), (3.5, 6., 3.5, 18.5), (3.5, 18.5, 10., 18.5), (18.3, 18.3, 21.5, 21.5)], Some((15.5, 15.5, 4., false))),
            Icon::Drive => (&[(4., 7., 20., 7.), (20., 7., 20., 17.), (20., 17., 4., 17.), (4., 17., 4., 7.), (15.5, 13.5, 17., 13.5), (4., 11., 20., 11.)], None),
            Icon::Check => (&[(5., 12.5, 10., 17.5), (10., 17.5, 19., 7.)], None),
            Icon::Enter => (&[(19., 5., 19., 13.), (19., 13., 5., 13.), (5., 13., 9.5, 8.5), (5., 13., 9.5, 17.5)], None),
            Icon::More => (&[(4.4, 11.6, 5.4, 11.6), (4.4, 12.4, 5.4, 12.4), (11.5, 11.6, 12.5, 11.6), (11.5, 12.4, 12.5, 12.4), (18.6, 11.6, 19.6, 11.6), (18.6, 12.4, 19.6, 12.4)], None),
            Icon::Mask => (
                &[
                    (2.5, 11., 21.5, 11.), (6.5, 11., 8., 5.), (8., 5., 16., 5.), (16., 5., 17.5, 11.),
                    (4.5, 15., 10., 15.), (10., 15., 9., 19.), (9., 19., 5.5, 19.), (5.5, 19., 4.5, 15.), (10., 15.5, 14., 15.5),
                    (14., 15., 19.5, 15.), (19.5, 15., 18.5, 19.), (18.5, 19., 15., 19.), (15., 19., 14., 15.),
                ],
                None,
            ),
            Icon::Clock => (&[(12., 7., 12., 12.), (12., 12., 15.5, 14.)], Some((12., 12., 8.5, false))),
            Icon::ToTray => (&[(12., 4., 12., 15.), (12., 15., 7.5, 10.5), (12., 15., 16.5, 10.5), (5., 20., 19., 20.)], None),
            Icon::Pause => (&[(9., 6., 9., 18.), (15., 6., 15., 18.)], None),
            Icon::Play => (&[(8., 5.5, 18., 12.), (18., 12., 8., 18.5), (8., 18.5, 8., 5.5)], None),
            Icon::Copy => (&[(9., 8., 19., 8.), (19., 8., 19., 20.), (19., 20., 9., 20.), (9., 20., 9., 8.), (15., 4., 5., 4.), (5., 4., 5., 16.)], None),
            Icon::Cut => (&[(6., 4., 15.5, 16.), (18., 4., 8.5, 16.), (15.5, 16., 18.5, 16.), (18.5, 16., 18.5, 20.), (18.5, 20., 15.5, 20.), (15.5, 20., 15.5, 16.), (8.5, 16., 5.5, 16.), (5.5, 16., 5.5, 20.), (5.5, 20., 8.5, 20.), (8.5, 20., 8.5, 16.)], None),
            Icon::Picture => (&[(4., 5., 20., 5.), (20., 5., 20., 19.), (20., 19., 4., 19.), (4., 19., 4., 5.), (4., 16., 9., 11.), (9., 11., 14., 16.), (14., 16., 16.5, 13.5), (16.5, 13.5, 20., 17.)], Some((15.5, 9., 1.4, false))),
            Icon::Key => (&[(11.2, 12.8, 20., 4.), (17., 7., 19.5, 9.5), (14.2, 9.8, 16.2, 11.8)], Some((8., 16., 4.4, false))),
            Icon::Eye => (&[(2.5, 12., 6., 8.), (6., 8., 12., 6.), (12., 6., 18., 8.), (18., 8., 21.5, 12.), (21.5, 12., 18., 16.), (18., 16., 12., 18.), (12., 18., 6., 16.), (6., 16., 2.5, 12.)], Some((12., 12., 2.8, false))),
            Icon::Tab => (&[(4., 12., 16., 12.), (16., 12., 11.5, 7.5), (16., 12., 11.5, 16.5), (20., 6., 20., 18.)], None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What LzGuiFont lends: a font's file has the length and the letters first, then the
    /// lock screen's digits, then the outlines.
    fn lent(file: &[u8]) -> Vec<u8> {
        let text = u32::from_le_bytes(file[4..8].try_into().unwrap()) as usize;
        let two = |at: usize| u16::from_le_bytes([file[at], file[at + 1]]) as usize;
        let (h, mut at) = (two(12 + text), 14 + text);
        for _ in 0..12 {
            at += 6 + two(at + 4) * h;
        }
        [&(text as u64).to_le_bytes(), &file[8..8 + text], &file[at..]].concat()
    }

    #[test]
    fn a_themes_font_is_as_large_as_inter() {
        let x = |f: &fontdue::Font, size: f32| f.metrics('x', size).height as i32;
        let inter = fontdue::Font::from_bytes(include_bytes!("../fonts/inter-regular.otf") as &[u8], fontdue::FontSettings::default()).unwrap();
        for file in [&include_bytes!("../../../fonts/nunito/nunito.bin")[..], include_bytes!("../../../fonts/serif/serif.bin"), include_bytes!("../../../fonts/soft/soft.bin"), include_bytes!("../../../fonts/figtree/figtree.bin"), include_bytes!("../../../fonts/grotesk/grotesk.bin")] {
            let (faces, scale) = lent_faces(lent(file).as_ptr()).unwrap();
            for f in &faces {
                assert!("aZ0é…č".chars().all(|c| f.lookup_glyph_index(c) != 0));
                assert!((x(f, 100.0 * scale) - x(&inter, 100.0)).abs() <= 6, "{} beside {}", x(f, 100.0 * scale), x(&inter, 100.0));
            }
        }
        // Inter itself comes without outlines.
        assert!(lent_faces([0u64, 0].as_ptr() as *const u8).is_none());
    }
}
