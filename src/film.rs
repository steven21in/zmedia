//! Video files: finding the pictures in them, by time, and what they are coded in.
//! MP4 and MOV (`mp4.rs`) and AVI have a table of all pictures, Matroska files (`mkv.rs`)
//! are read one picture after the other.

use crate::mkv::Mkv;
use crate::mp4;
use std::io::SeekFrom;
use symphonia::core::io::MediaSource;

/// Does this copy decode H.264 and AAC? (Cargo.toml)
pub const LICENSED: bool = cfg!(feature = "licensed");
pub const H264: &str = "H.264";
/// The endings of video files that can be played.
pub const KINDS: [&str; 7] = ["mp4", "m4v", "mov", "mkv", "webm", "avi", "3gp"];
/// The largest picture taken from a file (bytes).
const PICTURE_MAX: usize = 32 << 20;
/// The largest picture shown (pixels): 4K.
const PIXELS_MAX: usize = 4096 * 2304;
pub const DAMAGED: &str = "This file is damaged, or not a video.";
const UNREAD: &str = "The file could not be read. Is its drive still there?";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Codec {
    H264,
    /// Each picture is a JPEG of its own.
    Jpeg,
}

/// Where a picture is in the file. Times in microseconds from the film's start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub at: u64,
    pub size: u32,
    /// When it is decoded, and when it is shown.
    pub dts: i64,
    pub pts: i64,
    /// It needs no other picture.
    pub key: bool,
}

/// What a file says about its pictures.
#[derive(Clone, Debug, PartialEq)]
pub struct About {
    pub codec: Codec,
    pub w: usize,
    pub h: usize,
    /// Microseconds.
    pub len: i64,
    /// Quarter turns to the right a picture needs (phones film on their side).
    pub turns: u8,
    /// H.264's settings, as a decoder wants them, and how many bytes tell a unit's length.
    pub head: Vec<u8>,
    pub unit: usize,
}

/// A picture as it is in the file, ready for a decoder.
pub struct Coded {
    pub data: Vec<u8>,
    pub dts: Option<i64>,
    pub pts: i64,
    pub key: bool,
}

enum From {
    Table { src: Box<dyn MediaSource>, all: Vec<Sample>, next: usize },
    Mkv(Mkv),
}

pub struct Film {
    from: From,
    pub about: About,
}

/// "HEVC (H.265)" for a file's name of a coding.
pub fn coding(cc: &[u8; 4]) -> Result<Codec, String> {
    let other = match cc {
        b"avc1" | b"avc3" | b"H264" | b"h264" | b"X264" | b"x264" if LICENSED => return Ok(Codec::H264),
        b"avc1" | b"avc3" | b"H264" | b"h264" | b"X264" | b"x264" => H264,
        b"MJPG" | b"mjpg" | b"jpeg" | b"mjpa" => return Ok(Codec::Jpeg),
        b"hvc1" | b"hev1" | b"dvh1" | b"dvhe" => "H.265 (HEVC)",
        b"av01" => "AV1",
        b"vp09" => "VP9",
        b"vp08" => "VP8",
        b"mp4v" | b"XVID" | b"xvid" | b"DIVX" | b"divx" | b"DX50" | b"FMP4" => "MPEG-4 (DivX)",
        _ => return Err("This kind of video can't be played yet.".into()),
    };
    Err(cannot(other))
}

pub fn cannot(what: &str) -> String {
    if !LICENSED {
        return format!("This video is in {what}, which this version of Video can't play yet.");
    }
    format!("This video is in {what}, which can't be played yet. H.264 videos can.")
}

pub fn read_at(src: &mut dyn MediaSource, at: u64, n: usize) -> Result<Vec<u8>, String> {
    let mut d = vec![0; n];
    src.seek(SeekFrom::Start(at)).and_then(|_| src.read_exact(&mut d)).map_err(|e| if e.kind() == std::io::ErrorKind::UnexpectedEof { DAMAGED } else { UNREAD })?;
    Ok(d)
}

