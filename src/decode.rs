//! Sound files: what is in them (title, length, cover) and their samples, as 16-bit
//! stereo at the file's own rate. The reading and decoding is Symphonia's.

use crate::film::LICENSED;
use symphonia::core::codecs::audio::well_known::CODEC_ID_AAC;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::common::Limit;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::{MetadataContainer, MetadataOptions, StandardTag, StandardVisualKey};
use std::io::SeekFrom;
use symphonia::core::units::{Time, TimeBase, Timestamp};

/// The endings of sound files that can be played.
pub const KINDS: [&str; 13] = ["mp3", "m4a", "m4b", "aac", "flac", "ogg", "oga", "wav", "aif", "aiff", "caf", "mp2", "mka"];

pub fn ext(name: &str) -> String {
    name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_ascii_lowercase())
}

/// What a file says about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub title: String,
    pub artist: String,
    /// Who the whole album is by, if the file says so.
    pub album_artist: String,
    pub album: String,
    pub track: u32,
    pub disc: u32,
    pub year: u32,
    pub ms: u64,
    /// "FLAC", "MP3"...
    pub format: &'static str,
    pub rate: u32,
    /// A picture file (JPEG, PNG).
    pub cover: Option<Vec<u8>>,
}

/// A file being played.
pub struct Sound {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    base: TimeBase,
    pub info: Info,
    /// After a jump: samples before this time (ms) are left out.
    skip: u64,
    /// Samples as decoded, all channels.
    raw: Vec<i16>,
    /// Packets in a row that couldn't be decoded.
    bad: u32,
    /// Read to its end. Jumping back needs the file opened again: Symphonia's MP4 reader
    /// doesn't find its place any more.
    pub ended: bool,
}

const DAMAGED: &str = "This file is damaged, or not a sound file.";

const NO_AAC: &str = "This song is in AAC, which this version of Music can't play yet. MP3, FLAC and Ogg songs can.";

fn why(e: Error) -> String {
    match e {
        Error::Unsupported(_) => "This kind of sound file can't be played yet.".into(),
        Error::IoError(e) if e.kind() != std::io::ErrorKind::UnexpectedEof => "The file could not be read. Is its drive still there?".into(),
        _ => DAMAGED.into(),
    }
}

type Reader = Box<dyn FormatReader>;

fn reader(src: Box<dyn MediaSource>, name: &str, covers: bool) -> Result<Reader, String> {
    let mss = MediaSourceStream::new(src, Default::default());
    let mut hint = Hint::new();
    hint.with_extension(&ext(name));
    let visuals = if covers { Limit::Maximum(24 << 20) } else { Limit::None };
    let meta = MetadataOptions::default().limit_visual_bytes(visuals);
    let aac = !LICENSED && ext(name) == "aac";
    symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), meta).map_err(|e| if aac { NO_AAC.into() } else { why(e) })
}

/// Read a file's tags, not its sound. `covers`: its picture too.
pub fn info(mut src: Box<dyn MediaSource>, name: &str, covers: bool) -> Result<Info, String> {
    let i = wave_tags(&mut src);
    describe(&mut reader(src, name, covers)?, i)
}

/// The tags of a WAV file ("LIST" chunk, "INFO" kind), which Symphonia leaves out. Nothing
/// for other files.
fn wave_tags(src: &mut Box<dyn MediaSource>) -> Info {
    let mut i = Info::default();
    let _ = read_wave_tags(src, &mut i);
    let _ = src.seek(SeekFrom::Start(0));
    i
}

