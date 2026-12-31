//! The Music window: pages on the left, songs in the middle, what plays on the right (or
//! along the bottom of a narrow window).

use crate::Host;
use crate::canvas::{Canvas, Fonts, Rect, mix, rect};
use crate::cover::{self, Covers};
use crate::field::{Clip, Edit, Field, NoClip, To, edit};
use crate::icons::{self, Sign};
use crate::keys::{self, Cap, Key};
use crate::library::{Group, Id, Library, sort_key};
use crate::queue::{Queue, Repeat};
use crate::radio::{self, Ask, On, Radio, Search, Station};
use std::fmt::Write;

const BG: u32 = 0x10131A;
const SIDE: u32 = 0x181B23;
const LINE: u32 = 0x262A34;
const FIELD: u32 = 0x23262F;
const CARD: u32 = 0x232733;
const TRACK: u32 = 0x3D414C;
const ACCENT: u32 = 0x0A84FF;
const ROW: u32 = 0x1D3A66;
const PLAYING: u32 = 0x64B0FF;
const TEXT: u32 = 0xF2F3F5;
const SOFT: u32 = 0xC9CDD6;
const DIM: u32 = 0x8E939E;
const WHITE: u32 = 0xFFFFFF;
const RED: u32 = 0xE5484D;
const HOLD_MS: u64 = 450;

/// The menu commands, in the order the desktop knows them (src/musicapp.rs).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    Play,
    Next,
    Previous,
    Shuffle,
    Repeat,
    Favourite,
    Songs,
    Albums,
    Artists,
    Folders,
    Favourites,
    Queue,
    Search,
    NewPlaylist,
    Rescan,
    /// Stop for now: something else plays.
    Pause,
    ClearQueue,
    Radio,
}

impl Cmd {
    #[rustfmt::skip]
    pub const ALL: [Cmd; 18] = [
        Cmd::Play, Cmd::Next, Cmd::Previous, Cmd::Shuffle, Cmd::Repeat, Cmd::Favourite, Cmd::Songs, Cmd::Albums, Cmd::Artists, Cmd::Folders,
        Cmd::Favourites, Cmd::Queue, Cmd::Search, Cmd::NewPlaylist, Cmd::Rescan, Cmd::Pause, Cmd::ClearQueue, Cmd::Radio,
    ];
}

#[derive(Clone, PartialEq, Debug)]
pub enum Page {
    Songs,
    Albums,
    Artists,
    Folders,
    Favourites,
    Radio,
    /// A playlist.
    List(usize),
    Queue,
    /// One album, artist or folder, and the page it was opened from.
    One(Group, Box<Page>),
}

/// The pages on the left: name, icon.
const PAGES: [(&str, Sign, Page); 6] = [
    ("Songs", Sign::Note, Page::Songs),
    ("Albums", Sign::Disc, Page::Albums),
    ("Artists", Sign::Person, Page::Artists),
    ("Folders", Sign::Folder, Page::Folders),
    ("Favourites", Sign::Heart, Page::Favourites),
    ("Radio", Sign::Radio, Page::Radio),
];

const CHIPS: [&str; 3] = ["All", "Recently added", "Most played"];
/// Of the Radio page; from the third on, tags stations have.
const BANDS: [&str; 9] = ["Popular", "My stations", "Pop", "Rock", "Jazz", "Classical", "News", "Electronic", "Country"];
const MINE: usize = 1;
/// Letters come one after the other: the directory is asked when none did for this long.
const TYPED_MS: u64 = 600;

/// What can be tapped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Nothing,
    Page(usize),
    List(usize),
    NewList,
    Search,
    ClearSearch,
    Chip(usize),
    Song(usize),
    Station(usize),
    /// A station's heart.
    Keep(usize),
    More(usize),
    Group(usize),
    Back,
    PlayAll,
    ShuffleAll,
    PageMenu,
    /// Ask the directory of stations once more.
    Again,
    Seek,
    Volume,
    Mute,
    Do(Cmd),
    Item(usize),
    Outside,
    Key(Key),
    Name,
    Yes,
    No,
}

/// What a row of a menu does.
#[derive(Clone, PartialEq, Debug)]
enum Do {
    PlayNext(Vec<Id>),
    Add(Vec<Id>),
    Favour(Id),
    /// Pick a playlist for these.
    Lists(Vec<Id>),
    AddTo(usize, Vec<Id>),
    NewWith(Vec<Id>),
    TakeOut(usize, Id),
    Unqueue(usize),
    Album(Id),
    Artist(Id),
    Rename(usize),
    Delete(usize),
}

struct Menu {
    at: (i32, i32),
    items: Vec<(String, Do)>,
    scroll: i32,
}

enum Then {
    NewList(Vec<Id>),
    Rename(usize),
    Delete(usize),
}

/// A question over the window: a name, or whether to delete.
struct Sheet {
    title: String,
    name: Option<Field>,
    then: Then,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    /// It may still be a tap.
    Tap,
    Rows,
    Side,
    Items,
    Seek,
    Volume,
    Field,
    Done,
}

struct Press {
    slot: u32,
    act: Act,
    drag: Drag,
    from: (i32, i32),
    last: (i32, i32),
    at: u64,
    moved: u64,
    speed: f32,
    again: u64,
}

/// What the middle shows.
#[derive(Default)]
struct Shown {
    songs: Vec<Id>,
    groups: Vec<Group>,
    stations: Vec<Station>,
}

