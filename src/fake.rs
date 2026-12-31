//! A desktop to test against: one drive with files in memory, and a sound mixer that plays
//! when told to. (The preview uses it too, so what it needs comes by `super`.)
#![allow(dead_code)]

use super::canvas::Rect;
use super::{Entry, Host, Link};
use std::collections::BTreeMap;
use symphonia::core::io::MediaSource;

pub const HOME: &str = "Stick|USB|";

pub struct Fake {
    /// Address and name of each file ("Stick|USB|Music/a.mp3").
    pub files: BTreeMap<String, Vec<u8>>,
    pub away: bool,
    pub opened: usize,
    pub kept: String,
    pub clip: String,
    pub given: Vec<(String, String)>,
    pub now: u64,
    pub px: Vec<u32>,
    pub shown: Vec<Rect>,
    pub rate: u32,
    /// Taken and not heard yet; everything heard so far.
    pub queue: Vec<i16>,
    pub heard: Vec<i16>,
    pub paused: bool,
    pub whole: bool,
    /// What was asked for the small window last.
    pub small: Option<bool>,
    pub light: Option<u8>,
    pub vol: (u8, bool),
    pub loudest: u8,
    /// The internet: what listens at "name:port", and the calls made (from 1 on).
    pub servers: BTreeMap<String, Server>,
    pub calls: Vec<Call>,
    /// The clock: 2026-12-25.
    pub time: u64,
}

/// Is given a call and what was newly said, says what to answer.
pub type Server = Box<dyn FnMut(&mut Call, &[u8])>;

#[derive(Default)]
pub struct Call {
    pub to: String,
    pub heard: Vec<u8>,
    pub say: Vec<u8>,
    pub ended: bool,
    pub closed: bool,
    /// Whatever the server has to remember.
    pub note: usize,
}

impl Fake {
    pub fn new(w: i32, h: i32) -> Fake {
        Fake { files: BTreeMap::new(), away: false, opened: 0, kept: String::new(), clip: String::new(), given: vec![], now: 1000, px: vec![0; (w * h) as usize], shown: vec![], rate: 0, queue: vec![], heard: vec![], paused: false, whole: false, small: None, light: Some(50), vol: (50, false), loudest: 100, servers: BTreeMap::new(), calls: vec![], time: 1_798_156_800 }
    }

    pub fn song(&mut self, path: &str, d: &[u8]) {
        self.files.insert(format!("{HOME}{path}"), d.to_vec());
    }

