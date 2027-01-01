//! A film being played: its pictures and its sound in step. The sound sets the pace (the
//! mixer plays evenly, and an ear hears a gap sooner than an eye sees a late picture);
//! without sound the clock does.

use crate::Host;
use crate::decode::Sound;
use crate::film::{Coded, Film};
use crate::picture::{Eye, Planes, spare};
use crate::stretch::Stretch;

/// The mixer fills the sound chip's memory this far ahead, beside what waits (us).
const LEAD: i64 = 60_000;
/// Sound handed to the mixer ahead of time (ms).
const AHEAD_MS: u64 = 700;
/// Pictures decoded ahead: a hard one may take longer than its turn.
const READY: usize = 4;
/// Pictures held back at most for one that is shown earlier (Matroska doesn't say when a
/// picture is decoded).
const LATER: usize = 4;
/// So far behind (us), pictures are left out up to the next one that needs no other.
const LOST: i64 = 700_000;
/// In steps of a hundredth.
pub const SPEEDS: [u32; 6] = [50, 75, 100, 125, 150, 200];

pub struct Reel {
    place: (String, String),
    film: Film,
    eye: Eye,
    sound: Option<Sound>,
    /// Why there is no sound, if there should be.
    pub mute: Option<String>,
    /// Decoded and not shown yet, by time.
    waiting: Vec<(i64, Planes)>,
    /// The next one to decode.
    next: Option<Coded>,
    /// All pictures are decoded.
    dry: bool,
    pub shown: Option<Planes>,
    pub playing: bool,
    /// It played to its end.
    pub over: bool,
    /// After a jump: pictures and sound before this are left out.
    from: Option<i64>,
    /// Hundredths.
    speed: u32,
    stretch: Stretch,
    /// Samples the mixer had no room for yet.
    ready: Vec<i16>,
    /// The film time where what the mixer was given ends (us), and the sound's end.
    given: i64,
    quiet: bool,
    rate: u32,
    /// Without sound: the film time at a clock time.
    at: (i64, u64),
    /// Pictures in a row that couldn't be decoded.
    bad: u32,
}

impl Reel {
    pub fn open(host: &mut dyn Host, to: &str, name: &str, at: i64) -> Result<Reel, String> {
        let film = Film::open(host.open(to, name)?)?;
        let (sound, mute) = match host.open(to, name).and_then(|f| Sound::open(f, name)) {
            Ok(s) => (Some(s), None),
            Err(e) if e.contains("no sound") || name.to_ascii_lowercase().ends_with(".avi") => (None, None),
            Err(_) => (None, Some("The sound of this video can't be played yet.".to_string())),
        };
        let mut r = Reel {
            place: (to.into(), name.into()),
            eye: Eye::new(&film.about),
            film,
            sound,
            mute,
            waiting: vec![],
            next: None,
            dry: false,
            shown: None,
            playing: true,
            over: false,
            from: None,
            speed: 100,
            stretch: Stretch::default(),
            ready: vec![],
            given: 0,
            quiet: true,
            rate: 0,
            at: (0, 0),
            bad: 0,
        };
        r.next = r.film.next()?;
        r.seek(host, at)?;
        Ok(r)
    }

    /// Is it on its way to another place?
    pub fn seeking(&self) -> bool {
        self.from.is_some()
    }

    /// How long it is (us), and how large.
    pub fn len(&self) -> i64 {
        self.film.about.len
    }

    pub fn size(&self) -> (usize, usize) {
        let a = &self.film.about;
        if a.turns % 2 == 1 { (a.h, a.w) } else { (a.w, a.h) }
    }

    pub fn speed(&self) -> u32 {
        self.speed
    }

    /// The film time now (us).
    pub fn now(&self, host: &mut dyn Host) -> i64 {
        if let Some(t) = self.from {
            return t;
        }
        let t = if self.quiet {
            if self.playing { self.at.0 + (host.now().saturating_sub(self.at.1) * 10 * self.speed as u64) as i64 } else { self.at.0 }
        } else {
            let left = host.sound_left() as i64 * 1_000_000 / self.rate.max(1) as i64 + LEAD;
            self.given - left * self.speed as i64 / 100
        };
        t.clamp(0, self.len().max(0))
    }

