//! Pictures of a film: from the file's bytes to brightness and colour planes, and those,
//! scaled, to the window's pixels.

use crate::canvas::Rect;
use crate::film::{About, Codec, Coded, DAMAGED};
#[cfg(feature = "licensed")]
use rusty_h264_common::YuvFrame;
#[cfg(feature = "licensed")]
use rusty_h264_decoder::{DecodeError, Decoder};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

/// A decoded picture: a plane of brightness, two of colour (smaller, or as large).
#[derive(Clone, Default, PartialEq)]
pub struct Planes {
    pub w: usize,
    pub h: usize,
    /// The colour planes' size.
    pub cw: usize,
    pub ch: usize,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
    /// Brightness goes from 0 to 255, as in photos, not from 16 to 235.
    pub full: bool,
}

pub enum Eye {
    #[cfg(feature = "licensed")]
    H264(Box<Decoder>),
    Jpeg,
}

impl Eye {
    pub fn new(a: &About) -> Eye {
        match a.codec {
            Codec::Jpeg => Eye::Jpeg,
            // (film.rs doesn't let one come here.)
            #[cfg(not(feature = "licensed"))]
            Codec::H264 => Eye::Jpeg,
            #[cfg(feature = "licensed")]
            Codec::H264 => {
                let mut d = Box::new(Decoder::new());
                let _ = d.decode(&a.head);
                Eye::H264(d)
            }
        }
    }

    /// None: nothing to show came of it.
    pub fn see(&mut self, c: &Coded) -> Result<Option<Planes>, String> {
        match self {
            Eye::Jpeg => jpeg(&c.data).map(Some),
            #[cfg(feature = "licensed")]
            Eye::H264(d) => match d.decode(&c.data) {
                Ok(f) => Ok(f.map(|f| Planes { w: f.width, h: f.height, cw: f.width.div_ceil(2), ch: f.height.div_ceil(2), y: f.y, u: f.u, v: f.v, full: false })),
                Err(DecodeError::Unsupported(what)) => Err(format!("This video can't be played yet ({what}).")),
                Err(_) => Err(DAMAGED.into()),
            },
        }
    }

    /// A picture that isn't needed any more: its memory is used for the next one.
    #[cfg_attr(not(feature = "licensed"), allow(unused_variables))]
    pub fn back(&mut self, p: Planes) {
        #[cfg(feature = "licensed")]
        if let Eye::H264(d) = self {
            d.recycle_frame(YuvFrame { width: p.w, height: p.h, y: p.y, u: p.u, v: p.v });
        }
    }
}

/// Do no other pictures need this one? Then it can be left out when there is no time.
pub fn spare(c: &Coded) -> bool {
    let mut any = false;
    let refs = c.data.windows(5).filter(|w| w[..4] == [0, 0, 0, 1] && matches!(w[4] & 31, 1 | 5)).inspect(|_| any = true).any(|w| w[4] >> 5 & 3 != 0);
    any && !refs
}

fn jpeg(d: &[u8]) -> Result<Planes, String> {
    let to = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::YCbCr);
    let mut j = JpegDecoder::new_with_options(d, to);
    let px = j.decode().map_err(|_| DAMAGED)?;
    let (w, h) = j.dimensions().ok_or(DAMAGED)?;
    if px.len() < w * h * 3 {
        return Err(DAMAGED.into());
    }
    let plane = |k: usize| px.as_chunks::<3>().0[..w * h].iter().map(|p| p[k]).collect();
    Ok(Planes { w, h, cw: w, ch: h, y: plane(0), u: plane(1), v: plane(2), full: true })
}

impl Planes {
    /// Turned to the right by `n` quarters.
    pub fn turned(self, n: u8) -> Planes {
        if n.is_multiple_of(4) {
            return self;
        }
        let t = |d: &[u8], w: usize, h: usize| turn(d, w, h, n);
        let swap = n % 2 == 1;
        let two = |a: usize, b: usize| if swap { (b, a) } else { (a, b) };
        let ((w, h), (cw, ch)) = (two(self.w, self.h), two(self.cw, self.ch));
        Planes { w, h, cw, ch, y: t(&self.y, self.w, self.h), u: t(&self.u, self.cw, self.ch), v: t(&self.v, self.cw, self.ch), full: self.full }
    }
}

