//! Drawing the Video window, and telling the desktop what is where.

use super::*;
use crate::canvas::{Canvas, mix};
use crate::icons::{self, Sign};
use std::fmt::Write;

const BG: u32 = 0x10131A;
const GLASS: u32 = 0x1A1D27;
const TRACK: u32 = 0x4A4E5A;
const ACCENT: u32 = 0x0A84FF;
const TEXT: u32 = 0xF2F3F5;
const DIM: u32 = 0x9A9FAB;
const WHITE: u32 = 0xFFFFFF;

impl App {
    pub(super) fn draw(&mut self, host: &mut dyn Host) {
        self.dirty = false;
        self.hits.clear();
        let (w, h) = (self.w, self.h);
        // (A film is dark around it in the light look too.)
        crate::look::keep_dark(self.show.is_some());
        if self.show.is_some() { self.draw_film(host, w, h) } else { self.draw_list(host, w, h) }
        crate::look::keep_dark(false);
    }

    fn pressed(&self, a: Act) -> bool {
        self.press.as_ref().is_some_and(|p| p.act == a && p.drag == Drag::Tap)
    }

    fn draw_note(&self, c: &mut Canvas, middle: i32, bottom: i32) {
        let Some((t, _)) = &self.note else { return };
        let size = self.s(21);
        let tw = c.fonts.width(t, size, true).min(c.w - self.s(80));
        let r = rect(middle - tw / 2 - self.s(22), bottom - self.s(54), tw + self.s(44), self.s(54));
        c.round_a(r, self.s(27), 0x39404F, 240);
        c.centred(rect(r.x + self.s(14), r.y, r.w - self.s(28), r.h), t, size, true, WHITE);
    }

    // ---- the list ----

