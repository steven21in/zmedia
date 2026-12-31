//! Album pictures: the one in the file or its folder, or one made up from the album's name.

use crate::Host;
use crate::canvas::{Canvas, Rect, mix};
use crate::decode;
use crate::library::{Song, fold};
use std::collections::HashMap;
use std::rc::Rc;

/// A square picture.
pub struct Pic {
    pub side: usize,
    pub px: Vec<u32>,
}

/// The side covers are kept at; the window shows them smaller.
const SIDE: usize = 400;
/// Covers kept at `SIDE`, and small ones for lists.
const LARGE_MAX: usize = 24;
const SMALL_MAX: usize = 600;

#[derive(Default)]
pub struct Covers {
    /// By album; None: it has none.
    large: HashMap<String, Option<Rc<Pic>>>,
    /// By album and side.
    small: HashMap<(String, usize), Rc<Pic>>,
    /// Albums whose cover something on the screen waits for.
    pub wanted: Vec<(String, Song)>,
}

/// Songs of an album in one folder share a cover; songs of no album have their own.
pub fn key(s: &Song) -> String {
    if s.album.is_empty() { format!("{}/{}", s.to, s.file) } else { format!("{}|{}", s.to, fold(&s.album)) }
}

impl Covers {
    /// `song`'s cover, `side` pixels wide; while it isn't read yet, a made-up one.
    pub fn get(&mut self, song: &Song, side: usize) -> Rc<Pic> {
        let k = key(song);
        if let Some(p) = self.small.get(&(k.clone(), side)) {
            return p.clone();
        }
        match self.large.get(&k) {
            Some(large) => {
                let p = Rc::new(large.as_ref().map_or_else(|| made(name_of(song), side), |l| shrink(l, side)));
                if self.small.len() >= SMALL_MAX {
                    self.small.clear();
                }
                self.small.insert((k, side), p.clone());
                p
            }
            None => {
                if !self.wanted.iter().any(|w| w.0 == k) {
                    self.wanted.push((k, song.clone()));
                }
                Rc::new(made(name_of(song), side))
            }
        }
    }

    /// The made-up cover of something that has no file.
    pub fn made(&mut self, s: &Song, side: usize) -> Rc<Pic> {
        if self.small.len() >= SMALL_MAX {
            self.small.clear();
        }
        self.small.entry((format!("made|{}", s.title), side)).or_insert_with(|| Rc::new(made(&s.title, side))).clone()
    }

    /// Read one of the covers waited for. True: there was one.
    pub fn read_on(&mut self, host: &mut dyn Host) -> bool {
        let Some((k, song)) = self.wanted.pop() else { return false };
        let pic = read(host, &song).map(Rc::new);
        if self.large.len() >= LARGE_MAX {
            // (Those with a picture are the large ones to keep. They can be read again.)
            self.large.retain(|_, p| p.is_none());
        }
        self.large.insert(k, pic);
        true
    }
}

fn read(host: &mut dyn Host, s: &Song) -> Option<Pic> {
    let own = host.open(&s.to, &s.file).ok().and_then(|f| decode::info(f, &s.file, true).ok()).and_then(|i| i.cover);
    let square = |d: &[u8]| picture(d).map(|(w, h, px)| crop(&px, w, h, SIDE));
    if let Some(p) = own.and_then(|d| square(&d)) {
        return Some(p);
    }
    let names = ["cover.jpg", "folder.jpg", "cover.png", "folder.png", "front.jpg", "album.jpg"];
    let rows = host.list(&s.to).ok()?;
    let e = names.iter().find_map(|n| rows.iter().find(|r| !r.dir && r.name.eq_ignore_ascii_case(n) && r.size < 24 << 20))?;
    let mut d = Vec::new();
    std::io::Read::read_to_end(&mut host.open(&s.to, &e.name).ok()?, &mut d).ok()?;
    square(&d)
}

