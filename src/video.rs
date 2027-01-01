//! The Video window: the films there are, and one of them being played, with controls over
//! it that go away by themselves.

use crate::canvas::{Fonts, Rect, rect};
use crate::film::{self, Film};
use crate::library::{DEPTH, NOT_MUSIC, inside};
use crate::picture::{Eye, Painter, fit};
use crate::reel::{Reel, SPEEDS};
use crate::zoom::{Spot, Zoom, between};
use crate::{Entry, Host, Window, subs};

/// The controls go after this long, the note, and the sign of a jump.
const SHOW_MS: u64 = 3500;
const NOTE_MS: u64 = 5000;
const SIGN_MS: u64 = 700;
/// The map of a film that is zoomed in, after a finger moved it.
const MAP_MS: u64 = 1200;
/// Two taps this close are one double tap.
const TWICE_MS: u64 = 300;
/// Two fingers that land within this time belong together.
const TOGETHER_MS: u64 = 500;
/// One jump back or forward (us).
const JUMP: i64 = 10_000_000;
/// Films whose place is remembered.
const PLACES: usize = 100;
/// So near its start or end (us) a film begins from the start the next time.
const EDGE: i64 = 5_000_000;
const SAVE_MS: u64 = 30_000;

/// The menu commands, in the order the desktop knows them (src/videoapp.rs).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    Play,
    Back,
    Forward,
    Slower,
    Faster,
    Normal,
    Subtitles,
    Full,
    Lock,
    /// To the list of all films.
    Videos,
    Rescan,
    Again,
    ZoomIn,
    ZoomOut,
    /// The whole picture again.
    Whole,
    /// Into the small window over other apps, and back.
    Small,
}

impl Cmd {
    #[rustfmt::skip]
    pub const ALL: [Cmd; 16] = [
        Cmd::Play, Cmd::Back, Cmd::Forward, Cmd::Slower, Cmd::Faster, Cmd::Normal, Cmd::Subtitles, Cmd::Full, Cmd::Lock, Cmd::Videos, Cmd::Rescan, Cmd::Again, Cmd::ZoomIn, Cmd::ZoomOut,
        Cmd::Whole, Cmd::Small,
    ];
}

/// What can be tapped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Nothing,
    /// The film itself.
    Picture,
    Card(usize),
    Close,
    Seek,
    Volume,
    Mute,
    Speed,
    /// The small picture that shows which part is seen.
    Map,
    Do(Cmd),
}

/// A film in the list.
struct Clip {
    to: String,
    e: Entry,
    /// Its length (us) and one of its pictures; None: not looked at yet.
    seen: Option<(i64, Option<Poster>)>,
}

struct Poster {
    w: i32,
    h: i32,
    px: Vec<u32>,
}

/// The film being played.
struct Show {
    reel: Reel,
    to: String,
    name: String,
    lines: Vec<subs::Line>,
}

