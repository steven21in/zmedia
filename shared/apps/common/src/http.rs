//! Fetching over the internet, a step at a time: the window never waits for a server.
//! HTTP/1.1 with and without TLS (rustls), and the song titles radio stations mix into
//! their sound. (apps/store builds this file too.)

use crate::{Host, Link};
use rustls::pki_types::{ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, RootCertStore};
use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// How long a server may say nothing.
const PATIENCE_MS: u64 = 15_000;
const HEAD_MAX: usize = 64 << 10;
const REDIRECTS: u32 = 6;

// The time, for certificates (at the end of this file).
use clock::clock;

#[derive(Debug)]
struct Clock;
impl rustls::time_provider::TimeProvider for Clock {
    fn current_time(&self) -> Option<UnixTime> {
        let t = clock(|c| c.load(Ordering::Relaxed));
        (t > 0).then(|| UnixTime::since_unix_epoch(std::time::Duration::from_secs(t)))
    }
}

/// How to speak TLS: made once.
#[derive(Clone)]
pub struct Tls(Arc<ClientConfig>);

impl Tls {
    /// Trusting the authorities browsers trust.
    pub fn new() -> Tls {
        Tls::trusting(RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() })
    }

    pub fn trusting(roots: RootCertStore) -> Tls {
        let made = ClientConfig::builder_with_details(Arc::new(rustls_rustcrypto::provider()), Arc::new(Clock));
        let c = made.with_safe_default_protocol_versions().expect("TLS 1.2 and 1.3").with_root_certificates(roots).with_no_client_auth();
        Tls(Arc::new(c))
    }
}

impl Default for Tls {
    fn default() -> Tls {
        Tls::new()
    }
}

/// An address taken apart.
#[derive(Clone, Debug, PartialEq)]
pub struct Url {
    pub tls: bool,
    pub host: String,
    pub port: u16,
    pub path: String,
}

impl Url {
    pub fn parse(t: &str) -> Option<Url> {
        let t = t.trim();
        let (kind, rest) = t.split_once("://")?;
        let tls = match kind.to_ascii_lowercase().as_str() {
            "https" => true,
            "http" => false,
            _ => return None,
        };
        let rest = rest.split('#').next()?;
        let cut = rest.find(['/', '?']).unwrap_or(rest.len());
        let (at, path) = rest.split_at(cut);
        // (A name and password before the host are left out.)
        let at = at.rsplit('@').next()?;
        let (host, port) = match at.rsplit_once(':') {
            Some((h, p)) => (h, p.parse().ok()?),
            None => (at, if tls { 443 } else { 80 }),
        };
        if host.is_empty() || !host.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b)) || path.bytes().any(|b| b <= b' ' || b == 0x7F) {
            return None;
        }
        Some(Url { tls, host: host.to_ascii_lowercase(), port, path: if path.starts_with('/') { path.into() } else { format!("/{path}") } })
    }

    /// Where a "Location: `to`" from here leads.
    pub fn follow(&self, to: &str) -> Option<Url> {
        let home = |path: &str| Url { path: path.to_string(), ..self.clone() };
        match to.trim() {
            t if t.contains("://") => Url::parse(t),
            t if t.starts_with("//") => Url::parse(&format!("{}:{t}", if self.tls { "https" } else { "http" })),
            t if t.starts_with('/') => Some(home(t)),
            t => Some(home(&format!("{}/{t}", self.path.split('?').next()?.rsplit_once('/')?.0))),
        }
    }
}