    /// Go on at `us`. The picture stays until the new one is there.
    pub fn seek(&mut self, host: &mut dyn Host, us: i64) -> Result<(), String> {
        let us = us.clamp(0, (self.len() - 100_000).max(0));
        self.film.seek(us)?;
        self.eye = Eye::new(&self.film.about);
        self.next = self.film.next()?;
        self.waiting.clear();
        (self.from, self.dry, self.over, self.bad) = (Some(us), false, false, 0);
        self.sound_at(host, us)
    }

    /// Start the sound at `us`: it waits until the picture is there.
    fn sound_at(&mut self, host: &mut dyn Host, us: i64) -> Result<(), String> {
        self.at = (us, host.now());
        (self.given, self.quiet) = (us, true);
        self.stretch.clear();
        self.ready.clear();
        host.sound_drop();
        if self.sound.as_ref().is_some_and(|s| s.ended) {
            let (to, name) = &self.place;
            self.sound = host.open(to, name).and_then(|f| Sound::open(f, name)).ok();
        }
        if let Some(s) = &mut self.sound {
            // (A Matroska file can't go to before its first mark, a little after its start.)
            let ms = us as u64 / 1000;
            if ![0, 100, 1000].iter().any(|more| s.seek(ms + more).is_ok()) {
                return Ok(()); // past the sound's end, most likely
            }
            if self.rate != s.info.rate {
                self.rate = s.info.rate;
                host.sound_open(self.rate)?;
            }
            self.quiet = false;
            host.sound_pause(true);
        }
        Ok(())
    }

    pub fn play(&mut self, host: &mut dyn Host, on: bool) -> Result<(), String> {
        if on && self.over {
            self.seek(host, 0)?;
        }
        let now = self.now(host);
        self.playing = on;
        self.at = (now, host.now());
        if self.from.is_none() && !self.quiet {
            host.sound_pause(!on);
        }
        Ok(())
    }

    pub fn set_speed(&mut self, host: &mut dyn Host, speed: u32) -> Result<(), String> {
        let now = self.now(host);
        self.speed = speed;
        self.sound_at(host, now)?;
        if self.from.is_none() {
            self.start(host);
        }
        Ok(())
    }

    /// The picture is there: sound and clock go.
    fn start(&mut self, host: &mut dyn Host) {
        self.at.1 = host.now();
        if !self.quiet {
            // (The first samples wait for the picture, or it would start behind.)
            self.feed(host);
            host.sound_pause(!self.playing);
        }
    }

    /// Hand sound to the mixer.
    fn feed(&mut self, host: &mut dyn Host) {
        let Some(s) = self.sound.as_mut().filter(|_| !self.quiet) else { return };
        let most = self.rate as u64 * AHEAD_MS / 1000;
        let mut raw = vec![];
        while (host.sound_left() as u64) < most {
            if self.ready.is_empty() {
                raw.clear();
                match s.next(&mut raw) {
                    Ok(Some(at)) => {
                        // The sound's own times keep the two in step over hours.
                        let gap = at as i64 * 1000 - self.given;
                        if self.speed != 100 {
                            self.stretch.go(&raw, self.rate, self.speed as f64 / 100., &mut self.ready);
                        } else if gap > 30_000 {
                            // It begins later, or has a hole: silence until then.
                            let n = (gap.min(10_000_000) * self.rate as i64 / 1_000_000) as usize * 2;
                            self.ready.resize(n, 0);
                            self.ready.append(&mut raw);
                        } else {
                            self.ready.append(&mut raw);
                            self.given = at as i64 * 1000;
                        }
                    }
                    _ => break,
                }
                continue;
            }
            let n = host.sound_write(&self.ready);
            if n == 0 {
                break;
            }
            self.ready.drain(..n);
            self.given += n as i64 / 2 * 10_000 * self.speed as i64 / self.rate as i64;
        }
        if s.ended && host.sound_left() == 0 {
            // It ends before the film: the clock takes over.
            self.at = (self.given - LEAD * self.speed as i64 / 100, host.now());
            self.quiet = true;
        }
    }

