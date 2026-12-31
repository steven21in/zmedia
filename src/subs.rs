//! Subtitles, from the text file beside a film (SRT, or the web's VTT).

/// The endings of such files.
pub const KINDS: [&str; 2] = ["srt", "vtt"];

/// When (us, from and to) which lines are to be read.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub from: i64,
    pub to: i64,
    pub text: String,
}

/// Which of a folder's files are `film`'s subtitles: the same name, perhaps with a language
/// before the ending ("Lake.en.srt").
pub fn of<'a>(film: &str, names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let stem = film.rsplit_once('.').map_or(film, |n| n.0).to_lowercase();
    names
        .filter(|n| {
            let n = n.to_lowercase();
            let Some((rest, end)) = n.rsplit_once('.') else { return false };
            KINDS.contains(&end) && rest.strip_prefix(&stem).is_some_and(|l| l.is_empty() || l.starts_with('.'))
        })
        .min_by_key(|n| n.len())
}

/// The bytes as text: UTF-8, UTF-16, or what old programs wrote.
fn text(d: &[u8]) -> String {
    let wide = |big: bool| {
        let v: Vec<u16> = d[2..].as_chunks::<2>().0.iter().map(|c| if big { u16::from_be_bytes(*c) } else { u16::from_le_bytes(*c) }).collect();
        String::from_utf16_lossy(&v)
    };
    match d {
        [0xFF, 0xFE, ..] => wide(false),
        [0xFE, 0xFF, ..] => wide(true),
        _ => match std::str::from_utf8(d.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(d)) {
            Ok(t) => t.into(),
            Err(_) => d.iter().map(|&b| b as char).collect(),
        },
    }
}

/// "00:01:02,345", "01:02.345" in microseconds.
fn time(t: &str) -> Option<i64> {
    let (t, ms) = t.trim().split_once([',', '.'])?;
    let mut s = 0i64;
    for p in t.split(':') {
        s = s.checked_mul(60)?.checked_add(p.parse::<u32>().ok()? as i64)?;
    }
    let ms: i64 = format!("{:0<3}", ms.get(..3.min(ms.len()))?).parse().ok()?;
    Some((s * 1000 + ms) * 1000)
}

/// Without "<i>" and "{\an8}", and with "&amp;" and the like as they are meant.
fn plain(t: &str) -> String {
    let mut o = String::new();
    let mut until = None;
    for (i, c) in t.char_indices() {
        match (until, c) {
            (Some(e), c) if c == e => until = None,
            (Some(_), _) => {}
            (None, '<') if t[i..].contains('>') => until = Some('>'),
            (None, '{') if t[i..].starts_with("{\\") && t[i..].contains('}') => until = Some('}'),
            _ => o.push(c),
        }
    }
    o.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&").trim().into()
}

pub fn read(d: &[u8]) -> Vec<Line> {
    let mut out: Vec<Line> = vec![];
    let mut on = false;
    let t = text(d);
    for l in t.lines() {
        if let Some((a, b)) = l.split_once("-->") {
            // (Behind the time VTT may say where on the screen.)
            let to = b.split_whitespace().next().and_then(time);
            on = false;
            if let (Some(from), Some(to)) = (time(a), to) {
                out.push(Line { from, to, text: String::new() });
                on = true;
            }
        } else if l.trim().is_empty() {
            on = false;
        } else if on && let Some(k) = out.last_mut() {
            let l = plain(l);
            if !l.is_empty() {
                k.text += if k.text.is_empty() { "" } else { "\n" };
                k.text += &l;
            }
        }
    }
    out.retain(|l| !l.text.is_empty() && l.to > l.from);
    out.sort_by_key(|l| l.from);
    out
}

/// What is to be read at `us`.
pub fn at(all: &[Line], us: i64) -> String {
    let end = all.partition_point(|l| l.from <= us);
    // (Two people may speak at once; none stays for more than some lines.)
    let v: Vec<&str> = all[end.saturating_sub(4)..end].iter().filter(|l| us < l.to).map(|l| l.text.as_str()).collect();
    v.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_kinds() {
        let srt = "\u{feff}1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>We should have</i>\r\nbrought the other boat.\r\n\r\n2\r\n00:01:00,000 --> 00:01:02,000 X1:0\r\n{\\an8}2 > 1 & that\r\n";
        let v = read(srt.as_bytes());
        assert_eq!(v.len(), 2);
        assert_eq!(at(&v, 1_600_000), "We should have\nbrought the other boat.");
        assert_eq!((at(&v, 1_400_000), at(&v, 3_000_000), at(&v, 61_000_000)), (String::new(), String::new(), "2 > 1 & that".into()));
        let vtt = "WEBVTT\n\nNOTE by hand\n\nintro\n00:01.5 --> 00:03.000 line:80%\n<v Ann>Fish &amp; chips\n\n00:02.000 --> 00:04.000\nYes";
        assert_eq!(at(&read(vtt.as_bytes()), 2_500_000), "Fish & chips\nYes");
        let wide: Vec<u8> = [0xFF, 0xFE].into_iter().chain("1\n00:00:00,000 --> 00:00:01,000\nHé\n".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(at(&read(&wide), 0), "Hé");
        assert_eq!(at(&read(b"1\n00:00:00,000 --> 00:00:01,000\nH\xE9\n"), 0), "Hé");
        assert!(read(b"no times --> here\nx").is_empty());
    }

    #[test]
    fn beside_the_film() {
        let v = ["Lake.mp4", "Lake two.srt", "lake.en.srt", "Lake.SRT", "Lake.txt"];
        assert_eq!(of("Lake.mp4", v.into_iter()), Some("Lake.SRT"));
        assert_eq!(of("Lake two.mkv", v.into_iter()), Some("Lake two.srt"));
        assert_eq!(of("Sea.mp4", v.into_iter()), None);
    }
}
