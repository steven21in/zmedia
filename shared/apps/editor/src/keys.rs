//! The on-screen keyboard: letters, two pages of signs, Tab and arrows.

use crate::canvas::{Icon, Rect, rect};
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Char(char),
    Shift,
    /// Letters, signs, more signs.
    Page,
    Back,
    Enter,
    Tab,
    Left,
    Right,
    Up,
    Down,
    Hide,
}

pub enum Cap {
    Letter(char),
    Word(&'static str),
    Icon(Icon),
}

pub const LETTERS: u8 = 0;

/// The keys of `page` in `r`: where each is, what is on it. `gap` between them.
pub fn keys(r: Rect, page: u8, shift: bool, gap: i32) -> Vec<(Rect, Key, Cap)> {
    let rows: [&str; 4] = match page {
        LETTERS => ["1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm"],
        1 => ["1234567890", "()[]{}<>\\|", "+-*/=_^$.,", "?!:;\"'@"],
        _ => ["1234567890", "#%&~`\u{b0}\u{20ac}\u{a3}\u{b1}\u{d7}", "\u{e4}\u{f6}\u{fc}\u{df}\u{e9}\u{e8}\u{e0}\u{e7}\u{f1}\u{e5}", "\u{201e}\u{201c}\u{201d}\u{2013}\u{2026}\u{a7}\u{2022}"],
    };
    let mut out = Vec::new();
    let (kh, kw) = ((r.h - 6 * gap) / 5, (r.w - 11 * gap) / 10);
    for (n, row) in rows.iter().enumerate() {
        let count = row.chars().count() as i32;
        let mut x = r.x + (r.w - count * kw - (count - 1) * gap) / 2;
        let y = r.y + gap + n as i32 * (kh + gap);
        if n == 3 {
            let side = x - r.x - 2 * gap;
            if page == LETTERS {
                out.push((rect(r.x + gap, y, side, kh), Key::Shift, Cap::Icon(Icon::Shift)));
            }
            out.push((rect(r.right() - gap - side, y, side, kh), Key::Back, Cap::Icon(Icon::Delete)));
        }
        for c in row.chars() {
            let c = if shift && page == LETTERS { c.to_ascii_uppercase() } else { c };
            out.push((rect(x, y, kw, kh), Key::Char(c), Cap::Letter(c)));
            x += kw + gap;
        }
    }
    let y = r.y + gap + 4 * (kh + gap);
    let mut x = r.x + gap;
    let mut key = |tenths: i32, k: Key, cap: Cap| {
        let w = (kw + gap) * tenths / 10 - gap;
        out.push((rect(x, y, w, kh), k, cap));
        x += w + gap;
    };
    key(10, Key::Hide, Cap::Icon(Icon::Hide));
    key(10, Key::Page, Cap::Word(["{ } $", "\u{e4} \u{e9}", "abc"][page.min(2) as usize]));
    key(9, Key::Tab, Cap::Icon(Icon::Tab));
    key(33, Key::Char(' '), Cap::Word("space"));
    for (k, i) in [(Key::Left, Icon::Back), (Key::Up, Icon::Up), (Key::Down, Icon::Hide), (Key::Right, Icon::Forward)] {
        key(6, k, Cap::Icon(i));
    }
    key(14, Key::Enter, Cap::Icon(Icon::Enter));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_fit_and_reach_every_sign_of_a_regex() {
        let r = rect(10, 20, 1000, 400);
        let mut chars = Vec::new();
        for page in 0..3 {
            let k = keys(r, page, false, 8);
            for (i, (a, key, _)) in k.iter().enumerate() {
                assert!(a.x >= r.x && a.right() <= r.right() && a.y >= r.y && a.bottom() <= r.bottom(), "{key:?} {a:?}");
                assert!(a.w > 40, "{key:?} {a:?}");
                assert!(k[..i].iter().all(|(b, ..)| b.and(*a).w == 0 || b.and(*a).h == 0), "{key:?}");
                if let Key::Char(c) = key {
                    chars.push(*c);
                }
            }
        }
        assert!("\\d+(a|b)[^c]{2}.*?$1/_-<>=!#%&~`@\"';:,".chars().all(|c| chars.contains(&c)));
    }
}