    /// Do some work. True: there is a new picture in `shown`.
    pub fn tick(&mut self, host: &mut dyn Host) -> Result<bool, String> {
        if self.over {
            return Ok(false);
        }
        if self.from.is_none() && self.playing {
            self.feed(host);
        }
        let now = self.now(host);
        if !self.dry && (self.waiting.len() < READY || !self.first_is_next()) {
            self.decode(now)?;
        }
        if let Some(to) = self.from {
            // The first picture at or after where to go. (Or the last there is.)
            let there = self.waiting.first().is_some_and(|w| w.0 + 500 >= to);
            if !(there && self.first_is_next() || self.dry) {
                return Ok(false);
            }
            self.from = None;
            self.start(host);
            if self.waiting.is_empty() {
                return Ok(false);
            }
            let (_, p) = self.waiting.remove(0);
            self.show(p);
            return Ok(true);
        }
        let mut new = false;
        while self.first_is_next() && self.waiting.first().is_some_and(|w| w.0 <= now) {
            let (_, p) = self.waiting.remove(0);
            self.show(p);
            new = true;
        }
        if self.dry && self.waiting.is_empty() && self.playing && now >= self.len() - 1000 {
            (self.over, self.playing) = (true, false);
            self.at = (self.len(), host.now());
            self.quiet = true;
        }
        Ok(new)
    }

    fn show(&mut self, p: Planes) {
        if let Some(old) = self.shown.replace(p.turned(self.film.about.turns)) {
            if self.film.about.turns == 0 {
                self.eye.back(old);
            }
        }
    }

    /// Is the first picture that waits the next one in time, whatever is decoded after it?
    fn first_is_next(&self) -> bool {
        let Some(first) = self.waiting.first() else { return false };
        match &self.next {
            Some(c) => c.dts.is_some_and(|d| d > first.0) || c.dts.is_none() && self.waiting.len() > LATER,
            None => true,
        }
    }

    /// Decode the next picture; `now`: the film time.
    fn decode(&mut self, now: i64) -> Result<(), String> {
        let Some(c) = &self.next else {
            self.dry = true;
            return Ok(());
        };
        let late = if self.from.is_none() && self.playing { now - c.pts } else { 0 };
        if late > LOST && self.film.key_between(c.pts, now) {
            self.film.seek(now)?;
            self.waiting.clear();
            self.next = self.film.next()?;
            return Ok(());
        }
        // (No time for it, or it comes before where to go, and nobody needs it.)
        let skip = (late > 50_000 || self.from.is_some_and(|t| c.pts + 500 < t)) && spare(c);
        if !skip {
            match self.eye.see(c) {
                Ok(Some(p)) => {
                    self.bad = 0;
                    // Before where to go: only needed to decode the others.
                    if self.from.is_some_and(|t| c.pts + 500 < t) {
                        self.eye.back(p);
                    } else {
                        let k = self.waiting.partition_point(|w| w.0 <= c.pts);
                        self.waiting.insert(k, (c.pts, p));
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    self.bad += 1;
                    if self.bad > 30 {
                        return Err(e);
                    }
                }
            }
        }
        self.next = self.film.next()?;
        Ok(())
    }

    /// How long nothing needs to be done (ms).
    pub fn wait(&self, host: &mut dyn Host) -> u32 {
        if self.over {
            return 1000;
        }
        if self.from.is_some() || !self.dry && (self.waiting.len() < READY || !self.first_is_next()) {
            return 0;
        }
        if !self.playing {
            return 1000;
        }
        let left = self.waiting.first().map_or(20_000, |w| w.0 - self.now(host));
        (left * 100 / self.speed as i64 / 1000).clamp(1, 50) as u32
    }
}

#[cfg(all(test, feature = "licensed"))]
mod tests {
    use super::*;
    use crate::canvas::rect;
    use crate::fake::{Fake, HOME, sample};
    use crate::picture::{Painter, fit};

    fn desktop() -> Fake {
        let mut h = Fake::new(320, 180);
        for n in ["clip.mp4", "clip.mkv", "clip.avi", "turned.mov", "divx.mp4", "tone.mp3"] {
            h.song(n, &sample(n));
        }
        h
    }

