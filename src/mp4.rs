//! MP4 and MOV files: the table of their pictures. (Symphonia reads their sound, but
//! doesn't say when a picture is shown, nor which ones to start from.)

use crate::film::{About, Codec, DAMAGED, Sample, coding, read_at};
use symphonia::core::io::MediaSource;

/// The largest description of a film ("moov") read: hours of it.
const MOOV_MAX: u64 = 128 << 20;
const SAMPLES_MAX: usize = 4_000_000;

fn be(d: &[u8], at: usize, n: usize) -> u64 {
    d.get(at..at + n).map_or(0, |b| b.iter().fold(0, |a, &x| a << 8 | x as u64))
}

fn u32_(d: &[u8], at: usize) -> u32 {
    be(d, at, 4) as u32
}

/// Does a file that begins with this box look like one of these?
pub fn is_box(name: &[u8]) -> bool {
    matches!(name, b"ftyp" | b"moov" | b"mdat" | b"free" | b"skip" | b"wide" | b"pnot")
}

/// The boxes in `d`: name and contents.
fn boxes(d: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let h = d.get(at..at + 8)?;
        let (mut n, mut head) = (be(h, 0, 4) as usize, 8);
        if n == 1 {
            (n, head) = (be(d, at + 8, 8) as usize, 16);
        } else if n == 0 {
            n = d.len() - at;
        }
        let end = at.checked_add(n).filter(|_| n >= head)?.min(d.len());
        let b = d.get(at + head..end)?;
        at = end;
        Some(([h[4], h[5], h[6], h[7]], b))
    })
}

fn find<'a>(d: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(d).find(|b| b.0 == *name).map(|b| b.1)
}

pub fn read(src: &mut dyn MediaSource) -> Result<(About, Vec<Sample>), String> {
    let size = src.byte_len().unwrap_or(u64::MAX);
    let mut at = 0u64;
    let mut parts = false;
    while at + 8 <= size {
        let h = read_at(src, at, 16.min(size - at) as usize)?;
        let (n, head) = match be(&h, 0, 4) {
            0 => (size - at, 8),
            1 => (be(&h, 8, 8), 16),
            n => (n, 8),
        };
        if n < head {
            break;
        }
        parts |= &h[4..8] == b"moof";
        if &h[4..8] == b"moov" {
            if n > MOOV_MAX || at + n > size {
                return Err(DAMAGED.into());
            }
            let d = read_at(src, at + head, (n - head) as usize)?;
            return film(&d);
        }
        at = at.saturating_add(n);
    }
    // (The table is written last: a recording that was cut off has none.)
    Err(if parts { DAMAGED.into() } else { "This video has no end: its recording was cut off.".into() })
}

fn film(moov: &[u8]) -> Result<(About, Vec<Sample>), String> {
    let mvhd = find(moov, b"mvhd").ok_or(DAMAGED)?;
    let scale = if mvhd.first() == Some(&1) { u32_(mvhd, 20) } else { u32_(mvhd, 12) }.max(1) as i64;
    let mut why = String::from("There are no pictures in this file.");
    for (_, t) in boxes(moov).filter(|b| b.0 == *b"trak") {
        match track(t, scale) {
            Ok(Some((_, all))) if all.is_empty() && find(moov, b"mvex").is_some() => why = "This video is made for streaming, in pieces, which can't be played yet.".into(),
            Ok(Some(f)) => return Ok(f),
            Ok(None) => {}
            Err(e) => why = e,
        }
    }
    Err(why)
}

/// The film in a track; None: it holds something else.
fn track(t: &[u8], movie: i64) -> Result<Option<(About, Vec<Sample>)>, String> {
    let mdia = find(t, b"mdia").ok_or(DAMAGED)?;
    if find(mdia, b"hdlr").and_then(|h| h.get(8..12)) != Some(b"vide") {
        return Ok(None);
    }
    let mdhd = find(mdia, b"mdhd").ok_or(DAMAGED)?;
    let scale = if mdhd.first() == Some(&1) { u32_(mdhd, 20) } else { u32_(mdhd, 12) }.max(1) as i64;
    let stbl = find(mdia, b"minf").and_then(|m| find(m, b"stbl")).ok_or(DAMAGED)?;
    // What the pictures are coded in.
    let stsd = find(stbl, b"stsd").and_then(|d| d.get(8..)).ok_or(DAMAGED)?;
    let (cc, entry) = boxes(stsd).next().ok_or(DAMAGED)?;
    let codec = coding(&cc)?;
    let (w, h) = (be(entry, 24, 2) as usize, be(entry, 26, 2) as usize);
    let (unit, head) = match codec {
        Codec::H264 => find(entry.get(78..).unwrap_or(&[]), b"avcC").and_then(settings).ok_or(DAMAGED)?,
        Codec::Jpeg => (0, vec![]),
    };
    let us = |v: i64| (v as i128 * 1_000_000 / scale as i128) as i64;
    let mut all = table(stbl)?;
    let shift = find(t, b"edts").and_then(|e| find(e, b"elst")).map_or(0, |e| edit(e, movie, scale));
    for s in &mut all {
        (s.dts, s.pts) = (us(s.dts + shift), us(s.pts + shift));
    }
    // (How long the last picture stays isn't kept: like the one before.)
    let end = all.iter().map(|s| s.pts).max().unwrap_or(0);
    let each = if all.len() > 1 { (all[all.len() - 1].dts - all[0].dts) / (all.len() as i64 - 1) } else { 40_000 };
    Ok(Some((About { codec, w, h, len: end + each, turns: find(t, b"tkhd").map_or(0, turns), head, unit }, all)))
}

