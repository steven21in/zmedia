//! Matroska files (MKV): their pictures, one after the other, and where to start for a
//! jump. (Symphonia reads their sound; its jumps don't stop at a picture that needs no other.)

use crate::film::{H264, LICENSED, About, Codec, DAMAGED, cannot, read_at};
use crate::mp4::settings;
use symphonia::core::io::MediaSource;

const INFO: u32 = 0x1549_A966;
const TRACKS: u32 = 0x1654_AE6B;
const CUES: u32 = 0x1C53_BB6B;
const CLUSTER: u32 = 0x1F43_B675;
const SEEK_HEAD: u32 = 0x114D_9B74;
const SEGMENT: u32 = 0x1853_8067;
const GROUP: u32 = 0xA0;
/// The largest list or picture read (bytes).
const MOST: u64 = 64 << 20;

/// An element's name, where its contents are, and their length (MAX: not known).
#[derive(Clone, Copy, Debug)]
struct Head {
    id: u32,
    at: u64,
    len: u64,
}

impl Head {
    fn end(&self) -> u64 {
        self.at.saturating_add(self.len)
    }
}

/// A number of 1 to 8 bytes, and how many. `whole`: with the mark of its length, as names are kept.
fn number(d: &[u8], whole: bool) -> Option<(u64, usize)> {
    let first = *d.first()?;
    let n = first.leading_zeros() as usize + 1;
    if n > 8 || d.len() < n {
        return None;
    }
    let mut v = if whole { first as u64 } else { first as u64 & ((1u64 << (8 - n)) - 1) };
    let mut ones = v == (1u64 << (8 - n)) - 1;
    for &b in &d[1..n] {
        v = v << 8 | b as u64;
        ones &= b == 255;
    }
    Some((if ones && !whole { u64::MAX } else { v }, n))
}

fn head(d: &[u8], at: u64) -> Option<Head> {
    let (id, a) = number(d, true)?;
    let (len, b) = number(&d[a..], false)?;
    Some(Head { id: u32::try_from(id).ok()?, at: at + (a + b) as u64, len })
}

/// The elements in `d`: name and contents.
fn elements(d: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let h = head(&d[at..], at as u64)?;
        let b = d.get(h.at as usize..h.end().min(d.len() as u64) as usize)?;
        at = (h.end().min(d.len() as u64)) as usize;
        Some((h.id, b))
    })
}

fn find(d: &[u8], id: u32) -> Option<&[u8]> {
    elements(d).find(|e| e.0 == id).map(|e| e.1)
}

fn uint(d: &[u8]) -> u64 {
    d.iter().take(8).fold(0, |a, &b| a << 8 | b as u64)
}

fn float(d: &[u8]) -> f64 {
    match d.len() {
        4 => f32::from_bits(uint(d) as u32) as f64,
        8 => f64::from_bits(uint(d)),
        _ => 0.,
    }
}

pub struct Mkv {
    src: Box<dyn MediaSource>,
    /// The number the pictures' blocks have.
    track: u64,
    /// Nanoseconds a tick.
    scale: i64,
    /// Where the clusters begin, and the file ends.
    first: u64,
    size: u64,
    /// Places to start from: time (us) and cluster.
    cues: Vec<(i64, u64)>,
    at: u64,
    /// The time of the cluster we are in, in ticks.
    time: i64,
    /// After a jump: nothing before a picture that needs no other.
    fresh: bool,
}

impl Mkv {
    pub fn open(src: Box<dyn MediaSource>) -> Result<(About, Mkv), String> {
        let size = src.byte_len().ok_or(DAMAGED)?;
        let mut m = Mkv { src, track: 0, scale: 1_000_000, first: 0, size, cues: vec![], at: 0, time: 0, fresh: false };
        let file = m.head(0)?.ok_or(DAMAGED)?;
        let segment = m.head(file.end())?.filter(|h| h.id == SEGMENT).ok_or(DAMAGED)?;
        let (mut len, mut about, mut cues) = (0., None, vec![]);
        let mut wanted = None;
        let mut at = segment.at;
        while let Some(h) = m.head(at)? {
            match h.id {
                CLUSTER => {
                    m.first = at;
                    break;
                }
                INFO | TRACKS | CUES | SEEK_HEAD if h.len <= MOST => {
                    let d = read_at(&mut *m.src, h.at, h.len as usize)?;
                    match h.id {
                        INFO => {
                            m.scale = find(&d, 0x2A_D7B1).map_or(1_000_000, uint) as i64;
                            len = find(&d, 0x4489).map_or(0., float);
                        }
                        TRACKS => about = Some(m.tracks(&d)?),
                        CUES => cues = d,
                        // Where the cues are, if they come last.
                        _ => wanted = elements(&d).filter(|e| e.0 == 0x4DBB).find(|e| find(e.1, 0x53AB) == Some(&CUES.to_be_bytes())).and_then(|e| find(e.1, 0x53AC)).map(uint),
                    }
                }
                _ => {}
            }
            at = h.end();
        }
        if cues.is_empty() {
            if let Some(h) = wanted.and_then(|w| m.head(segment.at.saturating_add(w)).ok().flatten()).filter(|h| h.id == CUES && h.len <= MOST) {
                cues = read_at(&mut *m.src, h.at, h.len as usize).unwrap_or_default();
            }
        }
        for (_, c) in elements(&cues).filter(|c| c.0 == 0xBB) {
            let place = elements(c).filter(|p| p.0 == 0xB7).find(|p| find(p.1, 0xF7).map(uint) == Some(m.track)).and_then(|p| find(p.1, 0xF1));
            if let (Some(t), Some(p)) = (find(c, 0xB3), place) {
                m.cues.push((m.us(uint(t) as i64), segment.at.saturating_add(uint(p))));
            }
        }
        let mut about: About = about.ok_or(DAMAGED)?;
        if m.first == 0 {
            return Err(DAMAGED.into());
        }
        m.at = m.first;
        about.len = (len * m.scale as f64 / 1000.) as i64;
        if about.len == 0 {
            // (A recording that was cut off, or a stream.)
            about.len = m.last()?;
        }
        Ok((about, m))
    }