    /// Which of the 120 pictures this is, by its brightness on the left.
    fn number(p: &Planes) -> i32 {
        p.y[p.w * (p.h / 2) + 60] as i32 - 40
    }
    fn flash(p: &Planes) -> bool {
        p.y[p.w * (p.h / 2) + 250] > 120
    }

    fn settle(r: &mut Reel, h: &mut Fake) {
        for _ in 0..500 {
            if r.tick(h).unwrap() && r.from.is_none() {
                return;
            }
        }
        panic!("no picture");
    }

    #[test]
    fn plays_through_in_step_with_the_sound() {
        for name in ["clip.mp4", "clip.mkv"] {
            let mut h = desktop();
            let mut r = Reel::open(&mut h, HOME, name, 0).unwrap();
            assert_eq!((r.size(), r.mute.clone()), ((320, 180), None), "{name}");
            assert!((r.len() - 4_000_000).abs() < 40_000, "{name}: {}", r.len());
            let (mut seen, mut flashes) = (vec![], vec![]);
            let mut last = false;
            for _ in 0..3000 {
                if r.tick(&mut h).unwrap() {
                    let p = r.shown.as_ref().unwrap();
                    seen.push(number(p));
                    if flash(p) && !last {
                        // What is heard now went to the mixer LEAD ago.
                        flashes.push(h.heard.len() as i64 / 2 * 1000 / 48);
                    }
                    last = flash(p);
                }
                if r.over {
                    break;
                }
                h.pass(2);
            }
            assert!(r.over, "{name}: at {}", r.now(&mut h));
            assert!((117..=121).contains(&seen.len()), "{name}: {} pictures", seen.len());
            assert!(seen.windows(2).all(|w| (0..=3).contains(&(w[1] - w[0]))), "{name}: {seen:?}");
            // The beeps, as the mixer took them, and the flashes 60 ms later (its lead).
            let beeps: Vec<i64> = (1..4).map(|s| h.heard.chunks(2).skip(s * 48000 - 9600).position(|f| f[0].abs() > 2000).unwrap() as i64 * 1000 / 48 + s as i64 * 1_000_000 - 200_000).collect();
            assert_eq!(flashes.len(), 3, "{name}: {flashes:?}");
            for (f, b) in flashes.iter().zip(&beeps) {
                assert!((f - b - LEAD).abs() < 30_000, "{name}: flash {f}, beep {b}");
            }
        }
    }

    #[test]
    fn jumps_to_the_picture_asked_for() {
        for name in ["clip.mp4", "clip.mkv"] {
            let mut h = desktop();
            let mut r = Reel::open(&mut h, HOME, name, 0).unwrap();
            settle(&mut r, &mut h);
            r.play(&mut h, false).unwrap();
            for (us, n) in [(2_500_000, 75), (500_000, 15), (3_900_000, 117), (0, 0), (1_990_000, 60)] {
                r.seek(&mut h, us).unwrap();
                settle(&mut r, &mut h);
                let is = number(r.shown.as_ref().unwrap());
                assert!((is - n).abs() <= 2, "{name}: {is} at {us}");
                assert!((r.now(&mut h) - us).abs() < 100_000, "{name}");
            }
            // Paused, nothing moves; then it goes on, sound and all.
            let at = r.now(&mut h);
            h.pass(500);
            assert!(!r.tick(&mut h).unwrap());
            assert_eq!(r.now(&mut h), at);
            r.play(&mut h, true).unwrap();
            for _ in 0..500 {
                r.tick(&mut h).unwrap();
                h.pass(2);
            }
            assert!((r.now(&mut h) - at - 1_000_000).abs() < 80_000, "{name}: {}", r.now(&mut h) - at);
        }
    }

    #[test]
    fn faster_and_after_the_end() {
        let mut h = desktop();
        let mut r = Reel::open(&mut h, HOME, "clip.mp4", 0).unwrap();
        settle(&mut r, &mut h);
        r.set_speed(&mut h, 200).unwrap();
        let mut ms = 0;
        while !r.over && ms < 5000 {
            r.tick(&mut h).unwrap();
            h.pass(2);
            ms += 2;
        }
        assert!((1800..2300).contains(&ms), "{ms}");
        // Again from the start.
        r.play(&mut h, true).unwrap();
        settle(&mut r, &mut h);
        assert!(number(r.shown.as_ref().unwrap()) <= 2);
    }