impl Show {
    /// The film's width and height. (Of what a phone's settings name the picture knows better.)
    fn size(&self) -> (usize, usize) {
        self.reel.shown.as_ref().map_or_else(|| self.reel.size(), |p| (p.w, p.h))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    Tap,
    Rows,
    Seek,
    Volume,
    /// The film, zoomed in, goes with the finger.
    Pan,
    Map,
    /// Up and down on the film: brightness (left) or volume, and what it was.
    Level(bool, i32),
    Done,
}

struct Press {
    slot: u32,
    act: Act,
    drag: Drag,
    since: u64,
    /// Where the film was (us) then, and the volume.
    before: (i64, (u8, bool)),
    from: (i32, i32),
    last: (i32, i32),
    moved: u64,
    speed: f32,
    /// The same across.
    across: f32,
}

/// Two fingers on the film.
struct Pinch {
    slots: [u32; 2],
    at: [Spot; 2],
    /// How far apart they began, the zoom then, and the part of the film between them.
    apart: f32,
    zoom: f32,
    film: Spot,
}

pub struct App {
    w: i32,
    h: i32,
    /// Thousandths: 1000 on the Surface's screen.
    unit: i32,
    fonts: Fonts,
    films: Vec<Clip>,
    folders: Vec<(String, u8)>,
    scanning: bool,
    /// Where films were left: address, name, time (us); the newest first.
    places: Vec<(String, String, i64)>,
    show: Option<Show>,
    painter: Painter,
    /// For the map.
    small: Painter,
    zoom: Zoom,
    pinch: Option<Pinch>,
    map_until: u64,
    map: Rect,
    /// Brightness (true) or volume is being changed: how much it is, until when it is shown.
    level: Option<(bool, u8, u64)>,
    /// The brightness a finger set last (for the tests).
    light: u8,
    scroll: i32,
    scroll_max: i32,
    fling: Option<(f32, u64)>,
    hits: Vec<(Rect, Act)>,
    press: Option<Press>,
    /// The controls are there until then.
    until: u64,
    locked: bool,
    full: bool,
    /// In the small window over other apps: only a few buttons, after a tap.
    small_window: bool,
    subtitles: bool,
    vol: (u8, bool),
    /// How far the volume goes: 100 or, with the booster, 200.
    loudest: u8,
    /// A finger is on the slider: where it is (us), and whether the film played before.
    seeking: Option<(i64, bool)>,
    /// The last tap on the film: when, and on which side (-1, 0, 1).
    tapped: Option<(u64, i64)>,
    /// A jump's sign: how far (us), until when.
    sign: Option<(i64, u64)>,
    note: Option<(String, u64)>,
    save_at: u64,
    dirty: bool,
    fresh: bool,
    /// Something lay over the black beside the film.
    bars: bool,
    /// Drawn last: the second, the subtitle, and whether something lay over the film.
    last: (i64, String, bool),
    seek_bar: Rect,
    volume_bar: Rect,
}

fn time(us: i64) -> String {
    let s = us / 1_000_000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// The name without its ending.
fn title(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |n| n.0)
}

impl App {
    /// `short`: the shorter side of the screen in pixels.
    pub fn new(host: &mut dyn Host, short: i32) -> App {
        let mut a = App {
            w: 1,
            h: 1,
            unit: (short * 1000 / 1200).clamp(500, 3000),
            fonts: Fonts::new(),
            films: vec![],
            folders: vec![],
            scanning: false,
            places: vec![],
            show: None,
            painter: Painter::default(),
            small: Painter::default(),
            zoom: Zoom::default(),
            pinch: None,
            map_until: 0,
            map: Rect::default(),
            level: None,
            light: 0,
            scroll: 0,
            scroll_max: 0,
            fling: None,
            hits: vec![],
            press: None,
            until: 0,
            locked: false,
            full: false,
            small_window: false,
            subtitles: true,
            vol: host.volume(),
            loudest: host.loudest(),
            seeking: None,
            tapped: None,
            sign: None,
            note: None,
            save_at: 0,
            dirty: true,
            fresh: true,
            bars: true,
            last: (0, String::new(), false),
            seek_bar: Rect::default(),
            volume_bar: Rect::default(),
        };
        for l in host.kept().lines() {
            let p: Vec<&str> = l.splitn(4, '\t').collect();
            match p[..] {
                ["at", us, to, name] => {
                    let us = us.parse().unwrap_or(0);
                    // (The desktop adds the last place at the end: that one is newest.)
                    a.places.retain(|p| p.0 != to || p.1 != name);
                    a.places.push((to.into(), name.into(), us));
                }
                ["last", us] => {
                    if let (Some(p), Ok(us)) = (a.places.first_mut(), us.parse()) {
                        p.2 = us;
                    }
                }
                ["subtitles", v] => a.subtitles = v == "1",
                _ => {}
            }
        }
        a.rescan(host);
        a
    }

    fn s(&self, v: i32) -> i32 {
        v * self.unit / 1000
    }

    fn say(&mut self, host: &mut dyn Host, t: impl Into<String>) {
        self.note = Some((t.into(), host.now() + NOTE_MS));
        self.dirty = true;
    }

    fn told(&mut self, host: &mut dyn Host, r: Result<(), String>) {
        if let Err(e) = r {
            self.say(host, e);
        }
        self.dirty = true;
    }

    // ---- the films there are ----

    fn rescan(&mut self, host: &mut dyn Host) {
        self.folders = host.roots().into_iter().map(|r| (r, 0)).collect();
        self.scanning = true;
        for f in &mut self.films {
            f.e.size = 0; // (until it is seen again)
        }
    }

    /// Look at one folder.
    fn scan_on(&mut self, host: &mut dyn Host) {
        let Some((to, depth)) = self.folders.pop() else {
            self.films.retain(|f| f.e.size > 0);
            (self.scanning, self.dirty) = (false, true);
            return;
        };
        for e in host.list(&to).unwrap_or_default() {
            if e.dir {
                let hidden = e.name.starts_with('.') || depth == 0 && NOT_MUSIC.contains(&e.name.to_lowercase().as_str());
                if depth < DEPTH && !hidden {
                    self.folders.push((inside(&to, &e.name), depth + 1));
                }
            } else if film::KINDS.contains(&crate::decode::ext(&e.name).as_str()) && e.size > 0 {
                match self.films.iter_mut().find(|f| f.to == to && f.e.name == e.name) {
                    Some(f) => {
                        if f.e.date != e.date {
                            f.seen = None;
                        }
                        f.e = e;
                    }
                    None => self.films.push(Clip { to: to.clone(), e, seen: None }),
                }
            }
        }
        // The newest first.
        self.films.sort_by(|a, b| b.e.date.cmp(&a.e.date).then_with(|| a.e.name.to_lowercase().cmp(&b.e.name.to_lowercase())));
        self.dirty |= self.show.is_none();
    }