    /// The directory of radio stations, and the first of them, which sends `sound`.
    pub fn radio(&mut self, sound: Vec<u8>) {
        const STATIONS: [(&str, &str, &str, u32); 8] = [
            ("Tide FM", "Netherlands", "jazz,soul", 128),
            ("Radio Lantern", "Germany", "pop,hits", 192),
            ("Northern Classics", "Norway", "classical", 256),
            ("Mill Street Rock", "United Kingdom", "rock", 128),
            ("Morning Paper News", "India", "news,talk", 64),
            ("Circuit", "France", "electronic", 320),
            ("Old Barn Country", "Canada", "country,folk", 96),
            ("Copper Coast", "Portugal", "", 128),
        ];
        let line = |(k, s): (usize, &(&str, &str, &str, u32))| format!(r#"{{"stationuuid":"id{k}","name":"{}","url":"http://live{k}.test/","country":"{}","tags":"{}","codec":"MP3","bitrate":{},"hls":0}}"#, s.0, s.1, s.2, s.3);
        let directory = move |c: &mut Call, said: &[u8]| {
            if said.is_empty() {
                return;
            }
            let ask = String::from_utf8_lossy(&c.heard).to_lowercase();
            let word = ask.split(['?', '&', ' ']).find_map(|p| p.strip_prefix("name=").or(p.strip_prefix("tag="))).unwrap_or("").replace("%20", " ");
            let v: Vec<String> = STATIONS.iter().enumerate().filter(|(_, s)| s.0.to_lowercase().contains(&word) || s.2.contains(&word)).map(line).collect();
            c.say = format!("HTTP/1.0 200 OK\r\n\r\n[{}]", v.join(",")).into_bytes();
            c.ended = true;
        };
        self.servers.insert("all.api.radio-browser.info:80".into(), Box::new(directory));
        let live = move |c: &mut Call, said: &[u8]| {
            if !said.is_empty() {
                c.say = b"HTTP/1.0 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 64000\r\n\r\n".to_vec();
            } else if c.say.len() < 64 << 10 {
                for _ in 0..64000 {
                    c.say.push(sound[c.note % sound.len()]);
                    c.note += 1;
                }
                let t = b"StreamTitle='Ada Brook - Morning Freight';";
                c.say.push(3);
                c.say.extend(t);
                c.say.extend(vec![0; 48 - t.len()]);
            }
        };
        self.servers.insert("live0.test:80".into(), Box::new(live));
    }

    /// `ms` go by, and the mixer plays.
    pub fn pass(&mut self, ms: u64) {
        self.now += ms;
        if !self.paused {
            let n = ((self.rate as u64 * ms / 1000) as usize * 2).min(self.queue.len());
            self.heard.extend(self.queue.drain(..n));
        }
    }
}

/// `ms` of a tone, as a WAV file.
pub fn tone(rate: u32, channels: u16, ms: u32, hz: u32) -> Vec<u8> {
    let n = (rate as u64 * ms as u64 / 1000) as u32;
    let mut d = b"WAVEfmt ".to_vec();
    d.extend(16u32.to_le_bytes());
    d.extend([1, 0]);
    d.extend(channels.to_le_bytes());
    d.extend(rate.to_le_bytes());
    d.extend((rate * channels as u32 * 2).to_le_bytes());
    d.extend((channels * 2).to_le_bytes());
    d.extend([16, 0]);
    d.extend(b"data");
    d.extend((n * channels as u32 * 2).to_le_bytes());
    for i in 0..n {
        let v = ((i as f64 * hz as f64 * std::f64::consts::TAU / rate as f64).sin() * 9000.) as i16;
        (0..channels).for_each(|_| d.extend(v.to_le_bytes()));
    }
    riff(d)
}

fn riff(d: Vec<u8>) -> Vec<u8> {
    let mut f = b"RIFF".to_vec();
    f.extend((d.len() as u32).to_le_bytes());
    f.extend(d);
    f
}

/// A tenth of a second of sound with tags.
pub fn tagged(title: &str, artist: &str, album: &str, track: u32) -> Vec<u8> {
    // (Tags between the format and the samples.)
    let wave = tone(8000, 1, 100, 440);
    let mut d = wave[8..36].to_vec();
    let mut l = b"INFO".to_vec();
    for (k, v) in [("INAM", title.to_string()), ("IART", artist.into()), ("IPRD", album.into()), ("ITRK", if track > 0 { track.to_string() } else { String::new() })] {
        if !v.is_empty() {
            let mut v = v.into_bytes();
            v.push(0);
            l.extend(k.as_bytes());
            l.extend((v.len() as u32).to_le_bytes());
            l.extend(&v);
            l.extend(vec![0; v.len() % 2]);
        }
    }
    d.extend(b"LIST");
    d.extend((l.len() as u32).to_le_bytes());
    d.extend(l);
    d.extend(&wave[36..]);
    riff(d)
}

pub fn sample(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/samples/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

impl Host for Fake {
    fn roots(&mut self) -> Vec<String> {
        if self.away { vec![] } else { vec![HOME.into()] }
    }
    fn list(&mut self, to: &str) -> Result<Vec<Entry>, String> {
        let dir = if to.ends_with('|') { to.to_string() } else { format!("{to}/") };
        let mut out: Vec<Entry> = vec![];
        for (p, d) in &self.files {
            let Some(rest) = p.strip_prefix(&dir) else { continue };
            let (name, is) = rest.split_once('/').map_or((rest, false), |r| (r.0, true));
            if !out.iter().any(|e| e.name == name) {
                out.push(Entry { dir: is, size: d.len() as u64, date: "2026-12-24 09:12".into(), day: "24 Dec 2026".into(), name: name.into() });
            }
        }
        Ok(out)
    }
    fn open(&mut self, to: &str, name: &str) -> Result<Box<dyn MediaSource>, String> {
        self.opened += 1;
        let d = self.files.get(&super::library::inside(to, name)).ok_or(format!("\"{name}\" isn't there any more."))?;
        Ok(Box::new(std::io::Cursor::new(d.clone())))
    }
    fn keep(&mut self, t: &str) -> bool {
        self.kept = t.into();
        true
    }
    fn kept(&mut self) -> String {
        self.kept.clone()
    }
    fn given(&mut self) -> Option<(String, String)> {
        self.given.pop()
    }
    fn sound_open(&mut self, rate: u32) -> Result<(), String> {
        (self.rate, self.paused) = (rate, false);
        self.queue.clear();
        Ok(())
    }
    fn sound_write(&mut self, samples: &[i16]) -> usize {
        let room = (self.rate as usize * 3).saturating_sub(self.queue.len());
        let n = room.min(samples.len()) / 2 * 2;
        self.queue.extend(&samples[..n]);
        n
    }
    fn sound_left(&mut self) -> usize {
        self.queue.len() / 2
    }
    fn sound_pause(&mut self, on: bool) {
        self.paused = on;
    }
    fn sound_drop(&mut self) {
        self.queue.clear();
    }
    fn volume(&mut self) -> (u8, bool) {
        self.vol
    }
    fn set_volume(&mut self, v: u8, muted: bool) {
        self.vol = (v, muted);
    }
    fn loudest(&mut self) -> u8 {
        self.loudest
    }
    fn connect(&mut self, name: &str, port: u16) -> Result<u64, String> {
        self.calls.push(Call { to: format!("{name}:{port}"), ..Default::default() });
        Ok(self.calls.len() as u64)
    }
    fn link(&mut self, k: u64) -> Link {
        let c = &self.calls[k as usize - 1];
        match self.servers.contains_key(&c.to) {
            false => Link::Failed(format!("{} wasn't found.", c.to)),
            true if c.ended => Link::Ended,
            true => Link::Open,
        }
    }
    fn send(&mut self, k: u64, d: &[u8]) -> usize {
        let c = &mut self.calls[k as usize - 1];
        c.heard.extend_from_slice(d);
        if let Some(s) = self.servers.get_mut(&c.to) {
            s(c, d);
        }
        d.len()
    }
    fn receive(&mut self, k: u64, d: &mut [u8]) -> usize {
        let c = &mut self.calls[k as usize - 1];
        if let Some(s) = self.servers.get_mut(&c.to) {
            s(c, &[]);
        }
        let n = c.say.len().min(d.len());
        c.say.drain(..n).zip(d).for_each(|(b, d)| *d = b);
        n
    }
    fn hang_up(&mut self, k: u64) {
        self.calls[k as usize - 1].closed = true;
    }
    fn clock(&mut self) -> u64 {
        self.time
    }
    fn brightness(&mut self) -> Option<u8> {
        self.light
    }
    fn set_brightness(&mut self, v: u8) {
        self.light = Some(v);
    }
    fn full(&mut self, on: bool) {
        self.whole = on;
    }
    fn small(&mut self, on: Option<bool>) {
        self.small = on;
    }
    fn copy(&mut self, t: &str) {
        self.clip = t.into();
    }
    fn paste(&mut self) -> Option<String> {
        Some(self.clip.clone())
    }
    fn now(&mut self) -> u64 {
        self.now
    }
    fn px(&mut self) -> &mut [u32] {
        &mut self.px
    }
    fn present(&mut self, r: Rect) {
        self.shown.push(r);
    }
}
