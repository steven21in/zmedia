//! Internet radio: finding stations in the free directory Radio Browser
//! (radio-browser.info, its data is in the public domain), and playing them live.

use crate::Host;
use crate::http::{Get, Tls, Url, quoted};
use crate::film::LICENSED;
use symphonia::core::codecs::audio::well_known::{CODEC_ID_AAC, CODEC_ID_MP3};
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia::core::packet::Packet;
use symphonia::core::units::{Duration, Timestamp};

/// The directory's servers: all have the same stations.
const DIRECTORY: [&str; 3] = ["https://de1.api.radio-browser.info", "https://de2.api.radio-browser.info", "http://all.api.radio-browser.info"];
/// Stations asked for at once.
const MANY: usize = 100;
const ANSWER_MAX: usize = 4 << 20;
/// Sound kept before a station starts, and starts again after it ran dry (ms).
const READY_MS: u64 = 1500;
/// The station may send that much more than was played yet.
const AHEAD: usize = 256 << 10;
/// Tries to get a lost station back, one after the other.
const TRIES: u32 = 5;
const GONE: &str = "The station went off the air.";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Station {
    /// The directory's number for it; empty for an address typed in.
    pub id: String,
    pub name: String,
    pub url: String,
    pub country: String,
    pub tags: String,
    pub codec: String,
    pub kbps: u32,
}

impl Station {
    /// An address typed in.
    pub fn typed(url: &str) -> Option<Station> {
        let u = Url::parse(url)?;
        Some(Station { name: u.host, url: url.trim().into(), ..Default::default() })
    }

    /// "Germany · MP3 128 kbps · jazz".
    pub fn about(&self) -> String {
        let sound = if self.kbps > 0 { format!("{} {} kbps", self.codec, self.kbps) } else { self.codec.clone() };
        let tag = self.tags.split(',').next().unwrap_or("").trim();
        let v: Vec<&str> = [self.country.as_str(), sound.trim(), tag].into_iter().filter(|t| !t.is_empty()).collect();
        if v.is_empty() { self.url.clone() } else { v.join(" \u{b7} ") }
    }

    fn line(&self) -> String {
        [&self.id, &self.name, &self.url, &self.country, &self.tags, &self.codec, &self.kbps.to_string()].map(|t| t.replace(|c: char| c.is_control(), " ")).join("\u{1f}")
    }

    fn from_line(l: &str) -> Option<Station> {
        let v: Vec<&str> = l.split('\u{1f}').collect();
        let [id, name, url, country, tags, codec, kbps] = v[..] else { return None };
        Some(Station { id: id.into(), name: name.into(), url: url.into(), country: country.into(), tags: tags.into(), codec: codec.into(), kbps: kbps.parse().ok()? })
    }
}

/// Stations as one line of text, to keep them.
pub fn to_text(v: &[Station]) -> String {
    v.iter().map(Station::line).collect::<Vec<_>>().join("\u{1e}")
}

pub fn from_text(t: &str) -> Vec<Station> {
    t.split('\u{1e}').filter_map(Station::from_line).collect()
}

// ---- the directory ----

/// What to look for.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Those most people listen to.
    Popular,
    /// A kind of music, as stations tag themselves.
    Tag(String),
    Words(String),
}

impl Ask {
    fn path(&self) -> String {
        let most = format!("limit={MANY}&hidebroken=true&order=clickcount&reverse=true");
        match self {
            Ask::Popular => format!("/json/stations/search?{most}"),
            Ask::Tag(t) => format!("/json/stations/search?{most}&tag={}", quoted(t)),
            Ask::Words(t) => format!("/json/stations/search?{most}&name={}", quoted(t)),
        }
    }
}

/// A question to the directory on its way.
pub struct Search {
    pub ask: Ask,
    server: usize,
    get: Option<Get>,
    got: Vec<u8>,
}

impl Search {
    pub fn new(ask: Ask) -> Search {
        Search { ask, server: 0, get: None, got: vec![] }
    }

