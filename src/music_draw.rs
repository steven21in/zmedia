//! Drawing the Music window, and telling the desktop what is where.

use super::*;

impl App {
    pub(super) fn layout(&self) -> Layout {
        let (w, h) = (self.w, self.h);
        let kh = if self.keys { self.s(430).min(h * 45 / 100) } else { 0 };
        let keys = rect(0, h - kh, w, kh);
        let tall = w >= self.s(1080) && keys.y >= self.s(640);
        let now = if tall {
            rect(w - self.s(430), 0, self.s(430), keys.y)
        } else {
            let bar = if self.keys { 0 } else { self.s(116) };
            rect(0, keys.y - bar, w, bar)
        };
        let (right, bottom) = if tall { (now.x, keys.y) } else { (w, now.y) };
        let sw = if right >= self.s(860) { self.s(300) } else { self.s(76) };
        Layout { side: rect(0, 0, sw, bottom), mid: rect(sw, 0, right - sw, bottom), now, tall, keys }
    }

    pub fn draw(&mut self, host: &mut dyn Host) {
        self.dirty = false;
        let (w, h) = (self.w, self.h);
        let l = self.layout();
        self.hits.clear();
        self.spot.clear();
        self.covers.wanted.clear();
        let mut fonts = std::mem::take(&mut self.fonts);
        let all = rect(0, 0, w, h);
        let mut c = Canvas { px: host.px(), w, h, clip: all, fonts: &mut fonts };
        c.fill(l.mid, BG);
        self.draw_middle(&mut c, l.mid);
        c.clip = all;
        self.draw_side(&mut c, l.side);
        c.clip = all;
        if l.tall {
            self.draw_panel(&mut c, l.now);
        } else if l.now.h > 0 {
            self.draw_bar(&mut c, l.now);
        }
        if self.menu.is_some() {
            self.draw_menu(&mut c, l.keys.y);
        }
        if self.sheet.is_some() {
            self.hits.clear();
            self.spot.clear();
            c.wash(all, 0, 140);
            self.draw_sheet(&mut c, rect(0, 0, w, l.keys.y));
        }
        if self.keys {
            self.draw_keys(&mut c, l.keys);
        }
        if let Some((t, _)) = &self.note {
            let size = self.s(20);
            let tw = c.fonts.width(t, size, true).min(w - self.s(80));
            let bottom = if l.tall { l.keys.y } else { l.now.y };
            let r = rect(l.mid.x + (l.mid.w - tw) / 2 - self.s(22), bottom - self.s(74), tw + self.s(44), self.s(52));
            c.round(r, self.s(26), 0x39404F);
            c.centred(r.inset(self.s(14)), t, size, true, WHITE);
        }
        self.fonts = fonts;
        // Only what changed goes to the screen.
        let px = host.px();
        let n = (w * h) as usize;
        if std::mem::take(&mut self.fresh) || self.drawn.len() != n {
            self.drawn = px[..n].to_vec();
            return host.present(all);
        }
        let (mut y0, mut y1, mut x0, mut x1) = (h, 0, w, 0);
        for (y, (now, was)) in px[..n].chunks_exact(w as usize).zip(self.drawn.chunks_exact_mut(w as usize)).enumerate() {
            if now != was {
                let first = now.iter().zip(was.iter()).position(|(a, b)| a != b).unwrap_or(0) as i32;
                let last = now.iter().zip(was.iter()).rposition(|(a, b)| a != b).unwrap_or(0) as i32;
                was.copy_from_slice(now);
                (y0, y1, x0, x1) = (y0.min(y as i32), y as i32 + 1, x0.min(first), x1.max(last + 1));
            }
        }
        if y1 > y0 {
            host.present(rect(x0, y0, x1 - x0, y1 - y0));
        }
    }

    fn pressed(&self, a: Act) -> bool {
        self.press.as_ref().is_some_and(|p| p.act == a && p.drag == Drag::Tap)
    }

    /// What can be tapped in `r`, as far as it is to be seen.
    fn hit(&mut self, c: &Canvas, r: Rect, a: Act) {
        let r = r.and(c.clip);
        if r.w > 0 && r.h > 0 {
            self.hits.push((r, a));
        }
    }

    // ---- left ----

    fn draw_side(&mut self, c: &mut Canvas, r: Rect) {
        c.fill(r, SIDE);
        c.fill(rect(r.right() - 1, r.y, 1, r.h), LINE);
        c.clip = r;
        self.hit(c, r, Act::Nothing);
        let wide = r.w > self.s(200);
        let (step, pad) = (self.s(58), self.s(if wide { 14 } else { 8 }));
        let mut y = r.y + self.s(20) - self.side_scroll;
        let top = y;
        let root = match &self.page {
            Page::One(_, from) => (**from).clone(),
            p => p.clone(),
        };
        let item = |a: &mut App, c: &mut Canvas, y: i32, sign: Sign, name: &str, on: bool, act: Act| {
            let b = rect(r.x + pad, y, r.w - 2 * pad, step);
            if on {
                c.round(b, a.s(12), ACCENT);
            } else if a.pressed(act) {
                c.round(b, a.s(12), CARD);
            }
            let ink = if on { WHITE } else { SOFT };
            let box_ = if wide { rect(b.x + a.s(14), b.y, a.s(36), b.h) } else { b };
            icons::draw(c, box_, sign, a.s(30), ink);
            if wide {
                c.line(rect(b.x + a.s(64), b.y, b.w - a.s(76), b.h), name, a.s(24), false, ink);
            }
            a.hit(c, b, act);
        };
        for (k, (name, sign, page)) in PAGES.iter().enumerate() {
            item(self, c, y, *sign, name, *page == root, Act::Page(k));
            y += step;
        }
        y += self.s(20);
        if wide {
            c.line(rect(r.x + self.s(30), y, r.w - self.s(60), self.s(30)), "PLAYLISTS", self.s(18), false, DIM);
            y += self.s(38);
        } else {
            c.fill(rect(r.x + pad, y - self.s(10), r.w - 2 * pad, 1), LINE);
        }
        for k in 0..self.lib.playlists.len() {
            let name = self.lib.playlists[k].name.clone();
            item(self, c, y, Sign::Lines, &name, root == Page::List(k), Act::List(k));
            y += step;
        }
        item(self, c, y, Sign::Plus, "New playlist", false, Act::NewList);
        self.side_max = (y + step + self.s(20) - top - r.h).max(0);
        self.side_scroll = self.side_scroll.min(self.side_max);
    }