    /// A picture for film `k` in the list, and how long it is.
    fn look(&mut self, host: &mut dyn Host, k: usize) {
        let f = &self.films[k];
        let r = host.open(&f.to, &f.e.name).and_then(Film::open);
        let (w, h) = (self.s(400), self.s(225));
        let seen = r.map_or((0, None), |mut film| {
            let len = film.about.len;
            let picture = (|| {
                // (Many films begin black.)
                film.seek((len / 10).min(60_000_000)).ok()?;
                let mut eye = Eye::new(&film.about);
                for _ in 0..8 {
                    if let Some(p) = eye.see(&film.next().ok()??).ok()? {
                        return Some(p.turned(film.about.turns));
                    }
                }
                None
            })();
            let poster = picture.map(|p| {
                let mut px = vec![0; (w * h) as usize];
                Painter::default().paint(&p, &mut px, w as usize, crate::picture::fit(p.w, p.h, rect(0, 0, w, h)));
                Poster { w, h, px }
            });
            (len, poster)
        });
        self.films[k].seen = Some(seen);
        self.dirty = true;
    }

    fn place(&self, to: &str, name: &str) -> i64 {
        self.places.iter().find(|p| p.0.eq_ignore_ascii_case(to) && p.1.eq_ignore_ascii_case(name)).map_or(0, |p| p.2)
    }

    // ---- playing ----

    fn open(&mut self, host: &mut dyn Host, to: &str, name: &str) {
        self.close(host);
        let at = self.place(to, name);
        let reel = match Reel::open(host, to, name, at) {
            Ok(r) => r,
            Err(e) => return self.say(host, format!("{name}: {e}")),
        };
        if let Some(why) = reel.mute.clone() {
            self.say(host, why);
        } else if at > 0 {
            self.say(host, format!("Goes on at {}", time(at)));
        }
        let lines = self.read_lines(host, to, name);
        self.show = Some(Show { reel, to: to.into(), name: name.into(), lines });
        (self.locked, self.sign, self.fresh, self.dirty) = (false, None, true, true);
        (self.zoom, self.pinch, self.level) = (Zoom::default(), None, None);
        self.until = host.now() + SHOW_MS;
        self.save_at = host.now() + SAVE_MS;
        self.keep(host);
    }

    fn read_lines(&mut self, host: &mut dyn Host, to: &str, name: &str) -> Vec<subs::Line> {
        let rows = host.list(to).unwrap_or_default();
        let Some(file) = subs::of(name, rows.iter().filter(|e| e.size < 8 << 20).map(|e| e.name.as_str())) else { return vec![] };
        let mut d = vec![];
        let ok = host.open(to, file).is_ok_and(|mut f| std::io::Read::read_to_end(&mut f, &mut d).is_ok());
        if ok { subs::read(&d) } else { vec![] }
    }

    /// Back to the list.
    fn close(&mut self, host: &mut dyn Host) {
        if self.show.is_none() {
            return;
        }
        self.keep(host);
        self.show = None;
        host.sound_drop();
        (self.locked, self.seeking, self.tapped, self.sign) = (false, None, None, None);
        (self.zoom, self.pinch, self.level) = (Zoom::default(), None, None);
        (self.fresh, self.dirty) = (true, true);
        self.set_full(host, false);
        if self.small_window {
            host.small(None);
        }
    }

    fn set_full(&mut self, host: &mut dyn Host, on: bool) {
        if self.full != on {
            self.full = on;
            host.full(on);
            self.dirty = true;
        }
    }

    /// Remember where the film is.
    fn keep(&mut self, host: &mut dyn Host) {
        if let Some(s) = &self.show {
            let (at, len) = (s.reel.now(host), s.reel.len());
            let at = if s.reel.over || at < EDGE || at > len - EDGE { 0 } else { at };
            self.places.retain(|p| p.0 != s.to || p.1 != s.name);
            self.places.insert(0, (s.to.clone(), s.name.clone(), at));
            self.places.truncate(PLACES);
        }
        let mut t = format!("subtitles\t{}\n", self.subtitles as u8);
        for (to, name, at) in &self.places {
            t += &format!("at\t{at}\t{to}\t{name}\n");
        }
        host.keep(&t);
        self.save_at = host.now() + SAVE_MS;
    }

    fn play(&mut self, host: &mut dyn Host, on: bool) {
        let Some(s) = &mut self.show else { return };
        let r = s.reel.play(host, on);
        self.told(host, r);
        self.until = host.now() + SHOW_MS;
        if !on {
            self.keep(host);
        }
    }

    fn seek(&mut self, host: &mut dyn Host, us: i64) {
        if let Some(s) = &mut self.show {
            let over = std::mem::take(&mut s.reel.over);
            let r = s.reel.seek(host, us);
            if over {
                s.reel.playing = true;
            }
            self.told(host, r);
        }
    }

    /// Ten seconds back (-1) or forward; quick ones add up.
    fn jump(&mut self, host: &mut dyn Host, way: i64) {
        let Some(s) = &self.show else { return };
        let now = s.reel.now(host);
        let so_far = self.sign.map_or(0, |s| s.0).max(if way < 0 { i64::MIN } else { 0 }).min(if way < 0 { 0 } else { i64::MAX });
        self.sign = Some((so_far + way * JUMP, host.now() + SIGN_MS));
        self.seek(host, now + way * JUMP);
    }

