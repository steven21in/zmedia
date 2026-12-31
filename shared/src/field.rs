//! A text box: its text, caret, selection and undo, with the keys Windows uses (Ctrl+arrows
//! by word, Shift selects, Home, End, Ctrl+Backspace...). Every place that takes typing uses
//! this one, so the keys are the same everywhere.
//!
//! Nothing of the kernel in here: Draw and the browser build this same file.
#![allow(dead_code)] // (each of the three uses its own part)

use alloc::string::String;
use alloc::vec::Vec;
use core::ops::{Deref, Range};

/// Modifier keys, as `xhci::MOD_CTRL` and `MOD_SHIFT`.
pub const CTRL: u8 = 1;
pub const SHIFT: u8 = 2;

/// Where the caret goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum To {
    Left,
    Right,
    WordLeft,
    WordRight,
    /// Start and end of the line.
    Home,
    End,
    /// Start and end of all the text.
    Top,
    Bottom,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edit {
    /// Move the caret; true: selecting on the way.
    Go(To, bool),
    /// Remove what is selected, or from the caret to there.
    Remove(To),
    SelectAll,
    Copy,
    Cut,
    Paste,
    Undo,
    Redo,
}

/// What a key (its USB code) does in a text box with these modifiers held. None: nothing
/// (letters are typed, `insert`).
pub fn edit(mods: u8, code: u8) -> Option<Edit> {
    let (ctrl, shift) = (mods & CTRL != 0, mods & SHIFT != 0);
    if mods & !(CTRL | SHIFT) != 0 {
        return None;
    }
    let by = |plain, word| if ctrl { word } else { plain };
    Some(match code {
        0x50 => Edit::Go(by(To::Left, To::WordLeft), shift),
        0x4F => Edit::Go(by(To::Right, To::WordRight), shift),
        0x4A => Edit::Go(by(To::Home, To::Top), shift),
        0x4D => Edit::Go(by(To::End, To::Bottom), shift),
        0x2A => Edit::Remove(by(To::Left, To::WordLeft)),
        0x4C if shift && !ctrl => Edit::Cut,
        0x4C => Edit::Remove(by(To::Right, To::WordRight)),
        0x49 if shift && !ctrl => Edit::Paste,
        0x49 if ctrl && !shift => Edit::Copy,
        0x1D if ctrl && shift => Edit::Redo,
        _ if !ctrl || shift => return None,
        0x04 => Edit::SelectAll,
        0x06 => Edit::Copy,
        0x1B => Edit::Cut,
        0x19 => Edit::Paste,
        0x1D => Edit::Undo,
        0x1C => Edit::Redo,
        _ => return None,
    })
}

/// `Field::spot`, for text kept elsewhere.
pub fn spot_line((x, y, h): (i32, i32, i32), over: bool, prose: bool, before: &str, after: Option<char>) -> String {
    let (over, prose) = (over as u8, prose as u8);
    let before = before.replace(char::is_control, " ");
    let after = after.filter(|c| !c.is_control()).map_or(String::new(), String::from);
    alloc::format!("spot {x} {y} {h} {over} {prose} {prose}\t{before}\t{after}\n")
}

/// The clipboard.
pub trait Clip {
    fn get(&mut self) -> Option<String>;
    fn set(&mut self, text: &str);
}

/// What may be typed after `before`: the letter to put in, or None for none.
pub type Allow = fn(before: &str, c: char) -> Option<char>;

/// The last change, so typing a word is one step to undo.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Run {
    Typing,
    Removing,
    Other,
}

type State = (String, usize, usize);
const UNDO_MAX: usize = 100;

#[derive(Clone)]
pub struct Field {
    text: String,
    /// The caret, and the other end of the selection (the same: nothing selected). Bytes.
    at: usize,
    from: usize,
    /// Longest text, in letters.
    max: usize,
    allow: Allow,
    secret: bool,
    /// No words go here (an address, a path): none are suggested.
    wordless: bool,
    lines: bool,
    run: Run,
    past: Vec<State>,
    next: Vec<State>,
}

/// (A box for a short name or a search.)
impl Default for Field {
    fn default() -> Field {
        Field::new(200)
    }
}