    // ---- middle ----

    fn draw_middle(&mut self, c: &mut Canvas, r: Rect) {
        self.hit(c, r, Act::Nothing);
        let pad = self.s(if r.w > self.s(560) { 30 } else { 16 });
        let area = rect(r.x + pad, r.y, r.w - 2 * pad, r.h);
        let top = if self.header() { self.draw_header(c, area) } else { self.draw_search(c, area) };
        let list = rect(r.x, top, r.w, r.bottom() - top);
        c.clip = list;
        let v = std::mem::take(&mut self.shown);
        let area = rect(area.x, list.y, area.w, list.h);
        let high = if self.page == Page::Radio && !v.stations.is_empty() {
            self.draw_stations(c, area, &v.stations)
        } else if v.songs.is_empty() && v.groups.is_empty() {
            self.draw_empty(c, area);
            0
        } else if self.grid() {
            self.draw_albums(c, area, &v.groups)
        } else if !v.groups.is_empty() {
            self.draw_groups(c, area, &v.groups)
        } else {
            self.draw_songs(c, area, &v.songs)
        };
        self.shown = v;
        self.scroll_max = (high + self.s(20) - list.h).max(0);
        self.scroll = self.scroll.min(self.scroll_max);
        if self.scroll_max > 0 {
            // A thin bar tells how far down it is.
            let all = self.scroll_max + list.h;
            let (bh, room) = ((list.h * list.h / all).max(self.s(40)), list.h - self.s(12));
            let y = list.y + self.s(6) + (room - bh).max(0) * self.scroll / self.scroll_max;
            c.round(rect(r.right() - self.s(10), y, self.s(5), bh), self.s(3), 0x4A505E);
        }
    }

    /// A box to type in.
    fn draw_field(&mut self, c: &mut Canvas, r: Rect, f: &Field, hint: &str, size: i32, on: bool) {
        if f.is_empty() {
            c.line(r, hint, size, false, DIM);
        }
        let t = f.to_string();
        let sel = f.selected();
        let x = |c: &mut Canvas, n: usize| r.x + c.fonts.width(&t[..n], size, false);
        if on && !sel.is_empty() {
            let (a, b) = (x(c, sel.start), x(c, sel.end));
            c.fill(rect(a, r.y + r.h / 5, b - a, r.h * 3 / 5).and(r), 0x24518C);
        }
        c.line(r, &t, size, false, TEXT);
        if on && sel.is_empty() {
            let at = x(c, f.at()).min(r.right());
            c.fill(rect(at, r.y + r.h / 5, self.s(2).max(1), r.h * 3 / 5), ACCENT);
            self.spot = f.spot((at, r.y + r.h / 5, r.h * 3 / 5), true, false);
        }
    }

    fn draw_search(&mut self, c: &mut Canvas, r: Rect) -> i32 {
        let b = rect(r.x, r.y + self.s(26), r.w, self.s(54));
        if self.typing {
            c.ring(b, self.s(14), self.s(2).max(1), ACCENT, FIELD);
        } else {
            c.round(b, self.s(14), FIELD);
        }
        icons::draw(c, rect(b.x + self.s(8), b.y, self.s(52), b.h), Sign::Find, self.s(30), DIM);
        let t = rect(b.x + self.s(64), b.y, b.w - self.s(124), b.h);
        let search = self.search.clone();
        self.draw_field(c, t, &search, if self.page == Page::Radio { "Search stations, or type an address" } else { "Search songs, albums, artists" }, self.s(24), self.typing);
        if self.typing {
            self.box_text = t.x;
        }
        self.hit(c, b, Act::Search);
        if !self.search.is_empty() {
            let x = rect(b.right() - self.s(56), b.y, self.s(56), b.h);
            icons::draw(c, x, Sign::Close, self.s(26), DIM);
            self.hit(c, x, Act::ClearSearch);
        }
        let y = b.bottom() + self.s(18);
        let size = self.s(21);
        let count = self.count();
        let cw = c.fonts.width(&count, size, false);
        let mut x = r.x;
        let radio = self.page == Page::Radio;
        if radio || self.page == Page::Songs {
            let (names, on) = if radio { (&BANDS[..], if self.search.is_empty() { self.band } else { usize::MAX }) } else { (&CHIPS[..], self.chip) };
            for (k, name) in names.iter().enumerate() {
                let w = c.fonts.width(name, size, false) + self.s(40);
                if x + w > r.right() {
                    break;
                }
                let b = rect(x, y, w, self.s(44));
                c.round(b, self.s(22), if k == on { ACCENT } else if self.pressed(Act::Chip(k)) { CARD } else { FIELD });
                c.centred(b, name, size, false, if k == on { WHITE } else { TEXT });
                self.hit(c, b, Act::Chip(k));
                x += w + self.s(10);
            }
        }
        if x + cw + self.s(20) < r.right() {
            let b = rect(r.x, y, r.w, self.s(44));
            if self.page == Page::Songs { c.right_text(b, &count, self.s(20), false, DIM) } else { c.line(b, &count, self.s(20), false, DIM) }
        }
        y + self.s(44) + self.s(12)
    }

    /// "128 songs · 8 h 14 min".
    fn count(&self) -> String {
        let v = &self.shown;
        if self.lib.scanning() && v.songs.is_empty() && v.groups.is_empty() {
            return "Looking for music...".into();
        }
        if self.page == Page::Radio {
            return match v.stations.len() {
                0 => String::new(),
                1 => "1 station".into(),
                n => format!("{n} stations"),
            };
        }
        let ms: u64 = v.songs.iter().map(|&i| self.lib.songs[i].ms).sum();
        let n = v.groups.len();
        let many = |one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        match self.page {
            Page::Albums => many("album"),
            Page::Artists => many("artist"),
            Page::Folders => many("folder"),
            _ if ms > 0 => format!("{} \u{b7} {}", crate::library::songs(v.songs.len()), long_time(ms)),
            _ => crate::library::songs(v.songs.len()),
        }
    }

