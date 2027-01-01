//! The players' workings and window contents, without anything that needs Zarus OS: the
//! same code runs in the tests on a PC.
//!
//! - `decode`: sound files: tags, covers, samples (Symphonia reads them)
//! - `library`: the songs there are, favourites and playlists, and how they are kept
//! - `queue`: what plays now and next, handed to the sound mixer
//! - `radio`: internet radio stations; `http`: how they are reached
//! - `cover`: album pictures
//! - `film`: video files (`mp4`, `mkv`); `picture`: their pictures; `stretch`: sound faster or
//!   slower; `subs`: subtitles; `reel`: all of it played in step
//! - `music`: the Music window; `video`: the Video window; `icons`, `keys`, `field`, `canvas`: what it is drawn with
extern crate alloc;

#[path = "../shared/apps/common/src/look.rs"]
pub mod look;
#[path = "../shared/apps/common/src/canvas.rs"]
pub mod canvas;
pub mod cover;
pub mod decode;
pub mod film;
#[cfg(test)]
mod fake;
// The text box every part of Zarus OS uses.
#[path = "../shared/src/field.rs"]
pub mod field;
#[path = "../shared/apps/common/src/http.rs"]
pub mod http;
#[cfg(test)]
#[path = "../shared/apps/common/src/http_tests.rs"]
mod http_tests;
pub mod icons;
// The Text Editor's on-screen keyboard.
#[path = "../shared/apps/editor/src/keys.rs"]
pub mod keys;
pub mod library;
mod mkv;
mod mp4;
pub mod music;
pub mod picture;
pub mod queue;
pub mod radio;
pub mod reel;
pub mod stretch;
pub mod subs;
pub mod video;
pub mod zoom;

use canvas::Rect;
use symphonia::core::io::MediaSource;

/// The volume's colour above 100%, with the volume booster.
const LOUD: u32 = 0xFF9F0A;

/// The volume at `part` of a slider that goes to `loudest`. With the booster it holds on to
/// 100 for a little way, so that it is easy to find and nobody goes past it by a hair.
fn volume_at(part: f32, loudest: u8) -> u8 {
    let v = (part.clamp(0.0, 1.0) * loudest as f32 + 0.5) as u8;
    if loudest > 100 && (95..=105).contains(&v) { 100 } else { v }
}

/// A row of a folder. Folders have lasting addresses ("ZARUSOS|USB stick|Music").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub dir: bool,
    pub size: u64,
    /// "2026-12-24 09:12", as far as the drive knows.
    pub date: String,
    /// The day in the user's own format.
    pub day: String,
    pub name: String,
}

impl Entry {
    /// From the desktop's "kind, size, date, day, name", tabs between.
    pub fn from_line(l: &str) -> Option<Entry> {
        let mut p = l.splitn(5, '\t');
        Some(Entry { dir: p.next()? == "folder", size: p.next()?.parse().ok()?, date: p.next()?.into(), day: p.next()?.into(), name: p.next()?.into() })
    }
}

/// What `http` says about us, and that stations may mix titles into their sound.
pub const ASKS: &str = "User-Agent: InternetRadio/1.0\r\nIcy-MetaData: 1\r\n";

/// How a connection is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Waiting,
    Open,
    /// The other side said its last; what came may still wait to be taken.
    Ended,
    Failed(String),
}