impl Deref for Field {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

impl Field {
    pub const fn new(max: usize) -> Field {
        Field { text: String::new(), at: 0, from: 0, max, allow: |_, c| Some(c), secret: false, wordless: false, lines: false, run: Run::Other, past: Vec::new(), next: Vec::new() }
    }

    /// With `text` in it, the caret at the end.
    pub fn with(mut self, text: &str) -> Field {
        self.set(text);
        self
    }

    pub const fn allow(mut self, f: Allow) -> Field {
        self.allow = f;
        self
    }

    /// A password: it can't be copied or undone, and nothing tells where its words are.
    pub fn secret(mut self) -> Field {
        self.secret = true;
        self.text.reserve(self.max * 4); // (never moved, so no copies are left behind)
        self
    }

    /// An address or a path: no words are suggested.
    pub const fn wordless(mut self) -> Field {
        self.wordless = true;
        self
    }

    /// May words be suggested here?
    pub fn takes_words(&self) -> bool {
        !self.secret && !self.wordless
    }

    /// What stands before the caret in its line, and the letter after it. None: something is
    /// selected.
    pub fn around(&self) -> Option<(&str, Option<char>)> {
        let line = self.text[..self.at].rfind('\n').map_or(0, |i| i + 1);
        (self.at == self.from).then(|| (&self.text[line..self.at], self.text[self.at..].chars().next()))
    }

    /// Where its caret is, for the desktop's bar of suggested words (src/wordbar.rs): a line
    /// for a program's report. `over`: the bar goes above the caret; `prose`: sentences are
    /// written here, which words may be learned from. Empty: nothing to suggest.
    pub fn spot(&self, (x, y, h): (i32, i32, i32), over: bool, prose: bool) -> String {
        match self.around().filter(|_| self.takes_words()) {
            Some((before, after)) => spot_line((x, y, h), over, prose, before, after),
            None => String::new(),
        }
    }

    /// It has more than one line.
    pub const fn lines(mut self) -> Field {
        self.lines = true;
        self
    }

    pub fn at(&self) -> usize {
        self.at
    }

    /// The other end of the selection.
    pub fn from(&self) -> usize {
        self.from
    }

    /// The caret at `at` with what is between it and `from` selected (bytes).
    pub fn put(&mut self, at: usize, from: usize) {
        let whole = |mut i: usize| {
            i = i.min(self.text.len());
            while !self.text.is_char_boundary(i) {
                i -= 1;
            }
            i
        };
        (self.at, self.from) = (whole(at), whole(from));
        self.run = Run::Other;
    }

    /// What is selected (empty: nothing).
    pub fn selected(&self) -> Range<usize> {
        self.at.min(self.from)..self.at.max(self.from)
    }

    /// The text with [ ] round what is selected, or | at the caret. Of a password: nothing.
    pub fn marked(&self) -> String {
        if self.secret {
            return String::new();
        }
        let s = self.selected();
        let mut t = self.text.clone();
        if s.is_empty() {
            t.insert(s.end, '|');
        } else {
            t.insert(s.end, ']');
            t.insert(s.start, '[');
        }
        t
    }

    /// New text from elsewhere: the caret at its end, nothing to undo.
    pub fn set(&mut self, text: &str) {
        self.text.clear();
        self.text.push_str(text);
        (self.at, self.from) = (self.text.len(), self.text.len());
        (self.run, self.past, self.next) = (Run::Other, Vec::new(), Vec::new());
    }

    pub fn clear(&mut self) {
        self.set("");
    }

    pub fn select_all(&mut self) {
        self.put(self.text.len(), 0);
    }

    /// Forget it so that nothing is left in memory.
    pub fn wipe(&mut self) {
        // SAFETY: zero bytes are valid UTF-8.
        unsafe { self.text.as_bytes_mut().fill(0) };
        self.set("");
    }

    fn state(&self) -> State {
        (self.text.clone(), self.at, self.from)
    }

    fn remember(&mut self, run: Run) {
        if !self.secret && (run != self.run || run == Run::Other) {
            if self.past.len() == UNDO_MAX {
                self.past.remove(0);
            }
            self.past.push(self.state());
        }
        self.run = run;
        self.next.clear();
    }

    fn replace(&mut self, r: Range<usize>, with: &str) {
        self.at = r.start + with.len();
        self.from = self.at;
        self.text.replace_range(r, with);
    }

