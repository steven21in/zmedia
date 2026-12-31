//! What the desktop tells an app whose window it shows itself (Draw, Text Editor, Music,
//! Video, Gallery, Files...): LzDrawEvent, LzEditEvent, LzPlayEvent and so on give one `Event`.

pub const EV_DOWN: u32 = 1;
pub const EV_MOVE: u32 = 2;
pub const EV_UP: u32 = 3;
pub const EV_SIZE: u32 = 4;
pub const EV_KEY: u32 = 5;
pub const EV_WHEEL: u32 = 6;
pub const EV_COMMAND: u32 = 7;
pub const EV_GIVEN: u32 = 8;
pub const EV_CANCEL: u32 = 9;
pub const EV_CLOSE: u32 = 10;
/// Another accent colour, look or font (`LzGuiLook`, `LzGuiFont`).
pub const EV_LOOK: u32 = 11;

// Only for the Gallery and Files:
/// The app came to the front (`a` 1) or left it (0).
pub const EV_FRONT: u32 = 20;
/// Cover the private album: the window is about to go.
pub const EV_COVER: u32 = 21;
/// The question with number `a` was answered with its button.
pub const EV_ANSWERED: u32 = 22;
/// A sheet's text waits (`gallery::Op::Typed`); it was for purpose `a`.
pub const EV_TYPED: u32 = 23;

/// Only for Files: the folder, the drives or the clipboard changed (`files::Op::View`).
pub const EV_CHANGED: u32 = 24;
/// Row `a` of its menu (`files::Op::Menu`) was picked.
pub const EV_PICKED: u32 = 25;

// `a` of an EV_COMMAND that is no menu command (Music and Video):
/// Go to second `b` of the song.
pub const SEEK: i32 = 100;
/// Stop for now (something else plays, or the Surface sleeps).
pub const PAUSE: i32 = 101;
/// The film is in the small window over other apps now (`b` 1), or not any more.
pub const PIP: i32 = 102;

/// `slot` of the pointer (a mouse or touchpad); fingers have the numbers below.
pub const POINTER: u32 = 15;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Event {
    pub kind: u32,
    pub slot: u32,
    pub x: i32,
    pub y: i32,
    pub a: i32,
    pub b: i32,
    /// When it happened (uptime, ms).
    pub t: u64,
    /// Nothing yet.
    pub spare: u64,
}

/// Bytes of an `Event`.
pub const SIZE: usize = 40;