    /// The stations, once they are here; an error when no server answers.
    pub fn step(&mut self, host: &mut dyn Host, tls: &Tls) -> Option<Result<Vec<Station>, String>> {
        let r = match &mut self.get {
            None => {
                self.got.clear();
                Get::new(host, tls, &format!("{}{}", DIRECTORY[self.server], self.ask.path())).map(|g| {
                    self.get = Some(g);
                    false
                })
            }
            Some(g) => g.step(host, &mut self.got, 64 << 10).and_then(|_| if self.got.len() > ANSWER_MAX { Err("The answer is too long.".into()) } else { Ok(g.done) }),
        };
        let r = match r {
            Ok(false) => return None,
            Ok(true) => stations(&String::from_utf8_lossy(&self.got)).ok_or_else(|| "The list of stations makes no sense.".to_string()),
            Err(e) => Err(e),
        };
        self.close(host);
        if r.is_err() && self.server + 1 < DIRECTORY.len() {
            self.server += 1;
            return None;
        }
        Some(r)
    }

    pub fn close(&mut self, host: &mut dyn Host) {
        if let Some(mut g) = self.get.take() {
            g.close(host);
        }
    }
}

/// The directory's answer: those that can be played here.
fn stations(t: &str) -> Option<Vec<Station>> {
    let mut v: Vec<Station> = vec![];
    for o in objects(t)? {
        let get = |k: &str| o.iter().find(|f| f.0 == k).map_or("", |f| f.1.trim());
        let codec = get("codec").to_ascii_uppercase();
        let url = if get("url_resolved").is_empty() { get("url") } else { get("url_resolved") };
        if !matches!(codec.as_str(), "MP3" | "AAC" | "AAC+") || !LICENSED && codec != "MP3" || get("hls") == "1" || Url::parse(url).is_none() || get("name").is_empty() {
            continue;
        }
        let s = Station {
            id: get("stationuuid").into(),
            name: get("name").chars().map(|c| if c.is_control() { ' ' } else { c }).collect(),
            url: url.into(),
            country: get("country").strip_prefix("The ").unwrap_or(get("country")).into(),
            tags: get("tags").into(),
            codec,
            kbps: get("bitrate").parse().unwrap_or(0),
        };
        // (Many are in there more than once.)
        if !v.iter().any(|w| w.url == s.url || w.name.eq_ignore_ascii_case(&s.name) && w.country == s.country) {
            v.push(s);
        }
    }
    Some(v)
}

/// The fields of the objects in a JSON list, as text. Lists and objects inside are left out.
fn objects(t: &str) -> Option<Vec<Vec<(String, String)>>> {
    let b = t.as_bytes();
    let mut at = 0;
    let space = |at: &mut usize| {
        while b.get(*at).is_some_and(u8::is_ascii_whitespace) {
            *at += 1;
        }
        b.get(*at).copied()
    };
    let string = |at: &mut usize| -> Option<String> {
        *at += 1;
        let mut o = String::new();
        loop {
            let from = *at;
            while !matches!(b.get(*at)?, b'"' | b'\\') {
                *at += 1;
            }
            o.push_str(t.get(from..*at)?);
            *at += 1;
            if b[*at - 1] == b'"' {
                return Some(o);
            }
            let c = *b.get(*at)?;
            *at += 1;
            let hex = |at: &mut usize| {
                let v = u32::from_str_radix(t.get(*at..*at + 4)?, 16).ok()?;
                *at += 4;
                Some(v)
            };
            match c {
                b'n' | b'r' | b't' | b'b' | b'f' => o.push(' '),
                b'u' => {
                    let mut v = hex(at)?;
                    if (0xD800..0xDC00).contains(&v) && b.get(*at..*at + 2) == Some(b"\\u") {
                        *at += 2;
                        v = 0x10000 + ((v - 0xD800) << 10) + (hex(at)?.wrapping_sub(0xDC00) & 0x3FF);
                    }
                    o.push(char::from_u32(v).unwrap_or('?'));
                }
                c => o.push(c as char),
            }
        }
    };
    if space(&mut at)? != b'[' {
        return None;
    }
    at += 1;
    let mut all = vec![];
    loop {
        match space(&mut at)? {
            b']' => return Some(all),
            b',' => at += 1,
            b'{' => {
                at += 1;
                let mut o = vec![];
                loop {
                    match space(&mut at)? {
                        b'}' => break,
                        b',' => at += 1,
                        b'"' => {
                            let k = string(&mut at)?;
                            if space(&mut at)? != b':' {
                                return None;
                            }
                            at += 1;
                            match space(&mut at)? {
                                b'"' => o.push((k, string(&mut at)?)),
                                b'{' | b'[' => return None,
                                _ => {
                                    let from = at;
                                    while !matches!(b.get(at)?, b',' | b'}') {
                                        at += 1;
                                    }
                                    o.push((k, t.get(from..at)?.trim().into()));
                                }
                            }
                        }
                        _ => return None,
                    }
                }
                at += 1;
                all.push(o);
            }
            _ => return None,
        }
    }
}

