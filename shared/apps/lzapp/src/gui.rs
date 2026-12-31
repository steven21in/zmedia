//! What a program with a window of its own hears (`LzGuiEvent`): the browser, and Windows
//! programs by way of user32.dll and win32u.dll.

pub const EV_DOWN: u32 = 1;
pub const EV_MOVE: u32 = 2;
pub const EV_UP: u32 = 3;
pub const EV_KEYDOWN: u32 = 4;
pub const EV_KEYUP: u32 = 5;
pub const EV_CHAR: u32 = 6;
pub const EV_CLOSE: u32 = 7;
pub const EV_SIZE: u32 = 8;
pub const EV_FOCUS: u32 = 9;
pub const EV_WHEEL: u32 = 10;
/// (The browser: the engine sent something, `LzWebNext`.)
pub const EV_WEB: u32 = 11;
/// The person ended the window's full screen.
pub const EV_FULL_ENDS: u32 = 12;
/// The mouse moved over the window with no button held (only the browser is told).
pub const EV_HOVER: u32 = 13;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Event {
    pub kind: u32,
    pub pad: u32,
    /// The window.
    pub id: u64,
    pub x: i32,
    pub y: i32,
    pub key: u32,
    pub ch: u32,
}

/// Bytes of an `Event`.
pub const SIZE: usize = 32;