/// The pixels of a JPEG or PNG file.
fn picture(d: &[u8]) -> Option<(usize, usize, Vec<u32>)> {
    const MOST: usize = 6000;
    let rgb = |r: u8, g: u8, b: u8| (r as u32) << 16 | (g as u32) << 8 | b as u32;
    let (w, h, n, b) = if d.starts_with(&[0x89, b'P', b'N', b'G']) {
        let opt = zune_png::zune_core::options::DecoderOptions::default().set_max_width(MOST).set_max_height(MOST).png_set_strip_to_8bit(true);
        let mut p = zune_png::PngDecoder::new_with_options(d, opt);
        let b = p.decode().ok()?.u8()?;
        let (w, h) = p.get_dimensions()?;
        (w, h, p.get_colorspace()?.num_components(), b)
    } else {
        let opt = zune_jpeg::zune_core::options::DecoderOptions::default().set_max_width(MOST).set_max_height(MOST).jpeg_set_out_colorspace(zune_jpeg::zune_core::colorspace::ColorSpace::RGB);
        let mut p = zune_jpeg::JpegDecoder::new_with_options(d, opt);
        let b = p.decode().ok()?;
        let (w, h) = p.dimensions()?;
        (w, h, 3, b)
    };
    if w == 0 || h == 0 || b.len() < w * h * n {
        return None;
    }
    let px = b.chunks_exact(n).take(w * h).map(|c| match n {
        1 => rgb(c[0], c[0], c[0]),
        2 => mix(0, rgb(c[0], c[0], c[0]), c[1] as u32 + 1),
        3 => rgb(c[0], c[1], c[2]),
        _ => mix(0, rgb(c[0], c[1], c[2]), c[3] as u32 + 1),
    });
    Some((w, h, px.collect()))
}

/// The middle square of a picture, `side` wide.
fn crop(px: &[u32], w: usize, h: usize, side: usize) -> Pic {
    let s = w.min(h);
    let (x0, y0) = ((w - s) / 2, (h - s) / 2);
    scale(|x, y| px[(y0 + y) * w + x0 + x], s, side)
}

fn shrink(p: &Pic, side: usize) -> Pic {
    scale(|x, y| p.px[y * p.side + x], p.side, side)
}

/// Each new pixel is the average of those it covers.
fn scale(at: impl Fn(usize, usize) -> u32, from: usize, side: usize) -> Pic {
    let mut px = Vec::with_capacity(side * side);
    let span = |i: usize| {
        let a = i * from / side;
        a..((i + 1) * from / side).max(a + 1)
    };
    for y in 0..side {
        for x in 0..side {
            let (mut sum, mut n) = ([0u32; 3], 0);
            for yy in span(y) {
                for xx in span(x) {
                    let p = at(xx, yy);
                    sum = [sum[0] + (p >> 16 & 0xFF), sum[1] + (p >> 8 & 0xFF), sum[2] + (p & 0xFF)];
                    n += 1;
                }
            }
            px.push((sum[0] / n) << 16 | (sum[1] / n) << 8 | sum[2] / n);
        }
    }
    Pic { side, px }
}

fn name_of(s: &Song) -> &str {
    if s.album.is_empty() { &s.title } else { &s.album }
}

/// Sky, sun or moon, and hills: top, bottom, sun, near hill, far hill.
const SCENES: [[u32; 5]; 6] = [
    [0x3FA6DE, 0x1F5F94, 0xC8F1FF, 0x1A3E6B, 0x22507F],
    [0xF29A6B, 0xA0527F, 0xFFD98F, 0x5E2F80, 0x7E4090],
    [0x5FC28E, 0x2B7D63, 0xE9FFC2, 0x15463F, 0x1F5F52],
    [0xE8554B, 0x8A2A44, 0xFFC6A8, 0x45163A, 0x611F40],
    [0x8B7BFF, 0x4A3BA8, 0xE3DCFF, 0x241C5E, 0x32287A],
    [0xE0B65A, 0x9A6A2C, 0xFFF0B8, 0x4F3315, 0x6B481F],
];