/// `t` as a part of an address.
pub fn quoted(t: &str) -> String {
    t.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// How the answer's end is known.
enum Body {
    /// When the server hangs up.
    Open,
    Length(u64),
    /// In chunks: bytes left of this one; None: its size comes next.
    Chunks(Option<u64>),
}

pub struct Get {
    url: Url,
    tls: Tls,
    link: u64,
    session: Option<Box<ClientConnection>>,
    /// To send (without TLS), and what came and wasn't looked at yet.
    out: Vec<u8>,
    raw: Vec<u8>,
    asked: bool,
    body: Option<Body>,
    redirects: u32,
    /// Only this part is wanted: from which byte on, and how many.
    part: Option<(u64, u64)>,
    heard: u64,
    /// Sound between two titles, and how much of it is left.
    pub every: usize,
    pub until: usize,
    pub kind: String,
    /// What the station says it is, and what it says plays now.
    pub name: String,
    pub title: Option<String>,
    pub done: bool,
}

impl Get {
    pub fn new(host: &mut dyn Host, tls: &Tls, url: &str) -> Result<Get, String> {
        Get::part(host, tls, url, None)
    }

    /// Only a part of what is there: from which byte on, and how many.
    pub fn part(host: &mut dyn Host, tls: &Tls, url: &str, part: Option<(u64, u64)>) -> Result<Get, String> {
        let url = Url::parse(url).ok_or("This isn't an internet address.")?;
        let now = host.now();
        let mut g = Get {
            url,
            tls: tls.clone(),
            link: 0,
            session: None,
            out: vec![],
            raw: vec![],
            asked: false,
            body: None,
            redirects: 0,
            part,
            heard: now,
            every: 0,
            until: 0,
            kind: String::new(),
            name: String::new(),
            title: None,
            done: false,
        };
        g.start(host)?;
        Ok(g)
    }

    fn start(&mut self, host: &mut dyn Host) -> Result<(), String> {
        self.close(host);
        clock(|c| c.store(host.clock(), Ordering::Relaxed));
        self.link = host.connect(&self.url.host, self.url.port)?;
        (self.asked, self.body, self.session) = (false, None, None);
        (self.out, self.raw) = (vec![], vec![]);
        self.heard = host.now();
        if self.url.tls {
            let name = ServerName::try_from(self.url.host.clone()).map_err(|_| "This isn't an internet address.")?;
            let s = ClientConnection::new(self.tls.0.clone(), name).map_err(|e| format!("No safe connection: {e}"))?;
            self.session = Some(Box::new(s));
        }
        let port = if self.url.port == if self.url.tls { 443 } else { 80 } { String::new() } else { format!(":{}", self.url.port) };
        let range = self.part.map_or(String::new(), |(from, n)| format!("Range: bytes={from}-{}\r\n", from + n.max(1) - 1));
        let ask = format!("GET {} HTTP/1.1\r\nHost: {}{port}\r\n{}{range}Accept: */*\r\nConnection: close\r\n\r\n", self.url.path, self.url.host, crate::ASKS);
        match &mut self.session {
            // (It waits in there until the two have shaken hands.)
            Some(s) => s.writer().write_all(ask.as_bytes()).map_err(|e| e.to_string())?,
            None => self.out = ask.into_bytes(),
        }
        Ok(())
    }

    /// Hang up.
    pub fn close(&mut self, host: &mut dyn Host) {
        if self.link != 0 {
            host.hang_up(std::mem::take(&mut self.link));
        }
    }

    /// Whether the server answered.
    pub fn answered(&self) -> bool {
        self.body.is_some()
    }

    /// Send and take what there is; what belongs to the answer is added to `to`. At most
    /// about `most` bytes at a time. True: something came.
    pub fn step(&mut self, host: &mut dyn Host, to: &mut Vec<u8>, most: usize) -> Result<bool, String> {
        if self.done {
            return Ok(false);
        }
        let now = host.now();
        let state = host.link(self.link);
        if let Link::Failed(e) = state {
            return Err(e);
        }
        let mut got = false;
        if state != Link::Waiting {
            got = self.exchange(host, most)?;
        }
        if got {
            self.heard = now;
        }
        if self.body.is_none() && !self.raw.is_empty() {
            self.head(host)?;
        }
        if self.body.is_some() {
            self.unpack(to);
        }
        if self.done {
            self.close(host);
            return Ok(got);
        }
        if state == Link::Ended && !got {
            // The end of the answer, if it doesn't say how long it is.
            if matches!(self.body, Some(Body::Open)) {
                self.done = true;
                self.close(host);
                return Ok(false);
            }
            return Err("The server hung up.".into());
        }
        if now > self.heard + PATIENCE_MS {
            return Err("The server doesn't answer.".into());
        }
        Ok(got)
    }

    fn exchange(&mut self, host: &mut dyn Host, most: usize) -> Result<bool, String> {
        let bad = |e: rustls::Error| match e {
            rustls::Error::InvalidCertificate(_) => "The server can't prove who it is, so it wasn't connected.".to_string(),
            e => format!("The safe connection failed: {e}"),
        };
        if let Some(s) = &mut self.session {
            while s.wants_write() {
                s.write_tls(&mut self.out).map_err(|e| e.to_string())?;
            }
        }
        if !self.out.is_empty() {
            let n = host.send(self.link, &self.out);
            self.out.drain(..n);
        }
        let mut b = vec![0u8; most];
        let n = host.receive(self.link, &mut b);
        let Some(s) = &mut self.session else {
            self.raw.extend_from_slice(&b[..n]);
            return Ok(n > 0);
        };
        let mut from = &b[..n];
        while !from.is_empty() {
            if s.read_tls(&mut from).map_err(|e| e.to_string())? == 0 {
                break;
            }
            let had = s.process_new_packets().map_err(bad)?.plaintext_bytes_to_read();
            let at = self.raw.len();
            self.raw.resize(at + had, 0);
            let got = s.reader().read(&mut self.raw[at..]).unwrap_or(0);
            self.raw.truncate(at + got);
        }
        // (Its answer to theirs goes out at once.)
        while s.wants_write() {
            s.write_tls(&mut self.out).map_err(|e| e.to_string())?;
        }
        Ok(n > 0)
    }

    /// The first lines of the answer.
    fn head(&mut self, host: &mut dyn Host) -> Result<(), String> {
        let end = self.raw.windows(4).position(|w| w == b"\r\n\r\n").map(|i| (i, 4)).or_else(|| self.raw.windows(2).position(|w| w == b"\n\n").map(|i| (i, 2)));
        let Some((end, gap)) = end else {
            return if self.raw.len() > HEAD_MAX { Err("The server's answer makes no sense.".into()) } else { Ok(()) };
        };
        let head = String::from_utf8_lossy(&self.raw[..end]).into_owned();
        self.raw.drain(..end + gap);
        let mut lines = head.lines();
        // "HTTP/1.1 200 OK", or "ICY 200 OK" from old stations.
        let code: u32 = lines.next().and_then(|l| l.split_whitespace().nth(1)).and_then(|c| c.parse().ok()).ok_or("The server's answer makes no sense.")?;
        let all: Vec<(String, &str)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim())).collect();
        let get = |k: &str| all.iter().find(|h| h.0 == k).map(|h| h.1);
        if (300..400).contains(&code) {
            let to = get("location").and_then(|l| self.url.follow(l)).ok_or("The server sent us nowhere.")?;
            self.redirects += 1;
            if self.redirects > REDIRECTS {
                return Err("The server sent us round and round.".into());
            }
            self.url = to;
            return self.start(host);
        }
        // (A part has to be the one asked for.)
        let good = match self.part {
            None => code == 200,
            Some((from, _)) => code == 206 && get("content-range").and_then(|r| r.strip_prefix("bytes ")?.split_once('-')?.0.trim().parse().ok()) == Some(from),
        };
        if !good {
            return Err(match code {
                200 | 206 => "The server doesn't send a part of a file.".into(),
                404 | 410 => "This isn't there any more.".into(),
                401 | 403 => "The server doesn't let us in.".into(),
                500.. => "The server is out of order or full. Try again later.".into(),
                _ => format!("The server refused ({code})."),
            });
        }
        self.kind = get("content-type").unwrap_or("").split(';').next().unwrap_or("").trim().to_ascii_lowercase();
        self.name = get("icy-name").unwrap_or("").into();
        self.every = get("icy-metaint").and_then(|n| n.parse().ok()).filter(|n| (1..1 << 24).contains(n)).unwrap_or(0);
        self.until = self.every;
        self.body = Some(if get("transfer-encoding").is_some_and(|t| t.to_ascii_lowercase().contains("chunked")) {
            Body::Chunks(None)
        } else if let Some(n) = get("content-length").and_then(|n| n.parse().ok()) {
            Body::Length(n)
        } else {
            Body::Open
        });
        Ok(())
    }

    /// Move the answer's own bytes from `raw` to `to`.
    fn unpack(&mut self, to: &mut Vec<u8>) {
        let mut raw = std::mem::take(&mut self.raw);
        let mut at = 0;
        loop {
            let rest = &raw[at..];
            let n = match &mut self.body {
                Some(Body::Length(left)) => {
                    let n = rest.len().min(*left as usize);
                    *left -= n as u64;
                    self.done = *left == 0;
                    n
                }
                Some(Body::Chunks(Some(left))) if *left > 0 => {
                    let n = rest.len().min(*left as usize);
                    *left -= n as u64;
                    n
                }
                Some(Body::Chunks(size)) => {
                    // The line end after a chunk, then the next one's size.
                    let skip = if size.is_some() { 2 } else { 0 };
                    let Some(end) = rest.get(skip..).and_then(|r| r.iter().position(|&b| b == b'\n')) else { break };
                    let line = String::from_utf8_lossy(&rest[skip..skip + end]).into_owned();
                    let n = u64::from_str_radix(line.split(';').next().unwrap_or("").trim(), 16).unwrap_or(0);
                    *size = Some(n);
                    at += skip + end + 1;
                    if n == 0 {
                        self.done = true;
                        break;
                    }
                    continue;
                }
                _ => rest.len(),
            };
            if n == 0 {
                break;
            }
            to.extend_from_slice(&raw[at..at + n]);
            at += n;
        }
        raw.drain(..at);
        self.raw = raw;
    }

    /// Take the titles out of `from` (as `step` gave it); the sound goes to `sound`.
    pub fn untitle(&mut self, from: &mut Vec<u8>, sound: &mut Vec<u8>) {
        if self.every == 0 {
            return sound.append(from);
        }
        let mut at = 0;
        while at < from.len() {
            if self.until > 0 {
                let n = self.until.min(from.len() - at);
                sound.extend_from_slice(&from[at..at + n]);
                (at, self.until) = (at + n, self.until - n);
                continue;
            }
            let n = from[at] as usize * 16;
            let Some(t) = from.get(at + 1..at + 1 + n) else { break };
            if let Some(t) = title(t) {
                self.title = Some(t);
            }
            (at, self.until) = (at + 1 + n, self.every);
        }
        from.drain(..at);
    }
}

/// "StreamTitle='Artist - Song';StreamUrl='...';"
fn title(b: &[u8]) -> Option<String> {
    // (Old stations write Latin-1.)
    let t = std::str::from_utf8(b).map_or_else(|_| b.iter().map(|&c| c as char).collect(), String::from);
    let t = t.trim_end_matches('\0');
    let rest = &t[t.find("StreamTitle='")? + 13..];
    let t = rest.split("';").next()?.trim_end_matches('\'');
    Some(t.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string())
}

/// The time, for certificates (seconds since 1970).
mod clock {
    use super::AtomicU64;

    #[cfg(not(test))]
    pub fn clock<R>(f: impl FnOnce(&AtomicU64) -> R) -> R {
        static CLOCK: AtomicU64 = AtomicU64::new(0);
        f(&CLOCK)
    }

    /// (Tests run side by side: each has a time of its own.)
    #[cfg(test)]
    pub fn clock<R>(f: impl FnOnce(&AtomicU64) -> R) -> R {
        std::thread_local!(static CLOCK: AtomicU64 = const { AtomicU64::new(0) });
        CLOCK.with(f)
    }
}