fn turn(d: &[u8], w: usize, h: usize, n: u8) -> Vec<u8> {
    if n == 2 {
        return d[..w * h].iter().rev().copied().collect();
    }
    let mut out = vec![0; w * h];
    // (In squares: a whole line across would touch all of the picture's memory.)
    const SIDE: usize = 16;
    for y0 in (0..h).step_by(SIDE) {
        for x0 in (0..w).step_by(SIDE) {
            for y in y0..(y0 + SIDE).min(h) {
                for x in x0..(x0 + SIDE).min(w) {
                    let to = if n == 1 { x * h + h - 1 - y } else { (w - 1 - x) * h + y };
                    out[to] = d[y * w + x];
                }
            }
        }
    }
    out
}

/// A plane scaled to a new width, line by line; the two lines used last are kept.
#[derive(Default)]
struct Lines {
    /// For each new pixel: the one on its left, and how much of the next (of 256).
    at: Vec<(u32, u16)>,
    /// From how many to how many, which of them the first is, and how many are made.
    size: (usize, usize, usize, usize),
    held: [(usize, Vec<u8>); 2],
    out: Vec<u8>,
}

impl Lines {
    fn begin(&mut self, w: usize, to: usize, first: usize, n: usize) {
        if self.size != (w, to, first, n) {
            self.size = (w, to, first, n);
            self.at.clear();
            self.at.extend((first..first + n).map(|x| place(x, w, to)));
            self.out.resize(n, 0);
        }
        self.held = [(usize::MAX, std::mem::take(&mut self.held[0].1)), (usize::MAX, std::mem::take(&mut self.held[1].1))];
    }

    /// Line `y` of `to_h`, from the plane `d` of `h` lines, into `out`.
    fn line(&mut self, d: &[u8], h: usize, y: usize, to_h: usize) {
        let (a, f) = place(y, h, to_h);
        let (a, b) = (a as usize, (a as usize + 1).min(h - 1));
        for n in [a, b] {
            if self.held.iter().all(|l| l.0 != n) {
                // Over the one that isn't needed.
                let k = if self.held[0].0 == a || self.held[0].0 == b { 1 } else { 0 };
                let l = &mut self.held[k];
                l.0 = n;
                wide(&d[n * self.size.0..][..self.size.0], &self.at, self.size.0 == self.size.1 && self.size.3 == self.size.0, &mut l.1);
            }
        }
        let get = |n: usize| &self.held[if self.held[0].0 == n { 0 } else { 1 }].1[..];
        let (a, b) = (get(a), get(b));
        let (p, q) = (256 - f, f);
        for ((o, &a), &b) in self.out.iter_mut().zip(a).zip(b) {
            *o = ((a as u16 * p + b as u16 * q) >> 8) as u8;
        }
    }
}

/// Where new pixel `x` of `to` lies among `n` old ones.
fn place(x: usize, n: usize, to: usize) -> (u32, u16) {
    let p = (((2 * x + 1) * n * 128 / to) as i64 - 128).clamp(0, (n as i64 - 1) * 256);
    ((p >> 8) as u32, (p & 255) as u16)
}

fn wide(d: &[u8], at: &[(u32, u16)], same: bool, out: &mut Vec<u8>) {
    out.clear();
    if same {
        out.extend_from_slice(d);
        return;
    }
    let last = d.len() - 1;
    out.extend(at.iter().map(|&(x, f)| {
        let x = (x as usize).min(last);
        let (a, b) = (d[x] as u32, d[(x + 1).min(last)] as u32);
        ((a * (256 - f as u32) + b * f as u32) >> 8) as u8
    }));
}

/// Scales pictures and turns them into pixels.
#[derive(Default)]
pub struct Painter {
    y: Lines,
    u: Lines,
    v: Lines,
}

/// How much of which plane makes red, green and blue (see `line`).
struct Mix {
    zero: i16,
    y: i16,
    rv: i16,
    gu: i16,
    gv: i16,
    bu: i16,
}

