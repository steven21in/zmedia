//! What Draw asks for with `LzDrawHost` (src/user/draw.rs says what each number takes).

pub const LIST: u32 = 1;
pub const OPEN: u32 = 2;
pub const READ: u32 = 3;
pub const SAVE_START: u32 = 4;
pub const SAVE_DATA: u32 = 5;
pub const SAVE_END: u32 = 6;
pub const COPY: u32 = 7;
pub const PASTE: u32 = 8;
pub const REPORT: u32 = 9;
pub const ERROR: u32 = 10;
pub const FOLDER: u32 = 11;
pub const OPENED: u32 = 12;
pub const KEEP: u32 = 13;
pub const KEPT: u32 = 14;
pub const COPY_TEXT: u32 = 15;
pub const PASTE_TEXT: u32 = 16;

/// `OPEN`: the picture Files handed over (its name comes first, a line of its own).
pub const GIVEN_PICTURE: u64 = u64::MAX;