    /// Of an album, playlist...: its cover, name, and Play and Shuffle.
    fn draw_header(&mut self, c: &mut Canvas, r: Rect) -> i32 {
        let (title, sub) = match &self.page {
            Page::One(g, _) => (g.name.clone(), if self.shown.songs.iter().all(|&i| g.sub != self.lib.songs[i].album_by() && g.sub != "Various artists") { String::new() } else { g.sub.clone() }),
            Page::List(k) => (self.lib.playlists.get(*k).map_or(String::new(), |p| p.name.clone()), String::new()),
            Page::Queue => ("Queue".into(), String::new()),
            _ => ("Favourites".into(), String::new()),
        };
        let y = r.y + self.s(26);
        let side = self.s(120);
        let mut x = r.x;
        if matches!(self.page, Page::One(..)) {
            let b = rect(x - self.s(8), y, self.s(48), side);
            icons::draw(c, b, Sign::Back, self.s(32), if self.pressed(Act::Back) { WHITE } else { DIM });
            self.hit(c, b, Act::Back);
            x += self.s(48);
        }
        let art = rect(x, y, side, side);
        if let Some(&i) = self.shown.songs.first() {
            let p = self.covers.get(&self.lib.songs[i], side as usize);
            cover::draw(c, &p, art, self.s(14), BG);
        } else {
            c.round(art, self.s(14), FIELD);
            icons::draw(c, art, Sign::Note, self.s(52), DIM);
        }
        let x = art.right() + self.s(22);
        let w = r.right() - x;
        c.line(rect(x, y - self.s(4), w, self.s(40)), &title, self.s(30), true, TEXT);
        let count = self.count();
        let sub = if sub.is_empty() { count } else { format!("{sub} \u{b7} {count}") };
        c.line(rect(x, y + self.s(34), w, self.s(28)), &sub, self.s(20), false, DIM);
        let mut bx = x;
        let mut button = |a: &mut App, c: &mut Canvas, t: &str, sign: Sign, paper: u32, act: Act| {
            let tw = c.fonts.width(t, a.s(21), true);
            let b = rect(bx, y + side - a.s(46), tw + a.s(if t.is_empty() { 46 } else { 70 }), a.s(46));
            if b.right() > r.right() {
                return;
            }
            c.round(b, a.s(23), if a.pressed(act) { mix(paper, WHITE, 40) } else { paper });
            icons::draw(c, if t.is_empty() { b } else { rect(b.x + a.s(10), b.y, a.s(36), b.h) }, sign, a.s(24), WHITE);
            c.line(rect(b.x + a.s(50), b.y, tw + 2, b.h), t, a.s(21), true, WHITE);
            a.hit(c, b, act);
            bx = b.right() + a.s(10);
        };
        if !self.shown.songs.is_empty() && self.page != Page::Queue {
            button(self, c, "Play", Sign::Play, ACCENT, Act::PlayAll);
            button(self, c, "Shuffle", Sign::Shuffle, 0x343A48, Act::ShuffleAll);
        }
        if self.page == Page::Queue && !self.queue.songs.is_empty() {
            button(self, c, "Clear", Sign::Close, 0x343A48, Act::Do(Cmd::ClearQueue));
        }
        if self.page != Page::Favourites && (!self.shown.songs.is_empty() || matches!(self.page, Page::List(_))) {
            button(self, c, "", Sign::More, 0x343A48, Act::PageMenu);
        }
        art.bottom() + self.s(18)
    }

    fn draw_empty(&mut self, c: &mut Canvas, r: Rect) {
        let looking = self.lib.scanning() && !matches!(self.page, Page::List(_) | Page::Queue);
        let mut again = false;
        let (title, sub) = if self.page == Page::Radio {
            match &self.unfound {
                _ if self.ask().is_none() && self.search.is_empty() => ("No stations kept yet", "Tap a station's heart to find it here."),
                _ if self.ask().is_none() => ("Search all stations", "Type two letters or more, or the address of a station."),
                _ if self.asked != self.ask() => ("Looking for stations...", ""),
                Some(why) => {
                    again = true;
                    ("The list of stations can't be reached", why.as_str())
                }
                None => ("Nothing found", "Try fewer letters."),
            }
        } else if !self.search.is_empty() {
            ("Nothing found", "Try fewer letters.")
        } else if looking {
            ("Looking for music...", "")
        } else {
            match self.page {
                Page::Favourites => ("No favourites yet", "Tap the heart while a song plays, or hold a song."),
                Page::List(_) => ("This playlist is empty", "Hold a song and pick Add to a playlist."),
                Page::Queue => ("Nothing is waiting to play", "Pick a song, or hold one and pick Add to the queue."),
                Page::Songs if self.chip == 2 => ("Nothing played yet", "The songs you play most show here."),
                _ => ("No music yet", "Copy songs into a folder on this device, such as Music. They show here by themselves."),
            }
        };
        let y = r.y + (r.h / 2 - self.s(110)).max(self.s(10));
        icons::draw(c, rect(r.x, y, r.w, self.s(70)), if self.page == Page::Radio { Sign::Radio } else { Sign::Note }, self.s(64), 0x4A505E);
        c.centred(rect(r.x, y + self.s(84), r.w, self.s(34)), title, self.s(26), true, SOFT);
        for (k, l) in c.fonts.wrap(sub, self.s(21), false, r.w.min(self.s(620))).iter().enumerate() {
            c.centred(rect(r.x, y + self.s(126 + 30 * k as i32), r.w, self.s(30)), l, self.s(21), false, DIM);
        }
        if again {
            let b = rect(r.x + (r.w - self.s(180)) / 2, y + self.s(200), self.s(180), self.s(50));
            c.round(b, self.s(25), if self.pressed(Act::Again) { mix(ACCENT, WHITE, 40) } else { ACCENT });
            c.centred(b, "Try again", self.s(21), true, WHITE);
            self.hit(c, b, Act::Again);
        }
    }

    /// Which rows of `n`, `row` high, are to be seen in `r`.
    fn seen(&self, r: Rect, n: usize, row: i32) -> std::ops::Range<usize> {
        let first = (self.scroll / row).max(0) as usize;
        first.min(n)..((self.scroll + r.h) / row + 1).max(0).min(n as i32) as usize
    }

