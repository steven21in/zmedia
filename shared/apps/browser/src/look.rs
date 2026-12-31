//! The light look and the accent colour. Everything is drawn in the colours of the dark
//! look with the standard blue; here they become the others. Shared by the desktop
//! (src/lightlook.rs) and Zarus OS's own programs. Colours are 0x00RRGGBB.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

/// The standard accent colour.
pub const BLUE: u32 = 0x0A84FF;

static LIGHT: AtomicBool = AtomicBool::new(false);
static DARK: AtomicBool = AtomicBool::new(false);
static ACCENT: AtomicU32 = AtomicU32::new(BLUE);

/// What `LzGuiLook` answers: the accent colour, and bit 24 for the light look.
/// True: it is another look than before.
pub fn set(v: u32) -> bool {
    let (light, accent) = (v >> 24 & 1 != 0, v & 0xFF_FFFF);
    (LIGHT.swap(light, Relaxed) != light) | (ACCENT.swap(accent, Relaxed) != accent)
}

pub fn is_light() -> bool {
    LIGHT.load(Relaxed) && !DARK.load(Relaxed)
}

/// Draw dark from now on, whatever the look (a film), or no longer.
pub fn keep_dark(on: bool) {
    DARK.store(on, Relaxed);
}

/// Every shade of the accent colour the programs use (picked rows, links).
const SHADES: [u32; 15] = [
    BLUE, 0x0A4F99, 0x1F4F86, 0x24518C, 0x2A66A8, 0x2A5CB8, 0x0B2A4A, 0x1D3A66, 0x8AB4F0, 0x64B0FF, 0x9CC4F5, 0xA9BEDD, 0xC3D6EE, 0x173A63, 0x5AA9FF,
];

/// A program's colour with the accent colour chosen.
fn own(c: u32) -> u32 {
    let a = ACCENT.load(Relaxed);
    if a != BLUE && SHADES.contains(&c) { tint(c, a) } else { c }
}

/// In a program: a surface in `c`.
pub fn paper(c: u32) -> u32 {
    if is_light() && c != BLUE && SHADES.contains(&c) && high_low(c).0 < 0xC0 {
        // A picked row: a light shade of the accent colour.
        return mix(0xFF_FFFF, ACCENT.load(Relaxed), 56);
    }
    let c = own(c);
    if is_light() && c != ACCENT.load(Relaxed) { fill(c) } else { c }
}

/// In a program: letters and lines in `c` on `under`.
pub fn pen(c: u32, under: u32) -> u32 {
    let c = own(c);
    if is_light() { ink(c, under) } else { c }
}

fn parts(c: u32) -> (u32, u32, u32) {
    (c >> 16 & 0xFF, c >> 8 & 0xFF, c & 0xFF)
}

fn high_low(c: u32) -> (u32, u32) {
    let (r, g, b) = parts(c);
    (r.max(g).max(b), r.min(g).min(b))
}

/// `c`, a shade of the standard blue, as the same shade of `accent`.
pub fn tint(c: u32, accent: u32) -> u32 {
    // `c` is so much of the blue (of 256), and the rest something grey.
    let (hi, lo) = high_low(c);
    let part = ((hi - lo) * 256 / 0xF5) as i32;
    let m = |s: u32| {
        let of = |v: u32| (v >> s & 0xFF) as i32 * part / 256;
        ((((c >> s & 0xFF) as i32 - of(BLUE)).max(0) + of(accent)).min(255) as u32) << s
    };
    m(16) | m(8) | m(0)
}

/// How light a colour is to the eye, 0 to 255.
fn luma(c: u32) -> u32 {
    let (r, g, b) = parts(c);
    (r * 77 + g * 150 + b * 29) >> 8
}

/// Strong colours stay: on them, letters stay white too.
fn strong(c: u32) -> bool {
    let (hi, lo) = high_low(c);
    hi >= 0x78 && hi - lo > 60
}

/// `k` parts of 256 of `b` in `a`.
fn mix(a: u32, b: u32, k: u32) -> u32 {
    let m = |s: u32| ((a >> s & 0xFF) * (256 - k) + (b >> s & 0xFF) * k) >> 8 << s;
    m(16) | m(8) | m(0)
}

/// A surface in the light look: a page, a card, a button.
pub fn fill(c: u32) -> u32 {
    let (hi, lo) = high_low(c);
    if strong(c) || hi > 0xF0 {
        return c;
    }
    if hi >= 0xB8 {
        // A part of a drawing in the colour of letters (an arrow, a tick).
        return ink(c, 0xFF_FFFF);
    }
    if hi - lo > 26 && hi > 0x28 {
        // A dark shade of a colour (a picked row, a red button): a light one of it.
        let (r, g, b) = parts(c);
        return mix(0xFF_FFFF, (r * 235 / hi) << 16 | (g * 235 / hi) << 8 | b * 235 / hi, 56);
    }
    // Greys, by how light they were. Cards are lighter than the page they lie on, and the
    // brightest keys and the chosen part of a row of choices are white, as on paper.
    const STEPS: [(u32, u32); 14] = [
        (0, 0xF1F3F7),
        (26, 0xF1F3F7),
        (28, 0xE8EAF0),
        (31, 0xEAECF2),
        (33, 0xFFFFFF),
        (38, 0xFFFFFF),
        (41, 0xDFE2EA),
        (62, 0xDCDFE7),
        (75, 0xCBCFDA),
        (84, 0xD2D6E0),
        (90, 0xFFFFFF),
        (102, 0xFFFFFF),
        (112, 0xB9BECA),
        (184, 0xA0A6B4),
    ];
    let l = luma(c);
    let k = STEPS.iter().rposition(|s| s.0 <= l).unwrap_or(0);
    match STEPS.get(k + 1) {
        Some(&(end, to)) => mix(STEPS[k].1, to, (l - STEPS[k].0) * 256 / (end - STEPS[k].0)),
        None => STEPS[k].1,
    }
}

/// A thin line in the light look: part of a drawing (light grey before), or between things
/// (dark grey before).
pub fn line(c: u32) -> u32 {
    if (119..=0xF0).contains(&luma(c)) { ink(c, 0xFF_FFFF) } else { fill(c) }
}

/// Letters and thin lines in `c` in the light look, standing on `under` (as it is there now).
pub fn ink(c: u32, under: u32) -> u32 {
    let l = luma(c);
    if strong(under) || luma(under) < 150 {
        return c;
    }
    let (hi, lo) = high_low(c);
    if hi - lo > 45 {
        // A light colour (yellow, mint) is hard to read on white: darker.
        return if l > 125 { mix(c, 0, ((l - 125) * 256 / l).min(140)) } else { c };
    }
    match l {
        0..=64 => c,
        // Greyed out.
        65..=118 => 0xA6ABB8,
        119..=165 => 0x686E7E,
        166..=205 => 0x3E4350,
        _ => 0x171B24,
    }
}
