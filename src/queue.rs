//! What plays: the list of songs, the one that is on, and its samples on their way to the
//! sound mixer. The next song's samples follow the last one's without a gap.

use crate::Host;
use crate::decode::Sound;
use crate::library::{Id, Library};
use std::collections::VecDeque;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

/// From frame `at` of all handed over on, it is `song` from `ms` on.
#[derive(Clone, Copy)]
struct Mark {
    at: u64,
    song: usize,
    ms: u64,
}

#[derive(Default)]
pub struct Queue {
    /// The songs in the order they play, and which one is on (as heard).
    pub songs: Vec<Id>,
    pub at: usize,
    /// The order before Shuffle mixed it.
    plain: Vec<Id>,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub playing: bool,
    /// The song being decoded (it may be the one after the one heard), and its place.
    sound: Option<(usize, Sound)>,
    /// The song to open when there is none.
    open: usize,
    /// The samples ready are of another rate (rate, time, song): the mixer plays one at a
    /// time, so they wait until it has finished.
    change: Option<(u32, u64, usize)>,
    /// Decoded, but not taken by the mixer yet.
    ready: Vec<i16>,
    ready_from: usize,
    /// The rate the mixer is set to (0: not started).
    rate: u32,
    given: u64,
    marks: VecDeque<Mark>,
    /// Nothing more to decode: stop when the rest was heard.
    over: bool,
    /// Heard long enough to count as played.
    counted: bool,
    /// The last position known, for while nothing is loaded.
    pub ms: u64,
    seed: u64,
    /// Songs that couldn't be played, one after the other.
    failed: usize,
}

/// A song counts as played after this long, or half of it.
const COUNTS_MS: u64 = 30_000;
/// After this long, Previous goes to the song's start.
const AGAIN_MS: u64 = 3000;

impl Queue {
    pub fn song(&self) -> Option<Id> {
        self.songs.get(self.at).copied()
    }

    /// The song after this one, if there is one.
    pub fn next_song(&self) -> Option<Id> {
        self.after(self.at).map(|k| self.songs[k]).filter(|_| self.repeat != Repeat::One)
    }

    fn after(&self, k: usize) -> Option<usize> {
        match self.repeat {
            _ if self.songs.is_empty() => None,
            Repeat::One => Some(k),
            Repeat::All => Some((k + 1) % self.songs.len()),
            Repeat::Off => Some(k + 1).filter(|&n| n < self.songs.len()),
        }
    }