// ---- the sound ----

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Mp3,
    Aac { profile: u8, rate: u8, channels: u8 },
}

/// A piece of sound at the start of `b`: how long it is, how much of it is only its header,
/// and what it is. Err(true): more is needed to say; Err(false): there is none.
fn frame(b: &[u8]) -> Result<(usize, usize, Kind), bool> {
    let Some(&[a, h1, h2, h3]) = b.first_chunk::<4>() else { return Err(true) };
    if a != 0xFF || h1 & 0xE0 != 0xE0 {
        return Err(false);
    }
    if h1 & 0xF6 == 0xF0 {
        // AAC (ADTS).
        let Some(h) = b.first_chunk::<7>() else { return Err(true) };
        let len = (h[3] as usize & 3) << 11 | (h[4] as usize) << 3 | h[5] as usize >> 5;
        let head = if h1 & 1 == 0 { 9 } else { 7 };
        let (profile, rate, channels) = ((h2 >> 6) + 1, h2 >> 2 & 15, (h2 & 1) << 2 | h3 >> 6);
        return if len > head && rate < 13 && channels > 0 { Ok((len, head, Kind::Aac { profile, rate, channels })) } else { Err(false) };
    }
    // MP3: layer 3 of MPEG 1, 2 or 2.5.
    let (version, layer, rate, freq) = (h1 >> 3 & 3, h1 >> 1 & 3, h2 >> 4, h2 >> 2 & 3);
    if version == 1 || layer != 1 || freq == 3 || rate == 0 || rate == 15 {
        return Err(false);
    }
    const KBPS: [[usize; 14]; 2] = [[32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320], [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160]];
    let kbps = KBPS[(version != 3) as usize][rate as usize - 1];
    let hz = [44100, 48000, 32000][freq as usize] >> match version { 3 => 0, 2 => 1, _ => 2 };
    Ok((if version == 3 { 144_000 } else { 72_000 } * kbps / hz + (h2 >> 1 & 1) as usize, 0, Kind::Mp3))
}

/// Turns a station's bytes into samples, left and right.
#[derive(Default)]
struct Live {
    bytes: Vec<u8>,
    decoder: Option<(Kind, Box<dyn AudioDecoder>)>,
    /// The last piece was where the one before said it would be.
    sure: bool,
    rate: u32,
    raw: Vec<i16>,
    /// Bytes without sound in a row.
    junk: usize,
}

impl Live {
    /// The next samples, added to `out`. False: more bytes are needed.
    fn next(&mut self, out: &mut Vec<i16>) -> Result<bool, String> {
        let mut at = 0;
        let r = loop {
            let b = &self.bytes[at..];
            let (len, head, kind) = match frame(b) {
                Ok(f) => f,
                Err(true) => break Ok(false),
                Err(false) => {
                    (at, self.sure, self.junk) = (at + 1, false, self.junk + 1);
                    if self.junk > 512 << 10 {
                        break Err("This station's sound can't be played yet.".into());
                    }
                    continue;
                }
            };
            if b.len() < len {
                break Ok(false);
            }
            if !self.sure {
                // Sound can look like a header: the next one tells.
                match frame(&b[len..]) {
                    Ok((_, _, k)) if k == kind => {}
                    Err(true) => break Ok(false),
                    _ => {
                        (at, self.junk) = (at + 1, self.junk + 1);
                        continue;
                    }
                }
            }
            (self.sure, self.junk) = (true, 0);
            let packet = Packet::new(0, Timestamp::ZERO, Duration::from(1024u64), b[head..len].to_vec());
            at += len;
            if self.decoder.as_ref().is_none_or(|d| d.0 != kind) {
                self.decoder = Some((kind, decoder(kind)?));
            }
            let Some((_, d)) = &mut self.decoder else { break Ok(false) };
            // (The first pieces may need what came before we listened.)
            let Ok(s) = d.decode(&packet) else { continue };
            let (n, rate) = (s.num_planes(), s.spec().rate());
            self.raw.clear();
            s.copy_to_vec_interleaved(&mut self.raw);
            if n == 0 || rate == 0 || self.raw.is_empty() {
                continue;
            }
            self.rate = rate;
            crate::decode::two(&self.raw, n, out);
            break Ok(true);
        };
        self.bytes.drain(..at);
        r
    }
}