    fn draw_list(&mut self, host: &mut dyn Host, w: i32, h: i32) {
        self.fresh = false;
        let mut fonts = std::mem::take(&mut self.fonts);
        let all = rect(0, 0, w, h);
        let mut c = Canvas { px: host.px(), w, h, clip: all, fonts: &mut fonts };
        c.fill(all, BG);
        let pad = self.s(if w > self.s(700) { 36 } else { 18 });
        let gap = self.s(26);
        let room = w - 2 * pad;
        let across = ((room + gap) / (self.s(330) + gap)).max(1);
        let cw = (room - (across - 1) * gap) / across;
        let art = cw * 9 / 16;
        let step = art + self.s(92);
        let top = self.s(96);
        let rows = (self.films.len() as i32 + across - 1) / across;
        self.scroll_max = (top + rows * step - h).max(0);
        self.scroll = self.scroll.min(self.scroll_max);
        let y0 = top - self.scroll;
        c.line(rect(pad, y0 - self.s(74), room, self.s(52)), "Videos", self.s(34), true, TEXT);
        let count = match self.films.len() {
            _ if self.scanning => "Looking for videos...".to_string(),
            0 => String::new(),
            1 => "1 video".into(),
            n => format!("{n} videos"),
        };
        c.right_text(rect(pad, y0 - self.s(74), room, self.s(52)), &count, self.s(20), false, DIM);
        for (k, f) in self.films.iter().enumerate() {
            let k = k as i32;
            let card = rect(pad + k % across * (cw + gap), y0 + k / across * step, cw, step - self.s(16));
            if card.bottom() < 0 || card.y > h {
                continue;
            }
            let a = rect(card.x, card.y, cw, art);
            c.wash(a, 0x05060A, 256);
            let len = match &f.seen {
                Some((len, Some(p))) => {
                    // (Made once, for cards of about this size.)
                    for y in a.and(all).y..a.and(all).bottom() {
                        let from = ((y - a.y) * p.h / a.h * p.w) as usize;
                        for x in 0..a.w {
                            c.px[(y * w + a.x + x) as usize] = p.px[from + (x * p.w / a.w) as usize];
                        }
                    }
                    *len
                }
                other => {
                    icons::draw(&mut c, a, Sign::Film, self.s(56), 0x4A505E);
                    other.as_ref().map_or(0, |s| s.0)
                }
            };
            if self.pressed(Act::Card(k as usize)) {
                c.wash(a, WHITE, 40);
            }
            let at = self.place(&f.to, &f.e.name);
            if at > 0 && len > 0 {
                // How far it was watched.
                let b = rect(a.x, a.bottom() - self.s(6), a.w, self.s(6));
                c.wash(b, 0, 160);
                c.fill(rect(b.x, b.y, (b.w as i64 * at / len) as i32, b.h), ACCENT);
            }
            if len > 0 {
                let t = time(len);
                let tw = c.fonts.width(&t, self.s(18), true) + self.s(18);
                let b = rect(a.right() - tw - self.s(10), a.bottom() - self.s(46), tw, self.s(30));
                c.round_a(b, self.s(8), 0, 190);
                c.centred(b, &t, self.s(18), true, WHITE);
            }
            c.trim(a, self.s(14), BG);
            c.line(rect(card.x + self.s(4), a.bottom() + self.s(8), cw - self.s(8), self.s(32)), title(&f.e.name), self.s(22), true, TEXT);
            let folder = f.to.rsplit(['|', '/']).next().unwrap_or("");
            let sub = if folder.is_empty() { f.e.day.clone() } else { format!("{folder} \u{b7} {}", f.e.day) };
            c.line(rect(card.x + self.s(4), a.bottom() + self.s(38), cw - self.s(8), self.s(28)), &sub, self.s(18), false, DIM);
            self.hits.push((card.and(all), Act::Card(k as usize)));
        }
        if self.films.is_empty() && !self.scanning {
            let b = rect(0, h / 2 - self.s(130), w, self.s(90));
            icons::draw(&mut c, b, Sign::Film, self.s(84), 0x4A505E);
            c.centred(rect(pad, b.bottom() + self.s(18), room, self.s(40)), "No videos yet", self.s(28), true, TEXT);
            c.centred(rect(pad, b.bottom() + self.s(62), room, self.s(34)), if crate::film::LICENSED { "MP4, MOV, MKV and AVI files on this Surface or a USB stick show up here." } else { "AVI and MOV files with JPEG pictures play here. H.264 videos (most MP4 files) can't be played yet." }, self.s(21), false, DIM);
        }
        self.draw_note(&mut c, w / 2, h - self.s(24));
        self.fonts = fonts;
        host.present(all);
    }

    // ---- the film ----