fn read_wave_tags(src: &mut Box<dyn MediaSource>, i: &mut Info) -> std::io::Result<()> {
    let mut head = [0u8; 12];
    src.read_exact(&mut head)?;
    if &head[..4] != b"RIFF" || &head[8..] != b"WAVE" {
        return Ok(());
    }
    // (A handful of chunks; a file with more is odd.)
    for _ in 0..32 {
        let mut h = [0u8; 8];
        src.read_exact(&mut h)?;
        let len = u32::from_le_bytes([h[4], h[5], h[6], h[7]]);
        if &h[..4] != b"LIST" || len > 1 << 20 {
            src.seek(SeekFrom::Current(len as i64 + (len & 1) as i64))?;
            continue;
        }
        let mut d = vec![0u8; len as usize + (len & 1) as usize];
        src.read_exact(&mut d)?;
        let Some(mut rest) = d.strip_prefix(b"INFO") else { continue };
        while let Some((h, more)) = rest.split_at_checked(8) {
            let n = u32::from_le_bytes([h[4], h[5], h[6], h[7]]) as usize;
            let Some(v) = more.get(..n) else { break };
            let t = String::from_utf8_lossy(v);
            match &h[..4] {
                b"INAM" => i.title = clean(&t),
                b"IART" => i.artist = clean(&t),
                b"IPRD" => i.album = clean(&t),
                b"ITRK" | b"IPRT" => i.track = clean(&t).parse().unwrap_or(0),
                b"ICRD" => i.year = year(&t).unwrap_or(0),
                _ => {}
            }
            rest = more.get(n + (n & 1)..).unwrap_or(&[]);
        }
    }
    Ok(())
}