    fn set_speed(&mut self, host: &mut dyn Host, by: i32) {
        let Some(s) = &mut self.show else { return };
        let k = SPEEDS.iter().position(|&v| v == s.reel.speed()).unwrap_or(2) as i32;
        // (0: the button goes round.)
        let k = if by == 0 { (k + 1) % SPEEDS.len() as i32 } else { (k + by).clamp(0, SPEEDS.len() as i32 - 1) };
        let r = s.reel.set_speed(host, SPEEDS[k as usize]);
        self.told(host, r);
        self.until = host.now() + SHOW_MS;
        self.say(host, format!("Speed {}", speed(SPEEDS[k as usize])));
        self.note = self.note.take().map(|n| (n.0, host.now() + 1200));
    }

    pub fn go(&mut self, host: &mut dyn Host, c: Cmd) {
        let show = self.show.is_some();
        self.dirty = true;
        match c {
            Cmd::Play => {
                if let Some(on) = self.show.as_ref().map(|s| !s.reel.playing) {
                    self.play(host, on);
                }
            }
            Cmd::Back => self.jump(host, -1),
            Cmd::Forward => self.jump(host, 1),
            Cmd::Slower => self.set_speed(host, -1),
            Cmd::Faster => self.set_speed(host, 1),
            Cmd::Normal => {
                if let Some(s) = &mut self.show {
                    let r = s.reel.set_speed(host, 100);
                    self.told(host, r);
                }
            }
            Cmd::Subtitles if show => {
                if self.show.as_ref().is_some_and(|s| s.lines.is_empty()) {
                    return self.say(host, "This video has no subtitles. Put an .srt file with the same name beside it.");
                }
                self.subtitles = !self.subtitles;
                self.keep(host);
            }
            Cmd::Full => {
                if show || self.full {
                    self.set_full(host, !self.full);
                }
            }
            Cmd::Lock if show => {
                self.locked = !self.locked;
                self.until = host.now() + SHOW_MS;
            }
            Cmd::ZoomIn | Cmd::ZoomOut | Cmd::Whole if show => {
                let by = self.zoom.next(match c {
                    Cmd::ZoomIn => 1,
                    Cmd::ZoomOut => -1,
                    _ => 0,
                });
                self.zoom_to(host, by, (self.w as f32 / 2.0, self.h as f32 / 2.0));
            }
            Cmd::Small if show => {
                // (The desktop ends the full screen itself.)
                self.full = false;
                host.small(Some(!self.small_window));
            }
            Cmd::Small | Cmd::Subtitles | Cmd::Lock | Cmd::ZoomIn | Cmd::ZoomOut | Cmd::Whole => {}
            Cmd::Videos => self.close(host),
            Cmd::Rescan => {
                self.rescan(host);
                self.say(host, "Looking for videos...");
            }
            Cmd::Again => {
                self.seek(host, 0);
                self.play(host, true);
            }
        }
    }

    // ---- touch ----

    fn find_hit(&self, x: i32, y: i32) -> Act {
        self.hits.iter().rev().find(|(r, _)| r.has(x, y)).map_or(Act::Nothing, |h| h.1)
    }

    fn act(&mut self, host: &mut dyn Host, a: Act, at: (i32, i32)) {
        match a {
            Act::Picture => self.tap_film(host, at.0),
            Act::Card(k) => {
                if let Some((to, name)) = self.films.get(k).map(|f| (f.to.clone(), f.e.name.clone())) {
                    self.open(host, &to, &name);
                }
            }
            Act::Close => self.close(host),
            Act::Mute => {
                self.vol.1 = !self.vol.1;
                host.set_volume(self.vol.0, self.vol.1);
            }
            Act::Speed => self.set_speed(host, 0),
            Act::Do(c) => self.go(host, c),
            Act::Nothing | Act::Seek | Act::Volume | Act::Map => {}
        }
        self.dirty = true;
    }

    /// Once: the controls come or go. Twice: ten seconds, or in the middle the whole screen.
    fn tap_film(&mut self, host: &mut dyn Host, x: i32) {
        let now = host.now();
        if self.locked || self.small_window {
            self.until = if now < self.until { 0 } else { now + SHOW_MS };
            return;
        }
        let side = (x * 3 / self.w.max(1)) as i64 - 1;
        match self.tapped.take() {
            Some((at, was)) if was == side && now < at + TWICE_MS => {
                if side == 0 {
                    self.go(host, Cmd::Full);
                } else {
                    self.jump(host, side);
                    // (A third tap adds ten more.)
                    self.tapped = Some((now, side));
                }
            }
            _ => self.tapped = Some((now, side)),
        }
    }