    fn draw_film(&mut self, host: &mut dyn Host, w: i32, h: i32) {
        let now = host.now();
        let controls = self.controls(now);
        let (whole, map) = (self.whole(), self.map_shown(now));
        let Some(show) = self.show.take() else { return };
        let at = self.seeking.map_or_else(|| show.reel.now(host), |s| s.0);
        let all = rect(0, 0, w, h);
        // All of the film, and what of it is in the window.
        let film = self.zoom.place(whole, w, h);
        let r = film.and(all);
        let mut fonts = std::mem::take(&mut self.fonts);
        let mut c = Canvas { px: host.px(), w, h, clip: all, fonts: &mut fonts };
        let over = controls || map || self.level.is_some() || self.note.is_some();
        // Beside the film: black, where something lay over it too.
        let bars = std::mem::take(&mut self.fresh) || over || self.bars;
        self.bars = over;
        if bars {
            for b in [rect(0, 0, w, r.y), rect(0, r.bottom(), w, h - r.bottom()), rect(0, r.y, r.x, r.h), rect(r.right(), r.y, w - r.right(), r.h)] {
                c.fill(b, 0);
            }
        }
        match &show.reel.shown {
            Some(p) => self.painter.paint_part(p, c.px, w as usize, film, r),
            None => c.fill(r, 0),
        }
        self.hits.push((all, Act::Picture));
        let card = if self.locked || self.small_window { Rect::default() } else { rect(0, h - self.s(210), w, self.s(176)) };
        let words = std::mem::take(&mut self.last.1);
        if !words.is_empty() {
            let bottom = if controls && !self.locked && !self.small_window { card.y - self.s(16) } else { r.bottom() - self.s(36).min(r.h / 12) };
            self.draw_words(&mut c, &words, bottom);
        }
        self.last.1 = words;
        if let Some((far, _)) = self.sign {
            let d = self.s(170);
            let x = if far < 0 { w / 5 } else { w * 4 / 5 };
            let b = rect(x - d / 2, (h - d) / 2, d, d);
            c.round_a(b, d / 2, 0x16181F, 215);
            icons::draw(&mut c, rect(b.x, b.y + d / 5, d, d * 3 / 10), if far < 0 { Sign::Rewind } else { Sign::Forward }, self.s(46), WHITE);
            let t = format!("{}{} s", if far < 0 { "-" } else { "+" }, far.abs() / 1_000_000);
            c.centred(rect(b.x, b.y + d / 2, d, d / 4), &t, self.s(26), true, WHITE);
        }
        self.map = Rect::default();
        if self.small_window {
            if controls {
                self.draw_small(&mut c, &show, at);
            }
            self.fonts = fonts;
            self.show = Some(show);
            return host.present(if bars { all } else { r });
        }
        if !self.locked {
            self.draw_zoom(&mut c, &show, film, card.y, controls, map);
        }
        if controls {
            self.draw_top(&mut c, &show);
            if !self.locked {
                self.draw_card(&mut c, &show, at);
            }
        }
        self.draw_level(&mut c);
        let bottom = if controls && !self.locked { card.y - self.s(12) } else { h - self.s(30) };
        self.draw_note(&mut c, w / 2, bottom);
        self.fonts = fonts;
        self.show = Some(show);
        host.present(if bars { all } else { r });
    }

    /// The small window's own buttons: back to the app, away with it, play, and how far it is.
    fn draw_small(&mut self, c: &mut Canvas, show: &Show, at: i64) {
        let (w, h) = (c.w, c.h);
        c.wash(rect(0, 0, w, h), 0, 110);
        let d = self.s(68).min(w / 5).min(h / 3);
        let gap = d / 6;
        for (x, sign, act) in [(gap, Sign::Full, Act::Do(Cmd::Small)), (w - gap - d, Sign::Close, Act::Close)] {
            let b = rect(x, gap, d, d);
            c.round_a(b, d / 2, GLASS, 200);
            self.button(c, b, sign, d * 46 / 100, WHITE, act);
        }
        let big = d * 5 / 4;
        let play = rect((w - big) / 2, (h - big) / 2, big, big);
        c.round_a(play, big / 2, GLASS, 200);
        let on = show.reel.playing;
        self.button(c, if on { play } else { rect(play.x + big / 40, play.y, big, big) }, if on { Sign::Pause } else { Sign::Play }, big * 42 / 100, WHITE, Act::Do(Cmd::Play));
        let line = rect(d / 3, h - d / 3, w - 2 * (d / 3), self.s(6).max(3));
        c.round(line, line.h / 2, TRACK);
        let part = (line.w as i64 * at.clamp(0, show.reel.len()) / show.reel.len().max(1)) as i32;
        c.round(rect(line.x, line.y, part.max(line.h), line.h), line.h / 2, ACCENT);
    }

