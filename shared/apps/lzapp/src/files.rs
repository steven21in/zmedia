//! What Files asks for with `LzFilesHost` (src/user/filescalls.rs says what each takes), and
//! what it is told about the open folder (`View`).

use alloc::string::String;
use alloc::vec::Vec;

ops! {
    Error = 1,
    Answer = 2,
    // What there is to show.
    View = 3,
    Bin = 4,
    Read = 5,
    Children = 6,
    // To another folder.
    Home = 10,
    Place = 11,
    Into = 12,
    Up = 13,
    Crumb = 14,
    Child = 15,
    Typed = 16,
    Back = 17,
    Forward = 18,
    Stick = 19,
    Drives = 20,
    FindDrives = 21,
    NewTab = 25,
    Tab = 26,
    NextTab = 27,
    CloseTab = 28,
    Split = 29,
    Sort = 30,
    // Something is done with the files picked.
    Copy = 40,
    Paste = 41,
    PasteInto = 42,
    ToOther = 43,
    Rename = 44,
    NewFolder = 45,
    Delete = 46,
    DeleteForGood = 47,
    Restore = 48,
    Purge = 49,
    EmptyBin = 50,
    Undo = 51,
    Open = 52,
    Edit = 53,
    Draw = 54,
    Wallpaper = 55,
    ProfilePhoto = 56,
    Install = 57,
    ToDesktop = 58,
    // The desktop.
    Notify = 70,
    Menu = 71,
    Report = 72,
    Log = 73,
    Info = 74,
    Command = 75,
    Keep = 76,
    Kept = 77,
    Asked = 78,
    Reply = 79,
    Clip = 80,
    SetClip = 81,
}

/// `LzFilesHost`'s answer when it failed (`Op::Error` says why).
pub const FAILED: u64 = u64::MAX;

/// `Item::is`: a folder; the Text Editor can open it.
pub const DIR: u8 = 1;
pub const TEXT: u8 = 2;

/// The orders of `View::sort`.
pub const BY_NAME: u8 = 0;
pub const BY_DATE: u8 = 1;
pub const BY_TYPE: u8 = 2;
pub const BY_SIZE: u8 = 3;

/// A drive.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Place {
    pub name: String,
    pub detail: String,
    pub usb: bool,
    /// Why it can't be opened ("": it can).
    pub locked: String,
    pub total: u64,
    pub free: Option<u64>,
}

/// A file or folder.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Item {
    pub name: String,
    pub is: u8,
    pub size: u64,
    /// As FAT writes them.
    pub date: u16,
    pub time: u16,
}

/// The side of a split view that isn't in front.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Other {
    pub tab: u32,
    pub title: String,
    pub items: Vec<Item>,
    pub same_drive: bool,
}

/// Everything about the folder that is open.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct View {
    /// Which folder this is: goes along with what is to be done with its files, so that it is
    /// never done in another one.
    pub folder: u64,
    pub places: Vec<Place>,
    /// The drive it is on (None: This PC).
    pub at: Option<u32>,
    pub crumbs: Vec<String>,
    pub items: Vec<Item>,
    pub error: Option<String>,
    /// Is there something behind Back, Forward and Up?
    pub can: [bool; 3],
    pub tabs: Vec<String>,
    pub tab: u32,
    /// Split view: the tabs side by side, and whether the left one is in front.
    pub split: Option<(u32, u32)>,
    pub left: bool,
    pub other: Option<Other>,
    pub sort: u8,
    pub backwards: bool,
    /// Why nothing can be changed here ("": it can).
    pub fixed: String,
    /// A file is on the clipboard; a delete can be undone.
    pub paste: bool,
    pub undo: bool,
    /// Something is in the Recycle Bin.
    pub bin: bool,
}

/// Something in the Recycle Bin.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Binned {
    pub id: String,
    pub item: Item,
    pub folder: Vec<String>,
}

/// Something that goes over as bytes. (Names come from other people's drives and may hold
/// anything, line ends too, so everything has its length in front.)
pub trait Told: Sized {
    fn put(&self, to: &mut Vec<u8>);
    /// None: the bytes aren't one.
    fn take(from: &mut &[u8]) -> Option<Self>;

    fn bytes(&self) -> Vec<u8> {
        let mut v = Vec::new();
        self.put(&mut v);
        v
    }

    fn read(mut from: &[u8]) -> Option<Self> {
        let r = Self::take(&mut from)?;
        from.is_empty().then_some(r)
    }
}