    fn seek_at(&mut self, host: &mut dyn Host, x: i32) {
        let b = self.seek_bar;
        let Some(s) = &self.show else { return };
        let us = (s.reel.len() as i128 * (x - b.x).clamp(0, b.w) as i128 / b.w.max(1) as i128) as i64;
        let ready = !s.reel.seeking();
        if let Some(k) = &mut self.seeking {
            k.0 = us;
        }
        // The picture follows as fast as it can be made.
        if ready {
            self.seek(host, us);
        }
        self.dirty = true;
    }

    fn volume_at(&mut self, host: &mut dyn Host, x: i32) {
        let b = self.volume_bar;
        let v = crate::volume_at((x - b.x) as f32 / b.w.max(1) as f32, self.loudest);
        self.vol = (v, false);
        host.set_volume(v, false);
        self.dirty = true;
    }

    // ---- zoom ----

    /// The film's place in the window when it isn't zoomed.
    fn whole(&self) -> Rect {
        let all = rect(0, 0, self.w, self.h);
        let Some(s) = &self.show else { return all };
        let (w, h) = s.size();
        fit(w, h, all)
    }

    fn zoom_to(&mut self, host: &mut dyn Host, by: f32, p: Spot) {
        let now = host.now();
        self.zoom.go(self.whole(), self.w, self.h, by, p, now);
        self.zoomed(now);
    }

    /// Another part of the film is seen.
    fn zoomed(&mut self, now: u64) {
        (self.map_until, self.dirty, self.fresh) = (now + MAP_MS, true, true);
    }

    fn look_at(&mut self, host: &mut dyn Host, x: i32, y: i32) {
        let m = self.map;
        let film = ((x - m.x) as f32 / m.w.max(1) as f32, (y - m.y) as f32 / m.h.max(1) as f32);
        self.zoom.look(self.whole(), self.w, self.h, film);
        self.zoomed(host.now());
    }

    /// A second finger: from now on the two of them zoom the film. Far apart they often land
    /// on the buttons, the map or the card, and mean the film all the same.
    fn second(&mut self, host: &mut dyn Host, slot: u32, x: i32, y: i32) {
        if self.show.is_none() || self.locked || self.pinch.is_some() {
            return;
        }
        let Some(p) = &mut self.press else { return };
        let slider = matches!(p.drag, Drag::Seek | Drag::Volume);
        if slider && host.now() > p.since + TOGETHER_MS {
            return; // (that finger is busy with it)
        }
        p.drag = Drag::Done;
        p.act = Act::Picture;
        let at = [(p.last.0 as f32, p.last.1 as f32), (x as f32, y as f32)];
        let (slots, (us, vol)) = ([p.slot, slot], p.before);
        if slider {
            // What the first finger did there wasn't meant.
            if let Some((_, playing)) = self.seeking.take() {
                self.seek(host, us);
                if playing {
                    self.play(host, true);
                }
            } else {
                self.vol = vol;
                host.set_volume(vol.0, vol.1);
            }
        }
        let (apart, mid) = between(at[0], at[1]);
        self.zoom.stop();
        let film = self.zoom.under(self.whole(), self.w, self.h, mid);
        self.pinch = Some(Pinch { slots, at, apart, zoom: self.zoom.by, film });
        (self.tapped, self.level, self.dirty) = (None, None, true);
    }

    /// One of two fingers moved. False: it is none of them.
    fn pinched(&mut self, now: u64, slot: u32, x: i32, y: i32) -> bool {
        let fit = self.whole();
        let Some(p) = &mut self.pinch else { return false };
        let Some(k) = p.slots.iter().position(|&s| s == slot) else { return false };
        p.at[k] = (x as f32, y as f32);
        let (apart, mid) = between(p.at[0], p.at[1]);
        self.zoom.hold(fit, self.w, self.h, p.zoom * apart / p.apart, p.film, mid);
        self.zoomed(now);
        true
    }

    /// One of two fingers is up: the other one goes on moving the film.
    fn one_left(&mut self, now: u64, slot: u32) -> bool {
        let Some(p) = self.pinch.take_if(|p| p.slots.contains(&slot)) else { return false };
        let k = (p.slots[0] == slot) as usize;
        let at = (p.at[k].0 as i32, p.at[k].1 as i32);
        let drag = if self.zoom.on() { Drag::Pan } else { Drag::Done };
        self.press = Some(Press { slot: p.slots[k], act: Act::Picture, drag, since: now, before: (0, self.vol), from: at, last: at, moved: now, speed: 0., across: 0. });
        true
    }

    /// Up and down on the film's side: `from` and as much more as the finger went.
    fn set_level(&mut self, host: &mut dyn Host, light: bool, from: i32, up: i32) {
        let v = (from + up * 140 / self.h.max(1)).clamp(if light { 5 } else { 0 }, if light { 100 } else { self.loudest as i32 }) as u8;
        if light {
            host.set_brightness(v);
            self.light = v;
        } else {
            self.vol = (v, false);
            host.set_volume(v, false);
        }
        (self.level, self.dirty) = (Some((light, v, host.now() + SIGN_MS)), true);
    }