    /// Brightness or volume, while a finger changes it: at the top, away from the fingers.
    fn draw_level(&self, c: &mut Canvas) {
        let Some((light, v, _)) = self.level else { return };
        let (w, h) = (self.s(420).min(c.w * 8 / 10), self.s(76));
        let b = rect((c.w - w) / 2, self.s(30).min(c.h / 30), w, h);
        self.glass(c, b, h / 2);
        let sign = if light { Sign::Sun } else if v == 0 { Sign::Muted } else { Sign::Speaker };
        icons::draw(c, rect(b.x + self.s(14), b.y, self.s(60), h), sign, self.s(34), WHITE);
        c.right_text(rect(b.x, b.y, w - self.s(28), h), &format!("{v}%"), self.s(23), true, WHITE);
        let bar = rect(b.x + self.s(84), b.y + (h - self.s(10)) / 2, w - self.s(190), self.s(10).max(2));
        c.round(bar, bar.h / 2, TRACK);
        let top = if light { 100 } else { self.loudest as i32 };
        c.round(rect(bar.x, bar.y, (bar.w * v as i32 / top).max(bar.h), bar.h), bar.h / 2, if v > 100 { crate::LOUD } else { WHITE });
    }

    /// In, how much, out, at the right edge above the card; beside them the map: the whole
    /// film, small, with a frame around the part that is seen.
    fn draw_zoom(&mut self, c: &mut Canvas, show: &Show, film: Rect, bottom: i32, buttons: bool, map: bool) {
        let (edge, wide, high) = (self.s(34).min(c.w / 40), self.s(76), self.s(66));
        let col = rect(c.w - edge - wide, bottom - self.s(16) - 3 * high, wide, 3 * high);
        // (Not over the name and the lock in a low window.)
        let top = self.s(30).min(c.h / 30) + self.s(84);
        let room = col.y >= top;
        if buttons && room {
            self.glass(c, col, self.s(20));
            let row = |k: i32| rect(col.x, col.y + k * high, wide, high);
            let ink = |on: bool| if on { TEXT } else { 0x5C616D };
            self.button(c, row(0), Sign::Plus, self.s(30), ink(self.zoom.goal() < crate::zoom::MOST), Act::Do(Cmd::ZoomIn));
            c.centred(row(1), &format!("{}%", self.percent()), self.s(21), true, if self.zoom.on() { ACCENT } else { TEXT });
            self.hits.push((row(1), Act::Do(Cmd::Whole)));
            self.button(c, row(2), Sign::Minus, self.s(30), ink(self.zoom.goal() > 1.0), Act::Do(Cmd::ZoomOut));
        }
        let Some(p) = show.reel.shown.as_ref().filter(|_| map) else { return };
        let most = rect(0, 0, self.s(250).min(c.w / 4), self.s(180).min(c.h / 4));
        let (b, m) = (self.s(8), crate::picture::fit(p.w, p.h, most));
        let right = if buttons && room { col.x - self.s(14) } else { c.w - edge };
        // (At the top: subtitles are beside the lower end.)
        let m = rect(right - b - m.w, col.y + b, m.w, m.h);
        if m.y < top || m.x < 0 {
            return;
        }
        let round = rect(m.x - b, m.y - b, m.w + 2 * b, m.h + 2 * b);
        self.glass(c, round, self.s(14));
        self.small.paint(p, c.px, c.w as usize, m);
        let part = |v: i32, len: i32, n: i32| (v as i64 * n as i64 / len.max(1) as i64) as i32;
        let (x0, y0) = (part(film.x.min(0).abs(), film.w, m.w), part(film.y.min(0).abs(), film.h, m.h));
        let (fw, fh) = (part(film.w.min(c.w), film.w, m.w), part(film.h.min(c.h), film.h, m.h));
        let (f, t) = (rect(m.x + x0, m.y + y0, fw, fh).and(m), self.s(3).max(2));
        // What isn't seen is darker.
        for d in [rect(m.x, m.y, m.w, f.y - m.y), rect(m.x, f.bottom(), m.w, m.bottom() - f.bottom()), rect(m.x, f.y, f.x - m.x, f.h), rect(f.right(), f.y, m.right() - f.right(), f.h)] {
            for y in d.y..d.bottom() {
                for q in &mut c.px[(y * c.w + d.x) as usize..(y * c.w + d.x + d.w.max(0)) as usize] {
                    *q = *q >> 1 & 0x7F7F7F;
                }
            }
        }
        for l in [rect(f.x, f.y, f.w, t), rect(f.x, f.bottom() - t, f.w, t), rect(f.x, f.y, t, f.h), rect(f.right() - t, f.y, t, f.h)] {
            c.fill(l, WHITE);
        }
        self.map = m;
        self.hits.push((round, Act::Map));
    }