/// A player's window: what the desktop passes on to it.
pub trait Window {
    fn resize(&mut self, w: i32, h: i32);
    /// Another look: draw everything again.
    fn redraw(&mut self);
    /// Files was asked to play something: `Host::given`.
    fn given(&mut self, host: &mut dyn Host);
    /// A finger, or the pointer's button (`right`: its right one). `keyboard`: a real one is
    /// in use.
    fn down(&mut self, host: &mut dyn Host, slot: u32, x: i32, y: i32, right: bool, keyboard: bool);
    fn moved(&mut self, host: &mut dyn Host, slot: u32, x: i32, y: i32);
    fn up(&mut self, host: &mut dyn Host, slot: u32);
    /// The desktop took the finger back.
    fn cancel(&mut self);
    fn wheel(&mut self, host: &mut dyn Host, x: i32, y: i32, steps: i32);
    /// The wheel with Ctrl held.
    fn zoom_wheel(&mut self, host: &mut dyn Host, x: i32, y: i32, steps: i32) {
        self.wheel(host, x, y, steps);
    }
    fn key(&mut self, host: &mut dyn Host, c: char);
    /// A shortcut's key code, with Ctrl (1) and Shift (2).
    fn edit_key(&mut self, host: &mut dyn Host, mods: u8, code: u8);
    /// Row `n` of the menu commands the desktop knows.
    fn command(&mut self, host: &mut dyn Host, n: usize);
    fn seek_to(&mut self, host: &mut dyn Host, ms: u64);
    /// Stop for now: something else plays, or the sound chip failed.
    fn pause(&mut self, host: &mut dyn Host);
    /// It is in a small window over other apps now, or not any more.
    fn small(&mut self, _host: &mut dyn Host, _on: bool) {}
    /// Whatever goes on by itself; then the window is drawn, if it changed.
    fn tick(&mut self, host: &mut dyn Host);
    /// How long nothing needs to be done (ms).
    fn wait(&self, host: &mut dyn Host) -> u32;
    /// What plays and what is where, for the desktop.
    fn report(&self) -> String;
    /// A picture of what plays, `side` wide with its corners `round` against `paper`, when it
    /// is another than the last time.
    fn new_cover(&mut self, side: i32, round: i32, paper: u32) -> Option<Vec<u32>>;
}

/// What the desktop does for a player.
pub trait Host {
    /// The drives to look for music on: addresses of their top folders.
    fn roots(&mut self) -> Vec<String>;
    /// The folders in a folder, and the files that can be played or are pictures.
    fn list(&mut self, to: &str) -> Result<Vec<Entry>, String>;
    /// A file, to be read a piece at a time.
    fn open(&mut self, to: &str, name: &str) -> Result<Box<dyn MediaSource>, String>;
    /// Keep a text (the library), and get the one kept.
    fn keep(&mut self, t: &str) -> bool;
    fn kept(&mut self) -> String;
    /// The next file somebody asked to play: its folder and name.
    fn given(&mut self) -> Option<(String, String)>;

    /// Get ready to play left and right samples at `rate`; what waited before is dropped.
    fn sound_open(&mut self, rate: u32) -> Result<(), String>;
    /// How many of `samples` there was room for.
    fn sound_write(&mut self, samples: &[i16]) -> usize;
    /// Frames (left and right) taken but not heard yet.
    fn sound_left(&mut self) -> usize;
    fn sound_pause(&mut self, on: bool);
    /// Forget what waits, at once.
    fn sound_drop(&mut self);
    /// The volume, 0 to 100, and whether it is muted.
    fn volume(&mut self) -> (u8, bool);
    fn set_volume(&mut self, v: u8, muted: bool);
    /// How far the volume goes: 100, or 200 with the volume booster on (Settings > Sound).
    fn loudest(&mut self) -> u8 {
        100
    }
    /// The screen's brightness, 0 to 100; None: it can't be changed.
    fn brightness(&mut self) -> Option<u8>;
    fn set_brightness(&mut self, v: u8);

    /// Connect to a server on the internet: the connection's number. It is ready later.
    fn connect(&mut self, name: &str, port: u16) -> Result<u64, String>;
    fn link(&mut self, k: u64) -> Link;
    /// How many bytes were taken to send, and how many came.
    fn send(&mut self, k: u64, d: &[u8]) -> usize;
    fn receive(&mut self, k: u64, d: &mut [u8]) -> usize;
    fn hang_up(&mut self, k: u64);
    /// Seconds since 1970 (0: not known).
    fn clock(&mut self) -> u64;

    /// The whole screen for this window, or back.
    fn full(&mut self, on: bool);
    /// The small window over other apps: into it, or back; None: neither, it goes away.
    fn small(&mut self, on: Option<bool>);

    fn copy(&mut self, t: &str);
    fn paste(&mut self) -> Option<String>;
    fn now(&mut self) -> u64;
    /// The window's pixels, w * h of them.
    fn px(&mut self) -> &mut [u32];
    /// This part of them changed.
    fn present(&mut self, r: Rect);
}