macro_rules! numbers {
    ($($t:ty)*) => {$(
        impl Told for $t {
            fn put(&self, to: &mut Vec<u8>) {
                to.extend(self.to_le_bytes());
            }
            fn take(from: &mut &[u8]) -> Option<Self> {
                let (n, rest) = from.split_first_chunk()?;
                *from = rest;
                Some(<$t>::from_le_bytes(*n))
            }
        }
    )*};
}
numbers! { u8 u16 u32 u64 }

impl Told for bool {
    fn put(&self, to: &mut Vec<u8>) {
        to.push(*self as u8);
    }
    fn take(from: &mut &[u8]) -> Option<Self> {
        Some(u8::take(from)? != 0)
    }
}

impl Told for String {
    fn put(&self, to: &mut Vec<u8>) {
        (self.len() as u32).put(to);
        to.extend(self.as_bytes());
    }
    fn take(from: &mut &[u8]) -> Option<Self> {
        let n = u32::take(from)? as usize;
        let (t, rest) = from.split_at_checked(n)?;
        *from = rest;
        String::from_utf8(t.to_vec()).ok()
    }
}

impl<T: Told> Told for Vec<T> {
    fn put(&self, to: &mut Vec<u8>) {
        (self.len() as u32).put(to);
        self.iter().for_each(|x| x.put(to));
    }
    fn take(from: &mut &[u8]) -> Option<Self> {
        let n = u32::take(from)?;
        (0..n).map(|_| T::take(from)).collect()
    }
}

impl<T: Told> Told for Option<T> {
    fn put(&self, to: &mut Vec<u8>) {
        self.is_some().put(to);
        self.iter().for_each(|x| x.put(to));
    }
    fn take(from: &mut &[u8]) -> Option<Self> {
        if bool::take(from)? { T::take(from).map(Some) } else { Some(None) }
    }
}

impl<A: Told, B: Told> Told for (A, B) {
    fn put(&self, to: &mut Vec<u8>) {
        self.0.put(to);
        self.1.put(to);
    }
    fn take(from: &mut &[u8]) -> Option<Self> {
        Some((A::take(from)?, B::take(from)?))
    }
}

impl Told for [bool; 3] {
    fn put(&self, to: &mut Vec<u8>) {
        self.iter().for_each(|x| x.put(to));
    }
    fn take(from: &mut &[u8]) -> Option<Self> {
        Some([bool::take(from)?, bool::take(from)?, bool::take(from)?])
    }
}

macro_rules! told {
    ($($t:ident { $($f:ident)* })*) => {$(
        impl Told for $t {
            fn put(&self, to: &mut Vec<u8>) {
                $(self.$f.put(to);)*
            }
            fn take(from: &mut &[u8]) -> Option<Self> {
                Some($t { $($f: Told::take(from)?),* })
            }
        }
    )*};
}
told! {
    Place { name detail usb locked total free }
    Item { name is size date time }
    Other { tab title items same_drive }
    Binned { id item folder }
    View { folder places at crumbs items error can tabs tab split left other sort backwards fixed paste undo bin }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn sample() -> View {
        let item = |n: &str, is| Item { name: n.into(), is, size: 5_000_000_000, date: 0x5D9F, time: 7 };
        View {
            folder: 77,
            places: vec![Place { name: "USB Stick".into(), usb: true, free: Some(3), total: 9, ..Default::default() }],
            at: Some(0),
            crumbs: vec!["USB Stick".into(), "Fotos für Åsa".into()],
            items: vec![item("a\nb\t\0c", DIR), item("", TEXT)],
            can: [true, false, true],
            tabs: vec!["x".into()],
            split: Some((0, 1)),
            other: Some(Other { tab: 1, title: "t".into(), items: vec![item("q", 0)], same_drive: true }),
            fixed: "no".into(),
            undo: true,
            ..Default::default()
        }
    }

    #[test]
    fn a_folder_arrives_as_it_was_sent() {
        let v = sample();
        assert_eq!(View::read(&v.bytes()), Some(v));
    }

    #[test]
    fn a_part_of_one_is_none() {
        let b = sample().bytes();
        (0..b.len()).for_each(|n| assert_eq!(View::read(&b[..n]), None));
        assert_eq!(Vec::<String>::read(&[255; 4]), None);
        assert_eq!(View::read(&[b, vec![0]].concat()), None);
    }
}