    fn draw_songs(&mut self, c: &mut Canvas, r: Rect, v: &[Id]) -> i32 {
        let row = self.s(78);
        let on = self.queue.song();
        for k in self.seen(r, v.len(), row) {
            let i = v[k];
            let b = rect(r.x, r.y + k as i32 * row - self.scroll, r.w, row);
            let now = if self.page == Page::Queue { k == self.queue.at } else { on == Some(i) };
            let paper = if now { ROW } else if self.pressed(Act::Song(k)) || self.pressed(Act::More(k)) { CARD } else { BG };
            if paper != BG {
                c.round(b, self.s(12), paper);
            } else {
                c.fill(rect(b.x + self.s(14), b.bottom() - 1, b.w - self.s(28), 1), LINE);
            }
            let s = &self.lib.songs[i];
            let art = rect(b.x + self.s(14), b.y + self.s(12), self.s(54), self.s(54));
            let p = self.covers.get(s, art.w as usize);
            cover::draw(c, &p, art, self.s(8), paper);
            if now {
                // What plays has its sign on the cover.
                c.round_a(art, self.s(8), 0, 110);
                icons::draw(c, art, if self.queue.playing { Sign::Speaker } else { Sign::Pause }, self.s(28), WHITE);
            }
            let more = rect(b.right() - self.s(56), b.y, self.s(56), b.h);
            icons::draw(c, more, Sign::More, self.s(26), DIM);
            let tr = rect(more.x - self.s(70), b.y, self.s(70), b.h);
            c.right_text(tr, &time(s.ms), self.s(20), false, DIM);
            let x = art.right() + self.s(16);
            let heart = if s.favourite { self.s(34) } else { 0 };
            let w = tr.x - x - self.s(10) - heart;
            if s.favourite {
                icons::draw(c, rect(tr.x - heart, b.y, heart, b.h), Sign::HeartFull, self.s(20), RED);
            }
            let ink = if s.gone { DIM } else if now { PLAYING } else { TEXT };
            c.line(rect(x, b.y + self.s(10), w, self.s(32)), &s.title, self.s(24), now, ink);
            let sub = if s.album.is_empty() { s.by().to_string() } else { format!("{} \u{b7} {}", s.by(), s.album) };
            c.line(rect(x, b.y + self.s(42), w, self.s(26)), &sub, self.s(19), false, if now { 0xA9BEDD } else { DIM });
            self.hit(c, b, Act::Song(k));
            self.hit(c, more, Act::More(k));
        }
        v.len() as i32 * row
    }

    /// A station as a song without a file: that gives it a picture made up from its name.
    fn as_song(s: &Station) -> crate::library::Song {
        crate::library::Song { title: s.name.clone(), ..Default::default() }
    }

    fn draw_stations(&mut self, c: &mut Canvas, r: Rect, v: &[Station]) -> i32 {
        let row = self.s(78);
        let on = self.radio.station.as_ref().filter(|_| self.on_air).map(|s| s.url.clone());
        for k in self.seen(r, v.len(), row) {
            let s = &v[k];
            let b = rect(r.x, r.y + k as i32 * row - self.scroll, r.w, row);
            let now = on.as_ref() == Some(&s.url);
            let paper = if now { ROW } else if self.pressed(Act::Station(k)) || self.pressed(Act::Keep(k)) { CARD } else { BG };
            if paper != BG {
                c.round(b, self.s(12), paper);
            } else {
                c.fill(rect(b.x + self.s(14), b.bottom() - 1, b.w - self.s(28), 1), LINE);
            }
            let art = rect(b.x + self.s(14), b.y + self.s(12), self.s(54), self.s(54));
            let p = self.covers.made(&Self::as_song(s), art.w as usize);
            cover::draw(c, &p, art, art.w / 2, paper);
            if now {
                c.round_a(art, art.w / 2, 0, 110);
                icons::draw(c, art, if self.radio.playing() { Sign::Speaker } else { Sign::Play }, self.s(26), WHITE);
            }
            let heart = rect(b.right() - self.s(60), b.y, self.s(60), b.h);
            let (sign, ink) = if self.is_mine(s) { (Sign::HeartFull, RED) } else { (Sign::Heart, DIM) };
            icons::draw(c, heart, sign, self.s(26), ink);
            let x = art.right() + self.s(16);
            let w = heart.x - x - self.s(8);
            c.line(rect(x, b.y + self.s(10), w, self.s(32)), &s.name, self.s(24), now, if now { PLAYING } else { TEXT });
            c.line(rect(x, b.y + self.s(42), w, self.s(26)), &s.about(), self.s(19), false, if now { 0xA9BEDD } else { DIM });
            self.hit(c, b, Act::Station(k));
            self.hit(c, heart, Act::Keep(k));
        }
        v.len() as i32 * row
    }

    /// What the radio plays, or how far it is.
    fn air_line(&self) -> &str {
        match self.radio.on {
            On::Off => "Stopped",
            On::Tuning => "Connecting...",
            On::Air if self.radio.title.is_empty() => "On air",
            On::Air => &self.radio.title,
        }
    }

    fn draw_groups(&mut self, c: &mut Canvas, r: Rect, v: &[Group]) -> i32 {
        let row = self.s(78);
        for k in self.seen(r, v.len(), row) {
            let g = &v[k];
            let b = rect(r.x, r.y + k as i32 * row - self.scroll, r.w, row);
            let paper = if self.pressed(Act::Group(k)) { CARD } else { BG };
            c.round(b, self.s(12), paper);
            c.fill(rect(b.x + self.s(14), b.bottom() - 1, b.w - self.s(28), 1), LINE);
            let art = rect(b.x + self.s(14), b.y + self.s(12), self.s(54), self.s(54));
            let round = if self.page == Page::Artists { art.w / 2 } else { self.s(8) };
            let p = self.covers.get(&self.lib.songs[g.songs[0]], art.w as usize);
            cover::draw(c, &p, art, round, paper);
            let x = art.right() + self.s(16);
            let w = b.right() - x - self.s(56);
            c.line(rect(x, b.y + self.s(10), w, self.s(32)), &g.name, self.s(24), false, TEXT);
            c.line(rect(x, b.y + self.s(42), w, self.s(26)), &g.sub, self.s(19), false, DIM);
            self.hit(c, b, Act::Group(k));
        }
        v.len() as i32 * row
    }

    fn draw_albums(&mut self, c: &mut Canvas, r: Rect, v: &[Group]) -> i32 {
        let gap = self.s(22);
        let cols = ((r.w + gap) / (self.s(180) + gap)).max(2);
        let side = (r.w - (cols - 1) * gap) / cols;
        let row = side + self.s(82);
        let rows = (v.len() as i32 + cols - 1) / cols;
        for y in self.seen(r, rows as usize, row) {
            for (x, g) in v.iter().skip(y * cols as usize).take(cols as usize).enumerate() {
                let k = y * cols as usize + x;
                let b = rect(r.x + x as i32 * (side + gap), r.y + self.s(6) + y as i32 * row - self.scroll, side, row - self.s(16));
                let art = rect(b.x, b.y, side, side);
                let p = self.covers.get(&self.lib.songs[g.songs[0]], side as usize);
                cover::draw(c, &p, art, self.s(14), BG);
                if self.pressed(Act::Group(k)) {
                    c.round_a(art, self.s(14), 0, 80);
                }
                c.line(rect(b.x + 2, art.bottom() + self.s(6), side - 2, self.s(30)), &g.name, self.s(22), false, TEXT);
                c.line(rect(b.x + 2, art.bottom() + self.s(35), side - 2, self.s(26)), &g.sub, self.s(18), false, DIM);
                self.hit(c, b, Act::Group(k));
            }
        }
        rows * row
    }