    /// Put `with` in place of `r` (bytes), as one step to undo.
    pub fn exchange(&mut self, r: Range<usize>, with: &str) {
        self.remember(Run::Other);
        self.replace(r, with);
    }

    /// A letter was typed: it replaces what is selected.
    pub fn insert(&mut self, c: char) {
        let sel = self.selected();
        let Some(c) = (self.allow)(&self.text[..sel.start], c) else { return };
        if self.text.chars().count() - self.text[sel.clone()].chars().count() >= self.max {
            return;
        }
        // (A new word is a new step to undo.)
        let run = if sel.is_empty() && !c.is_whitespace() { Run::Typing } else { Run::Other };
        self.remember(run);
        self.run = Run::Typing;
        self.replace(sel, c.encode_utf8(&mut [0; 4]));
    }

    /// Paste `text`: what fits and may be typed here.
    pub fn insert_text(&mut self, text: &str) {
        let sel = self.selected();
        let mut room = self.max.saturating_sub(self.text.chars().count() - self.text[sel.clone()].chars().count());
        let mut new = String::from(&self.text[..sel.start]);
        for c in text.chars() {
            let c = match c {
                '\r' => continue,
                '\n' if self.lines => '\n',
                '\n' | '\t' => ' ',
                c if c.is_control() => continue,
                c => c,
            };
            if room == 0 {
                break;
            }
            if let Some(c) = (self.allow)(&new, c) {
                new.push(c);
                room -= 1;
            }
        }
        if new.len() > sel.start {
            self.remember(Run::Other);
            self.replace(sel.clone(), &new[sel.start..]);
        }
    }

    /// 0: a gap, 1: part of a word, 2: a sign.
    fn class(&self, c: char) -> u8 {
        match c {
            _ if self.secret => 1,
            c if c.is_whitespace() => 0,
            c if c.is_alphanumeric() || matches!(c, '_' | '\'' | '\u{2019}') => 1,
            _ => 2,
        }
    }

    /// Where `to` is from the caret.
    fn find(&self, to: To) -> usize {
        let (before, after) = self.text.split_at(self.at);
        match to {
            To::Left => before.char_indices().next_back().map_or(0, |c| c.0),
            To::Right => after.chars().next().map_or(self.at, |c| self.at + c.len_utf8()),
            // The start of this word, or of the one before.
            To::WordLeft => {
                let word = before.trim_end_matches(|c| self.class(c) == 0);
                let kind = word.chars().next_back().map(|c| self.class(c));
                word.trim_end_matches(|c| Some(self.class(c)) == kind).len()
            }
            // The start of the next word.
            To::WordRight => {
                let kind = after.chars().next().map(|c| self.class(c)).filter(|&k| k != 0);
                let rest = after.trim_start_matches(|c| Some(self.class(c)) == kind);
                self.text.len() - rest.trim_start_matches(|c| self.class(c) == 0).len()
            }
            To::Home => before.rfind('\n').map_or(0, |i| i + 1),
            To::End => after.find('\n').map_or(self.text.len(), |i| self.at + i),
            To::Top => 0,
            To::Bottom => self.text.len(),
        }
    }

    /// Do what a key asks for.
    pub fn edit(&mut self, e: Edit, clip: &mut dyn Clip) {
        let sel = self.selected();
        match e {
            Edit::Go(to, select) => {
                // Without Shift an arrow leaves the selection at that end of it.
                self.at = match to {
                    To::Left if !select && !sel.is_empty() => sel.start,
                    To::Right if !select && !sel.is_empty() => sel.end,
                    _ => self.find(to),
                };
                if !select {
                    self.from = self.at;
                }
                self.run = Run::Other;
            }
            Edit::Remove(to) => {
                let to = self.find(to);
                let r = if sel.is_empty() { self.at.min(to)..self.at.max(to) } else { sel };
                if !r.is_empty() {
                    let one = r.len() <= 4 && self.text[r.clone()].chars().count() == 1;
                    self.remember(if one { Run::Removing } else { Run::Other });
                    self.replace(r, "");
                }
            }
            Edit::SelectAll => self.select_all(),
            Edit::Copy | Edit::Cut => {
                if sel.is_empty() || self.secret {
                    return;
                }
                clip.set(&self.text[sel.clone()]);
                if e == Edit::Cut {
                    self.exchange(sel, "");
                }
            }
            Edit::Paste => {
                if let Some(t) = clip.get() {
                    self.insert_text(&t);
                }
            }
            Edit::Undo | Edit::Redo => {
                let now = self.state();
                let (take, keep) = if e == Edit::Undo { (&mut self.past, &mut self.next) } else { (&mut self.next, &mut self.past) };
                let Some(s) = take.pop() else { return };
                keep.push(now);
                (self.text, self.at, self.from) = s;
                self.run = Run::Other;
            }
        }
    }