impl Film {
    pub fn open(mut src: Box<dyn MediaSource>) -> Result<Film, String> {
        let start = read_at(&mut *src, 0, 12)?;
        let film = if &start[..4] == b"RIFF" && &start[8..] == b"AVI " {
            let (about, all) = avi(&mut *src)?;
            Film { about, from: From::Table { src, all, next: 0 } }
        } else if start[..4] == [0x1A, 0x45, 0xDF, 0xA3] {
            let (about, m) = Mkv::open(src)?;
            Film { about, from: From::Mkv(m) }
        } else if mp4::is_box(&start[4..8]) {
            let (about, all) = mp4::read(&mut *src)?;
            Film { about, from: From::Table { src, all, next: 0 } }
        } else {
            return Err(DAMAGED.into());
        };
        if let From::Table { all, .. } = &film.from {
            if all.is_empty() {
                return Err("There are no pictures in this file.".into());
            }
        }
        if film.about.w * film.about.h > PIXELS_MAX {
            return Err(format!("This video is too large ({} x {}) to play here.", film.about.w, film.about.h));
        }
        Ok(film)
    }

    /// The next picture, in the order they are decoded. None: the end.
    pub fn next(&mut self) -> Result<Option<Coded>, String> {
        match &mut self.from {
            From::Table { src, all, next } => {
                let Some(&s) = all.get(*next) else { return Ok(None) };
                *next += 1;
                if s.size as usize > PICTURE_MAX {
                    return Err(DAMAGED.into());
                }
                let data = match read_at(&mut **src, s.at, s.size as usize) {
                    Ok(d) => d,
                    // (A film cut short plays as far as it goes.)
                    Err(e) if e == DAMAGED => return Ok(None),
                    Err(e) => return Err(e),
                };
                let data = if self.about.unit > 0 { units(&data, self.about.unit) } else { data };
                Ok(Some(Coded { data, dts: Some(s.dts), pts: s.pts, key: s.key }))
            }
            From::Mkv(m) => Ok(m.next()?.map(|(d, pts, key)| Coded { data: units(&d, self.about.unit), dts: None, pts, key })),
        }
    }

    /// Go to the last picture at or before `us` that needs no other one.
    pub fn seek(&mut self, us: i64) -> Result<(), String> {
        match &mut self.from {
            From::Table { all, next, .. } => {
                // (Pictures are in decoding order; the key ones are in both orders.)
                let k = all.iter().enumerate().filter(|(_, s)| s.key).take_while(|(k, s)| *k == 0 || s.pts <= us).last();
                *next = k.map_or(0, |(k, _)| k);
                Ok(())
            }
            From::Mkv(m) => m.seek(us),
        }
    }

    /// Is there a picture that needs no other after `from`, up to `to`?
    pub fn key_between(&self, from: i64, to: i64) -> bool {
        match &self.from {
            From::Table { all, .. } => all.iter().any(|s| s.key && s.pts > from && s.pts <= to),
            _ => false,
        }
    }

    /// How many pictures a second, about.
    pub fn rate(&self) -> Option<f32> {
        match &self.from {
            From::Table { all, .. } if self.about.len > 0 => Some(all.len() as f32 * 1e6 / self.about.len as f32),
            _ => None,
        }
    }
}

/// A picture's units, each after its length in a file, each after a start mark for the decoder.
fn units(d: &[u8], unit: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(d.len() + 16);
    let mut rest = d;
    while let Some((n, more)) = rest.split_at_checked(unit) {
        let n = n.iter().fold(0usize, |a, &b| a << 8 | b as usize);
        let Some((u, more)) = more.split_at_checked(n) else { break };
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(u);
        rest = more;
    }
    out
}

// ---- AVI ----