    fn random(&mut self, n: usize) -> usize {
        self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.seed >> 33) % n.max(1) as u64) as usize
    }

    /// Mix all songs but the first `from`.
    fn mix(&mut self, from: usize) {
        for i in (from + 1..self.songs.len()).rev() {
            let k = from + self.random(i + 1 - from);
            self.songs.swap(i, k);
        }
    }

    /// Play `list` from its song `k` on.
    pub fn play(&mut self, host: &mut dyn Host, lib: &mut Library, list: Vec<Id>, k: usize) -> Result<(), String> {
        self.seed ^= host.now();
        self.plain = list.clone();
        self.songs = list;
        self.at = k.min(self.songs.len().saturating_sub(1));
        if self.shuffle && !self.songs.is_empty() {
            self.songs.swap(0, self.at);
            self.at = 0;
            self.mix(1);
        }
        self.failed = 0;
        self.go(host, lib, self.at, 0, true)
    }

    /// As it was when the player closed, without playing.
    pub fn restore(&mut self, songs: Vec<Id>, at: usize, ms: u64) {
        self.plain = songs.clone();
        self.at = at.min(songs.len().saturating_sub(1));
        (self.songs, self.ms) = (songs, ms);
    }

    /// Start song `k` of the queue at `ms`.
    fn go(&mut self, host: &mut dyn Host, lib: &mut Library, k: usize, ms: u64, play: bool) -> Result<(), String> {
        self.unload(host);
        (self.at, self.ms, self.counted) = (k, ms, false);
        self.open = k;
        let r = self.load(host, lib, k, ms);
        self.playing = play && r.is_ok();
        if self.rate != 0 {
            host.sound_pause(!self.playing);
        }
        r
    }

    fn unload(&mut self, host: &mut dyn Host) {
        if self.rate != 0 {
            host.sound_drop();
        }
        self.sound = None;
        self.ready.clear();
        self.ready_from = 0;
        self.marks.clear();
        self.change = None;
        self.over = false;
    }

    /// Something else is to use the mixer: hold still, and go on from here later.
    pub fn leave(&mut self, host: &mut dyn Host) {
        self.position(host);
        self.playing = false;
        self.unload(host);
        self.rate = 0;
    }

    /// Get song `k` ready to be decoded from `ms` on.
    fn load(&mut self, host: &mut dyn Host, lib: &mut Library, k: usize, ms: u64) -> Result<(), String> {
        let Some(&id) = self.songs.get(k) else { return Ok(()) };
        let (to, file) = (lib.songs[id].to.clone(), lib.songs[id].file.clone());
        let src = host.open(&to, &file).inspect_err(|_| lib.lost(id))?;
        let mut s = Sound::open(src, &file)?;
        if ms > 0 {
            s.seek(ms)?;
        }
        self.sound = Some((k, s));
        Ok(())
    }

    /// Where the song on is, in ms.
    pub fn position(&mut self, host: &mut dyn Host) -> u64 {
        if self.rate == 0 || self.marks.is_empty() {
            return self.ms;
        }
        let heard = self.given.saturating_sub(host.sound_left() as u64);
        while self.marks.len() > 1 && self.marks[1].at <= heard {
            let song = self.marks[0].song;
            self.marks.pop_front();
            // (Another song, or the same from its start.)
            self.counted &= self.marks[0].song == song && self.marks[0].ms > 500;
        }
        let m = self.marks[0];
        if m.song != self.at {
            (self.at, self.counted) = (m.song, false);
        }
        self.ms = m.ms + heard.saturating_sub(m.at) * 1000 / self.rate as u64;
        self.ms
    }

    pub fn length(&self, lib: &Library) -> u64 {
        self.song().map_or(0, |i| lib.songs[i].ms)
    }

    pub fn pause(&mut self, host: &mut dyn Host, lib: &mut Library) -> Result<(), String> {
        if self.playing {
            self.position(host);
            self.playing = false;
            host.sound_pause(true);
            return Ok(());
        }
        if self.songs.is_empty() {
            return Ok(());
        }
        self.failed = 0;
        if self.sound.is_none() && self.marks.is_empty() {
            return self.go(host, lib, self.at, self.ms, true);
        }
        self.playing = true;
        host.sound_pause(false);
        Ok(())
    }

    pub fn seek(&mut self, host: &mut dyn Host, lib: &mut Library, ms: u64) -> Result<(), String> {
        let end = self.length(lib);
        let ms = if end > 0 { ms.min(end.saturating_sub(300)) } else { ms };
        let (play, counted) = (self.playing, self.counted);
        // The same song still open: no need to read its start again.
        if let Some((k, mut s)) = self.sound.take_if(|s| s.0 == self.at && !s.1.ended) {
            self.unload(host);
            (self.open, self.ms) = (k, ms);
            s.seek(ms)?;
            self.sound = Some((k, s));
            return Ok(());
        }
        let r = self.go(host, lib, self.at, ms, play);
        self.counted = counted;
        r
    }

    pub fn next(&mut self, host: &mut dyn Host, lib: &mut Library) -> Result<(), String> {
        if self.songs.is_empty() {
            return Ok(());
        }
        self.failed = 0;
        let play = self.playing;
        // (Next leaves a song that repeats, and after the last comes the first, stopped.)
        let k = self.at + 1;
        if k < self.songs.len() || self.repeat == Repeat::All { self.go(host, lib, k % self.songs.len(), 0, play) } else { self.go(host, lib, 0, 0, false) }
    }

    pub fn previous(&mut self, host: &mut dyn Host, lib: &mut Library) -> Result<(), String> {
        if self.songs.is_empty() {
            return Ok(());
        }
        self.failed = 0;
        let play = self.playing;
        if self.position(host) > AGAIN_MS || self.at == 0 && self.repeat != Repeat::All {
            return self.go(host, lib, self.at, 0, play);
        }
        let n = self.songs.len();
        self.go(host, lib, (self.at + n - 1) % n, 0, play)
    }

    /// Go to song `k` of the queue.
    pub fn jump(&mut self, host: &mut dyn Host, lib: &mut Library, k: usize) -> Result<(), String> {
        self.failed = 0;
        self.go(host, lib, k, 0, true)
    }

    /// The song decoded ahead may no longer be the next one: decode what is on again.
    fn anew(&mut self, host: &mut dyn Host, lib: &mut Library) {
        let ms = self.position(host);
        let ahead = self.over || self.sound.as_ref().is_some_and(|s| s.0 != self.at) || self.marks.len() > 1;
        if ahead && !self.songs.is_empty() {
            let (play, counted) = (self.playing, self.counted);
            // (If it can't be read any more, the next look says so.)
            let _ = self.go(host, lib, self.at, ms, play);
            self.counted = counted;
        }
    }

    pub fn set_shuffle(&mut self, host: &mut dyn Host, lib: &mut Library, on: bool) {
        self.position(host);
        self.seed ^= host.now();
        self.shuffle = on;
        let Some(id) = self.song() else { return };
        if on {
            self.songs.swap(0, self.at);
            self.move_marks(|_| 0);
            self.mix(1);
        } else {
            self.songs = self.plain.clone();
            let k = self.songs.iter().position(|&s| s == id).unwrap_or(0);
            self.move_marks(|_| k);
        }
        self.anew(host, lib);
    }

    /// The songs changed places: `f` tells where the one that is on went.
    fn move_marks(&mut self, f: impl Fn(usize) -> usize) {
        let (was, now) = (self.at, f(self.at));
        self.at = now;
        self.marks.iter_mut().filter(|m| m.song == was).for_each(|m| m.song = now);
        if let Some(s) = &mut self.sound {
            // (Another song decoded ahead gets a number that is never `at`.)
            s.0 = if s.0 == was { now } else { usize::MAX };
        }
    }

    pub fn set_repeat(&mut self, host: &mut dyn Host, lib: &mut Library, r: Repeat) {
        self.repeat = r;
        self.anew(host, lib);
    }

    /// Put songs after the one that is on (`soon`) or at the end.
    pub fn add(&mut self, host: &mut dyn Host, lib: &mut Library, v: &[Id], soon: bool) {
        self.position(host);
        let k = if soon { self.at + 1 } else { self.songs.len() }.min(self.songs.len());
        self.songs.splice(k..k, v.iter().copied());
        let after = self.songs.get(self.at).and_then(|id| self.plain.iter().position(|p| p == id));
        let p = if soon { after.map_or(self.plain.len(), |p| p + 1) } else { self.plain.len() };
        self.plain.splice(p..p, v.iter().copied());
        self.anew(host, lib);
    }

    /// Take song `k` out of the queue.
    pub fn remove(&mut self, host: &mut dyn Host, lib: &mut Library, k: usize) {
        self.position(host);
        if k >= self.songs.len() {
            return;
        }
        let id = self.songs.remove(k);
        if let Some(p) = self.plain.iter().position(|&p| p == id) {
            self.plain.remove(p);
        }
        if k == self.at {
            let play = self.playing && k < self.songs.len();
            let _ = self.go(host, lib, k.min(self.songs.len().saturating_sub(1)), 0, play);
        } else {
            if k < self.at {
                self.move_marks(|a| a - 1);
            }
            self.anew(host, lib);
        }
    }

    pub fn clear(&mut self, host: &mut dyn Host) {
        self.unload(host);
        *self = Queue { shuffle: self.shuffle, repeat: self.repeat, rate: self.rate, given: self.given, seed: self.seed, ..Default::default() };
    }

    /// When the mixer needs more, at the latest (ms).
    pub fn wait(&self) -> u32 {
        if self.playing { 300 } else { 1000 }
    }

    /// Hand the mixer what it has room for. An error: a song that couldn't be played was
    /// left out.
    pub fn feed(&mut self, host: &mut dyn Host, lib: &mut Library) -> Result<(), String> {
        if !self.playing {
            return Ok(());
        }
        let r = self.fill(host, lib);
        self.position(host);
        let end = self.length(lib);
        if !self.counted && self.ms >= COUNTS_MS.min((end / 2).max(1000)) {
            self.counted = true;
            if let Some(i) = self.song() {
                lib.played(i);
            }
        }
        if self.over && self.ready_from >= self.ready.len() && host.sound_left() == 0 {
            // The end of the queue: ready to play it again.
            self.unload(host);
            (self.playing, self.at, self.ms) = (false, 0, 0);
        }
        let Err(e) = r else { return Ok(()) };
        // The song is damaged or gone: on to the next, but not round and round.
        self.failed += 1;
        let k = self.sound.take().map_or(self.open, |s| s.0);
        match self.after(k).filter(|_| self.failed < self.songs.len().min(20) && self.repeat != Repeat::One) {
            Some(n) => self.open = n,
            None => self.over = true,
        }
        Err(e)
    }

    fn fill(&mut self, host: &mut dyn Host, lib: &mut Library) -> Result<(), String> {
        loop {
            if let Some((rate, ms, k)) = self.change {
                if self.rate != 0 && host.sound_left() > 0 {
                    return Ok(());
                }
                self.change = None;
                host.sound_open(rate)?;
                (self.rate, self.given) = (rate, 0);
                self.marks.clear();
                self.marks.push_back(Mark { at: 0, song: k, ms });
            }
            if self.ready_from < self.ready.len() {
                let n = host.sound_write(&self.ready[self.ready_from..]);
                self.ready_from += n;
                self.given += n as u64 / 2;
                if self.ready_from < self.ready.len() {
                    return Ok(());
                }
            }
            if self.over {
                return Ok(());
            }
            self.ready.clear();
            self.ready_from = 0;
            let Some((k, sound)) = &mut self.sound else {
                self.load(host, lib, self.open, 0)?;
                self.over = self.sound.is_none();
                continue;
            };
            let k = *k;
            match sound.next(&mut self.ready)? {
                Some(ms) => {
                    self.failed = 0;
                    let rate = sound.info.rate;
                    if lib.songs[self.songs[k]].ms == 0 {
                        lib.songs[self.songs[k]].ms = sound.info.ms;
                    }
                    if rate != self.rate {
                        self.change = Some((rate, ms, k));
                    } else if self.marks.back().is_none_or(|m| m.song != k) || self.marks.back().is_some_and(|m| (m.ms + (self.given - m.at) * 1000 / rate as u64).abs_diff(ms) > 500) {
                        self.marks.push_back(Mark { at: self.given, song: k, ms });
                    }
                }
                None => match self.after(k) {
                    Some(n) => {
                        (self.sound, self.open) = (None, n);
                    }
                    None => self.over = true,
                },
            }
        }
    }
}

#[cfg(test)]
#[path = "queue_tests.rs"]
mod tests;