    fn percent(&self) -> i32 {
        (self.zoom.by * 100.0 + 0.5) as i32
    }

    /// Subtitles: white, with a dark edge, up to `bottom`.
    fn draw_words(&self, c: &mut Canvas, t: &str, bottom: i32) {
        let size = (c.h.min(c.w) * 42 / 1200).max(self.s(if self.small_window { 18 } else { 22 }));
        let mut lines: Vec<String> = vec![];
        for l in t.lines() {
            lines.extend(c.fonts.wrap(l, size, true, c.w * 85 / 100));
        }
        let step = size * 5 / 4;
        let mut y = bottom - step * lines.len() as i32;
        let e = (size / 16).max(1);
        for l in &lines {
            let x = (c.w - c.fonts.width(l, size, true)) / 2;
            for (dx, dy) in [(-e, 0), (e, 0), (0, -e), (0, e), (-e, -e), (e, -e), (-e, e), (e, e), (0, 2 * e)] {
                c.text(x + dx, y + dy, l, size, true, 0x101010);
            }
            c.text(x, y, l, size, true, WHITE);
            y += step;
        }
    }

    fn glass(&self, c: &mut Canvas, r: Rect, rad: i32) {
        c.round_a(r, rad, GLASS, 226);
    }

    /// A button with an icon, `r` high and wide to tap.
    fn button(&mut self, c: &mut Canvas, r: Rect, sign: Sign, size: i32, ink: u32, act: Act) {
        icons::draw(c, r, sign, size, if self.pressed(act) { mix(ink, ACCENT, 140) } else { ink });
        self.hits.push((r, act));
    }

    /// The name on the left, the lock on the right.
    fn draw_top(&mut self, c: &mut Canvas, show: &Show) {
        let (edge, top, high) = (self.s(34).min(c.w / 40), self.s(30).min(c.h / 30), self.s(70));
        let size = self.s(24);
        let t = if self.locked { "Unlock touch" } else { "Lock touch" };
        let short = c.w < self.s(900);
        let lw = if short { high } else { c.fonts.width(t, size, false) + self.s(98) };
        let lock = rect(c.w - edge - lw, top, lw, high);
        self.glass(c, lock, self.s(20));
        icons::draw(c, if short { lock } else { rect(lock.x + self.s(16), lock.y, self.s(50), lock.h) }, Sign::Lock, self.s(30), if self.locked { ACCENT } else { TEXT });
        if !short {
            c.line(rect(lock.x + self.s(72), lock.y, lw, lock.h), t, size, false, TEXT);
        }
        self.hits.push((lock, Act::Do(Cmd::Lock)));
        if self.locked {
            return;
        }
        let (w, h) = show.reel.size();
        let what = format!("{}p \u{b7} {}", w.min(h), crate::decode::ext(&show.name).to_uppercase());
        let small = self.s(23);
        let sub = if short { 0 } else { c.fonts.width(&what, small, false) + self.s(16) };
        let room = lock.x - self.s(20) - edge - self.s(100) - sub;
        let name = c.fonts.fit(title(&show.name), size, true, room.max(0));
        let nw = c.fonts.width(&name, size, true);
        let b = rect(edge, top, self.s(82) + nw + sub + self.s(28), high);
        self.glass(c, b, self.s(20));
        c.line(rect(b.x + self.s(82), b.y, nw + 2, b.h), &name, size, true, TEXT);
        if !short {
            c.line(rect(b.x + self.s(82) + nw + self.s(16), b.y, sub, b.h), &what, small, false, DIM);
        }
        self.button(c, rect(b.x, b.y, self.s(80), b.h), Sign::Close, self.s(28), TEXT, Act::Close);
    }