/// (Some files end their texts with zeros.)
fn clean(t: &str) -> String {
    t.split('\0').next().unwrap_or("").chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

fn year(t: &str) -> Option<u32> {
    t.get(..4).and_then(|y| y.parse().ok())
}

/// `i`: what is known already.
fn describe(f: &mut Reader, mut i: Info) -> Result<Info, String> {
    {
        // Later revisions are newer: they win.
        let mut m = f.metadata();
        while let Some(r) = m.current() {
            take(&mut i, &r.media);
            r.per_track.iter().for_each(|t| take(&mut i, &t.metadata));
            if m.pop().is_none() {
                break;
            }
        }
    }
    let t = f.default_track(TrackType::Audio).ok_or("There is no sound in this file.")?;
    let c = t.codec_params.as_ref().and_then(|c| c.audio()).ok_or("This kind of sound file can't be played yet.")?;
    i.rate = c.sample_rate.unwrap_or(0);
    let name = symphonia::default::get_codecs().get_audio_decoder(c.codec).map_or("", |d| d.codec.info.short_name);
    i.format = match name {
        n if n.starts_with("pcm") => "WAV",
        n if n.starts_with("adpcm") => "ADPCM",
        "mp3" => "MP3",
        "mp2" => "MP2",
        "mp1" => "MP1",
        "aac" => "AAC",
        _ if c.codec == CODEC_ID_AAC => "AAC",
        "alac" => "ALAC",
        "flac" => "FLAC",
        "vorbis" => "Ogg Vorbis",
        _ => "Sound",
    };
    let time = t.time_base.zip(t.duration).and_then(|(b, d)| b.calc_duration(d));
    let frames = || t.num_frames.filter(|_| i.rate > 0).map(|n| n * 1000 / i.rate as u64);
    i.ms = time.map(|t| t.as_millis().max(0) as u64).or_else(frames).unwrap_or(0);
    Ok(i)
}

fn take(i: &mut Info, m: &MetadataContainer) {
    let set = |to: &mut String, t: &str| {
        let t = clean(t);
        if !t.is_empty() {
            *to = t;
        }
    };
    for t in m.tags.iter().filter_map(|t| t.std.as_ref()) {
        match t {
            StandardTag::TrackTitle(t) => set(&mut i.title, t),
            StandardTag::Artist(t) => set(&mut i.artist, t),
            StandardTag::AlbumArtist(t) => set(&mut i.album_artist, t),
            StandardTag::Album(t) => set(&mut i.album, t),
            StandardTag::TrackNumber(n) => i.track = *n as u32,
            StandardTag::DiscNumber(n) => i.disc = *n as u32,
            StandardTag::RecordingYear(y) | StandardTag::ReleaseYear(y) => i.year = *y as u32,
            StandardTag::RecordingDate(t) | StandardTag::ReleaseDate(t) => i.year = year(t).unwrap_or(i.year),
            _ => {}
        }
    }
    let front = m.visuals.iter().find(|v| v.usage == Some(StandardVisualKey::FrontCover));
    if let Some(v) = front.or(m.visuals.first()) {
        i.cover = Some(v.data.to_vec());
    }
}

impl Sound {
    pub fn open(mut src: Box<dyn MediaSource>, name: &str) -> Result<Sound, String> {
        let known = wave_tags(&mut src);
        let mut format = reader(src, name, true)?;
        let info = describe(&mut format, known)?;
        let t = format.default_track(TrackType::Audio).ok_or(DAMAGED)?;
        let c = t.codec_params.as_ref().and_then(|c| c.audio()).ok_or(DAMAGED)?;
        if !LICENSED && c.codec == CODEC_ID_AAC {
            return Err(NO_AAC.into());
        }
        let decoder = symphonia::default::get_codecs().make_audio_decoder(c, &AudioDecoderOptions::default()).map_err(why)?;
        let base = t.time_base.or_else(|| TimeBase::try_from_recip(info.rate)).ok_or(DAMAGED)?;
        let mut s = Sound { track: t.id, base, decoder, format, info, skip: 0, raw: Vec::new(), bad: 0, ended: false };
        if s.info.rate == 0 {
            // Only the sound itself says how fast it is.
            s.next(&mut Vec::new())?;
            s.seek(0)?;
        }
        Ok(s)
    }

    /// The next samples, left and right, added to `out`, and the time (ms) of the first.
    /// None: the end.
    pub fn next(&mut self, out: &mut Vec<i16>) -> Result<Option<u64>, String> {
        let r = self.decode(out);
        self.ended = matches!(r, Ok(None));
        r
    }

    fn decode(&mut self, out: &mut Vec<i16>) -> Result<Option<u64>, String> {
        loop {
            let p = match self.format.next_packet() {
                Ok(Some(p)) if p.track_id == self.track => p,
                Ok(Some(_)) => continue,
                Ok(None) => return Ok(None),
                // (A file cut short plays as far as it goes.)
                Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
                Err(Error::DecodeError(_)) if self.bad < 100 => {
                    self.bad += 1;
                    continue;
                }
                Err(Error::ResetRequired) => return Ok(None),
                Err(e) => return Err(why(e)),
            };
            let mut at = self.ms(p.pts);
            let sound = match self.decoder.decode(&p) {
                Ok(b) => b,
                Err(Error::DecodeError(_) | Error::IoError(_)) if self.bad < 100 => {
                    self.bad += 1;
                    continue;
                }
                Err(e) => return Err(why(e)),
            };
            self.bad = 0;
            let (n, rate) = (sound.num_planes(), sound.spec().rate());
            self.raw.clear();
            sound.copy_to_vec_interleaved(&mut self.raw);
            self.info.rate = rate;
            if n == 0 || rate == 0 || self.raw.is_empty() {
                continue;
            }
            let mut frames = &self.raw[..];
            if at < self.skip {
                let early = self.skip as i128 * 1_000_000 - self.base.calc_time(p.pts).map_or(0, |t| t.as_nanos());
                let drop = ((early.max(0) * rate as i128 + 500_000_000) / 1_000_000_000) as usize * n;
                if drop >= frames.len() {
                    continue;
                }
                frames = &frames[drop..];
                at = self.skip;
            }
            self.skip = 0;
            two(frames, n, out);
            return Ok(Some(at));
        }
    }

    fn ms(&self, t: Timestamp) -> u64 {
        self.base.calc_time(t).map_or(0, |t| t.as_millis().max(0) as u64)
    }

    /// Go on at `ms`.
    pub fn seek(&mut self, ms: u64) -> Result<(), String> {
        let time = Time::try_from_nanos_i128(ms as i128 * 1_000_000).ok_or(DAMAGED)?;
        let at = self.format.seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track) }).map_err(why)?;
        self.decoder.reset();
        // (A file without an index may only get near it.)
        self.skip = if self.ms(at.actual_ts) <= ms { ms } else { 0 };
        self.bad = 0;
        Ok(())
    }
}