pub struct App {
    w: i32,
    h: i32,
    /// Thousandths: 1000 on the Surface's screen.
    unit: i32,
    fonts: Fonts,
    pub lib: Library,
    pub queue: Queue,
    pub radio: Radio,
    /// The radio is what plays (or was stopped last), not the queue.
    on_air: bool,
    band: usize,
    /// The stations kept.
    mine: Vec<Station>,
    /// What was found last, and what for; why nothing was.
    found: Vec<Station>,
    asked: Option<Ask>,
    finding: Option<Search>,
    unfound: Option<String>,
    find_at: u64,
    covers: Covers,
    pub page: Page,
    chip: usize,
    search: Field,
    /// Typing goes to the search box.
    typing: bool,
    shown: Shown,
    /// `shown` has to be made again, but not before this time.
    stale: Option<u64>,
    scroll: i32,
    scroll_max: i32,
    side_scroll: i32,
    side_max: i32,
    hits: Vec<(Rect, Act)>,
    menu: Option<Menu>,
    sheet: Option<Sheet>,
    press: Option<Press>,
    fling: Option<(Drag, f32, u64)>,
    keys: bool,
    keys_page: u8,
    shift: bool,
    /// A finger is on the slider: where it would jump to (ms).
    seeking: Option<u64>,
    note: Option<(String, u64)>,
    vol: (u8, bool),
    /// How far the volume goes: 100 or, with the booster, 200.
    loudest: u8,
    /// The second shown last.
    second: u64,
    /// The song the desktop has the picture of.
    told: Option<String>,
    save_at: u64,
    dirty: bool,
    fresh: bool,
    drawn: Vec<u32>,
    /// Where the sliders are.
    seek_bar: Rect,
    volume_bar: Rect,
    /// Where the text of the box in use begins.
    box_text: i32,
    /// Where its caret is, for the desktop's suggestions (`Field::spot`).
    spot: String,
}

struct Layout {
    side: Rect,
    mid: Rect,
    /// What plays: a panel on the right (tall) or a bar at the bottom.
    now: Rect,
    tall: bool,
    keys: Rect,
}