    fn slider(&self, c: &mut Canvas, r: Rect, part: f32, busy: bool) {
        self.slider_in(c, r, part, busy, ACCENT);
    }

    fn slider_in(&self, c: &mut Canvas, r: Rect, part: f32, busy: bool, ink: u32) {
        let th = self.s(8).max(2);
        let bar = rect(r.x, r.y + (r.h - th) / 2, r.w, th);
        c.round(bar, th / 2, TRACK);
        let x = (r.w as f32 * part.clamp(0.0, 1.0)) as i32;
        c.round(rect(bar.x, bar.y, x.max(th), th), th / 2, ink);
        let k = self.s(if busy { 34 } else { 26 });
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

    /// The card at the bottom: where it is, volume, back, play, forward, speed...
    fn draw_card(&mut self, c: &mut Canvas, show: &Show, at: i64) {
        let w = (c.w - 2 * self.s(24)).min(self.s(1240));
        let b = rect((c.w - w) / 2, c.h - self.s(210), w, self.s(176));
        self.glass(c, b, self.s(26));
        self.hits.push((b, Act::Nothing));
        let len = show.reel.len().max(1);
        let size = self.s(22);
        let (now, left) = (time(at), format!("-{}", time((len - at).max(0))));
        let tw = c.fonts.width("-0:00:00", size, false);
        let tw = if len >= 3_600_000_000 { tw } else { c.fonts.width("-00:00", size, false) };
        let line = rect(b.x + self.s(34), b.y + self.s(14), b.w - self.s(68), self.s(50));
        c.line(line, &now, size, false, TEXT);
        c.right_text(line, &left, size, false, TEXT);
        self.seek_bar = rect(line.x + tw + self.s(14), line.y, line.w - 2 * (tw + self.s(14)), line.h);
        self.slider(c, self.seek_bar, at as f32 / len as f32, self.seeking.is_some());
        self.hits.push((rect(self.seek_bar.x - self.s(12), b.y, self.seek_bar.w + self.s(24), self.s(66)), Act::Seek));
        // The row below.
        let (y, high) = (b.y + self.s(68), self.s(88));
        let (mid, tap) = (b.x + b.w / 2, self.s(74));
        let play = rect(mid - high / 2, y, high, high);
        let tight = b.w < self.s(880);
        let step = high / 2 + self.s(if tight { 4 } else { 20 });
        self.button(c, rect(mid - step - tap, y, tap, high), Sign::Rewind, self.s(34), TEXT, Act::Do(Cmd::Back));
        self.button(c, rect(mid + step, y, tap, high), Sign::Forward, self.s(34), TEXT, Act::Do(Cmd::Forward));
        c.round(play, high / 2, if self.pressed(Act::Do(Cmd::Play)) { 0xD5D8DE } else { WHITE });
        let on = show.reel.playing || self.seeking.is_some_and(|s| s.1);
        // (The triangle's weight is on its left.)
        icons::draw(c, if on { play } else { rect(play.x + high / 40, play.y, high, high) }, if on { Sign::Pause } else { Sign::Play }, high * 42 / 100, 0x15171D);
        self.hits.push((play, Act::Do(Cmd::Play)));
        let edge = b.x + self.s(16);
        let mute = rect(edge, y, self.s(68), high);
        self.button(c, mute, if self.vol.1 || self.vol.0 == 0 { Sign::Muted } else { Sign::Speaker }, self.s(32), TEXT, Act::Mute);
        self.volume_bar = Rect::default();
        if !tight {
            self.volume_bar = rect(mute.right() + self.s(2), y, self.s(190), high);
            let held = self.press.as_ref().is_some_and(|p| p.drag == Drag::Volume);
            self.volume_slider(c, held);
            self.hits.push((rect(self.volume_bar.x - self.s(6), y, self.volume_bar.w + self.s(18), high), Act::Volume));
        }
        let mut x = b.right() - self.s(24) - tap;
        self.button(c, rect(x, y, tap, high), if self.full { Sign::Small } else { Sign::Full }, self.s(34), TEXT, Act::Do(Cmd::Full));
        x -= tap;
        let ink = if show.lines.is_empty() { 0x5C616D } else if self.subtitles { ACCENT } else { TEXT };
        self.button(c, rect(x, y, tap, high), Sign::Subtitles, self.s(36), ink, Act::Do(Cmd::Subtitles));
        x -= tap;
        let s = rect(x, y, tap, high);
        let v = show.reel.speed();
        c.centred(s, &speed(v), self.s(24), true, if v == 100 { TEXT } else { ACCENT });
        self.hits.push((s, Act::Speed));
        // (Where there is little room: beside the sound's button.)
        let x = if tight { mute.right() } else { x - tap };
        self.button(c, rect(x, y, tap, high), Sign::Pip, self.s(36), TEXT, Act::Do(Cmd::Small));
    }

    /// What the pointer resting there says.
    fn tip(&self, a: Act) -> Option<&'static str> {
        Some(match a {
            Act::Close if self.small_window => "Close",
            Act::Close => "Back to all videos",
            Act::Mute => if self.vol.1 { "Sound on" } else { "Mute" },
            Act::Speed => "Speed",
            Act::Do(Cmd::Play) => if self.show.as_ref().is_some_and(|s| s.reel.playing) { "Pause" } else { "Play" },
            Act::Do(Cmd::Back) => "10 seconds back",
            Act::Do(Cmd::Forward) => "10 seconds forward",
            Act::Do(Cmd::Subtitles) => "Subtitles",
            Act::Do(Cmd::Full) => if self.full { "Window" } else { "Full screen" },
            Act::Do(Cmd::ZoomIn) => "Zoom in",
            Act::Do(Cmd::ZoomOut) => "Zoom out",
            Act::Do(Cmd::Whole) => "Whole picture",
            Act::Do(Cmd::Small) => if self.small_window { "Back to Video" } else { "Picture in picture" },
            Act::Map => "Move around",
            Act::Do(Cmd::Lock) => if self.locked { "Unlock touch" } else { "Lock touch" },
            _ => return None,
        })
    }

