//! The calls themselves. Linked by name: a program only asks for the ones it uses, and
//! doesn't start on a system that lacks one of them.

use crate::{event, gui};

#[link(name = "lzgui", kind = "raw-dylib")]
unsafe extern "system" {
    pub fn LzGuiCreate(w: u32, h: u32, title: *const u16) -> u64;
    pub fn LzGuiBuffer(id: u64) -> *mut u32;
    pub fn LzGuiResize(id: u64, w: u32, h: u32) -> u64;
    pub fn LzGuiPresent(id: u64) -> u64;
    pub fn LzGuiShow(id: u64, visible: u64, activate: u64) -> u64;
    pub fn LzGuiEvent(event: *mut gui::Event, timeout: u32) -> u64;
    pub fn LzGuiScreen() -> u64;
    /// The theme's font: its length (8 bytes), then the file.
    pub fn LzGuiFont() -> *const u8;
    /// The accent colour, and from bit 24 on the look.
    pub fn LzGuiLook() -> u64;
    pub fn LzGuiKeep(why: u64) -> u64;
    pub fn LzGuiDpi() -> u64;
    pub fn LzGuiStrip(id: u64, on: u64, x0: i32, x1: i32) -> u64;
    pub fn LzGuiKeyboard() -> u64;
    /// Suggested words (src/typing.rs).
    pub fn LzWords(op: u64, a: u64, b: u64) -> u64;
    pub fn LzGuiTips(id: u64, text: *const u8, len: u64) -> u64;
    /// Text for the clipboard.
    pub fn LzGuiCopy(text: *const u8, len: u64) -> u64;
    pub fn LzGuiPresentPart(id: u64, at: u64, size: u64) -> u64;
    pub fn LzGuiFull(id: u64, on: u64) -> u64;
    pub fn LzWebStart() -> u64;
    pub fn LzWebSend(message: *const u8, len: u64) -> u64;
    pub fn LzWebNext(buffer: *mut u8, size: u64, timeout: u32) -> u64;
    pub fn LzWebPixels(picture: u64) -> *const u32;
    pub fn LzWebKeep(name: *const u8, len: u64) -> u64;
    /// HTML files in Downloads, for bookmarks (src/user/web.rs).
    pub fn LzWebMarks(op: u64, buffer: *mut u8, size: u64, name: u64) -> u64;
    /// A file in Downloads: 0 is it there, 1 open it, 2 show it in Files.
    pub fn LzWebFile(op: u64, name: *const u8, len: u64) -> u64;
    /// The saved passwords (src/vault.rs).
    pub fn LzVault(op: u64, buffer: *mut u8, len: u64, size: u64) -> u64;

    // Of an app whose window the desktop shows. The next event, waiting up to `ms`; show a
    // part of surface `id` (x | y << 32, w | h << 32); and everything else, by its number.
    pub fn LzDrawEvent(event: *mut event::Event, ms: u32) -> u64;
    pub fn LzDrawPresent(id: u64, at: u64, size: u64) -> u64;
    /// `op`: one of draw.rs.
    pub fn LzDrawHost(op: u32, a: u64, b: u64, c: u64) -> u64;
    pub fn LzEditEvent(event: *mut event::Event, ms: u32) -> u64;
    pub fn LzEditPresent(id: u64, at: u64, size: u64) -> u64;
    /// `op`: one of edit.rs.
    pub fn LzEditHost(op: u32, a: u64, b: u64, c: u64) -> u64;
    pub fn LzPlayEvent(event: *mut event::Event, ms: u32) -> u64;
    pub fn LzPlayPresent(id: u64, at: u64, size: u64) -> u64;
    /// `op`: one of play.rs.
    pub fn LzPlayHost(op: u32, a: u64, b: u64, c: u64) -> u64;
    pub fn LzStoreEvent(event: *mut event::Event, ms: u32) -> u64;
    pub fn LzStorePresent(id: u64, at: u64, size: u64) -> u64;
    /// `op`: one of store.rs.
    pub fn LzStoreHost(op: u32, a: u64, b: u64, c: u64) -> u64;
    pub fn LzGalEvent(event: *mut event::Event, ms: u32) -> u64;
    pub fn LzGalPresent(id: u64, at: u64, size: u64) -> u64;
    /// `op`: a `gallery::Op`; a text whose parts are apart by zeros, and bytes for it or room
    /// for its answer.
    pub fn LzGalHost(op: u32, text: *const u8, len: u64, data: *mut u8, room: u64) -> u64;
    pub fn LzFilesEvent(event: *mut event::Event, ms: u32) -> u64;
    pub fn LzFilesPresent(id: u64, at: u64, size: u64) -> u64;
    /// `op`: a `files::Op`; the rest as for `LzGalHost`.
    pub fn LzFilesHost(op: u32, text: *const u8, len: u64, data: *mut u8, room: u64) -> u64;
    pub fn LzSettingsEvent(event: *mut event::Event, ms: u32) -> u64;
    pub fn LzSettingsPresent(id: u64, at: u64, size: u64) -> u64;
    /// `op`: a `settings::Op`; the rest as for `LzGalHost`.
    pub fn LzSettingsHost(op: u32, text: *const u8, len: u64, data: *mut u8, room: u64) -> u64;
}