    // ---- what plays ----

    fn slider(&self, c: &mut Canvas, r: Rect, part: f32, busy: bool) {
        self.slider_in(c, r, part, busy, ACCENT);
    }

    fn slider_in(&self, c: &mut Canvas, r: Rect, part: f32, busy: bool, ink: u32) {
        let th = self.s(8).max(2);
        let bar = rect(r.x, r.y + (r.h - th) / 2, r.w, th);
        c.round(bar, th / 2, TRACK);
        let x = (r.w as f32 * part.clamp(0.0, 1.0)) as i32;
        c.round(rect(bar.x, bar.y, x.max(th), th), th / 2, ink);
        let k = self.s(if busy { 32 } else { 26 });
        c.round(rect(r.x + x - k / 2, r.y + (r.h - k) / 2, k, k), k / 2, WHITE);
    }

    /// The volume. With the booster it has a mark at 100% and another colour above it.
    fn volume_slider(&self, c: &mut Canvas, held: bool) {
        let (r, v) = (self.volume_bar, if self.vol.1 { 0 } else { self.vol.0 });
        if self.loudest > 100 {
            c.fill(rect(r.x + r.w * 100 / self.loudest as i32 - 1, r.y + (r.h - self.s(20)) / 2, self.s(3).max(2), self.s(20)), DIM);
        }
        self.slider_in(c, r, v as f32 / self.loudest as f32, held, if v > 100 { crate::LOUD } else { ACCENT });
    }

    /// Where the song is (ms), how long it is, and that as a part of 1.
    fn progress(&self) -> (u64, u64, f32) {
        let len = self.queue.length(&self.lib);
        let at = self.seeking.unwrap_or(self.queue.ms).min(len.max(self.queue.ms));
        (at, len, if len > 0 { at as f32 / len as f32 } else { 0.0 })
    }

    fn round_button(&mut self, c: &mut Canvas, r: Rect, sign: Sign, size: i32, ink: u32, act: Act) {
        let ink = if self.pressed(act) { mix(ink, WHITE, 120) } else { ink };
        icons::draw(c, r, sign, size, ink);
        self.hit(c, r, act);
    }

    fn play_button(&mut self, c: &mut Canvas, r: Rect) {
        c.round(r, r.w / 2, if self.pressed(Act::Do(Cmd::Play)) { 0xD5D8DE } else { WHITE });
        let playing = self.playing();
        // (The triangle's weight is on its left.)
        let at = if playing { r } else { rect(r.x + r.w / 40, r.y, r.w, r.h) };
        icons::draw(c, at, if playing { Sign::Pause } else { Sign::Play }, r.w * 42 / 100, 0x15171D);
        self.hit(c, r, Act::Do(Cmd::Play));
    }

    fn draw_panel(&mut self, c: &mut Canvas, r: Rect) {
        c.fill(r, SIDE);
        c.fill(rect(r.x, r.y, 1, r.h), LINE);
        self.hit(c, r, Act::Nothing);
        let pad = self.s(30);
        let (x, w) = (r.x + pad, r.w - 2 * pad);
        let art = w.min(r.h - self.s(520)).max(self.s(120));
        let a = rect(x + (w - art) / 2, r.y + pad, art, art);
        if let Some(s) = self.radio.station.clone().filter(|_| self.on_air) {
            return self.draw_air(c, r, a, &s);
        }
        let song = self.queue.song().map(|i| self.lib.songs[i].clone());
        if let Some(s) = &song {
            let p = self.covers.get(s, art as usize);
            cover::draw(c, &p, a, self.s(22), SIDE);
        } else {
            c.round(a, self.s(22), FIELD);
            icons::draw(c, a, Sign::Note, art / 3, 0x4A505E);
        }
        let mut y = a.bottom() + self.s(26);
        let title = song.as_ref().map_or("Nothing plays", |s| &s.title);
        let tr = rect(x + self.s(40), y, w - self.s(80), self.s(46));
        c.centred(tr, title, self.s(32), true, TEXT);
        if let Some(s) = &song {
            let (sign, ink) = if s.favourite { (Sign::HeartFull, RED) } else { (Sign::Heart, DIM) };
            self.round_button(c, rect(r.right() - pad - self.s(36), y, self.s(46), self.s(46)), sign, self.s(28), ink, Act::Do(Cmd::Favourite));
        }
        y += self.s(46);
        let sub = song.as_ref().map_or("Pick a song to start".into(), |s| if s.album.is_empty() { s.by().to_string() } else { format!("{} \u{b7} {}", s.by(), s.album) });
        c.centred(rect(x, y, w, self.s(34)), &sub, self.s(23), false, DIM);
        y += self.s(40);
        let (at, len, part) = self.progress();
        self.seek_bar = rect(x, y, w, self.s(36));
        self.slider(c, self.seek_bar, part, self.seeking.is_some());
        self.hit(c, self.seek_bar.inset(-self.s(4)), Act::Seek);
        y += self.s(36);
        let t = rect(x, y, w, self.s(26));
        c.line(t, &time(at), self.s(19), false, DIM);
        c.right_text(t, &if len > 0 { format!("-{}", time(len.saturating_sub(at))) } else { String::new() }, self.s(19), false, DIM);
        if let Some(s) = song.as_ref().filter(|s| s.rate > 0) {
            let k = s.rate as f32 / 1000.0;
            let rate = if s.rate % 1000 == 0 { format!("{k:.0}") } else { format!("{k:.1}") };
            c.centred(t, &format!("{} \u{b7} {rate} kHz", s.format), self.s(19), false, DIM);
        }
        y += self.s(26);
        let row = rect(x, y, w, self.s(104));
        self.draw_buttons(c, row);
        y += row.h + self.s(6);
        self.draw_volume(c, rect(x, y, w, self.s(56)));
        y += self.s(56);
        let last = rect(x, y, w, self.s(56));
        if last.bottom() <= r.bottom() {
            let q = c.fonts.width("Queue", self.s(21), false);
            let next = self.queue.next_song().map(|i| self.lib.songs[i].title.clone());
            c.line(rect(x, last.y, w - q - self.s(20), last.h), &next.map_or(String::new(), |t| format!("Up next: {t}")), self.s(20), false, DIM);
            let b = rect(last.right() - q, last.y, q, last.h);
            c.line(b, "Queue", self.s(21), self.page == Page::Queue, ACCENT);
            self.hit(c, b.inset(-self.s(4)), Act::Do(Cmd::Queue));
        }
    }