    pub(super) fn told_desktop(&self) -> String {
        let b = |v: bool| v as u8;
        let mut o = String::new();
        if let Some(s) = &self.show {
            let _ = write!(
                o,
                "film {}\nposition {}\nlength {}\nplaying {}\nover {}\nspeed {}\nlines {}\nwords {}\n",
                s.name, self.last.0, (s.reel.len() + 500_000) / 1_000_000, b(s.reel.playing), b(s.reel.over), s.reel.speed(), s.lines.len(), self.last.1.replace('\n', " / ")
            );
        }
        if let Some((w, h)) = self.show.as_ref().map(Show::size) {
            let _ = writeln!(o, "picture {w} {h}");
        }
        let _ = write!(o, "small {}\n", b(self.small_window));
        let _ = write!(o, "films {}\nscanning {}\nfull {}\nlocked {}\nsubtitles {}\ncontrols {}\nzoom {}\nvolume {}\nlight {}\n", self.films.len(), b(self.scanning), b(self.full), b(self.locked), b(self.subtitles), b(self.show.is_some() && self.hits.iter().any(|h| !matches!(h.1, Act::Picture | Act::Map | Act::Nothing))), self.percent(), self.vol.0, self.light);
        if let Some((t, _)) = &self.note {
            let _ = writeln!(o, "note {t}");
        }
        for (r, a) in &self.hits {
            if *a == Act::Nothing {
                continue;
            }
            let _ = writeln!(o, "hit {} {} {} {} {}", r.x, r.y, r.w, r.h, format!("{a:?}").replace(' ', ""));
            if let Some(t) = self.tip(*a) {
                let _ = writeln!(o, "tip {} {} {} {} {t}", r.x, r.y, r.w, r.h);
            }
        }
        o
    }
}