fn decoder(k: Kind) -> Result<Box<dyn AudioDecoder>, String> {
    let mut p = AudioCodecParameters::new();
    match k {
        Kind::Mp3 => {
            p.for_codec(CODEC_ID_MP3);
        }
        Kind::Aac { profile, rate, channels } => {
            p.for_codec(CODEC_ID_AAC).with_extra_data(Box::new([profile << 3 | rate >> 1, rate << 7 | channels << 3]));
        }
    }
    symphonia::default::get_codecs().make_audio_decoder(&p, &AudioDecoderOptions::default()).map_err(|_| "This station's sound can't be played yet.".into())
}

// ---- what is on ----

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum On {
    /// Nothing, or stopped.
    #[default]
    Off,
    /// Not enough to play yet.
    Tuning,
    Air,
}

#[derive(Default)]
pub struct Radio {
    pub station: Option<Station>,
    pub on: On,
    /// What the station says plays.
    pub title: String,
    /// Since when it plays (uptime, ms).
    pub since: u64,
    pub tls: Option<Tls>,
    get: Option<Get>,
    /// As it came, with titles in it.
    came: Vec<u8>,
    live: Live,
    ready: Vec<i16>,
    ready_from: usize,
    /// The mixer's rate (0: not started by us).
    rate: u32,
    tries: u32,
    again: u64,
    /// Lists of addresses followed from one to the next.
    lists: u32,
    /// Telling the directory that somebody listens, as it asks for: that makes "Popular".
    click: Option<Get>,
}

impl Radio {
    pub fn tls(&mut self) -> Tls {
        self.tls.get_or_insert_with(Tls::new).clone()
    }

    pub fn playing(&self) -> bool {
        self.on != On::Off
    }

    /// Listen to `s`.
    pub fn play(&mut self, host: &mut dyn Host, s: Station) -> Result<(), String> {
        self.stop(host);
        self.title.clear();
        (self.tries, self.lists, self.since) = (0, 0, 0);
        let (url, id) = (s.url.clone(), s.id.clone());
        self.station = Some(s);
        self.tune(host, &url)?;
        if !id.is_empty() {
            let tls = self.tls();
            self.click = Get::new(host, &tls, &format!("{}/json/url/{}", DIRECTORY[0], quoted(&id))).ok();
        }
        Ok(())
    }

    fn tune(&mut self, host: &mut dyn Host, url: &str) -> Result<(), String> {
        let tls = self.tls();
        (self.live, self.came, self.ready_from) = (Live::default(), vec![], 0);
        self.ready.clear();
        self.get = Some(Get::new(host, &tls, url)?);
        self.on = On::Tuning;
        Ok(())
    }

    /// Stop, but stay on this station.
    pub fn stop(&mut self, host: &mut dyn Host) {
        for mut g in self.get.take().into_iter().chain(self.click.take()) {
            g.close(host);
        }
        if self.rate != 0 {
            host.sound_drop();
        }
        (self.on, self.rate, self.live, self.ready_from) = (On::Off, 0, Live::default(), 0);
        self.came.clear();
        self.ready.clear();
    }

    /// Go on listening. True: something to show changed.
    pub fn feed(&mut self, host: &mut dyn Host) -> Result<bool, String> {
        if let Some(g) = &mut self.click
            && (g.step(host, &mut vec![], 4096).is_err() || g.done)
            && let Some(mut g) = self.click.take()
        {
            g.close(host);
        }
        if self.on == On::Off {
            return Ok(false);
        }
        let (on, title) = (self.on, self.title.len());
        let r = self.receive(host).and_then(|_| self.sound(host));
        if let Err(e) = r {
            self.lost(host, e)?;
        }
        Ok(self.on != on || self.title.len() != title)
    }

