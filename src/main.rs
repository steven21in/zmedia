//! PLAYER.EXE: Music and Video, each as a program of its own from this one file (their
//! workings and window contents are in lib.rs).
//!
//! It draws the whole inside of its window into a surface that is never shown as a window;
//! the desktop copies the parts it presents (src/progwin.rs) and passes it fingers, keys and
//! menu commands (src/musicapp.rs, src/videoapp.rs, src/user/play.rs: LzPlay* calls).
//!
//! Unlike Zarus OS's other programs it uses Rust's standard library, because the sound
//! decoders do (rt.rs).
//!
//! Build: cargo build --release   (in this folder), then copy
//! target/x86_64-pc-windows-msvc/release/player.exe to apps/bin/player.exe
//! Test:  cargo test --lib --target x86_64-unknown-linux-gnu   (or your PC's own)

#![no_main]

// (Memory as in Zarus OS's other programs.)
#[path = "../shared/apps/draw/src/heap.rs"]
mod heap;
#[path = "../shared/apps/common/src/rt.rs"]
mod rt;

use playcore::canvas::{self, Rect};
use playcore::look;
use playcore::{Entry, Host, Link, Window, music, video};
use std::io::{self, Read, Seek, SeekFrom};
use symphonia::core::io::MediaSource;
use lzapp::calls::*;
use lzapp::event::*;
use lzapp::play as op;

lzapp::program!();

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetTickCount64() -> u64;
    fn ExitProcess(code: u32) -> !;
}

/// An EV_COMMAND's `a`: go to second `b` of the song.
/// Another one: stop for now.
/// The film is in the small window over other apps (`b` 1), or not any more.

/// Read ahead of what is asked for: tags are read a few bytes at a time.
const AHEAD: usize = 64 << 10;
/// Control Centre's card (src/musicapp.rs): its colour, and the cover's side and round corner
/// there where a menu bar is 60 pixels high.
const CARD: (u32, i32, i32) = (0x2A2D37, 96, 14);

fn host(op: u32, a: u64, b: u64, c: u64) -> u64 {
    // SAFETY: the kernel checks every address it is given.
    unsafe { LzPlayHost(op, a, b, c) }
}

fn give(op: u32, t: &str) -> u64 {
    host(op, t.as_ptr() as u64, t.len() as u64, 0)
}

/// The text the kernel has for us.
fn text() -> String {
    let n = host(op::TEXT_LEN, 0, 0, 0) as usize;
    let mut v = vec![0u8; n];
    let mut at = 0;
    while at < n {
        match host(op::TEXT, v[at..].as_mut_ptr() as u64, (n - at) as u64, at as u64) as usize {
            0 => break,
            k => at += k,
        }
    }
    v.truncate(at);
    String::from_utf8(v).unwrap_or_default()
}

/// The answer to a call that ended well or not.
fn told(ok: u64) -> Result<String, String> {
    if ok != 0 { Ok(text()) } else { Err(text()) }
}

/// A file on one of the drives.
struct File {
    k: u64,
    size: u64,
    at: u64,
    /// What was read last, and from where.
    held: Vec<u8>,
    from: u64,
}

impl Read for File {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let want = out.len().min((self.size - self.at.min(self.size)) as usize);
        if want == 0 {
            return Ok(0);
        }
        if !(self.from..self.from + self.held.len() as u64).contains(&self.at) {
            let n = AHEAD.min((self.size - self.at) as usize);
            self.held.resize(n, 0);
            self.from = self.at;
            if host(op::READ, self.held.as_mut_ptr() as u64, self.at, n as u64 | self.k << 32) == 0 {
                self.held.clear();
                return Err(io::Error::other("the file could not be read"));
            }
        }
        let o = (self.at - self.from) as usize;
        let n = want.min(self.held.len() - o);
        out[..n].copy_from_slice(&self.held[o..o + n]);
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for File {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.size.checked_add_signed(n),
            SeekFrom::Current(n) => self.at.checked_add_signed(n),
        };
        self.at = at.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

impl MediaSource for File {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        Some(self.size)
    }
}

impl Drop for File {
    fn drop(&mut self) {
        host(op::CLOSE, self.k, 0, 0);
    }
}

struct Zarus {
    surface: u64,
    px: *mut u32,
    size: usize,
    /// The desktop stopped our sound (`sound stop`, or the sound chip failed).
    stopped: bool,
}

impl Host for Zarus {
    fn roots(&mut self) -> Vec<String> {
        host(op::ROOTS, 0, 0, 0);
        text().lines().map(String::from).collect()
    }

    fn list(&mut self, to: &str) -> Result<Vec<Entry>, String> {
        Ok(told(give(op::LIST, to))?.lines().filter_map(Entry::from_line).collect())
    }