    #[test]
    fn a_slow_machine_leaves_pictures_out() {
        let mut h = desktop();
        let mut r = Reel::open(&mut h, HOME, "clip.mp4", 0).unwrap();
        settle(&mut r, &mut h);
        for _ in 0..45 {
            // (A picture takes 80 ms, two and a half times what there is.)
            r.tick(&mut h).unwrap();
            h.pass(80);
        }
        let (is, now) = (number(r.shown.as_ref().unwrap()) as i64, r.now(&mut h));
        assert!(now - is * 33_333 < 1_000_000, "picture {is} at {now}");
    }

    #[test]
    fn camera_videos_and_turned_ones() {
        let mut h = desktop();
        let mut r = Reel::open(&mut h, HOME, "clip.avi", 1_000_000).unwrap();
        settle(&mut r, &mut h);
        let p = r.shown.as_ref().unwrap();
        assert_eq!((p.w, p.h, r.mute.clone()), (320, 180, None));
        assert!((r.len() - 2_000_000).abs() < 40_000);
        let mut r = Reel::open(&mut h, HOME, "turned.mov", 0).unwrap();
        settle(&mut r, &mut h);
        assert_eq!(r.size(), (180, 320));
        let p = r.shown.as_ref().unwrap();
        // The bright left side is at the top now.
        assert_eq!((p.w, p.h), (180, 320));
        assert!(p.y[180 * 60 + 90] > 35 && p.y[180 * 250 + 90] < 25);
        // What can't be played says why.
        let why = |h: &mut Fake, n: &str| Reel::open(h, HOME, n, 0).err().unwrap();
        assert!(why(&mut h, "divx.mp4").contains("MPEG-4"));
        assert!(why(&mut h, "tone.mp3").contains("damaged"));
    }

    #[test]
    fn colours_and_places() {
        assert_eq!(fit(320, 180, rect(0, 0, 1800, 1200)), rect(0, 94, 1800, 1012));
        assert_eq!(fit(180, 320, rect(0, 0, 1800, 1200)), rect(562, 0, 675, 1200));
        // Colour bars, as every test picture has them: white, yellow, blue, red, black.
        let one = |y, u, v| {
            let mut p = Planes { w: 4, h: 4, cw: 2, ch: 2, y: vec![y; 16], u: vec![u; 4], v: vec![v; 4], ..Default::default() };
            let mut out = vec![0; 100];
            Painter::default().paint(&p, &mut out, 10, rect(1, 1, 9, 9));
            assert_eq!(out[0], 0);
            p.y[0] = 0;
            out[55]
        };
        for ((y, u, v), want) in [((235, 128, 128), 0xFFFFFF), ((16, 128, 128), 0), ((81, 90, 240), 0xFF0000), ((41, 240, 110), 0x0000FF), ((210, 16, 146), 0xFFFF00)] {
            let is = one(y, u, v);
            for s in [0, 8, 16] {
                let d = (is >> s & 255) as i32 - (want >> s & 255);
                assert!(d.abs() <= 3, "{is:06x} for {want:06x}");
            }
        }
    }
}

#[cfg(all(test, not(feature = "licensed")))]
mod tests_unlicensed {
    use super::*;
    use crate::fake::{Fake, HOME, sample};

    /// The copy in zStore: JPEG pictures play, H.264 says why not.
    #[test]
    fn without_h264() {
        let mut h = Fake::new(1, 1);
        for n in ["clip.mp4", "clip.mkv", "clip.avi", "turned.mov"] {
            h.song(n, &sample(n));
        }
        for n in ["clip.mp4", "clip.mkv"] {
            assert_eq!(Reel::open(&mut h, HOME, n, 0).err().unwrap(), "This video is in H.264, which this version of Video can't play yet.");
        }
        assert!(Reel::open(&mut h, HOME, "clip.avi", 0).is_ok());
    }
}