/// A cover for music without one: the same for the same name.
fn made(name: &str, side: usize) -> Pic {
    let seed = fold(name).bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    let c = SCENES[(seed >> 8) as usize % SCENES.len()];
    let s = side as f32;
    let (sx, sy, sr) = (s * (0.3 + (seed >> 20 & 31) as f32 / 80.0), s * 0.36, s * 0.15);
    let turn = (seed >> 30 & 63) as f32 / 10.0;
    let wave = |x: f32, base: f32, high: f32, off: f32| s * (base + high * libm::sinf(x / s * 5.0 + turn + off));
    let mut px = Vec::with_capacity(side * side);
    let rows: Vec<(f32, f32)> = (0..side).map(|x| (wave(x as f32, 0.69, 0.08, 0.0), wave(x as f32, 0.79, 0.05, 2.0))).collect();
    let cover = |d: f32| ((d + 0.5).clamp(0.0, 1.0) * 256.0) as u32;
    for y in 0..side {
        let sky = mix(c[0], c[1], (y * 256 / side) as u32);
        for (x, hill) in rows.iter().enumerate() {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let (dx, dy) = (fx - sx, fy - sy);
            let mut p = mix(sky, c[2], cover(sr - crate::canvas::sqrt(dx * dx + dy * dy)));
            p = mix(p, c[4], cover(fy - hill.0));
            px.push(mix(p, c[3], cover(fy - hill.1)));
        }
    }
    Pic { side, px }
}

/// Draw `p` at the top left of `r`, with round corners against `around`.
pub fn draw(c: &mut Canvas, p: &Pic, r: Rect, rad: i32, around: u32) {
    let side = p.side as i32;
    let seen = Rect { x: r.x, y: r.y, w: side.min(r.w), h: side.min(r.h) }.and(c.clip);
    for y in seen.y..seen.bottom() {
        let from = ((y - r.y) * side + seen.x - r.x) as usize;
        let to = (y * c.w + seen.x) as usize;
        let n = seen.w.max(0) as usize;
        c.px[to..to + n].copy_from_slice(&p.px[from..from + n]);
    }
    c.trim(Rect { x: r.x, y: r.y, w: side, h: side }, rad, around);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{Fake, HOME, sample, tagged};

    #[test]
    fn covers_come_from_the_file_the_folder_or_the_name() {
        let mut h = Fake::new(10, 10);
        h.song("a/x.mp3", &sample("tone.mp3"));
        h.song("b/y.wav", &tagged("Y", "", "Album", 0));
        h.song("b/Folder.png", &sample("red.png"));
        h.song("c/z.wav", &tagged("Z", "", "Other", 0));
        let mut c = Covers::default();
        let song = |d: &str, f: &str| Song { to: format!("{HOME}{d}"), file: f.into(), title: f.into(), ..Default::default() };
        for (s, own) in [(song("a", "x.mp3"), true), (song("b", "y.wav"), true), (song("c", "z.wav"), false)] {
            let made_up = c.get(&s, 40).px.clone();
            assert!(c.read_on(&mut h) && !c.read_on(&mut h));
            let p = c.get(&s, 40);
            assert_eq!((p.side, p.px.len(), p.px != made_up), (40, 1600, own));
            assert!(c.wanted.is_empty());
        }
        assert_eq!(c.get(&song("b", "y.wav"), 40).px[820], 0xFF0000);
    }

    #[test]
    fn damaged_pictures_are_none() {
        let d = sample("red.png");
        assert!(picture(&d).is_some_and(|p| (p.0, p.1) == (8, 6)));
        assert!(picture(&d[..d.len() / 2]).is_none() && picture(b"abc").is_none() && picture(&[]).is_none());
    }
}