    /// The connection failed: try again a few times, once it had worked.
    fn lost(&mut self, host: &mut dyn Host, why: String) -> Result<(), String> {
        if let Some(mut g) = self.get.take() {
            g.close(host);
        }
        self.tries += 1;
        if self.since == 0 || self.tries > TRIES {
            self.stop(host);
            self.since = 0;
            return Err(why);
        }
        self.again = host.now() + 1000 * self.tries as u64;
        Ok(())
    }

    fn receive(&mut self, host: &mut dyn Host) -> Result<(), String> {
        let Some(g) = &mut self.get else {
            if host.now() < self.again {
                return Ok(());
            }
            let url = self.station.as_ref().map_or(String::new(), |s| s.url.clone());
            return self.tune(host, &url);
        };
        if self.live.bytes.len() < AHEAD {
            // (Not all at once: the window has to stay quick.)
            for _ in 0..4 {
                if !g.step(host, &mut self.came, 16 << 10)? || g.done {
                    break;
                }
            }
        }
        if !g.answered() {
            return Ok(());
        }
        let list = matches!(g.kind.as_str(), "audio/x-mpegurl" | "audio/mpegurl" | "application/vnd.apple.mpegurl" | "application/x-mpegurl" | "audio/x-scpls" | "application/pls+xml") || g.kind.starts_with("text/");
        if list {
            if !g.done && self.came.len() < 64 << 10 {
                return Ok(());
            }
            // A list of addresses with the station's own in it.
            let t = String::from_utf8_lossy(&self.came).into_owned();
            g.close(host);
            self.lists += 1;
            if t.contains("#EXT-X-") || self.lists > 3 {
                return Err("This station's sound can't be played yet.".into());
            }
            let u = t.lines().map(|l| if l.starts_with("File") { l.split_once('=').map_or(l, |p| p.1) } else { l }).find(|l| Url::parse(l).is_some());
            return self.tune(host, u.ok_or("This address leads to no station.")?);
        }
        g.untitle(&mut self.came, &mut self.live.bytes);
        if let Some(t) = g.title.take() {
            self.title = t;
        }
        if !g.name.is_empty()
            && let Some(s) = self.station.as_mut().filter(|s| s.id.is_empty() && Url::parse(&s.url).is_some_and(|u| u.host == s.name))
        {
            s.name = std::mem::take(&mut g.name);
        }
        Ok(())
    }

    /// The station sends nothing more.
    fn over(&self) -> bool {
        self.get.as_ref().is_some_and(|g| g.done)
    }

    fn sound(&mut self, host: &mut dyn Host) -> Result<(), String> {
        loop {
            let waits = (self.ready.len() - self.ready_from) as u64 / 2 * 1000 / self.live.rate.max(1) as u64;
            if self.on == On::Tuning {
                // Collect a little first.
                if waits < READY_MS {
                    if self.live.next(&mut self.ready)? {
                        continue;
                    }
                    return if self.over() { Err(GONE.into()) } else { Ok(()) };
                }
                let now = host.now();
                if self.since == 0 {
                    self.since = now;
                }
                (self.on, self.tries) = (On::Air, 0);
            }
            if self.live.rate != self.rate && self.ready_from < self.ready.len() {
                host.sound_open(self.live.rate)?;
                host.sound_pause(false);
                self.rate = self.live.rate;
            }
            if self.ready_from < self.ready.len() {
                let n = host.sound_write(&self.ready[self.ready_from..]);
                self.ready_from += n;
                if self.ready_from < self.ready.len() {
                    return Ok(());
                }
            }
            self.ready.clear();
            self.ready_from = 0;
            if !self.live.next(&mut self.ready)? {
                if host.sound_left() == 0 {
                    // Ran dry.
                    self.on = On::Tuning;
                    if self.over() {
                        return Err(GONE.into());
                    }
                }
                return Ok(());
            }
        }
    }

    /// How long nothing has to be done (ms).
    pub fn wait(&self) -> u32 {
        match self.on {
            On::Off if self.click.is_none() => 1000,
            On::Air => 100,
            _ => 25,
        }
    }
}

#[cfg(test)]
#[path = "radio_tests.rs"]
mod tests;