    fn us(&self, ticks: i64) -> i64 {
        (ticks as i128 * self.scale as i128 / 1000) as i64
    }

    /// The element at `at`; None: the file ends there.
    fn head(&mut self, at: u64) -> Result<Option<Head>, String> {
        if at.saturating_add(2) > self.size {
            return Ok(None);
        }
        let d = read_at(&mut *self.src, at, 12.min(self.size - at) as usize)?;
        Ok(head(&d, at))
    }

    fn tracks(&mut self, d: &[u8]) -> Result<About, String> {
        let t = elements(d).filter(|t| t.0 == 0xAE).find(|t| find(t.1, 0x83).map(uint) == Some(1)).ok_or("There are no pictures in this file.")?.1;
        self.track = find(t, 0xD7).map(uint).ok_or(DAMAGED)?;
        let codec = find(t, 0x86).unwrap_or(&[]);
        let what = match codec {
            b"V_MPEG4/ISO/AVC" => (!LICENSED).then_some(H264),
            b"V_MPEGH/ISO/HEVC" => Some("H.265 (HEVC)"),
            b"V_AV1" => Some("AV1"),
            b"V_VP9" => Some("VP9"),
            b"V_VP8" => Some("VP8"),
            _ if codec.starts_with(b"V_MPEG4") => Some("MPEG-4 (DivX)"),
            _ => return Err("This kind of video can't be played yet.".into()),
        };
        if let Some(what) = what {
            return Err(cannot(what));
        }
        let (unit, head) = find(t, 0x63A2).and_then(settings).ok_or(DAMAGED)?;
        let v = find(t, 0xE0).ok_or(DAMAGED)?;
        let n = |id: u32| find(v, id).map_or(0, uint) as usize;
        Ok(About { codec: Codec::H264, w: n(0xB0), h: n(0xBA), len: 0, turns: 0, head, unit })
    }

    /// The clusters' times, from cluster to cluster: the last one that `ok` likes.
    fn walk(&mut self, ok: impl Fn(i64) -> bool) -> Result<(i64, u64), String> {
        let (mut at, mut best) = (self.first, (0, self.first));
        while let Some(h) = self.head(at)? {
            if h.id == CLUSTER {
                let d = read_at(&mut *self.src, h.at, 32.min(self.size - h.at) as usize)?;
                let t = self.us(find(&d, 0xE7).map_or(0, uint) as i64);
                if !ok(t) {
                    break;
                }
                best = (t, at);
            }
            at = h.end();
        }
        Ok(best)
    }

    fn last(&mut self) -> Result<i64, String> {
        Ok(self.walk(|_| true)?.0 + 1_000_000)
    }

    pub fn seek(&mut self, us: i64) -> Result<(), String> {
        self.at = match self.cues.iter().take_while(|c| c.0 <= us).last() {
            Some(c) => c.1,
            None if self.cues.is_empty() => self.walk(|t| t <= us)?.1,
            None => self.first,
        };
        self.fresh = true;
        Ok(())
    }

    /// The next picture: its bytes, when it is shown (us), and whether it needs no other.
    pub fn next(&mut self) -> Result<Option<(Vec<u8>, i64, bool)>, String> {
        while let Some(h) = self.head(self.at)? {
            match h.id {
                // (Step inside; a block group holds a block.)
                CLUSTER => self.at = h.at,
                0xE7 if h.len <= 8 => {
                    self.time = uint(&read_at(&mut *self.src, h.at, h.len as usize)?) as i64;
                    self.at = h.end();
                }
                0xA3 | GROUP => {
                    self.at = h.end();
                    if h.end() > self.size {
                        return Ok(None); // cut off
                    }
                    if h.len > MOST {
                        return Err(DAMAGED.into());
                    }
                    // (Most blocks are sound: look at whose it is first.)
                    let top = read_at(&mut *self.src, h.at, 16.min(h.len) as usize)?;
                    let whose = if h.id == GROUP { head(&top, 0).filter(|b| b.id == 0xA1).and_then(|b| number(top.get(b.at as usize..)?, false)) } else { number(&top, false) };
                    if whose.is_some_and(|w| w.0 != self.track) {
                        continue;
                    }
                    let d = read_at(&mut *self.src, h.at, h.len as usize)?;
                    let (b, first) = if h.id == GROUP { (find(&d, 0xA1), find(&d, 0xFB).is_none()) } else { (Some(&d[..]), false) };
                    let Some((b, (who, n))) = b.and_then(|b| Some((b, number(b, false)?))) else { continue };
                    let Some(rest) = b.get(n..).filter(|r| who == self.track && r.len() > 3) else { continue };
                    let key = first || h.id != GROUP && rest[2] & 0x80 != 0;
                    if self.fresh && !key {
                        continue;
                    }
                    self.fresh = false;
                    let t = self.time + i16::from_be_bytes([rest[0], rest[1]]) as i64;
                    return Ok(Some((rest[3..].to_vec(), self.us(t), key)));
                }
                _ => self.at = h.end(),
            }
        }
        Ok(None)
    }
}