/// What to add to the times in the table, by the film's edit list: where in it the film
/// begins, and how long nothing is to be seen before.
fn edit(e: &[u8], movie: i64, scale: i64) -> i64 {
    let long = e.first() == Some(&1);
    let step = if long { 20 } else { 12 };
    let mut wait = 0i64;
    for x in e.get(8..).unwrap_or(&[]).chunks_exact(step).take(16) {
        let (len, from) = if long { (be(x, 0, 8) as i64, be(x, 8, 8) as i64) } else { (u32_(x, 0) as i64, u32_(x, 4) as i32 as i64) };
        if from >= 0 {
            return (wait as i128 * scale as i128 / movie as i128) as i64 - from;
        }
        wait = wait.saturating_add(len);
    }
    0
}

/// Quarter turns to the right, from the matrix in a track's header.
fn turns(h: &[u8]) -> u8 {
    let at = if h.first() == Some(&1) { 52 } else { 40 };
    let v = |k: usize| (u32_(h, at + k * 4) as i32).signum();
    match (v(0), v(1), v(3), v(4)) {
        (0, 1, -1, 0) => 1,
        (-1, 0, 0, -1) => 2,
        (0, -1, 1, 0) => 3,
        _ => 0,
    }
}

/// All pictures of a track, times in the track's own units.
fn table(stbl: &[u8]) -> Result<Vec<Sample>, String> {
    let get = |n: &[u8; 4]| find(stbl, n).unwrap_or(&[]);
    let (stsz, stsc, stts, ctts) = (get(b"stsz"), get(b"stsc"), get(b"stts"), get(b"ctts"));
    let (all, count) = (u32_(stsz, 4), u32_(stsz, 8) as usize);
    if count > SAMPLES_MAX || all == 0 && stsz.len() < 12 + count * 4 {
        return Err(DAMAGED.into());
    }
    let size = |k: usize| if all != 0 { all } else { u32_(stsz, 12 + k * 4) };
    let (chunks, wide) = match find(stbl, b"stco") {
        Some(c) => (c, 4),
        None => (get(b"co64"), 8),
    };
    let mut out = Vec::with_capacity(count);
    // Where: chunks of so many pictures each, one after the other.
    let runs: Vec<(u32, u32)> = stsc.get(8..).unwrap_or(&[]).chunks_exact(12).map(|r| (u32_(r, 0), u32_(r, 4))).collect();
    let mut run = 0;
    for (c, at) in chunks.get(8..).unwrap_or(&[]).chunks_exact(wide).enumerate() {
        while runs.get(run + 1).is_some_and(|r| r.0 <= c as u32 + 1) {
            run += 1;
        }
        let mut at = be(at, 0, wide);
        for _ in 0..runs.get(run).map_or(0, |r| r.1) {
            if out.len() == count {
                break;
            }
            let size = size(out.len());
            out.push(Sample { at, size, dts: 0, pts: 0, key: true });
            at += size as u64;
        }
    }
    // When.
    let mut k = 0;
    let mut t = 0i64;
    for r in stts.get(8..).unwrap_or(&[]).chunks_exact(8) {
        for _ in 0..u32_(r, 0) {
            let Some(s) = out.get_mut(k) else { break };
            (s.dts, s.pts) = (t, t);
            (k, t) = (k + 1, t + u32_(r, 4) as i64);
        }
    }
    out.truncate(k);
    k = 0;
    for r in ctts.get(8..).unwrap_or(&[]).chunks_exact(8) {
        for _ in 0..u32_(r, 0) {
            let Some(s) = out.get_mut(k) else { break };
            s.pts += u32_(r, 4) as i32 as i64;
            k += 1;
        }
    }
    // Which ones need no other. (No list: all of them.)
    if let Some(keys) = find(stbl, b"stss") {
        out.iter_mut().for_each(|s| s.key = false);
        for n in keys.get(8..).unwrap_or(&[]).chunks_exact(4) {
            if let Some(s) = (u32_(n, 0) as usize).checked_sub(1).and_then(|k| out.get_mut(k)) {
                s.key = true;
            }
        }
    }
    Ok(out)
}

/// H.264's settings ("avcC"): how many bytes tell a unit's length, and the settings with
/// a start mark before each.
pub fn settings(c: &[u8]) -> Option<(usize, Vec<u8>)> {
    if c.first() != Some(&1) {
        return None;
    }
    let mut out = vec![];
    let mut at = 6;
    let mut sets = |n: usize, at: &mut usize| -> Option<()> {
        for _ in 0..n {
            let len = be(c, *at, 2) as usize;
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(c.get(*at + 2..*at + 2 + len)?);
            *at += 2 + len;
        }
        Some(())
    };
    sets((*c.get(5)? & 31) as usize, &mut at)?;
    let n = *c.get(at)? as usize;
    at += 1;
    sets(n, &mut at)?;
    Some(((c[4] & 3) as usize + 1, out))
}