    fn open(&mut self, to: &str, name: &str) -> Result<Box<dyn MediaSource>, String> {
        let n = give(op::OPEN, &format!("{to}\t{name}"));
        if n == 0 {
            return Err(text());
        }
        Ok(Box::new(File { k: (n & 0xFF) - 1, size: n >> 8, at: 0, held: vec![], from: 0 }))
    }

    fn keep(&mut self, t: &str) -> bool {
        give(op::KEEP, t) != 0
    }

    fn kept(&mut self) -> String {
        host(op::KEPT, 0, 0, 0);
        text()
    }

    fn given(&mut self) -> Option<(String, String)> {
        (host(op::GIVEN, 0, 0, 0) != 0).then(text)?.split_once('\t').map(|(to, name)| (to.into(), name.into()))
    }

    fn sound_open(&mut self, rate: u32) -> Result<(), String> {
        told(host(op::SOUND, rate as u64, 0, 0)).map(|_| ())
    }

    fn sound_write(&mut self, samples: &[i16]) -> usize {
        let n = host(op::WRITE, samples.as_ptr() as u64, samples.len() as u64, 0);
        self.stopped |= n == u64::MAX;
        (n as usize).min(if self.stopped { 0 } else { samples.len() })
    }

    fn sound_left(&mut self) -> usize {
        host(op::LEFT, 0, 0, 0) as usize
    }

    fn sound_pause(&mut self, on: bool) {
        host(op::PAUSE, on as u64, 0, 0);
    }

    fn sound_drop(&mut self) {
        host(op::EMPTY, 0, 0, 0);
    }

    fn volume(&mut self) -> (u8, bool) {
        let v = host(op::VOLUME, 0, 0, 0);
        (v as u8, v >> 8 & 1 != 0)
    }

    fn set_volume(&mut self, v: u8, muted: bool) {
        host(op::SET_VOLUME, v as u64, muted as u64, 0);
    }

    fn loudest(&mut self) -> u8 {
        if host(op::VOLUME, 0, 0, 0) >> 9 & 1 != 0 { 200 } else { 100 }
    }

    fn small(&mut self, on: Option<bool>) {
        host(op::SMALL, on.map_or(0, |v| if v { 1 } else { 2 }), 0, 0);
    }

    fn brightness(&mut self) -> Option<u8> {
        host(op::LIGHT, 0, 0, 0).checked_sub(1).map(|v| v as u8)
    }

    fn set_brightness(&mut self, v: u8) {
        host(op::SET_LIGHT, v as u64, 0, 0);
    }

    fn connect(&mut self, name: &str, port: u16) -> Result<u64, String> {
        let k = give(op::CONNECT, &format!("{name}:{port}"));
        if k == 0 { Err(text()) } else { Ok(k) }
    }

    fn link(&mut self, k: u64) -> Link {
        match host(op::LINK, k, 0, 0) {
            0 => Link::Waiting,
            1 => Link::Open,
            2 => Link::Ended,
            _ => Link::Failed(text()),
        }
    }

    fn send(&mut self, k: u64, d: &[u8]) -> usize {
        (host(op::SEND, d.as_ptr() as u64, d.len() as u64, k) as usize).min(d.len())
    }

    fn receive(&mut self, k: u64, d: &mut [u8]) -> usize {
        (host(op::RECEIVE, d.as_mut_ptr() as u64, d.len() as u64, k) as usize).min(d.len())
    }

    fn hang_up(&mut self, k: u64) {
        host(op::HANG_UP, k, 0, 0);
    }

    fn clock(&mut self) -> u64 {
        host(op::CLOCK, 0, 0, 0)
    }

    fn full(&mut self, on: bool) {
        host(op::FULL, on as u64, 0, 0);
    }

    fn copy(&mut self, t: &str) {
        give(op::COPY, t);
    }

    fn paste(&mut self) -> Option<String> {
        host(op::PASTE, 0, 0, 0);
        Some(text()).filter(|t| !t.is_empty())
    }

    fn now(&mut self) -> u64 {
        // SAFETY: no arguments.
        unsafe { GetTickCount64() }
    }

    fn px(&mut self) -> &mut [u32] {
        // SAFETY: our surface stays where it is until we end, and `size` pixels of it are
        // in use (`EV_SIZE`); nothing else in the program touches it.
        unsafe { std::slice::from_raw_parts_mut(self.px, self.size) }
    }

    fn present(&mut self, r: Rect) {
        // SAFETY: the kernel checks the numbers against the surface.
        unsafe { LzPlayPresent(self.surface, r.x as u32 as u64 | (r.y as u64) << 32, r.w as u32 as u64 | (r.h as u64) << 32) };
    }
}