/// `n` channels to left and right.
pub(crate) fn two(from: &[i16], n: usize, out: &mut Vec<i16>) {
    match n {
        1 => out.extend(from.iter().flat_map(|&s| [s, s])),
        2 => out.extend_from_slice(from),
        // Front left and right, the centre in both, and what is behind to its side.
        // (The fourth of six or more is the deep one, which small speakers can't play.)
        _ => out.extend(from.chunks_exact(n).flat_map(|f| {
            let v = |k: usize| f.get(k).map_or(0, |&s| s as i32);
            let (mid, back) = if n == 4 { (0, 2) } else { (v(2), if n >= 6 { 4 } else { 3 }) };
            let mix = |side: usize| ((v(side) * 10 + mid * 7 + v(back + side) * 7) / 24).clamp(-32768, 32767) as i16;
            [mix(0), mix(1)]
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{sample, tone};

    #[test]
    fn a_wave_file_plays_and_jumps() {
        let d = tone(44100, 2, 3000, 440);
        let mut s = Sound::open(Box::new(std::io::Cursor::new(d)), "a.wav").unwrap();
        assert_eq!((s.info.ms, s.info.rate, s.info.format), (3000, 44100, "WAV"));
        let mut all = vec![];
        let first = s.next(&mut all).unwrap();
        assert_eq!(first, Some(0));
        while s.next(&mut all).unwrap().is_some() {}
        assert_eq!(all.len(), 3 * 44100 * 2);
        s.seek(1500).unwrap();
        let mut part = vec![];
        assert_eq!(s.next(&mut part).unwrap(), Some(1500));
        while s.next(&mut part).unwrap().is_some() {}
        assert_eq!(part.len(), all.len() / 2);
        assert!(part[..] == all[all.len() / 2..]);
    }

    #[test]
    fn rubbish_is_refused() {
        for d in [vec![], vec![0u8; 5000], b"This is a text, not a song.".repeat(300)] {
            assert!(Sound::open(Box::new(std::io::Cursor::new(d)), "a.mp3").is_err());
        }
    }

    #[test]
    fn six_channels_become_two() {
        let mut out = vec![];
        two(&[1000, 0, 0, 9999, 0, 0, 0, 1000, 0, 9999, 0, 0], 6, &mut out);
        assert_eq!(out, [416, 0, 0, 416]);
        two(&[-32768; 6], 6, &mut out);
        assert_eq!(out[4..], [-32768, -32768]);
    }

    /// Every kind of file, with a cover and tags, made by samples/make.py.
    #[test]
    fn every_format() {
        for (name, format) in [("tone.mp3", "MP3"), ("tone.m4a", "AAC"), ("tone.flac", "FLAC"), ("tone.ogg", "Ogg Vorbis"), ("alac.m4a", "ALAC")] {
            let d = sample(name);
            let i = info(Box::new(std::io::Cursor::new(d.clone())), name, true).unwrap();
            assert_eq!((i.title.as_str(), i.artist.as_str(), i.album.as_str(), i.track, i.year, i.format), ("Copper Morning", "Lena Hart", "First Light", 3, 2024, format), "{name}");
            assert!((1990..=2100).contains(&i.ms), "{name}: {} ms", i.ms);
            assert_eq!(i.cover.is_some(), name != "tone.ogg", "{name}");
            if !LICENSED && format == "AAC" {
                let e = |n: &str| Sound::open(Box::new(std::io::Cursor::new(sample(n))), n).err().unwrap();
                assert_eq!((e(name), e("tone.aac")), (NO_AAC.into(), NO_AAC.into()));
                continue;
            }
            let mut s = Sound::open(Box::new(std::io::Cursor::new(d.clone())), name).unwrap();
            let mut all = vec![];
            while s.next(&mut all).unwrap().is_some() {}
            let n = all.len() / 2;
            assert!((n as i64 - 2 * 44100).abs() < 4000, "{name}: {n}");
            // 440 Hz: count how often it goes up through zero in the middle second.
            let l: Vec<i16> = all.chunks(2).map(|f| f[0]).skip(22050).take(44100).collect();
            let ups = l.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
            assert!((438..=442).contains(&ups), "{name}: {ups} Hz");
            let mut s = Sound::open(Box::new(std::io::Cursor::new(d)), name).unwrap();
            s.next(&mut vec![]).unwrap();
            s.seek(1000).unwrap();
            let mut part = vec![];
            let at = s.next(&mut part).unwrap().unwrap_or_else(|| panic!("{name}: nothing after a jump"));
            assert!((950..=1050).contains(&at), "{name}: {at}");
            while s.next(&mut part).unwrap().is_some() {}
            assert!((part.len() as i64 / 2 - 44100).abs() < 4000, "{name}: {}", part.len() / 2);
        }
    }
}