/// The pictures of an AVI file, by its index, or by walking through it.
fn avi(src: &mut dyn MediaSource) -> Result<(About, Vec<Sample>), String> {
    let size = src.byte_len().unwrap_or(0);
    let word = |d: &[u8], at: usize| d.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (mut about, mut stream, mut us) = (None, 0u8, 0i64);
    let mut at = 12u64;
    let (mut movi, mut index) = (0..0, vec![]);
    while at + 12 <= size {
        let h = read_at(src, at, 12)?;
        let (n, body) = (word(&h, 4) as u64, at + 8);
        if &h[..4] == b"LIST" && &h[8..] == b"hdrl" {
            let d = read_at(src, body, n.min(1 << 20) as usize)?;
            (about, stream, us) = avi_head(&d)?;
        } else if &h[..4] == b"LIST" && &h[8..] == b"movi" {
            movi = body..(body + n).min(size);
        } else if &h[..4] == b"idx1" && n < 64 << 20 {
            index = read_at(src, body, n.min(size - body) as usize)?;
        }
        at = body + n + (n & 1);
    }
    let about: About = about.ok_or(DAMAGED)?;
    let name = [b'0' + stream / 10, b'0' + stream % 10, b'd'];
    let mut all: Vec<(u64, u32, bool)> = vec![];
    // (Places in the index count from "movi", or from the file's start.)
    let zero = index.chunks_exact(16).next().map_or(0, |e| if (word(e, 8) as u64) < movi.start { movi.start } else { 0 });
    for e in index.chunks_exact(16).filter(|e| e[..3] == name) {
        all.push((zero + word(e, 8) as u64 + 8, word(e, 12), word(e, 4) & 0x10 != 0));
    }
    if all.is_empty() {
        let mut at = movi.start + 4;
        while at + 8 <= movi.end {
            let h = read_at(src, at, 8)?;
            let n = word(&h, 4);
            if h[..3] == name {
                all.push((at + 8, n, about.codec == Codec::Jpeg || all.is_empty()));
            }
            // ("rec " lists hold more pieces: step inside.)
            at += if &h[..4] == b"LIST" { 12 } else { 8 + n as u64 + (n & 1) as u64 };
        }
    }
    let all: Vec<Sample> = all.into_iter().enumerate().map(|(k, (at, size, key))| Sample { at, size, dts: k as i64 * us, pts: k as i64 * us, key: key || about.codec == Codec::Jpeg }).filter(|s| s.size > 0).collect();
    Ok((About { len: all.last().map_or(0, |s| s.pts + us), ..about }, all))
}

/// From an AVI's "hdrl" list: the pictures, their stream's number, microseconds each.
fn avi_head(d: &[u8]) -> Result<(Option<About>, u8, i64), String> {
    let word = |at: usize| d.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (mut at, mut streams, mut us) = (4, 0u8, 0i64);
    let mut video = false;
    while at + 8 <= d.len() {
        let n = word(at + 4) as usize;
        let id = &d[at..at + 4];
        let b = at + 8;
        match id {
            b"LIST" => {
                at += 12;
                continue;
            }
            b"strh" => {
                video = d.get(b..b + 4) == Some(b"vids");
                streams += 1;
                let (scale, rate) = (word(b + 20) as i64, word(b + 24) as i64);
                us = if rate > 0 { scale * 1_000_000 / rate } else { 0 };
            }
            b"strf" if video => {
                let cc = word(b + 16).to_le_bytes();
                let codec = coding(&cc)?;
                let (w, h) = (word(b + 4) as i32, word(b + 8) as i32);
                let us = us.clamp(1_000, 10_000_000);
                let about = About { codec, w: w.unsigned_abs() as usize, h: h.unsigned_abs() as usize, len: 0, turns: 0, head: vec![], unit: 0 };
                return Ok((Some(about), streams - 1, us));
            }
            _ => {}
        }
        at = b + n + (n & 1);
    }
    Err("There are no pictures in this file.".into())
}