    /// The panel while the radio plays.
    fn draw_air(&mut self, c: &mut Canvas, r: Rect, a: Rect, s: &Station) {
        let pad = self.s(30);
        let (x, w) = (r.x + pad, r.w - 2 * pad);
        let p = self.covers.made(&Self::as_song(s), a.w as usize);
        cover::draw(c, &p, a, self.s(22), SIDE);
        let mut y = a.bottom() + self.s(26);
        c.centred(rect(x + self.s(40), y, w - self.s(80), self.s(46)), &s.name, self.s(30), true, TEXT);
        let (sign, ink) = if self.is_mine(s) { (Sign::HeartFull, RED) } else { (Sign::Heart, DIM) };
        self.round_button(c, rect(r.right() - pad - self.s(36), y, self.s(46), self.s(46)), sign, self.s(28), ink, Act::Do(Cmd::Favourite));
        y += self.s(46);
        // (Titles are long: two lines of them.)
        let line = self.air_line().to_string();
        for l in c.fonts.wrap(&line, self.s(22), false, w).iter().take(2) {
            c.centred(rect(x, y, w, self.s(30)), l, self.s(22), false, DIM);
            y += self.s(30);
        }
        y = a.bottom() + self.s(142);
        self.seek_bar = Rect::default();
        let live = self.radio.on == On::Air;
        let t = if live { format!("LIVE \u{b7} {}", time(self.second * 1000)) } else { "LIVE".into() };
        let tw = c.fonts.width(&t, self.s(19), true) + self.s(44);
        let b = rect(x + (w - tw) / 2, y, tw, self.s(34));
        c.round(b, self.s(17), FIELD);
        c.round(rect(b.x + self.s(14), b.y + self.s(12), self.s(10), self.s(10)), self.s(5), if live { RED } else { DIM });
        c.line(rect(b.x + self.s(32), b.y, tw, b.h), &t, self.s(19), true, if live { TEXT } else { DIM });
        y += self.s(44);
        self.draw_buttons(c, rect(x, y, w, self.s(104)));
        y += self.s(110);
        self.draw_volume(c, rect(x, y, w, self.s(56)));
        y += self.s(56);
        let last = rect(x, y, w, self.s(56));
        if last.bottom() <= r.bottom() {
            c.centred(last, &s.about(), self.s(19), false, DIM);
        }
    }

    /// Shuffle, back, play, on, repeat.
    fn draw_buttons(&mut self, c: &mut Canvas, r: Rect) {
        let big = self.s(88).min(r.h);
        let mid = r.x + r.w / 2;
        let at = |x: i32, w: i32| rect(x - w / 2, r.y + (r.h - w) / 2, w, w);
        let (step, size) = (self.s(82), self.s(64));
        self.play_button(c, at(mid, big));
        self.round_button(c, at(mid - step, size), Sign::Previous, self.s(30), TEXT, Act::Do(Cmd::Previous));
        self.round_button(c, at(mid + step, size), Sign::Next, self.s(30), TEXT, Act::Do(Cmd::Next));
        if self.on_air {
            return;
        }
        let ink = |on: bool| if on { ACCENT } else { DIM };
        let side = self.s(152).min(r.w / 2 - size / 2);
        self.round_button(c, at(mid - side, size), Sign::Shuffle, self.s(32), ink(self.queue.shuffle), Act::Do(Cmd::Shuffle));
        let sign = if self.queue.repeat == Repeat::One { Sign::RepeatOne } else { Sign::Repeat };
        self.round_button(c, at(mid + side, size), sign, self.s(32), ink(self.queue.repeat != Repeat::Off), Act::Do(Cmd::Repeat));
    }

    fn draw_volume(&mut self, c: &mut Canvas, r: Rect) {
        let b = rect(r.x, r.y, self.s(46), r.h);
        self.round_button(c, b, if self.vol.1 || self.vol.0 == 0 { Sign::Muted } else { Sign::Speaker }, self.s(30), SOFT, Act::Mute);
        self.volume_bar = rect(b.right() + self.s(14), r.y, r.w - b.w - self.s(24), r.h);
        let held = self.press.as_ref().is_some_and(|p| p.drag == Drag::Volume);
        self.volume_slider(c, held);
        self.hit(c, self.volume_bar.inset(-self.s(4)), Act::Volume);
    }