    /// Backspace.
    pub fn back(&mut self) {
        self.edit(Edit::Remove(To::Left), &mut NoClip);
    }

    /// The part of the text (bytes) to show in a box `room` wide, so the caret is in it.
    /// `width` measures a piece of the text.
    pub fn window(&self, room: usize, width: impl Fn(&str) -> usize) -> Range<usize> {
        let len = self.text.len();
        if width(&self.text) <= room {
            return 0..len;
        }
        // Some of what comes after the caret shows too.
        let ahead = width(&self.text[self.at..]).min(room / 4);
        let mut start = 0;
        while start < self.at && width(&self.text[start..self.at]) + ahead > room {
            start += self.text[start..].chars().next().map_or(1, char::len_utf8);
        }
        let mut end = self.at;
        for c in self.text[self.at..].chars() {
            if width(&self.text[start..end + c.len_utf8()]) > room {
                break;
            }
            end += c.len_utf8();
        }
        start..end
    }
}

pub struct NoClip;
impl Clip for NoClip {
    fn get(&mut self) -> Option<String> {
        None
    }
    fn set(&mut self, _: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Board(String);
    impl Clip for Board {
        fn get(&mut self) -> Option<String> {
            Some(self.0.clone())
        }
        fn set(&mut self, t: &str) {
            self.0 = String::from(t);
        }
    }

    const LEFT: u8 = 0x50;
    const RIGHT: u8 = 0x4F;
    const HOME: u8 = 0x4A;
    const END: u8 = 0x4D;
    const BACK: u8 = 0x2A;
    const DEL: u8 = 0x4C;

    /// Press keys, then the text with [ ] round the selection and | at the caret.
    fn press(f: &mut Field, b: &mut Board, keys: &[(u8, u8)]) -> String {
        for &(m, k) in keys {
            f.edit(edit(m, k).unwrap(), b);
        }
        f.marked()
    }

    #[test]
    fn words_and_selection() {
        let (mut f, mut b) = (Field::new(99).with("one two.txt  gr\u{fc}n don't"), Board(String::new()));
        let mut p = |k: &[(u8, u8)]| press(&mut f, &mut b, k);
        assert_eq!(p(&[(CTRL, LEFT)]), "one two.txt  gr\u{fc}n |don't");
        assert_eq!(p(&[(CTRL, LEFT)]), "one two.txt  |gr\u{fc}n don't");
        assert_eq!(p(&[(CTRL, LEFT), (CTRL, LEFT)]), "one two|.txt  gr\u{fc}n don't");
        // Ctrl+Shift+Left again and again takes one more word each time.
        assert_eq!(p(&[(CTRL | SHIFT, LEFT)]), "one [two].txt  gr\u{fc}n don't");
        assert_eq!(p(&[(CTRL | SHIFT, LEFT)]), "[one two].txt  gr\u{fc}n don't");
        assert_eq!(p(&[(CTRL | SHIFT, RIGHT)]), "one [two].txt  gr\u{fc}n don't");
        assert_eq!(p(&[(0, LEFT)]), "one |two.txt  gr\u{fc}n don't");
        assert_eq!(p(&[(CTRL, RIGHT), (CTRL, RIGHT), (CTRL, RIGHT)]), "one two.txt  |gr\u{fc}n don't");
        assert_eq!(p(&[(SHIFT, END)]), "one two.txt  [gr\u{fc}n don't]");
        assert_eq!(p(&[(0, RIGHT), (SHIFT, LEFT)]), "one two.txt  gr\u{fc}n don'[t]");
        assert_eq!(p(&[(0, HOME), (0, LEFT), (CTRL, LEFT)]), "|one two.txt  gr\u{fc}n don't");
        assert_eq!(p(&[(CTRL, DEL)]), "|two.txt  gr\u{fc}n don't");
        assert_eq!(p(&[(0, END), (CTRL, BACK), (0, BACK), (0, BACK), (0, RIGHT)]), "two.txt  gr\u{fc}|");
        assert_eq!(p(&[(CTRL, 0x04), (0, DEL), (0, DEL), (0, BACK)]), "|");
    }

    #[test]
    fn clipboard_and_undo() {
        let (mut f, mut b) = (Field::new(12), Board(String::new()));
        "red blue".chars().for_each(|c| f.insert(c));
        assert_eq!(press(&mut f, &mut b, &[(CTRL | SHIFT, LEFT), (CTRL, 0x1B)]), "red |");
        assert_eq!(b.0, "blue");
        assert_eq!(press(&mut f, &mut b, &[(0, HOME), (CTRL, 0x19)]), "blue|red ");
        // No room for all of it; line ends become gaps.
        b.0 = String::from("a\r\nbcdefgh");
        assert_eq!(press(&mut f, &mut b, &[(SHIFT, 0x49)]), "bluea bc|red ");
        assert_eq!(press(&mut f, &mut b, &[(CTRL, 0x1D), (CTRL, 0x1D)]), "|red ");
        assert_eq!(press(&mut f, &mut b, &[(CTRL, 0x1D)]), "red [blue]");
        // Typing comes back a word at a time.
        assert_eq!(press(&mut f, &mut b, &[(CTRL, 0x1D)]), "red|");
        assert_eq!(press(&mut f, &mut b, &[(CTRL, 0x1D), (CTRL, 0x1D)]), "|");
        assert_eq!(press(&mut f, &mut b, &[(CTRL, 0x1C), (CTRL | SHIFT, 0x1D), (CTRL, 0x1C), (CTRL, 0x1C)]), "blue|red ");
        // Copy with nothing selected leaves the clipboard alone; typing replaces a selection.
        press(&mut f, &mut b, &[(CTRL, 0x06)]);
        assert_eq!(b.0, "a\r\nbcdefgh");
        press(&mut f, &mut b, &[(CTRL, 0x04)]);
        f.insert('x');
        assert_eq!(press(&mut f, &mut b, &[]), "x|");
    }

    #[test]
    fn a_password_gives_nothing_away() {
        let (mut f, mut b) = (Field::new(63).secret().with("my dog.7"), Board(String::from("old")));
        assert_eq!(press(&mut f, &mut b, &[(CTRL, LEFT)]), "");
        assert_eq!(f.at(), 0);
        press(&mut f, &mut b, &[(CTRL, 0x04), (CTRL, 0x06), (SHIFT, DEL)]);
        assert_eq!((&*f, b.0.as_str()), ("my dog.7", "old"));
        f.insert('n');
        press(&mut f, &mut b, &[(CTRL, 0x1D)]);
        assert_eq!(&*f, "n");
        assert!(f.past.is_empty());
    }

    #[test]
    fn lines_and_what_shows() {
        let (mut f, mut b) = (Field::new(99).lines().with("ab cd\nef gh"), Board(String::new()));
        assert_eq!(press(&mut f, &mut b, &[(0, HOME)]), "ab cd\n|ef gh");
        assert_eq!(press(&mut f, &mut b, &[(CTRL, LEFT), (0, END)]), "ab cd|\nef gh");
        assert_eq!(press(&mut f, &mut b, &[(CTRL, END), (CTRL | SHIFT, HOME)]), "[ab cd\nef gh]");
        let mut f = Field::new(99).with("0123456789abcdef");
        let w = |t: &str| t.chars().count();
        assert_eq!(&f[f.window(20, w)], "0123456789abcdef");
        assert_eq!(&f[f.window(8, w)], "89abcdef");
        f.put(9, 9);
        assert_eq!(&f[f.window(8, w)], "3456789a");
        f.put(0, 0);
        assert_eq!(&f[f.window(8, w)], "01234567");
        // A place inside a letter is moved to its start.
        f.set("\u{fc}");
        f.put(1, 9);
        assert_eq!((f.at(), f.from()), (0, 2));
    }

    #[test]
    fn only_what_may_be_typed() {
        let mut f = Field::new(9).allow(|before, c| if before.is_empty() { Some(c.to_ascii_uppercase()) } else { Some(c).filter(|&c| c != '/') });
        f.insert_text("a/b");
        assert_eq!(&*f, "Ab");
    }
}