fn time(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// "8 h 14 min".
fn long_time(ms: u64) -> String {
    let m = (ms + 30_000) / 60_000;
    if m >= 60 { format!("{} h {} min", m / 60, m % 60) } else { format!("{m} min") }
}

impl App {
    /// `short`: the shorter side of the screen in pixels.
    pub fn new(host: &mut dyn Host, short: i32) -> App {
        let mut lib = Library::load(host);
        lib.rescan(host);
        let mut queue = Queue::default();
        queue.shuffle = lib.setting("shuffle") == "1";
        queue.repeat = match lib.setting("repeat") {
            "all" => Repeat::All,
            "one" => Repeat::One,
            _ => Repeat::Off,
        };
        // What played last is ready to go on.
        let n = |k: &str| lib.setting(k).parse::<u64>().unwrap_or(0);
        let (at, ms) = (n("at") as usize, n("ms"));
        queue.restore(std::mem::take(&mut lib.last), at, ms);
        let page = PAGES.iter().find(|p| p.0 == lib.setting("page")).map_or(Page::Songs, |p| p.2.clone());
        let mine = radio::from_text(lib.setting("stations"));
        let mut radio = Radio::default();
        radio.station = radio::from_text(lib.setting("station")).pop();
        let on_air = radio.station.is_some() && lib.setting("onair") == "1";
        App {
            radio,
            on_air,
            band: if mine.is_empty() { 0 } else { MINE },
            mine,
            found: vec![],
            asked: None,
            finding: None,
            unfound: None,
            find_at: 0,
            w: 1,
            h: 1,
            unit: (short * 1000 / 1200).clamp(500, 3000),
            fonts: Fonts::new(),
            lib,
            queue,
            covers: Covers::default(),
            page,
            chip: 0,
            search: Field::new(200),
            typing: false,
            shown: Shown::default(),
            stale: Some(0),
            scroll: 0,
            scroll_max: 0,
            side_scroll: 0,
            side_max: 0,
            hits: vec![],
            menu: None,
            sheet: None,
            press: None,
            fling: None,
            keys: false,
            keys_page: keys::LETTERS,
            shift: false,
            seeking: None,
            note: None,
            vol: host.volume(),
            loudest: host.loudest(),
            second: 0,
            told: None,
            save_at: 0,
            dirty: true,
            fresh: true,
            drawn: vec![],
            seek_bar: Rect::default(),
            volume_bar: Rect::default(),
            box_text: 0,
            spot: String::new(),
        }
    }

    pub fn resize(&mut self, w: i32, h: i32) {
        (self.w, self.h) = (w, h);
        (self.dirty, self.fresh, self.menu) = (true, true, None);
    }

    fn s(&self, v: i32) -> i32 {
        v * self.unit / 1000
    }

    fn say(&mut self, host: &mut dyn Host, t: impl Into<String>) {
        self.note = Some((t.into(), host.now() + 5000));
        self.dirty = true;
    }

    fn told(&mut self, host: &mut dyn Host, r: Result<(), String>) {
        if let Err(e) = r {
            self.say(host, e);
        }
        self.dirty = true;
    }

    fn change(&mut self) {
        self.stale = Some(0);
        self.dirty = true;
    }

    pub fn go(&mut self, p: Page) {
        if self.page != p {
            self.scroll = 0;
        }
        if let Some(k) = PAGES.iter().find(|k| k.2 == p) {
            self.lib.set("page", k.0);
        }
        self.page = p;
        (self.fling, self.menu, self.typing, self.keys) = (None, None, false, false);
        self.search.clear();
        self.change();
    }

    // ---- what the middle shows ----

    fn collect(&mut self) {
        let l = &self.lib;
        let t = self.search.to_string();
        let finding = !t.trim().is_empty();
        let mut s = Shown::default();
        let there = |v: &[Id]| v.iter().copied().filter(|&i| !l.songs[i].gone).collect::<Vec<_>>();
        match &self.page {
            // (Looking for something looks everywhere, but in an album or playlist only there.)
            Page::Songs => {
                s.songs = match self.chip {
                    1 => l.recent(),
                    2 => l.most_played(),
                    _ => l.by_title(),
                }
            }
            Page::Albums => s.groups = l.albums(),
            Page::Artists => s.groups = l.artists(),
            Page::Folders => s.groups = l.folders(),
            Page::Favourites => s.songs = l.favourites(),
            Page::List(k) => s.songs = l.playlists.get(*k).map_or(vec![], |p| there(&p.songs)),
            Page::Queue => s.songs = self.queue.songs.clone(),
            Page::One(g, _) => s.songs = there(&g.songs),
            Page::Radio => s.stations = self.stations(),
        }
        if finding && !matches!(self.page, Page::Queue | Page::Radio) {
            s.songs = l.filter(s.songs, &t);
            let has = |g: &Group| !l.filter(g.songs.clone(), &t).is_empty();
            s.groups.retain(has);
        }
        self.shown = s;
    }

    /// Whether the middle is a grid of pictures.
    fn grid(&self) -> bool {
        self.page == Page::Albums
    }

    fn header(&self) -> bool {
        !matches!(self.page, Page::Songs | Page::Albums | Page::Artists | Page::Folders | Page::Radio)
    }

    // ---- radio ----

    /// What the Radio page asks the directory for; None: it shows the stations kept.
    fn ask(&self) -> Option<Ask> {
        let t = self.search.to_string().trim().to_string();
        match self.band {
            _ if t.chars().count() > 1 && Station::typed(&t).is_none() => Some(Ask::Words(t)),
            _ if !t.is_empty() => None,
            0 => Some(Ask::Popular),
            MINE => None,
            k => Some(Ask::Tag(BANDS[k].to_lowercase())),
        }
    }

    fn stations(&self) -> Vec<Station> {
        let t = self.search.to_string();
        if let Some(s) = Station::typed(&t) {
            return vec![s];
        }
        match self.ask() {
            Some(a) if self.asked.as_ref() == Some(&a) => self.found.clone(),
            Some(_) => vec![],
            None => self.mine.clone(),
        }
    }

    /// Ask the directory what the page needs, and take its answer.
    fn find_stations(&mut self, host: &mut dyn Host) {
        let want = if self.page == Page::Radio { self.ask() } else { None };
        if let Some(f) = &mut self.finding
            && want.as_ref() != Some(&f.ask)
        {
            f.close(host);
            self.finding = None;
        }
        let Some(want) = want.filter(|w| self.asked.as_ref() != Some(w)) else { return };
        if self.finding.is_none() {
            if host.now() < self.find_at {
                return;
            }
            self.finding = Some(Search::new(want.clone()));
        }
        let tls = self.radio.tls();
        let Some(r) = self.finding.as_mut().and_then(|f| f.step(host, &tls)) else { return };
        (self.finding, self.asked) = (None, Some(want));
        (self.found, self.unfound) = match r {
            Ok(v) => (v, None),
            Err(e) => (vec![], Some(e)),
        };
        self.change();
    }

    fn is_mine(&self, s: &Station) -> bool {
        self.mine.iter().any(|m| m.url == s.url)
    }

    /// Keep a station, or not any more.
    fn keep_station(&mut self, s: Station) {
        if self.is_mine(&s) {
            self.mine.retain(|m| m.url != s.url);
        } else {
            self.mine.push(s);
        }
        self.lib.set("stations", &radio::to_text(&self.mine));
        self.change();
    }

    fn listen(&mut self, host: &mut dyn Host, s: Station) {
        if !self.on_air {
            self.queue.leave(host);
        }
        self.on_air = true;
        self.lib.set("onair", "1");
        self.lib.set("station", &radio::to_text(std::slice::from_ref(&s)));
        let r = self.radio.play(host, s);
        self.told(host, r);
    }

    /// Songs play from now on.
    fn off_air(&mut self, host: &mut dyn Host) {
        if self.on_air {
            self.radio.stop(host);
            self.on_air = false;
            self.lib.set("onair", "0");
        }
    }

    /// The station after (`by` 1) or before this one, of those shown or kept.
    fn other_station(&mut self, host: &mut dyn Host, by: isize) {
        let Some(now) = self.radio.station.as_ref().map(|s| s.url.clone()) else { return };
        let v = [&self.shown.stations, &self.mine, &self.found].into_iter().find(|v| v.len() > 1 && v.iter().any(|s| s.url == now));
        let Some(v) = v else { return };
        let k = v.iter().position(|s| s.url == now).unwrap_or(0) as isize + by;
        let s = v[k.rem_euclid(v.len() as isize) as usize].clone();
        self.listen(host, s);
    }

    /// Something plays, whichever it is.
    pub fn playing(&self) -> bool {
        if self.on_air { self.radio.playing() } else { self.queue.playing }
    }

    // ---- commands ----

    pub fn command(&mut self, host: &mut dyn Host, c: Cmd) {
        self.dirty = true;
        match c {
            Cmd::Play if self.on_air => {
                if self.radio.playing() {
                    self.radio.stop(host);
                } else if let Some(s) = self.radio.station.clone() {
                    self.listen(host, s);
                }
            }
            Cmd::Pause if self.on_air => self.radio.stop(host),
            Cmd::Next if self.on_air => self.other_station(host, 1),
            Cmd::Previous if self.on_air => self.other_station(host, -1),
            Cmd::Favourite if self.on_air => {
                if let Some(s) = self.radio.station.clone() {
                    self.keep_station(s);
                }
            }
            Cmd::Play => {
                // Nothing chosen yet: what is on the screen, or everything.
                if self.queue.songs.is_empty() {
                    let v = if self.shown.songs.is_empty() { self.lib.by_title() } else { self.shown.songs.clone() };
                    if v.is_empty() {
                        return self.say(host, "There is no music to play yet.");
                    }
                    let r = self.queue.play(host, &mut self.lib, v, 0);
                    return self.told(host, r);
                }
                let r = self.queue.pause(host, &mut self.lib);
                self.told(host, r);
            }
            Cmd::Pause => {
                if self.queue.playing {
                    let r = self.queue.pause(host, &mut self.lib);
                    self.told(host, r);
                }
            }
            Cmd::Next => {
                let r = self.queue.next(host, &mut self.lib);
                self.told(host, r);
            }
            Cmd::Previous => {
                let r = self.queue.previous(host, &mut self.lib);
                self.told(host, r);
            }
            Cmd::Shuffle => {
                let on = !self.queue.shuffle;
                self.queue.set_shuffle(host, &mut self.lib, on);
                self.lib.set("shuffle", if on { "1" } else { "0" });
                self.change();
            }
            Cmd::Repeat => {
                let (r, name) = match self.queue.repeat {
                    Repeat::Off => (Repeat::All, "all"),
                    Repeat::All => (Repeat::One, "one"),
                    Repeat::One => (Repeat::Off, "off"),
                };
                self.queue.set_repeat(host, &mut self.lib, r);
                self.lib.set("repeat", name);
            }
            Cmd::Favourite => {
                if let Some(i) = self.queue.song() {
                    self.lib.favour(i);
                    self.change();
                }
            }
            Cmd::Songs => self.go(Page::Songs),
            Cmd::Albums => self.go(Page::Albums),
            Cmd::Artists => self.go(Page::Artists),
            Cmd::Folders => self.go(Page::Folders),
            Cmd::Favourites => self.go(Page::Favourites),
            Cmd::Radio => self.go(Page::Radio),
            Cmd::Queue => self.go(if self.page == Page::Queue { Page::Songs } else { Page::Queue }),
            Cmd::Search => {
                if self.page == Page::Queue {
                    self.go(Page::Songs);
                }
                self.typing = true;
                self.search.select_all();
            }
            Cmd::NewPlaylist => self.ask_name("New playlist", "", Then::NewList(vec![])),
            Cmd::Rescan => {
                self.lib.rescan(host);
                self.say(host, "Looking for music...");
            }
            Cmd::ClearQueue => {
                self.queue.clear(host);
                self.change();
            }
        }
    }

    fn ask_name(&mut self, title: &str, was: &str, then: Then) {
        let mut f = Field::new(80);
        f.set(was);
        f.select_all();
        self.sheet = Some(Sheet { title: title.into(), name: Some(f), then });
        (self.menu, self.typing, self.dirty) = (None, false, true);
    }

    /// Play the songs shown, from `k` on.
    fn play(&mut self, host: &mut dyn Host, k: usize) {
        let radio = self.on_air;
        self.off_air(host);
        if radio && (if self.page == Page::Queue { k == self.queue.at } else { self.shown.songs.get(k).copied() == self.queue.song() }) {
            // The song that waited meanwhile goes on.
            let r = self.queue.pause(host, &mut self.lib);
            return self.told(host, r);
        }
        if self.page == Page::Queue {
            // (The same song again: go on or stop.)
            let r = if k == self.queue.at { self.queue.pause(host, &mut self.lib) } else { self.queue.jump(host, &mut self.lib, k) };
            return self.told(host, r);
        }
        if self.shown.songs.get(k).copied() == self.queue.song() && self.queue.song().is_some() {
            return self.command(host, Cmd::Play);
        }
        let v = self.shown.songs.clone();
        let r = self.queue.play(host, &mut self.lib, v, k);
        self.told(host, r);
    }

    /// Play `v` from the start.
    fn play_all(&mut self, host: &mut dyn Host, v: Vec<Id>, shuffle: bool) {
        if v.is_empty() {
            return;
        }
        self.off_air(host);
        self.queue.shuffle = shuffle;
        self.lib.set("shuffle", if shuffle { "1" } else { "0" });
        let k = if shuffle { host.now() as usize * 7919 % v.len() } else { 0 };
        let r = self.queue.play(host, &mut self.lib, v, k);
        self.told(host, r);
    }

    /// Files was asked to play this: the songs of its folder follow.
    pub fn given(&mut self, host: &mut dyn Host) {
        let mut last = None;
        while let Some(g) = host.given() {
            last = Some(g);
        }
        let Some((to, name)) = last else { return };
        let id = match self.lib.take(host, &to, &name) {
            Ok(i) => i,
            Err(e) => return self.say(host, format!("{name}: {e}")),
        };
        let v = self.lib.sorted(self.lib.there(), |s| sort_key(&s.file));
        let v: Vec<Id> = v.into_iter().filter(|&i| self.lib.songs[i].to.eq_ignore_ascii_case(&to)).collect();
        let k = v.iter().position(|&i| i == id).unwrap_or(0);
        self.off_air(host);
        let r = self.queue.play(host, &mut self.lib, v, k);
        self.told(host, r);
        self.change();
    }

    pub fn seek_to(&mut self, host: &mut dyn Host, ms: u64) {
        if self.on_air {
            return;
        }
        let r = self.queue.seek(host, &mut self.lib, ms);
        self.told(host, r);
    }

    // ---- menus ----

    fn song_menu(&mut self, row: usize, at: (i32, i32)) {
        let Some(&i) = self.shown.songs.get(row) else { return };
        let s = &self.lib.songs[i];
        let mut m = vec![];
        let mut add = |t: &str, d: Do| m.push((t.to_string(), d));
        if self.page == Page::Queue {
            add("Remove from the queue", Do::Unqueue(row));
        } else {
            add("Play next", Do::PlayNext(vec![i]));
            add("Add to the queue", Do::Add(vec![i]));
        }
        add("Add to a playlist...", Do::Lists(vec![i]));
        add(if s.favourite { "Remove from favourites" } else { "Add to favourites" }, Do::Favour(i));
        if let Page::List(k) = self.page {
            add("Remove from this playlist", Do::TakeOut(k, i));
        }
        if !s.album.is_empty() {
            add("Go to the album", Do::Album(i));
        }
        if !s.artist.is_empty() {
            add("Go to the artist", Do::Artist(i));
        }
        self.open_menu(at, m);
    }

    fn many_menu(&mut self, v: Vec<Id>, list: Option<usize>, at: (i32, i32)) {
        let mut m = vec![];
        if !v.is_empty() {
            m.push(("Play next".to_string(), Do::PlayNext(v.clone())));
            m.push(("Add to the queue".into(), Do::Add(v.clone())));
            m.push(("Add to a playlist...".into(), Do::Lists(v)));
        }
        if let Some(k) = list {
            m.push(("Rename...".into(), Do::Rename(k)));
            m.push(("Delete the playlist...".into(), Do::Delete(k)));
        }
        self.open_menu(at, m);
    }

    fn open_menu(&mut self, at: (i32, i32), items: Vec<(String, Do)>) {
        self.menu = (!items.is_empty()).then_some(Menu { at, items, scroll: 0 });
        (self.typing, self.keys, self.dirty) = (false, false, true);
    }

    fn choose(&mut self, host: &mut dyn Host, d: Do) {
        let n = crate::library::songs;
        match d {
            Do::PlayNext(v) => {
                self.queue.add(host, &mut self.lib, &v, true);
                self.say(host, if v.len() == 1 { "Plays next".into() } else { format!("{} play next", n(v.len())) });
            }
            Do::Add(v) => {
                self.queue.add(host, &mut self.lib, &v, false);
                self.say(host, format!("{} added to the queue", n(v.len())));
            }
            Do::Favour(i) => self.lib.favour(i),
            Do::Lists(v) => {
                let at = self.press_point();
                let mut m = vec![("New playlist...".to_string(), Do::NewWith(v.clone()))];
                m.extend(self.lib.playlists.iter().enumerate().map(|(k, p)| (p.name.clone(), Do::AddTo(k, v.clone()))));
                self.open_menu(at, m);
            }
            Do::AddTo(k, v) => {
                let (added, name) = (self.lib.add_to(k, &v), self.lib.playlists[k].name.clone());
                self.say(host, if added == 0 { format!("Already in {name}") } else { format!("{} added to {name}", n(added)) });
            }
            Do::NewWith(v) => self.ask_name("New playlist", "", Then::NewList(v)),
            Do::TakeOut(k, i) => self.lib.remove_from(k, i),
            Do::Unqueue(k) => self.queue.remove(host, &mut self.lib, k),
            Do::Album(i) => self.open_group(Page::Albums, i),
            Do::Artist(i) => self.open_group(Page::Artists, i),
            Do::Rename(k) => {
                let name = self.lib.playlists[k].name.clone();
                self.ask_name("Rename the playlist", &name, Then::Rename(k));
            }
            Do::Delete(k) => {
                let title = format!("Delete the playlist \"{}\"? Its songs stay where they are.", self.lib.playlists[k].name);
                self.sheet = Some(Sheet { title, name: None, then: Then::Delete(k) });
            }
        }
        self.change();
    }

    fn press_point(&self) -> (i32, i32) {
        self.menu.as_ref().map_or((self.w / 2, self.h / 2), |m| m.at)
    }

    fn open_group(&mut self, from: Page, i: Id) {
        let all = if from == Page::Albums { self.lib.albums() } else { self.lib.artists() };
        if let Some(g) = all.into_iter().find(|g| g.songs.contains(&i)) {
            self.go(Page::One(g, Box::new(from)));
        }
    }

    fn answer(&mut self, host: &mut dyn Host, yes: bool) {
        let Some(s) = self.sheet.take() else { return };
        self.keys = false;
        self.change();
        if !yes {
            return;
        }
        let name = s.name.map_or(String::new(), |f| f.to_string());
        match s.then {
            Then::NewList(v) => {
                let k = self.lib.new_playlist(&name);
                self.lib.add_to(k, &v);
                if v.is_empty() {
                    self.go(Page::List(k));
                } else {
                    let name = self.lib.playlists[k].name.clone();
                    self.say(host, format!("{} added to {name}", crate::library::songs(v.len())));
                }
            }
            Then::Rename(k) => self.lib.rename_playlist(k, &name),
            Then::Delete(k) => {
                self.lib.delete_playlist(k);
                if let Page::List(p) = self.page {
                    self.go(if p == k { Page::Songs } else { Page::List(p - (p > k) as usize) });
                }
            }
        }
    }

    // ---- keys ----

    fn field(&mut self) -> Option<&mut Field> {
        match &mut self.sheet {
            Some(s) => s.name.as_mut(),
            None if self.typing => Some(&mut self.search),
            None => None,
        }
    }

    pub fn key(&mut self, host: &mut dyn Host, c: char) {
        self.dirty = true;
        if self.menu.is_some() {
            if c == '\u{1b}' {
                self.menu = None;
            }
            return;
        }
        let sheet = self.sheet.is_some();
        match c {
            '\r' if sheet => return self.answer(host, true),
            '\u{1b}' if sheet => return self.answer(host, false),
            '\r' if self.typing => {
                (self.typing, self.keys) = (false, false);
                return;
            }
            '\u{1b}' if self.typing || !self.search.is_empty() => {
                self.search.clear();
                (self.typing, self.keys) = (false, false);
                return self.change();
            }
            _ => {}
        }
        let editing = match c {
            '\u{2190}' => Some(Edit::Go(To::Left, false)),
            '\u{2192}' => Some(Edit::Go(To::Right, false)),
            _ => None,
        };
        if let Some(f) = self.field() {
            match (editing, c) {
                (Some(e), _) => f.edit(e, &mut NoClip),
                (_, '\u{8}') => f.back(),
                (_, c) if c >= ' ' && !('\u{2190}'..='\u{2193}').contains(&c) => f.insert(c),
                _ => {}
            }
            if !sheet {
                self.scroll = 0;
                self.stale = Some(0);
                self.find_at = host.now() + TYPED_MS;
            }
            return;
        }
        if sheet {
            return;
        }
        match c {
            ' ' => self.command(host, Cmd::Play),
            '\u{2190}' | '\u{2192}' if self.on_air => {}
            '\u{2190}' | '\u{2192}' => {
                let at = self.queue.position(host);
                let r = self.queue.seek(host, &mut self.lib, if c == '\u{2190}' { at.saturating_sub(5000) } else { at + 5000 });
                self.told(host, r);
            }
            '\u{2191}' | '\u{2193}' => {
                let row = self.s(78);
                self.scroll_by(Drag::Rows, if c == '\u{2191}' { -row } else { row });
            }
            '\u{1b}' => {
                if let Page::One(_, from) = self.page.clone() {
                    self.go(*from);
                }
            }
            // Any letter starts a search.
            c if c.is_alphanumeric() && self.page != Page::Queue => {
                self.typing = true;
                self.search.clear();
                self.search.insert(c);
                (self.scroll, self.stale) = (0, Some(0));
                self.find_at = host.now() + TYPED_MS;
            }
            _ => {}
        }
    }

    /// A shortcut's key code, with Ctrl (1) and Shift (2).
    pub fn edit_key(&mut self, host: &mut dyn Host, mods: u8, code: u8) {
        if let Some(e) = edit(mods, code)
            && let Some(f) = self.field()
        {
            f.edit(e, &mut Board(host));
            (self.stale, self.dirty) = (Some(0), true);
            return;
        }
        if self.sheet.is_some() || mods & 1 == 0 {
            return;
        }
        match code {
            0x09 => self.command(host, Cmd::Search),      // F
            0x11 => self.command(host, Cmd::NewPlaylist), // N
            0x4F => self.command(host, Cmd::Next),
            0x50 => self.command(host, Cmd::Previous),
            _ => {}
        }
    }

    fn press_key(&mut self, host: &mut dyn Host, k: Key) {
        match k {
            Key::Char(c) => {
                self.key(host, c);
                self.shift = false;
            }
            Key::Shift => self.shift = !self.shift,
            Key::Page => self.keys_page = (self.keys_page + 1) % 3,
            Key::Back => self.key(host, '\u{8}'),
            Key::Enter => self.key(host, '\r'),
            Key::Left => self.key(host, '\u{2190}'),
            Key::Right => self.key(host, '\u{2192}'),
            Key::Hide => self.keys = false,
            Key::Tab | Key::Up | Key::Down => {}
        }
        self.dirty = true;
    }

    // ---- touch ----

    fn find_hit(&self, x: i32, y: i32) -> Act {
        self.hits.iter().rev().find(|(r, _)| r.has(x, y)).map_or(Act::Nothing, |h| h.1)
    }

    /// What a finger that moves here scrolls.
    fn under(&self, x: i32, y: i32) -> Drag {
        let l = self.layout();
        if self.sheet.is_some() {
            Drag::Done
        } else if self.menu.is_some() {
            Drag::Items
        } else if l.side.has(x, y) {
            Drag::Side
        } else if l.mid.has(x, y) {
            Drag::Rows
        } else {
            Drag::Done
        }
    }

    fn scroll_by(&mut self, d: Drag, by: i32) -> bool {
        let max = (self.scroll_max, self.side_max);
        let (v, max) = match d {
            Drag::Rows => (&mut self.scroll, max.0),
            Drag::Side => (&mut self.side_scroll, max.1),
            Drag::Items => match &mut self.menu {
                Some(m) => (&mut m.scroll, i32::MAX / 2),
                None => return false,
            },
            _ => return false,
        };
        let was = *v;
        *v = (*v + by).clamp(0, max.max(0));
        self.dirty |= *v != was;
        *v != was
    }

    /// A finger, or the pointer's button (`right`: its right one). `keyboard`: a real one is
    /// in use, so none is needed on the screen.
    pub fn down(&mut self, host: &mut dyn Host, slot: u32, x: i32, y: i32, right: bool, keyboard: bool) {
        if self.press.is_some() {
            return; // (one finger at a time)
        }
        let now = host.now();
        self.dirty = true;
        let moving = self.fling.take().is_some();
        let act = self.find_hit(x, y);
        let mut drag = if moving && matches!(act, Act::Song(_) | Act::Group(_) | Act::More(_) | Act::Station(_) | Act::Keep(_)) { Drag::Done } else { Drag::Tap };
        if keyboard {
            self.keys = false;
        }
        if !matches!(act, Act::Search | Act::Key(_) | Act::ClearSearch) && self.typing {
            (self.typing, self.keys) = (false, false);
        }
        match act {
            Act::Seek => {
                drag = Drag::Seek;
                self.seek_at(x);
            }
            Act::Volume => {
                drag = Drag::Volume;
                self.volume_at(host, x);
            }
            Act::Search | Act::Name => {
                self.typing = act == Act::Search;
                self.keys = !keyboard;
                self.place_caret(x, false);
                drag = Drag::Field;
            }
            Act::Key(k) => {
                self.press_key(host, k);
                drag = Drag::Done;
            }
            _ if right => {
                self.hold(act, (x, y));
                drag = Drag::Done;
            }
            _ => {}
        }
        self.press = Some(Press { slot, act, drag, from: (x, y), last: (x, y), at: now, moved: now, speed: 0.0, again: now + HOLD_MS });
    }

    /// Held, or a right click: the menu of what is there. True: there is one.
    fn hold(&mut self, act: Act, at: (i32, i32)) -> bool {
        match act {
            Act::Song(k) | Act::More(k) => self.song_menu(k, at),
            Act::Group(k) => {
                let v = self.shown.groups.get(k).map_or(vec![], |g| g.songs.clone());
                self.many_menu(v, None, at);
            }
            Act::List(k) => {
                let v = self.lib.playlists[k].songs.iter().copied().filter(|&i| !self.lib.songs[i].gone).collect();
                self.many_menu(v, Some(k), at);
            }
            _ => return false,
        }
        true
    }

    fn part(r: Rect, x: i32) -> f32 {
        ((x - r.x) as f32 / r.w.max(1) as f32).clamp(0.0, 1.0)
    }

    fn seek_at(&mut self, x: i32) {
        let len = self.queue.length(&self.lib);
        self.seeking = (len > 0).then(|| (len as f32 * Self::part(self.seek_bar, x)) as u64);
        self.dirty = true;
    }

    fn volume_at(&mut self, host: &mut dyn Host, x: i32) {
        let v = crate::volume_at(Self::part(self.volume_bar, x), self.loudest);
        if (v, false) != self.vol {
            self.vol = (v, false);
            host.set_volume(v, false);
            self.dirty = true;
        }
    }

    /// Put the caret of the box in use where the finger is.
    fn place_caret(&mut self, x: i32, on: bool) {
        let size = self.s(24);
        let left = self.box_text;
        let mut fonts = std::mem::take(&mut self.fonts);
        if let Some(f) = self.field() {
            let t = f.to_string();
            let mut at = t.len();
            for (i, c) in t.char_indices() {
                let to = left + fonts.width(&t[..i], size, false) + fonts.width(&t[i..i + c.len_utf8()], size, false) / 2;
                if x < to {
                    at = i;
                    break;
                }
            }
            let from = if on { f.from() } else { at };
            f.put(at, from);
        }
        self.fonts = fonts;
        self.dirty = true;
    }

    pub fn moved(&mut self, host: &mut dyn Host, slot: u32, x: i32, y: i32) {
        let slop = self.s(14);
        let Some(p) = self.press.as_mut().filter(|p| p.slot == slot) else { return };
        let now = host.now();
        let (from, last) = (p.from, p.last);
        if p.drag == Drag::Tap {
            if (x - from.0).abs() + (y - from.1).abs() >= slop {
                let d = self.under(from.0, from.1);
                if let Some(p) = &mut self.press {
                    (p.drag, p.last, p.moved) = (d, (x, y), now);
                }
                self.dirty = true;
            }
            return;
        }
        let dy = y - last.1;
        let dt = (now - p.moved).max(1) as f32 / 1000.0;
        p.speed = p.speed * 0.6 - dy as f32 / dt * 0.4;
        (p.last, p.moved) = ((x, y), now);
        match p.drag {
            Drag::Rows | Drag::Side | Drag::Items => {
                let d = p.drag;
                self.scroll_by(d, -dy);
            }
            Drag::Seek => self.seek_at(x),
            Drag::Volume => self.volume_at(host, x),
            Drag::Field => self.place_caret(x, true),
            _ => {}
        }
    }

    pub fn up(&mut self, host: &mut dyn Host, slot: u32) {
        let Some(p) = self.press.take_if(|p| p.slot == slot) else { return };
        let now = host.now();
        self.dirty = true;
        match p.drag {
            Drag::Tap if self.find_hit(p.last.0, p.last.1) == p.act => self.act(host, p.act, p.last),
            Drag::Seek => {
                if let Some(ms) = self.seeking.take() {
                    let r = self.queue.seek(host, &mut self.lib, ms);
                    self.told(host, r);
                }
            }
            Drag::Rows | Drag::Side | Drag::Items if now - p.moved < 60 && p.speed.abs() > 150.0 => {
                self.fling = Some((p.drag, p.speed.clamp(-9000.0, 9000.0), now));
            }
            _ => {}
        }
    }

    /// The fingers turned out to be one of the desktop's own gestures.
    pub fn cancel(&mut self) {
        (self.press, self.seeking, self.dirty) = (None, None, true);
    }

    pub fn wheel(&mut self, host: &mut dyn Host, x: i32, y: i32, steps: i32) {
        self.fling = None;
        if self.volume_bar.inset(-self.s(20)).has(x, y) {
            let v = (self.vol.0 as i32 - steps * 2).clamp(0, self.loudest as i32) as u8;
            self.vol = (v, false);
            host.set_volume(v, false);
            self.dirty = true;
            return;
        }
        let d = self.under(x, y);
        self.scroll_by(d, steps * self.s(60));
    }

    pub fn act(&mut self, host: &mut dyn Host, a: Act, at: (i32, i32)) {
        self.dirty = true;
        match a {
            Act::Page(k) => self.go(PAGES[k].2.clone()),
            Act::List(k) => self.go(Page::List(k)),
            Act::NewList => self.command(host, Cmd::NewPlaylist),
            Act::ClearSearch => {
                self.search.clear();
                self.change();
            }
            Act::Chip(k) => {
                if self.page == Page::Radio {
                    self.band = k;
                    self.search.clear();
                } else {
                    self.chip = k;
                }
                self.scroll = 0;
                self.change();
            }
            Act::Song(k) => self.play(host, k),
            Act::Station(k) => {
                let Some(s) = self.shown.stations.get(k).cloned() else { return };
                // (The same again: stop, or go on.)
                if self.on_air && self.radio.station.as_ref().is_some_and(|n| n.url == s.url) {
                    return self.command(host, Cmd::Play);
                }
                self.listen(host, s);
            }
            Act::Keep(k) => {
                if let Some(s) = self.shown.stations.get(k).cloned() {
                    self.keep_station(s);
                }
            }
            Act::Again => {
                self.asked = None;
                self.change();
            }
            Act::More(k) => self.song_menu(k, at),
            Act::Group(k) => {
                if let Some(g) = self.shown.groups.get(k).cloned() {
                    let from = Box::new(self.page.clone());
                    self.go(Page::One(g, from));
                }
            }
            Act::Back => {
                if let Page::One(_, from) = self.page.clone() {
                    self.go(*from);
                }
            }
            Act::PlayAll => self.play_all(host, self.shown.songs.clone(), false),
            Act::ShuffleAll => self.play_all(host, self.shown.songs.clone(), true),
            Act::PageMenu => {
                let list = if let Page::List(k) = self.page { Some(k) } else { None };
                self.many_menu(self.shown.songs.clone(), list, at);
            }
            Act::Mute => {
                self.vol.1 = !self.vol.1;
                host.set_volume(self.vol.0, self.vol.1);
            }
            Act::Do(c) => self.command(host, c),
            Act::Item(k) => {
                let d = self.menu.as_ref().and_then(|m| m.items.get(k)).map(|i| i.1.clone());
                if let Some(d) = d {
                    let was = self.menu.take();
                    let point = was.map(|m| m.at);
                    if let (Do::Lists(_), Some(p)) = (&d, point) {
                        self.menu = Some(Menu { at: p, items: vec![], scroll: 0 });
                    }
                    self.choose(host, d);
                }
            }
            Act::Outside => self.menu = None,
            Act::Yes => self.answer(host, true),
            Act::No => self.answer(host, false),
            Act::Nothing | Act::Search | Act::Name | Act::Seek | Act::Volume | Act::Key(_) => {}
        }
    }

    // ---- time ----

    /// How long nothing has to be done (ms).
    pub fn wait(&self) -> u32 {
        if self.dirty || self.stale == Some(0) || self.lib.scanning() || !self.covers.wanted.is_empty() {
            return 0;
        }
        if self.fling.is_some() {
            return 8;
        }
        if self.press.is_some() {
            return 25;
        }
        let net = if self.finding.is_some() { 25 } else { self.radio.wait() };
        self.queue.wait().min(net)
    }

    /// Whatever goes on by itself; then the window is drawn, if it changed.
    pub fn tick(&mut self, host: &mut dyn Host) {
        let now = host.now();
        match self.radio.feed(host) {
            Ok(changed) => self.dirty |= changed,
            Err(e) => self.say(host, e),
        }
        self.find_stations(host);
        let (was, at) = (self.queue.song(), self.queue.playing);
        if let Err(e) = self.queue.feed(host, &mut self.lib) {
            self.say(host, e);
        }
        let ms = self.queue.position(host);
        if (self.queue.song(), self.queue.playing) != (was, at) {
            self.dirty = true;
        }
        let second = if self.on_air { self.air_time(now) } else { ms / 1000 };
        if second != self.second {
            self.second = second;
            self.dirty = true;
        }
        if let Some((d, v, t)) = self.fling {
            let dt = (now - t) as f32 / 1000.0;
            if dt > 0.0 {
                let on = self.scroll_by(d, (v * dt) as i32);
                let v = v * (1.0 - 2.2 * dt).max(0.0);
                self.fling = (on && v.abs() > 60.0).then_some((d, v, now));
            }
        }
        if let Some(p) = &self.press {
            let (act, drag, at, last, again) = (p.act, p.drag, p.at, p.last, p.again);
            if drag == Drag::Tap && now >= at + HOLD_MS && self.hold(act, last) {
                if let Some(p) = &mut self.press {
                    p.drag = Drag::Done;
                }
            } else if let Act::Key(k) = act
                && now >= again
                && !matches!(k, Key::Shift | Key::Page | Key::Hide | Key::Enter)
            {
                self.press_key(host, k);
                if let Some(p) = &mut self.press {
                    p.again = now + 60;
                }
            }
        }
        if self.note.as_ref().is_some_and(|n| now >= n.1) {
            (self.note, self.dirty) = (None, true);
        }
        let (vol, loudest) = (host.volume(), host.loudest());
        if (vol, loudest) != (self.vol, self.loudest) && !self.press.as_ref().is_some_and(|p| p.drag == Drag::Volume) {
            (self.vol, self.loudest, self.dirty) = (vol, loudest, true);
        }
        // The library grows while it is looked for: shown twice a second.
        if self.press.is_none() && self.fling.is_none() {
            let start = now;
            while self.lib.scanning() && host.now() < start + 12 {
                if self.lib.scan_on(host) && self.stale.is_none() {
                    self.stale = Some(now + 500);
                }
            }
            if !self.lib.scanning() && self.stale.is_some() {
                self.stale = Some(0);
            }
            if !self.lib.scanning() && self.covers.read_on(host) {
                self.dirty = true;
            }
        }
        if self.stale.is_some_and(|t| now >= t) {
            self.stale = None;
            self.collect();
            self.dirty = true;
        }
        if now >= self.save_at && !self.lib.scanning() {
            self.keep(host);
            self.save_at = now + 1000;
        }
        if self.dirty {
            self.draw(host);
        }
    }

    /// Seconds the station has been on.
    fn air_time(&self, now: u64) -> u64 {
        if self.radio.on == On::Air { now.saturating_sub(self.radio.since) / 1000 } else { 0 }
    }

    /// Keep the library, the queue and its place.
    fn keep(&mut self, host: &mut dyn Host) {
        let at = self.queue.at.to_string();
        if self.lib.setting("at") != at || self.lib.last != self.queue.songs || !self.queue.playing {
            self.lib.set("at", &at);
            // (Its place in the song only when it stops: not a write every few seconds.)
            let ms = if self.queue.playing { 0 } else { self.queue.ms };
            self.lib.set("ms", &ms.to_string());
            self.lib.remember(&self.queue.songs);
        }
        self.lib.save(host);
    }
}

impl crate::Window for App {
    /// (The cover in Control Centre too.)
    fn redraw(&mut self) {
        (self.dirty, self.fresh, self.told) = (true, true, None);
    }

    fn resize(&mut self, w: i32, h: i32) {
        self.resize(w, h);
    }
    fn given(&mut self, host: &mut dyn Host) {
        self.given(host);
    }
    fn down(&mut self, host: &mut dyn Host, slot: u32, x: i32, y: i32, right: bool, keyboard: bool) {
        self.down(host, slot, x, y, right, keyboard);
    }
    fn moved(&mut self, host: &mut dyn Host, slot: u32, x: i32, y: i32) {
        self.moved(host, slot, x, y);
    }
    fn up(&mut self, host: &mut dyn Host, slot: u32) {
        self.up(host, slot);
    }
    fn cancel(&mut self) {
        self.cancel();
    }
    fn wheel(&mut self, host: &mut dyn Host, x: i32, y: i32, steps: i32) {
        self.wheel(host, x, y, steps);
    }
    fn key(&mut self, host: &mut dyn Host, c: char) {
        self.key(host, c);
    }
    fn edit_key(&mut self, host: &mut dyn Host, mods: u8, code: u8) {
        self.edit_key(host, mods, code);
    }
    fn command(&mut self, host: &mut dyn Host, n: usize) {
        if let Some(&c) = Cmd::ALL.get(n) {
            self.command(host, c);
        }
    }
    fn seek_to(&mut self, host: &mut dyn Host, ms: u64) {
        self.seek_to(host, ms);
    }
    fn pause(&mut self, host: &mut dyn Host) {
        self.command(host, Cmd::Pause);
    }
    fn tick(&mut self, host: &mut dyn Host) {
        self.tick(host);
    }
    fn wait(&self, _host: &mut dyn Host) -> u32 {
        self.wait()
    }
    fn report(&self) -> String {
        self.report()
    }
    fn new_cover(&mut self, side: i32, round: i32, paper: u32) -> Option<Vec<u32>> {
        self.new_cover(side, round, paper)
    }
}

struct Board<'a>(&'a mut dyn Host);
impl Clip for Board<'_> {
    fn get(&mut self) -> Option<String> {
        self.0.paste()
    }
    fn set(&mut self, t: &str) {
        self.0.copy(t);
    }
}

#[path = "music_draw.rs"]
mod drawing;
#[cfg(test)]
#[path = "music_tests.rs"]
mod tests;