    /// The narrow window's bar.
    fn draw_bar(&mut self, c: &mut Canvas, r: Rect) {
        c.fill(r, SIDE);
        c.fill(rect(r.x, r.y, r.w, 1), LINE);
        self.hit(c, r, Act::Nothing);
        self.volume_bar = Rect::default();
        let station = self.radio.station.clone().filter(|_| self.on_air);
        let (at, len, part) = self.progress();
        self.seek_bar = Rect::default();
        if station.is_none() {
            self.seek_bar = rect(r.x + self.s(20), r.y + self.s(4), r.w - self.s(40), self.s(30));
            self.slider(c, self.seek_bar, part, self.seeking.is_some());
            self.hit(c, rect(r.x, r.y - self.s(6), r.w, self.s(40)), Act::Seek);
        }
        let y = r.y + self.s(36);
        let art = rect(r.x + self.s(20), y + self.s(6), self.s(62), self.s(62));
        let song = self.queue.song().map(|i| self.lib.songs[i].clone());
        if let Some(s) = &station {
            let p = self.covers.made(&Self::as_song(s), art.w as usize);
            cover::draw(c, &p, art, art.w / 2, SIDE);
        } else if let Some(s) = &song {
            let p = self.covers.get(s, art.w as usize);
            cover::draw(c, &p, art, self.s(10), SIDE);
        } else {
            c.round(art, self.s(10), FIELD);
            icons::draw(c, art, Sign::Note, self.s(30), DIM);
        }
        let size = self.s(60);
        let mut x = r.right() - self.s(12) - size;
        let by = y + (self.s(74) - size) / 2;
        let mut place = |w: i32| {
            let b = rect(x, by, size, size);
            x -= w;
            b
        };
        let ink = |on: bool| if on { ACCENT } else { DIM };
        if r.w > self.s(700) && station.is_none() {
            let sign = if self.queue.repeat == Repeat::One { Sign::RepeatOne } else { Sign::Repeat };
            let b = place(size + self.s(6));
            self.round_button(c, b, sign, self.s(30), ink(self.queue.repeat != Repeat::Off), Act::Do(Cmd::Repeat));
            let b = place(size + self.s(6));
            self.round_button(c, b, Sign::Shuffle, self.s(30), ink(self.queue.shuffle), Act::Do(Cmd::Shuffle));
        }
        let b = place(size + self.s(6));
        self.round_button(c, b, Sign::Lines, self.s(30), ink(self.page == Page::Queue), Act::Do(Cmd::Queue));
        let b = place(size + self.s(10));
        self.round_button(c, b, Sign::Next, self.s(30), TEXT, Act::Do(Cmd::Next));
        let b = place(size + self.s(10));
        self.play_button(c, b);
        let b = place(size);
        self.round_button(c, b, Sign::Previous, self.s(30), TEXT, Act::Do(Cmd::Previous));
        let tx = art.right() + self.s(16);
        let w = b.x - tx - self.s(8);
        if w > self.s(60) {
            let title = station.as_ref().map(|s| &s.name).or(song.as_ref().map(|s| &s.title));
            c.line(rect(tx, y + self.s(6), w, self.s(32)), title.map_or("Nothing plays", |t| t), self.s(23), true, TEXT);
            let sub = match (&station, &song) {
                (Some(_), _) => self.air_line().to_string(),
                (_, Some(s)) => format!("{} / {} \u{b7} {}", time(at), time(len), s.by()),
                _ => String::new(),
            };
            c.line(rect(tx, y + self.s(38), w, self.s(28)), &sub, self.s(19), false, DIM);
        }
    }

    // ---- over the window ----

    fn draw_menu(&mut self, c: &mut Canvas, bottom: i32) {
        let Some(m) = self.menu.take() else { return };
        self.hit(c, rect(0, 0, self.w, self.h), Act::Outside);
        let row = self.s(56);
        let w = m.items.iter().map(|i| c.fonts.width(&i.0, self.s(22), false)).max().unwrap_or(0).clamp(self.s(220), self.w - self.s(100)) + self.s(48);
        let all = m.items.len() as i32 * row;
        let h = all.min(bottom - self.s(40));
        let scroll = m.scroll.min(all - h);
        let x = m.at.0.min(self.w - w - self.s(12)).max(self.s(12));
        let y = m.at.1.min(bottom - h - self.s(20)).max(self.s(12));
        let r = rect(x, y, w, h + self.s(12));
        c.round_a(rect(r.x - 3, r.y - 1, r.w + 6, r.h + 6), self.s(18), 0, 70);
        c.ring(r, self.s(16), 1, 0x3A404D, CARD);
        self.hit(c, r, Act::Nothing);
        let was = c.clip;
        c.clip = rect(r.x, r.y + self.s(6), r.w, h);
        for (k, (t, _)) in m.items.iter().enumerate() {
            let b = rect(r.x + self.s(6), r.y + self.s(6) + k as i32 * row - scroll, r.w - self.s(12), row);
            if self.pressed(Act::Item(k)) {
                c.round(b, self.s(10), ACCENT);
            }
            let bad = t.starts_with("Delete");
            c.line(rect(b.x + self.s(18), b.y, b.w - self.s(30), b.h), t, self.s(22), false, if bad && !self.pressed(Act::Item(k)) { 0xFF8A8D } else { TEXT });
            self.hit(c, b, Act::Item(k));
        }
        c.clip = was;
        self.menu = Some(Menu { scroll, ..m });
    }

    fn draw_sheet(&mut self, c: &mut Canvas, r: Rect) {
        let Some(s) = self.sheet.take() else { return };
        self.hit(c, r, Act::Nothing);
        let w = self.s(620).min(r.w - self.s(40));
        let lines = c.fonts.wrap(&s.title, self.s(26), true, w - self.s(60));
        let th = lines.len() as i32 * self.s(36);
        let h = th + self.s(if s.name.is_some() { 200 } else { 130 });
        let b = rect((r.w - w) / 2, ((r.h - h) / 2).max(self.s(8)), w, h);
        c.ring(b, self.s(22), 1, 0x3A404D, CARD);
        let (x, inner) = (b.x + self.s(30), w - self.s(60));
        for (k, l) in lines.iter().enumerate() {
            c.line(rect(x, b.y + self.s(24) + k as i32 * self.s(36), inner, self.s(36)), l, self.s(26), true, TEXT);
        }
        let mut y = b.y + self.s(24) + th + self.s(12);
        if let Some(f) = &s.name {
            let fr = rect(x, y, inner, self.s(56));
            c.ring(fr, self.s(12), self.s(2).max(1), ACCENT, BG);
            let t = rect(fr.x + self.s(18), fr.y, fr.w - self.s(36), fr.h);
            self.draw_field(c, t, f, "Name", self.s(24), true);
            self.box_text = t.x;
            self.hit(c, fr, Act::Name);
            y += self.s(56) + self.s(14);
        }
        let (yes, paper) = match s.then {
            Then::NewList(_) => ("Create", ACCENT),
            Then::Rename(_) => ("Rename", ACCENT),
            Then::Delete(_) => ("Delete", RED),
        };
        let bw = self.s(160);
        for (k, (t, paper, act)) in [("Cancel", 0x343A48, Act::No), (yes, paper, Act::Yes)].into_iter().enumerate() {
            let q = rect(b.right() - self.s(30) - bw * (2 - k as i32) - self.s(12) * (1 - k as i32), y, bw, self.s(54));
            c.round(q, self.s(14), if self.pressed(act) { mix(paper, WHITE, 40) } else { paper });
            c.centred(q, t, self.s(23), true, WHITE);
            self.hit(c, q, act);
        }
        self.sheet = Some(s);
    }