    /// What a finger that moves on the film does.
    fn drag_film(&self, host: &mut dyn Host, from: (i32, i32), to: (i32, i32)) -> Drag {
        if self.locked {
            return Drag::Done;
        }
        if self.zoom.on() {
            return Drag::Pan;
        }
        let side = from.0 * 3 / self.w.max(1);
        if (to.1 - from.1).abs() < (to.0 - from.0).abs() || side == 1 {
            return Drag::Done;
        }
        if side == 0 {
            return host.brightness().map_or(Drag::Done, |v| Drag::Level(true, v as i32));
        }
        Drag::Level(false, if self.vol.1 { 0 } else { self.vol.0 as i32 })
    }

    fn scroll_by(&mut self, by: i32) -> bool {
        let was = self.scroll;
        self.scroll = (self.scroll + by).clamp(0, self.scroll_max);
        self.dirty |= self.scroll != was;
        self.scroll != was
    }
}

pub fn speed(v: u32) -> String {
    if v.is_multiple_of(100) { format!("{}\u{d7}", v / 100) } else { format!("{}\u{d7}", format!("{:.2}", v as f32 / 100.).trim_end_matches('0')) }
}

impl Window for App {
    fn resize(&mut self, w: i32, h: i32) {
        (self.w, self.h) = (w, h);
        (self.dirty, self.fresh, self.press, self.pinch) = (true, true, None, None);
    }

    fn redraw(&mut self) {
        (self.dirty, self.fresh) = (true, true);
    }

    fn given(&mut self, host: &mut dyn Host) {
        let mut last = None;
        while let Some(g) = host.given() {
            last = Some(g);
        }
        if let Some((to, name)) = last {
            self.open(host, &to, &name);
        }
    }

    fn down(&mut self, host: &mut dyn Host, slot: u32, x: i32, y: i32, right: bool, _keyboard: bool) {
        if self.press.is_some() && !right {
            return self.second(host, slot, x, y);
        }
        if self.press.is_some() || right {
            return;
        }
        let now = host.now();
        let moving = self.fling.take().is_some();
        let act = self.find_hit(x, y);
        let before = (self.show.as_ref().map_or(0, |s| s.reel.now(host)), self.vol);
        self.zoom.stop();
        let mut drag = if moving { Drag::Done } else { Drag::Tap };
        if self.show.is_some() && act != Act::Picture {
            self.until = now + SHOW_MS;
        }
        match act {
            Act::Seek => {
                drag = Drag::Seek;
                let playing = self.show.as_ref().is_some_and(|s| s.reel.playing);
                self.seeking = Some((0, playing));
                if playing && let Some(s) = &mut self.show {
                    let _ = s.reel.play(host, false);
                }
                self.seek_at(host, x);
            }
            Act::Volume => {
                drag = Drag::Volume;
                self.volume_at(host, x);
            }
            Act::Map => {
                drag = Drag::Map;
                self.look_at(host, x, y);
            }
            _ => {}
        }
        self.press = Some(Press { slot, act, drag, since: now, before, from: (x, y), last: (x, y), moved: now, speed: 0., across: 0. });
        self.dirty = true;
    }

    fn moved(&mut self, host: &mut dyn Host, slot: u32, x: i32, y: i32) {
        let now = host.now();
        if self.pinched(now, slot, x, y) {
            return;
        }
        let slop = self.s(14);
        let rows = self.show.is_none();
        let Some(p) = self.press.as_mut().filter(|p| p.slot == slot) else { return };
        if p.drag == Drag::Tap {
            if (x - p.from.0).abs() + (y - p.from.1).abs() >= slop {
                (p.last, p.moved) = ((x, y), now);
                let (from, film) = (p.from, p.act == Act::Picture);
                let drag = if rows { Drag::Rows } else if film { self.drag_film(host, from, (x, y)) } else { Drag::Done };
                if let Some(p) = &mut self.press {
                    // (From here on: nothing jumps.)
                    (p.drag, p.from) = (drag, (x, y));
                }
                self.dirty = true;
            }
            return;
        }
        let (dx, dy) = (x - p.last.0, y - p.last.1);
        let dt = (now - p.moved).max(1) as f32 / 1000.0;
        p.speed = p.speed * 0.6 - dy as f32 / dt * 0.4;
        p.across = p.across * 0.6 - dx as f32 / dt * 0.4;
        let (from, film) = (p.from, p.act == Act::Picture);
        (p.last, p.moved) = ((x, y), now);
        match p.drag {
            Drag::Rows => {
                self.scroll_by(-dy);
            }
            Drag::Seek => self.seek_at(host, x),
            Drag::Volume => self.volume_at(host, x),
            Drag::Map => self.look_at(host, x, y),
            Drag::Level(light, was) => return self.set_level(host, light, was, from.1 - y),
            Drag::Pan => {
                self.zoom.slide(self.whole(), self.w, self.h, (dx as f32, dy as f32));
                return self.zoomed(now);
            }
            Drag::Done if film => return,
            _ => {}
        }
        if self.show.is_some() {
            self.until = now + SHOW_MS;
        }
    }