const fn mix(zero: i16, y: f32, rv: f32, gu: f32, gv: f32, bu: f32) -> Mix {
    Mix { zero, y: (y * 16384.0) as i16, rv: (rv * 8192.0) as i16, gu: (gu * 8192.0) as i16, gv: (gv * 8192.0) as i16, bu: (bu * 8192.0) as i16 }
}
/// Small videos, large ones, and photos.
const BT601: Mix = mix(16, 1.1644, 1.596, 0.3918, 0.813, 2.0172);
const BT709: Mix = mix(16, 1.1644, 1.7927, 0.2132, 0.5329, 2.1124);
const PHOTO: Mix = mix(0, 1.0, 1.402, 0.3441, 0.7141, 1.772);

/// A * b / 65536, which the processor does eight at a time.
#[inline(always)]
fn part(a: i16, b: i16) -> i16 {
    ((a as i32 * b as i32) >> 16) as i16
}

fn line(y: &[u8], u: &[u8], v: &[u8], m: &Mix, out: &mut [u32]) {
    for (((o, &y), &u), &v) in out.iter_mut().zip(y).zip(u).zip(v) {
        // (In 32nds.)
        let y = part((y as i16 - m.zero) << 7, m.y) + 16;
        let (u, v) = ((u as i16 - 128) << 8, (v as i16 - 128) << 8);
        let r = ((y + part(v, m.rv)) >> 5).clamp(0, 255);
        let g = ((y - part(u, m.gu) - part(v, m.gv)) >> 5).clamp(0, 255);
        let b = ((y + part(u, m.bu)) >> 5).clamp(0, 255);
        *o = (r as u32) << 16 | (g as u32) << 8 | b as u32;
    }
}

impl Painter {
    /// Fill `r` of the window (`wide` pixels across) with the picture.
    pub fn paint(&mut self, p: &Planes, out: &mut [u32], wide: usize, r: Rect) {
        self.paint_part(p, out, wide, r, r);
    }

    /// What of the picture at `all`, which may be larger than the window, lies in `r`.
    pub fn paint_part(&mut self, p: &Planes, out: &mut [u32], wide: usize, all: Rect, r: Rect) {
        let r = r.and(all);
        let (w, h) = (r.w.max(0) as usize, r.h.max(0) as usize);
        if w == 0 || h == 0 || p.w == 0 || p.h == 0 || r.x < 0 || r.y < 0 || r.x as usize + w > wide {
            return;
        }
        let (aw, ah) = (all.w as usize, all.h as usize);
        let (x0, y0) = ((r.x - all.x) as usize, (r.y - all.y) as usize);
        let m = if p.full { &PHOTO } else if p.h.min(p.w) > 576 { &BT709 } else { &BT601 };
        self.y.begin(p.w, aw, x0, w);
        self.u.begin(p.cw, aw, x0, w);
        self.v.begin(p.cw, aw, x0, w);
        for k in 0..h {
            let at = (r.y as usize + k) * wide + r.x as usize;
            let Some(to) = out.get_mut(at..at + w) else { return };
            self.y.line(&p.y, p.h, y0 + k, ah);
            self.u.line(&p.u, p.ch, y0 + k, ah);
            self.v.line(&p.v, p.ch, y0 + k, ah);
            line(&self.y.out, &self.u.out, &self.v.out, m, to);
        }
    }
}

/// The largest place in `r` for a picture of `w` x `h`, in its middle.
pub fn fit(w: usize, h: usize, r: Rect) -> Rect {
    let (w, h) = (w.max(1) as i64, h.max(1) as i64);
    let (nw, nh) = if w * r.h as i64 > h * r.w as i64 { (r.w as i64, h * r.w as i64 / w) } else { (w * r.h as i64 / h, r.h as i64) };
    let (nw, nh) = (nw.max(1) as i32, nh.max(1) as i32);
    Rect { x: r.x + (r.w - nw) / 2, y: r.y + (r.h - nh) / 2, w: nw, h: nh }
}