    fn draw_keys(&mut self, c: &mut Canvas, r: Rect) {
        c.fill(r, 0x171A22);
        self.hits.push((r, Act::Nothing));
        let g = self.s(8);
        for (b, k, cap) in keys::keys(r, self.keys_page, self.shift, g) {
            let act = Act::Key(k);
            let on = self.press.as_ref().is_some_and(|p| p.act == act) || k == Key::Shift && self.shift || k == Key::Enter;
            c.round(b, self.s(10), if on { ACCENT } else if matches!(k, Key::Char(_)) { 0x3A404F } else { 0x272C38 });
            match cap {
                Cap::Letter(ch) => c.centred(b, ch.encode_utf8(&mut [0; 4]), self.s(25), false, WHITE),
                Cap::Word(t) => c.centred(b, t, self.s(21), false, 0xB9BECA),
                Cap::Icon(i) => c.icon(b, i, self.s(26), WHITE),
            }
            // No gaps between keys for a finger to fall in.
            self.hits.push((rect(b.x - g / 2, b.y - g / 2, b.w + g, b.h + g), act));
        }
    }

    // ---- what the desktop is told ----

    /// The names of the icons, for the pointer.
    fn tip(&self, a: Act) -> Option<String> {
        let narrow = self.layout().side.w <= self.s(200);
        Some(
            match a {
                Act::Page(k) if narrow => PAGES[k].0,
                Act::List(k) if narrow => return self.lib.playlists.get(k).map(|p| p.name.clone()),
                Act::NewList if narrow => "New playlist",
                Act::ClearSearch => "Clear the search",
                Act::More(_) | Act::PageMenu => "More",
                Act::Back => "Back",
                Act::Mute => if self.vol.1 { "Sound on" } else { "Mute" },
                Act::Do(Cmd::Play) if self.on_air => if self.playing() { "Stop" } else { "Play" },
                Act::Do(Cmd::Next) if self.on_air => "Next station",
                Act::Do(Cmd::Previous) if self.on_air => "Previous station",
                Act::Do(Cmd::Play) => if self.playing() { "Pause" } else { "Play" },
                Act::Do(Cmd::Next) => "Next song",
                Act::Do(Cmd::Previous) => "Previous song",
                Act::Keep(k) => if self.shown.stations.get(k).is_some_and(|s| self.is_mine(s)) { "Remove from My stations" } else { "Add to My stations" },
                Act::Do(Cmd::Shuffle) => "Shuffle",
                Act::Do(Cmd::Repeat) => match self.queue.repeat {
                    Repeat::Off => "Repeat",
                    Repeat::All => "Repeat: all songs",
                    Repeat::One => "Repeat: this song",
                },
                Act::Do(Cmd::Queue) if !self.layout().tall => "Queue",
                Act::Do(Cmd::Favourite) => "Favourite",
                Act::Key(Key::Hide) => "Hide the keys",
                _ => return None,
            }
            .into(),
        )
    }

    /// Lines for the desktop: what plays (for its card in Control Centre), what is where,
    /// and facts for the tests.
    pub fn report(&self) -> String {
        let b = |v: bool| v as u8;
        let mut o = String::new();
        if let Some(s) = self.radio.station.as_ref().filter(|_| self.on_air) {
            let title = if self.radio.on == On::Air && !self.radio.title.is_empty() { &self.radio.title } else { &s.name };
            let _ = write!(o, "song {title}\nartist {}\nradio {:?}\nstation {}\n", if *title == s.name { self.air_line() } else { &s.name }, self.radio.on, s.name);
        } else if let Some(s) = self.queue.song().map(|i| &self.lib.songs[i]) {
            let _ = write!(o, "song {}\nartist {}\nposition {}\nlength {}\n", s.title, s.by(), self.queue.ms / 1000, s.ms / 1000);
        }
        let _ = write!(
            o,
            "playing {}\nat {}\nqueue {}\nshuffle {}\nrepeat {:?}\nsongs {}\nshown {}\nscanning {}\nlists {}\nsheet {}\nmenu {}\nkeys {}\npage {}\n",
            b(self.playing()), self.queue.at, self.queue.songs.len(), b(self.queue.shuffle), self.queue.repeat, self.lib.there().len(), self.shown.songs.len().max(self.shown.groups.len()).max(self.shown.stations.len()), b(self.lib.scanning()), self.lib.playlists.len(),
            if self.sheet.is_some() { "open" } else { "none" }, b(self.menu.is_some()), b(self.keys),
            match &self.page {
                Page::One(g, _) => g.name.clone(),
                Page::List(k) => format!("List{k}"),
                p => format!("{p:?}"),
            }
        );
        o.push_str(&self.spot);
        for (r, a) in &self.hits {
            if matches!(a, Act::Nothing | Act::Outside) {
                continue;
            }
            let _ = writeln!(o, "hit {} {} {} {} {}", r.x, r.y, r.w, r.h, format!("{a:?}").replace(' ', ""));
            if let Some(t) = self.tip(*a) {
                let _ = writeln!(o, "tip {} {} {} {} {t}", r.x, r.y, r.w, r.h);
            }
        }
        o
    }

    /// The playing song's cover, `side` wide with its corners `round` against `paper`, when it
    /// is another than the last time.
    pub fn new_cover(&mut self, side: i32, round: i32, paper: u32) -> Option<Vec<u32>> {
        let station = self.radio.station.as_ref().filter(|_| self.on_air).map(Self::as_song);
        let radio = station.is_some();
        let s = station.or_else(|| self.queue.song().map(|i| self.lib.songs[i].clone()))?;
        let k = cover::key(&s) + if radio { &s.title } else { "" };
        let waited = self.covers.wanted.len();
        let p = if radio { self.covers.made(&s, side as usize) } else { self.covers.get(&s, side as usize) };
        let real = self.covers.wanted.len() == waited && !self.covers.wanted.iter().any(|w| w.0 == k);
        let name = format!("{k}{real}");
        if self.told.as_ref() == Some(&name) {
            return None;
        }
        self.told = Some(name);
        let mut px = vec![crate::look::paper(paper); (side * side) as usize];
        let all = rect(0, 0, side, side);
        cover::draw(&mut Canvas { px: &mut px, w: side, h: side, clip: all, fonts: &mut self.fonts }, &p, all, round, paper);
        Some(px)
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

    /// Hold it instead.
    pub fn tap_long(&mut self, host: &mut dyn Host, a: Act) {
        self.tick(host);
        let r = self.hits.iter().rev().find(|h| h.1 == a).map_or(Rect::default(), |h| h.0);
        self.down(host, 0, r.x + r.w / 2, r.y + r.h / 2, true, true);
        self.up(host, 0);
        self.tick(host);
    }
}