    fn up(&mut self, host: &mut dyn Host, slot: u32) {
        let now = host.now();
        if self.one_left(now, slot) {
            return;
        }
        let Some(p) = self.press.take_if(|p| p.slot == slot) else { return };
        self.dirty = true;
        match p.drag {
            Drag::Tap if self.find_hit(p.last.0, p.last.1) == p.act => self.act(host, p.act, p.last),
            Drag::Seek => {
                if let Some((us, playing)) = self.seeking.take() {
                    self.seek(host, us);
                    if playing {
                        self.play(host, true);
                    }
                }
            }
            Drag::Rows if now - p.moved < 60 && p.speed.abs() > 150.0 => self.fling = Some((p.speed.clamp(-9000.0, 9000.0), now)),
            Drag::Pan if now - p.moved < 60 && p.speed.abs() + p.across.abs() > 200.0 => {
                let most = |v: f32| (-v).clamp(-6000.0, 6000.0);
                self.zoom.fling((most(p.across), most(p.speed)), now);
            }
            _ => {}
        }
    }

    fn cancel(&mut self) {
        if let Some((_, true)) = self.seeking.take()
            && let Some(s) = &mut self.show
        {
            s.reel.playing = true;
        }
        (self.press, self.pinch, self.dirty) = (None, None, true);
    }

    fn wheel(&mut self, host: &mut dyn Host, _x: i32, _y: i32, steps: i32) {
        self.fling = None;
        if self.show.is_none() {
            self.scroll_by(steps * self.s(60));
            return;
        }
        let v = (self.vol.0 as i32 - steps * 2).clamp(0, self.loudest as i32) as u8;
        self.vol = (v, false);
        host.set_volume(v, false);
        (self.until, self.dirty) = (host.now() + SHOW_MS, true);
    }

    fn zoom_wheel(&mut self, host: &mut dyn Host, x: i32, y: i32, steps: i32) {
        if self.show.is_none() || self.locked {
            return;
        }
        let one = if steps < 0 { 1.15 } else { 1.0 / 1.15 };
        let by = (0..steps.abs().min(10)).fold(self.zoom.goal(), |v, _| v * one);
        self.zoom_to(host, by, (x as f32, y as f32));
    }

    fn key(&mut self, host: &mut dyn Host, c: char) {
        self.dirty = true;
        if self.show.is_none() {
            match c {
                '\u{2191}' | '\u{2193}' => {
                    self.scroll_by(if c == '\u{2191}' { -1 } else { 1 } * self.s(120));
                }
                '\u{1b}' => self.set_full(host, false),
                _ => {}
            }
            return;
        }
        match c.to_ascii_lowercase() {
            ' ' | 'k' => self.go(host, Cmd::Play),
            '\u{2190}' | 'j' => self.go(host, Cmd::Back),
            '\u{2192}' | 'l' => self.go(host, Cmd::Forward),
            '\u{2191}' => self.wheel(host, 0, 0, -3),
            '\u{2193}' => self.wheel(host, 0, 0, 3),
            'm' => self.act(host, Act::Mute, (0, 0)),
            'f' | '\r' => self.go(host, Cmd::Full),
            'c' => self.go(host, Cmd::Subtitles),
            'p' => self.go(host, Cmd::Small),
            '<' | '-' => self.go(host, Cmd::Slower),
            '>' | '+' => self.go(host, Cmd::Faster),
            // (Small keyboards send ` for their Esc key.)
            '\u{1b}' | '`' | '~' if self.full => self.set_full(host, false),
            '\u{1b}' | '\u{8}' => self.close(host),
            _ => {}
        }
    }

    fn edit_key(&mut self, _host: &mut dyn Host, _mods: u8, _code: u8) {}

    fn command(&mut self, host: &mut dyn Host, n: usize) {
        if let Some(&c) = Cmd::ALL.get(n) {
            self.go(host, c);
        }
    }

    fn seek_to(&mut self, host: &mut dyn Host, ms: u64) {
        self.seek(host, ms as i64 * 1000);
    }

    fn small(&mut self, host: &mut dyn Host, on: bool) {
        self.small_window = on;
        // (Back in its window the controls are there for a while.)
        self.until = if on { 0 } else { host.now() + SHOW_MS };
        (self.locked, self.zoom, self.tapped) = (false, Zoom::default(), None);
        (self.sign, self.level, self.press, self.pinch) = (None, None, None, None);
        (self.dirty, self.fresh) = (true, true);
    }

    fn pause(&mut self, host: &mut dyn Host) {
        if self.show.as_ref().is_some_and(|s| s.reel.playing) {
            self.play(host, false);
        }
    }

