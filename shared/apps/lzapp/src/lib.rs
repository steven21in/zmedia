//! What Zarus OS and its own apps (apps/draw, editor, player, gallery, browser)
//! agree on, in one place: the calls (calls.rs), the events (event.rs, gui.rs) and the
//! numbers that say what an app asks for (draw.rs and so on). The kernel uses this crate
//! too, so neither side can have a number of its own.
//!
//! An app and the system can be of different ages: the one comes from an update, the other
//! from a store or an older copy. So every app's file carries the version of all this it was
//! built with (`program!`), and the system reads it (`check`) before it starts the app.
//!
//! When something here changes:
//! - A new call, event or number: `INTERFACE` goes up by one.
//! - Something that apps already use now works another way, or is gone: `INTERFACE` goes up
//!   by one, and `OLDEST` becomes the same number.
//!
//! What exists keeps its number. The malware scanner is a part of the system rather than an
//! app, so what it and the kernel tell each other isn't here (src/user/scanner.rs).
//! Test: cargo test

#![no_std]

extern crate alloc;

/// The things one app asks for, by number.
macro_rules! ops {
    ($($name:ident = $n:literal,)*) => {
        #[derive(Clone, Copy, PartialEq, Eq)]
        #[repr(u32)]
        pub enum Op {
            $($name = $n,)*
        }

        impl Op {
            pub fn of(n: u32) -> Option<Op> {
                match n {
                    $($n => Some(Op::$name),)*
                    _ => None,
                }
            }
        }
    };
}

#[cfg(target_os = "windows")]
pub mod calls;
pub mod draw;
pub mod edit;
pub mod event;
pub mod files;
pub mod gallery;
pub mod gui;
pub mod play;
pub mod settings;
pub mod store;

/// The version of the calls, events and numbers in this crate.
pub const INTERFACE: u32 = 3;
/// The oldest version an app may be built with and still run on this system.
pub const OLDEST: u32 = 1;

/// The largest piece of a file or text that goes over in one call.
pub const PIECE: usize = 1 << 20;

/// The part of an app's file with its version: these letters, then the number.
const SECTION: &[u8; 8] = b".lzapp\0\0";
const MARK: &[u8; 8] = b"LZAPP\0\0\0";

/// What `program!` puts into an app's file.
#[repr(C)]
pub struct Mark {
    mark: [u8; 8],
    interface: u32,
}

impl Mark {
    pub const NOW: Mark = Mark { mark: *MARK, interface: INTERFACE };
}

/// Once in every app's main.rs: its file says which version it was built with.
#[macro_export]
macro_rules! program {
    () => {
        #[used]
        #[unsafe(link_section = ".lzapp")]
        static LZAPP: $crate::Mark = $crate::Mark::NOW;
    };
}

/// Why an app can't run on this system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Misfit {
    /// It was built for an older system.
    TooOld,
    /// It needs a newer system.
    TooNew,
}

/// Does an app built with version `n` run on this system?
pub const fn fits(n: u32) -> Result<(), Misfit> {
    if n < OLDEST {
        Err(Misfit::TooOld)
    } else if n > INTERFACE {
        Err(Misfit::TooNew)
    } else {
        Ok(())
    }
}

/// Does the app in `file` (a whole .exe) run on this system?
pub fn check(file: &[u8]) -> Result<(), Misfit> {
    fits(interface(file))
}

/// The version the app in `file` was built with. (Apps from before there were versions
/// don't say: that was 1.)
pub fn interface(file: &[u8]) -> u32 {
    section(file).unwrap_or(1)
}

fn section(file: &[u8]) -> Option<u32> {
    let at = |o: usize, n: usize| file.get(o..o.checked_add(n)?);
    let short = |o: usize| Some(u16::from_le_bytes(at(o, 2)?.try_into().ok()?) as usize);
    let long = |o: usize| Some(u32::from_le_bytes(at(o, 4)?.try_into().ok()?));
    let pe = long(0x3C)? as usize;
    if at(0, 2)? != b"MZ" || at(pe, 4)? != b"PE\0\0" {
        return None;
    }
    let first = pe + 24 + short(pe + 20)?;
    let head = (0..short(pe + 6)?).map(|k| first + k * 40).find(|&h| at(h, 8) == Some(SECTION))?;
    let data = long(head + 20)? as usize;
    (at(data, 8)? == MARK).then(|| long(data + 8))?
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::vec::Vec;

    /// The least of an .exe that holds a part called `name` with `data`.
    fn exe(name: &[u8; 8], data: &[u8]) -> Vec<u8> {
        let mut f = std::vec![0u8; 0x200];
        f[..2].copy_from_slice(b"MZ");
        f[0x3C] = 0x80;
        f[0x80..0x84].copy_from_slice(b"PE\0\0");
        f[0x86] = 2;
        f[0x94] = 0xF0;
        let first = 0x80 + 24 + 0xF0;
        f[first..first + 5].copy_from_slice(b".text");
        f[first + 40..first + 48].copy_from_slice(name);
        f[first + 60..first + 64].copy_from_slice(&0x200u32.to_le_bytes());
        f.extend(data);
        f
    }

    fn mark(n: u32) -> Vec<u8> {
        [&MARK[..], &n.to_le_bytes()].concat()
    }

    #[test]
    fn an_app_says_its_version() {
        assert_eq!(interface(&exe(SECTION, &mark(7))), 7);
        assert_eq!(check(&exe(SECTION, &mark(INTERFACE))), Ok(()));
        assert_eq!(check(&exe(SECTION, &mark(INTERFACE + 1))), Err(Misfit::TooNew));
        assert_eq!(check(&exe(SECTION, &mark(OLDEST - 1))), Err(Misfit::TooOld));
    }

    #[test]
    fn without_a_version_it_is_the_first() {
        assert_eq!(interface(&exe(b".rdata\0\0", &mark(7))), 1);
        assert_eq!(interface(&exe(SECTION, b"something else")), 1);
        assert_eq!(interface(b""), 1);
        let whole = exe(SECTION, &mark(7));
        (0..whole.len()).for_each(|n| assert_eq!(interface(&whole[..n]), 1));
    }

    #[test]
    fn an_event_is_as_long_as_the_calls_say() {
        assert_eq!(size_of::<event::Event>(), event::SIZE);
        assert_eq!(size_of::<gui::Event>(), gui::SIZE);
    }
}