fn event(ms: u32) -> Option<Event> {
    let mut e = Event::default();
    // SAFETY: the kernel fills one event.
    (unsafe { LzPlayEvent(&mut e, ms) } != 0).then_some(e)
}

#[unsafe(no_mangle)]
pub extern "C" fn start() -> ! {
    std::panic::set_hook(Box::new(|info| {
        give(op::STOPPED, &info.to_string());
        // SAFETY: ends the program.
        unsafe { ExitProcess(255) }
    }));
    // SAFETY: plain system calls; the surface stays mapped until we end.
    unsafe {
        look::set(LzGuiLook() as u32);
        canvas::lend_font(LzGuiFont());
        let screen = LzGuiScreen();
        let (w, h) = (screen as u32, (screen >> 32) as u32);
        let title = [b'M' as u16, 0];
        let id = LzGuiCreate(w, h, title.as_ptr());
        let px = LzGuiBuffer(id);
        if id == 0 || px.is_null() {
            ExitProcess(1);
        }
        run(Zarus { surface: id, px, size: 0, stopped: false }, w.min(h) as i32)
    }
}

/// `short`: the screen's shorter side.
fn run(mut h: Zarus, short: i32) -> ! {
    let mut app: Option<Box<dyn Window>> = None;
    let mut said = String::new();
    loop {
        let mut next = event(app.as_ref().map_or(1000, |a| a.wait(&mut h)));
        // Everything that came meanwhile, then draw once.
        for _ in 0..64 {
            let Some(e) = next else { break };
            handle(&mut app, &mut h, short, e);
            next = event(0);
        }
        if let Some(e) = next {
            handle(&mut app, &mut h, short, e);
        }
        let Some(a) = app.as_mut() else { continue };
        a.tick(&mut h);
        if std::mem::take(&mut h.stopped) {
            a.pause(&mut h);
        }
        // What plays and what is where, when it changed.
        let now = a.report();
        if now != said {
            give(op::REPORT, &now);
            said = now;
        }
        let (paper, side, round) = CARD;
        let side = side * short / 1200;
        if let Some(px) = a.new_cover(side, round * short / 1200, paper) {
            host(op::COVER, side as u64, px.as_ptr() as u64, 0);
        }
    }
}

/// Music (0) or Video, as the desktop started this program.
fn window(h: &mut Zarus, short: i32) -> Box<dyn Window> {
    if host(op::WHICH, 0, 0, 0) == 0 { Box::new(music::App::new(h, short)) } else { Box::new(video::App::new(h, short)) }
}

fn handle(app: &mut Option<Box<dyn Window>>, h: &mut Zarus, short: i32, e: Event) {
    if e.kind == EV_LOOK {
        // SAFETY: plain system calls.
        if unsafe { look::set(LzGuiLook() as u32) | canvas::lend_font(LzGuiFont()) } && let Some(a) = app {
            a.redraw();
        }
        return;
    }
    if e.kind == EV_SIZE {
        let (w, hh) = (e.x.max(1), e.y.max(1));
        // SAFETY: our own surface; the kernel refuses sizes that don't fit it.
        if unsafe { LzGuiResize(h.surface, w as u32, hh as u32) } != 0 {
            h.size = w as usize * hh as usize;
            let new = app.is_none();
            let a = app.get_or_insert_with(|| window(h, short));
            a.resize(w, hh);
            if new {
                a.given(h);
            }
        }
        return;
    }
    let Some(a) = app else { return };
    match e.kind {
        // (a: a keyboard is there to type on; b: a right click.)
        EV_DOWN => a.down(h, e.slot, e.x, e.y, e.b != 0, e.a != 0 || e.slot == POINTER),
        EV_MOVE => a.moved(h, e.slot, e.x, e.y),
        EV_UP => a.up(h, e.slot),
        // (Bit 16: a shortcut, its code in b's low byte, Ctrl and Shift above.)
        EV_KEY if e.b & 1 << 16 != 0 => a.edit_key(h, (e.b >> 8) as u8, e.b as u8),
        EV_KEY => {
            if let Some(c) = char::from_u32(e.a as u32) {
                a.key(h, c);
            }
        }
        EV_WHEEL if e.b != 0 => a.zoom_wheel(h, e.x, e.y, e.a),
        EV_WHEEL => a.wheel(h, e.x, e.y, e.a),
        EV_COMMAND if e.a == SEEK => a.seek_to(h, e.b.max(0) as u64 * 1000),
        EV_COMMAND if e.a == PAUSE => a.pause(h),
        EV_COMMAND if e.a == PIP => a.small(h, e.b != 0),
        EV_COMMAND => a.command(h, e.a as usize),
        EV_GIVEN => a.given(h),
        EV_CANCEL => a.cancel(),
        _ => {}
    }
}