    fn tick(&mut self, host: &mut dyn Host) {
        let now = host.now();
        let mut picture = false;
        if let Some(s) = &mut self.show {
            let was = (s.reel.playing, s.reel.over);
            match s.reel.tick(host) {
                Ok(new) => picture = new,
                Err(e) => {
                    self.close(host);
                    self.say(host, e);
                }
            }
            if let Some(s) = &self.show
                && (s.reel.playing, s.reel.over) != was
            {
                // The end: the controls come back, and the window with them.
                (self.until, self.dirty) = (now + SHOW_MS, true);
                self.keep(host);
            }
        }
        if self.tapped.is_some_and(|t| now >= t.0 + TWICE_MS) {
            // It stayed at one.
            self.tapped = None;
            if self.sign.is_none() {
                self.until = if self.controls(now) { 0 } else { now + SHOW_MS };
                self.dirty = true;
            }
        }
        if self.sign.is_some_and(|s| now >= s.1) {
            (self.sign, self.dirty) = (None, true);
        }
        if self.level.is_some_and(|l| now >= l.2) {
            (self.level, self.dirty) = (None, true);
        }
        if self.zoom.moving() && self.zoom.tick(self.whole(), self.w, self.h, now) {
            self.zoomed(now);
        }
        if self.note.as_ref().is_some_and(|n| now >= n.1) {
            (self.note, self.dirty) = (None, true);
        }
        if let Some((v, t)) = self.fling {
            let dt = (now - t) as f32 / 1000.0;
            if dt > 0.0 {
                let on = self.scroll_by((v * dt) as i32);
                let v = v * (1.0 - 2.2 * dt).max(0.0);
                self.fling = (on && v.abs() > 60.0).then_some((v, now));
            }
        }
        let (vol, loudest) = (host.volume(), host.loudest());
        if (vol, loudest) != (self.vol, self.loudest) && !self.press.as_ref().is_some_and(|p| p.drag == Drag::Volume) {
            (self.vol, self.loudest, self.dirty) = (vol, loudest, true);
        }
        if let Some(s) = &self.show {
            let playing = s.reel.playing;
            let at = s.reel.now(host);
            let words = if self.subtitles { subs::at(&s.lines, at) } else { String::new() };
            let over = self.controls(now) || self.sign.is_some() || self.level.is_some() || self.note.is_some() || self.map_shown(now);
            // (With nothing over the film its clock isn't seen.)
            if over && at / 1_000_000 != self.last.0 || words != self.last.1 || over != self.last.2 {
                self.dirty = true;
            }
            self.last = (at / 1_000_000, words, over);
            if playing && now >= self.save_at {
                self.keep(host);
            }
        } else if self.press.is_none() && self.fling.is_none() {
            while self.scanning && host.now() < now + 12 {
                self.scan_on(host);
            }
            if !self.scanning && let Some(k) = self.unseen() {
                self.look(host, k);
            }
        }
        if self.dirty || picture {
            self.draw(host);
        }
    }

    fn wait(&self, host: &mut dyn Host) -> u32 {
        if self.dirty {
            return 0;
        }
        if self.fling.is_some() || self.zoom.moving() {
            return 8;
        }
        let busy = self.press.is_some() || self.tapped.is_some() || self.sign.is_some() || self.level.is_some() || self.zoom.on();
        let most = if busy { 25 } else { 250 };
        match &self.show {
            Some(s) => s.reel.wait(host).min(most),
            None if self.scanning || self.unseen().is_some() => 0,
            None => most,
        }
    }

    fn report(&self) -> String {
        self.told_desktop()
    }

    fn new_cover(&mut self, _side: i32, _round: i32, _paper: u32) -> Option<Vec<u32>> {
        None
    }
}

impl App {
    /// Are the controls to be seen? They stay while it is paused or touched.
    fn controls(&self, now: u64) -> bool {
        let held = self.seeking.is_some() || self.press.as_ref().is_some_and(|p| p.act != Act::Picture);
        self.show.as_ref().is_some_and(|s| now < self.until || !self.locked && (held || !s.reel.playing && self.until > 0))
    }

    /// Is the map to be seen? While the film is moved, and with the controls.
    fn map_shown(&self, now: u64) -> bool {
        self.zoom.on() && !self.locked && (now < self.map_until || self.controls(now))
    }

    /// The first film on the screen without its picture.
    fn unseen(&self) -> Option<usize> {
        self.hits.iter().filter_map(|h| if let Act::Card(k) = h.1 { Some(k) } else { None }).find(|&k| self.films.get(k).is_some_and(|f| f.seen.is_none()))
    }

    // ---- for the tests and the preview ----

    /// Tap what is called `a`, as a finger does.
    pub fn tap(&mut self, host: &mut dyn Host, a: Act) {
        self.tick(host);
        let r = self.hits.iter().rev().find(|h| h.1 == a).map(|h| h.0);
        let Some(r) = r else { panic!("{a:?} isn't on the screen") };
        self.down(host, 0, r.x + r.w / 2, r.y + r.h / 2, false, true);
        self.up(host, 0);
        self.tick(host);
    }
}

#[path = "video_draw.rs"]
mod drawing;
#[cfg(all(test, feature = "licensed"))]
#[path = "video_tests.rs"]
mod tests;
