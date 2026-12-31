//! The songs Zarus OS knows: found by walking the drives, a folder or file at a time, and
//! kept in a text file so that the next start has them at once.

use crate::decode::{self, Info, KINDS, ext};
use crate::{Entry, Host};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// A song's place in `Library::songs`. It stays the same as long as the program runs.
pub type Id = usize;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    /// Its folder's address, and its name there.
    pub to: String,
    pub file: String,
    pub size: u64,
    pub date: String,
    pub title: String,
    pub artist: String,
    pub album_artist: String,
    pub album: String,
    pub track: u32,
    pub disc: u32,
    pub year: u32,
    pub ms: u64,
    pub format: String,
    pub rate: u32,
    pub plays: u32,
    pub favourite: bool,
    /// Not on its drive any more (or the drive isn't there).
    pub gone: bool,
}

impl Song {
    fn key(&self) -> String {
        key(&self.to, &self.file)
    }

    pub fn by(&self) -> &str {
        if self.artist.is_empty() { "Unknown artist" } else { &self.artist }
    }

    /// Who its album is listed under.
    pub fn album_by(&self) -> &str {
        if self.album_artist.is_empty() { self.by() } else { &self.album_artist }
    }

    pub fn album(&self) -> &str {
        if self.album.is_empty() { "Unknown album" } else { &self.album }
    }

    /// The folder's own name.
    pub fn folder(&self) -> &str {
        folder_name(&self.to)
    }

    fn learn(&mut self, i: Info) {
        self.title = if i.title.is_empty() { title_of(&self.file) } else { i.title };
        (self.artist, self.album_artist, self.album) = (i.artist, i.album_artist, i.album);
        (self.track, self.disc, self.year, self.ms, self.rate) = (i.track, i.disc, i.year, i.ms, i.rate);
        self.format = i.format.into();
    }
}

fn key(to: &str, file: &str) -> String {
    format!("{to}/{file}").to_lowercase()
}

/// "Stick|USB|Music/First Light": "First Light"; of a drive's top folder, the drive.
pub fn folder_name(to: &str) -> &str {
    let (drive, path) = to.rsplit_once('|').unwrap_or(("", to));
    if path.is_empty() {
        drive.split('|').next().unwrap_or(drive)
    } else { path.rsplit('/').next().unwrap_or(path) }
}

/// "03 - Glass River.mp3": "Glass River".
fn title_of(file: &str) -> String {
    let t = file.rsplit_once('.').map_or(file, |p| p.0);
    let rest = t.trim_start_matches(|c: char| c.is_ascii_digit());
    let short = rest.trim_start_matches([' ', '-', '.', '_']);
    // ("1999" and "7 Rings" are names, "07. Rings" is a number and a name.)
    let numbered = t.len() - rest.len() >= 1 && rest.len() > short.len() && (t.starts_with('0') || !rest.starts_with(' ') || rest.trim_start().starts_with('-'));
    if numbered && !short.is_empty() { short.into() } else { t.replace('_', " ") }
}

/// Words compared as people do: capitals and accents of the same letter together, "The" left out.
pub fn sort_key(t: &str) -> String {
    let t = fold(t);
    t.strip_prefix("the ").map_or(t.clone(), String::from)
}

/// Small letters without the usual accents, for looking for and sorting words.
pub fn fold(t: &str) -> String {
    t.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            '\u{e0}'..='\u{e5}' => 'a',
            '\u{e7}' => 'c',
            '\u{e8}'..='\u{eb}' => 'e',
            '\u{ec}'..='\u{ef}' => 'i',
            '\u{f1}' => 'n',
            '\u{f2}'..='\u{f6}' | '\u{f8}' => 'o',
            '\u{f9}'..='\u{fc}' => 'u',
            '\u{fd}' | '\u{ff}' => 'y',
            '\u{2019}' => '\'',
            c => c,
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playlist {
    pub name: String,
    pub songs: Vec<Id>,
}

/// Several songs under one name: an album, an artist, a folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: String,
    pub sub: String,
    pub songs: Vec<Id>,
}

#[derive(Default)]
pub struct Library {
    pub songs: Vec<Song>,
    pub playlists: Vec<Playlist>,
    /// The songs that played last, in their order.
    pub last: Vec<Id>,
    /// Settings of the window: a word and its value.
    pub settings: HashMap<String, String>,
    /// Whether there is something new to keep.
    changed: bool,
    by_key: HashMap<String, Id>,
    scan: Option<Scan>,
}

/// A look through the drives, under way.
#[derive(Default)]
struct Scan {
    /// Folders still to look into, and how deep they are.
    folders: Vec<(String, u8)>,
    /// Files whose tags are still to be read.
    files: Vec<(String, Entry)>,
    seen: HashSet<Id>,
    /// Drives that answered: songs that weren't seen there are gone.
    drives: Vec<String>,
}

/// Folders of programs and of the system hold sounds, but no music.
pub(crate) const NOT_MUSIC: [&str; 9] = ["zarus", "appdata", "windows", "program files", "program files (x86)", "programdata", "$recycle.bin", "system volume information", "node_modules"];
pub(crate) const DEPTH: u8 = 12;

fn drive_of(to: &str) -> &str {
    to.rsplit_once('|').map_or("", |p| p.0)
}

/// The address of `name` in folder `to`.
pub fn inside(to: &str, name: &str) -> String {
    if to.ends_with('|') { format!("{to}{name}") } else { format!("{to}/{name}") }
}

fn plain(t: &str) -> String {
    t.replace(['\t', '\n', '\r'], " ")
}

impl Library {
    pub fn load(host: &mut dyn Host) -> Library {
        let mut l = Library::default();
        let t = host.kept();
        let mut lists = Vec::new();
        for line in t.lines() {
            let p: Vec<&str> = line.split('\t').collect();
            let n = |k: usize| p.get(k).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
            let s = |k: usize| p.get(k).map_or(String::new(), |v| v.to_string());
            match p[0] {
                "song" if p.len() >= 17 => {
                    let song = Song {
                        to: s(1), file: s(2), size: n(3), date: s(4), title: s(5), artist: s(6), album_artist: s(7), album: s(8), track: n(9) as u32, disc: n(10) as u32, year: n(11) as u32,
                        ms: n(12), format: s(13), rate: n(14) as u32, plays: n(15) as u32, favourite: n(16) != 0, gone: false,
                    };
                    l.add(song);
                }
                "list" if p.len() >= 2 => lists.push((s(1), p[2..].iter().filter_map(|v| v.parse::<usize>().ok()).collect::<Vec<_>>())),
                "last" => l.last = p[1..].iter().filter_map(|v| v.parse().ok()).collect(),
                "set" if p.len() == 3 => {
                    l.settings.insert(s(1), s(2));
                }
                _ => {}
            }
        }
        let n = l.songs.len();
        l.last.retain(|&i| i < n);
        l.playlists = lists.into_iter().map(|(name, songs)| Playlist { name, songs: songs.into_iter().filter(|&i| i < n).collect() }).collect();
        l.changed = false;
        l
    }

    /// Keep it, if something changed.
    pub fn save(&mut self, host: &mut dyn Host) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        let mut t = String::new();
        // A song that is gone stays while it is a favourite or in a playlist: its drive may come back.
        let wanted: HashSet<Id> = self.playlists.iter().flat_map(|p| &p.songs).chain(&self.last).copied().collect();
        let mut at = HashMap::new();
        for (i, s) in self.songs.iter().enumerate() {
            if s.gone && !s.favourite && s.plays == 0 && !wanted.contains(&i) {
                continue;
            }
            at.insert(i, at.len());
            let _ = writeln!(
                t,
                "song\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                s.to, s.file, s.size, s.date, plain(&s.title), plain(&s.artist), plain(&s.album_artist), plain(&s.album), s.track, s.disc, s.year, s.ms, s.format, s.rate, s.plays, s.favourite as u8
            );
        }
        let row = |t: &mut String, songs: &[Id]| {
            songs.iter().filter_map(|i| at.get(i)).for_each(|i| {
                let _ = write!(t, "\t{i}");
            });
            t.push('\n');
        };
        for p in &self.playlists {
            let _ = write!(t, "list\t{}", plain(&p.name));
            row(&mut t, &p.songs);
        }
        t.push_str("last");
        row(&mut t, &self.last);
        let mut set: Vec<_> = self.settings.iter().collect();
        set.sort();
        set.iter().for_each(|(k, v)| {
            let _ = writeln!(t, "set\t{k}\t{}", plain(v));
        });
        // (Tried again with the next change, if the drive is away.)
        host.keep(&t);
    }

    pub fn set(&mut self, k: &str, v: &str) {
        if self.settings.get(k).is_none_or(|w| w != v) {
            self.settings.insert(k.into(), v.into());
            self.changed = true;
        }
    }

    pub fn remember(&mut self, songs: &[Id]) {
        if self.last != songs {
            self.last = songs.to_vec();
            self.changed = true;
        }
    }

    pub fn setting(&self, k: &str) -> &str {
        self.settings.get(k).map_or("", |v| v)
    }

    fn add(&mut self, s: Song) -> Id {
        let id = self.songs.len();
        self.by_key.insert(s.key(), id);
        self.songs.push(s);
        self.changed = true;
        id
    }

    pub fn find(&self, to: &str, file: &str) -> Option<Id> {
        self.by_key.get(&key(to, file)).copied()
    }

    /// A song known already or not, for a file asked for by name.
    pub fn take(&mut self, host: &mut dyn Host, to: &str, file: &str) -> Result<Id, String> {
        if let Some(i) = self.find(to, file).filter(|&i| !self.songs[i].gone) {
            return Ok(i);
        }
        let info = decode::info(host.open(to, file)?, file, false)?;
        let i = self.find(to, file).unwrap_or_else(|| self.add(Song { to: to.into(), file: file.into(), ..Default::default() }));
        self.songs[i].learn(info);
        self.songs[i].gone = false;
        self.changed = true;
        Ok(i)
    }

    // ---- looking for songs ----

    /// Look through the drives again.
    pub fn rescan(&mut self, host: &mut dyn Host) {
        let folders = host.roots().into_iter().map(|r| (r, 0)).collect();
        self.scan = Some(Scan { folders, ..Default::default() });
    }

    pub fn scanning(&self) -> bool {
        self.scan.is_some()
    }

    /// One folder or file of the scan. True: what can be shown changed.
    pub fn scan_on(&mut self, host: &mut dyn Host) -> bool {
        let Some(mut scan) = self.scan.take() else { return false };
        // (Tags first: songs appear while the rest is still looked for.)
        if let Some((to, e)) = scan.files.pop() {
            let info = host.open(&to, &e.name).and_then(|f| decode::info(f, &e.name, false));
            let new = Song { to: to.clone(), file: e.name.clone(), size: e.size, date: e.date.clone(), ..Default::default() };
            let was = self.find(&to, &e.name);
            // What can't be played isn't listed.
            if let Ok(info) = info {
                let id = was.unwrap_or_else(|| self.add(new));
                let s = &mut self.songs[id];
                (s.size, s.date, s.gone) = (e.size, e.date, false);
                s.learn(info);
                scan.seen.insert(id);
                self.changed = true;
            }
            self.scan = Some(scan);
            return true;
        }
        let mut news = false;
        if let Some((to, depth)) = scan.folders.pop() {
            if let Ok(rows) = host.list(&to) {
                if depth == 0 {
                    scan.drives.push(drive_of(&to).to_string());
                }
                for e in rows {
                    if e.dir {
                        let hidden = e.name.starts_with('.') || depth == 0 && NOT_MUSIC.contains(&e.name.to_lowercase().as_str());
                        if depth < DEPTH && !hidden {
                            scan.folders.push((inside(&to, &e.name), depth + 1));
                        }
                    } else if KINDS.contains(&ext(&e.name).as_str()) && e.size > 0 {
                        match self.find(&to, &e.name) {
                            Some(id) if self.songs[id].size == e.size && self.songs[id].date == e.date => {
                                news |= std::mem::take(&mut self.songs[id].gone);
                                scan.seen.insert(id);
                            }
                            _ => scan.files.push((to.clone(), e)),
                        }
                    }
                }
                // (Taken from the end: the first of the folder comes first.)
                scan.files.reverse();
            }
            self.scan = Some(scan);
            return news;
        }
        for (i, s) in self.songs.iter_mut().enumerate() {
            let there = scan.seen.contains(&i) || scan.drives.is_empty();
            s.gone |= !there;
        }
        self.save(host);
        true
    }

    /// Song `i` couldn't be opened: it isn't there.
    pub fn lost(&mut self, i: Id) {
        self.songs[i].gone = true;
    }

    // ---- what the window lists ----

    pub fn there(&self) -> Vec<Id> {
        (0..self.songs.len()).filter(|&i| !self.songs[i].gone).collect()
    }

    /// All songs by name.
    pub fn by_title(&self) -> Vec<Id> {
        self.sorted(self.there(), |s| (sort_key(&s.title), sort_key(s.by()), 0))
    }

    pub fn sorted<K: Ord>(&self, mut v: Vec<Id>, f: impl Fn(&Song) -> K) -> Vec<Id> {
        v.sort_by_cached_key(|&i| f(&self.songs[i]));
        v
    }

    /// Newest first.
    pub fn recent(&self) -> Vec<Id> {
        let mut v = self.by_title();
        v.sort_by(|&a, &b| self.songs[b].date.cmp(&self.songs[a].date));
        v
    }

    pub fn most_played(&self) -> Vec<Id> {
        let mut v = self.by_title();
        v.retain(|&i| self.songs[i].plays > 0);
        v.sort_by_key(|&i| std::cmp::Reverse(self.songs[i].plays));
        v
    }

    pub fn favourites(&self) -> Vec<Id> {
        let mut v = self.by_title();
        v.retain(|&i| self.songs[i].favourite);
        v
    }

    fn groups(&self, songs: Vec<Id>, key: impl Fn(&Song) -> (String, String), sub: impl Fn(&[Id]) -> String) -> Vec<Group> {
        let mut at: HashMap<(String, String), usize> = HashMap::new();
        let mut out: Vec<Group> = Vec::new();
        for i in songs {
            let (name, more) = key(&self.songs[i]);
            let k = *at.entry((fold(&name), fold(&more))).or_insert_with(|| {
                out.push(Group { name, sub: String::new(), songs: vec![] });
                out.len() - 1
            });
            out[k].songs.push(i);
        }
        out.iter_mut().for_each(|g| g.sub = sub(&g.songs));
        out.sort_by_cached_key(|g| (sort_key(&g.name), sort_key(&g.sub)));
        out
    }

    /// In the order of the record.
    fn by_track(&self) -> Vec<Id> {
        self.sorted(self.there(), |s| (s.disc, s.track, sort_key(&s.title)))
    }

    pub fn albums(&self) -> Vec<Group> {
        // Songs of an album by different people are one album if they share a folder.
        let mut folders: HashMap<(String, &str), HashSet<String>> = HashMap::new();
        for i in self.there() {
            let s = &self.songs[i];
            folders.entry((fold(s.album()), &s.to)).or_default().insert(fold(s.album_by()));
        }
        let mixed = |s: &Song| s.album_artist.is_empty() && folders.get(&(fold(s.album()), s.to.as_str())).is_some_and(|a| a.len() > 1) && !s.album.is_empty();
        self.groups(
            self.by_track(),
            |s| (s.album().into(), if mixed(s) { s.to.clone() } else { s.album_by().into() }),
            |v| {
                let first = &self.songs[v[0]];
                if v.iter().all(|&i| fold(self.songs[i].album_by()) == fold(first.album_by())) { first.album_by().into() } else { "Various artists".into() }
            },
        )
    }

    pub fn artists(&self) -> Vec<Group> {
        let v = self.sorted(self.there(), |s| (sort_key(s.album()), s.disc, s.track, sort_key(&s.title)));
        self.groups(v, |s| (s.album_by().into(), String::new()), |v| songs(v.len()))
    }

    pub fn folders(&self) -> Vec<Group> {
        let v = self.sorted(self.there(), |s| sort_key(&s.file));
        self.groups(v, |s| (s.folder().into(), s.to.clone()), |v| songs(v.len()))
    }

    /// Those of `v` with all the words of `t` in them.
    pub fn filter(&self, v: Vec<Id>, t: &str) -> Vec<Id> {
        let t = fold(t);
        let words: Vec<&str> = t.split_whitespace().collect();
        if words.is_empty() {
            return v;
        }
        let has = |i: &Id| {
            let s = &self.songs[*i];
            let all = fold(&format!("{} {} {} {}", s.title, s.artist, s.album_artist, s.album));
            words.iter().all(|w| all.contains(w))
        };
        v.into_iter().filter(has).collect()
    }

    // ---- what the person changes ----

    pub fn favour(&mut self, i: Id) {
        self.songs[i].favourite = !self.songs[i].favourite;
        self.changed = true;
    }

    pub fn played(&mut self, i: Id) {
        self.songs[i].plays += 1;
        self.changed = true;
    }

    /// A new playlist; its number. A name there is already gets a number.
    pub fn new_playlist(&mut self, name: &str) -> usize {
        let name = plain(name.trim());
        let name = if name.is_empty() { "New playlist".into() } else { name };
        let taken = |n: &str| self.playlists.iter().any(|p| fold(&p.name) == fold(n));
        let free = if taken(&name) { (2..).map(|k| format!("{name} {k}")).find(|n| !taken(n)).unwrap_or_default() } else { name };
        self.playlists.push(Playlist { name: free, songs: vec![] });
        self.changed = true;
        self.playlists.len() - 1
    }

    pub fn rename_playlist(&mut self, k: usize, name: &str) {
        if !name.trim().is_empty() {
            self.playlists[k].name = plain(name.trim());
            self.changed = true;
        }
    }

    pub fn delete_playlist(&mut self, k: usize) {
        self.playlists.remove(k);
        self.changed = true;
    }

    /// Add songs that aren't in it yet; how many those were.
    pub fn add_to(&mut self, k: usize, v: &[Id]) -> usize {
        let p = &mut self.playlists[k].songs;
        let n = p.len();
        v.iter().for_each(|i| {
            if !p.contains(i) {
                p.push(*i);
            }
        });
        self.changed |= p.len() > n;
        p.len() - n
    }

    pub fn remove_from(&mut self, k: usize, i: Id) {
        self.playlists[k].songs.retain(|&s| s != i);
        self.changed = true;
    }
}

pub fn songs(n: usize) -> String {
    format!("{n} song{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{Fake, HOME, tagged};

    fn scanned(h: &mut Fake) -> Library {
        let mut l = Library::load(h);
        l.rescan(h);
        while l.scanning() {
            l.scan_on(h);
        }
        l
    }

    #[test]
    fn songs_are_found_and_kept() {
        let mut h = Fake::new(100, 100);
        h.song("Music/a/02 - Two.wav", &tagged("", "", "", 0));
        h.song("Music/a/one.wav", &tagged("One", "Ann", "First", 1));
        h.song("AppData/x/click.wav", &tagged("Click", "", "", 0));
        h.song("Music/broken.mp3", b"no music in here");
        let mut l = scanned(&mut h);
        assert_eq!(l.by_title().iter().map(|&i| l.songs[i].title.as_str()).collect::<Vec<_>>(), ["One", "Two"]);
        let one = l.find(&format!("{HOME}Music/a"), "ONE.wav").unwrap();
        l.favour(one);
        l.played(one);
        let k = l.new_playlist(" Walk ");
        assert_eq!((l.add_to(k, &[one, one]), l.new_playlist("walk")), (1, 1));
        l.save(&mut h);
        // The next start knows them without reading a file, and which are gone.
        h.opened = 0;
        h.files.remove(&format!("{HOME}Music/a/02 - Two.wav"));
        h.song("Music/b/three.wav", &tagged("Three", "Bob", "Second", 0));
        let l = scanned(&mut h);
        assert_eq!(h.opened, 2); // (three, and the broken one again)
        assert_eq!(l.by_title().iter().map(|&i| l.songs[i].title.as_str()).collect::<Vec<_>>(), ["One", "Three"]);
        assert_eq!(l.favourites().len(), 1);
        assert_eq!(l.most_played(), l.favourites());
        assert_eq!((l.playlists[0].name.as_str(), &l.playlists[0].songs, l.playlists[1].name.as_str()), ("Walk", &l.favourites(), "walk 2"));
    }

    #[test]
    fn a_drive_that_is_away_keeps_its_songs() {
        let mut h = Fake::new(100, 100);
        h.song("one.wav", &tagged("One", "", "", 0));
        let mut l = scanned(&mut h);
        l.favour(0);
        l.save(&mut h);
        h.away = true;
        let l = scanned(&mut h);
        assert!(!l.songs[0].gone && l.songs[0].favourite);
    }

    #[test]
    fn albums_artists_and_words() {
        let mut h = Fake::new(100, 100);
        for (f, t, a, r, n) in [("m/1", "Zoo", "The Beats", "Live", 1), ("m/2", "Ant", "The Beats", "Live", 2), ("n/1", "Caf\u{e9}", "Ann", "Hits", 1), ("n/2", "Bee", "Bob", "Hits", 2)] {
            h.song(&format!("{f}.wav"), &tagged(t, a, r, n));
        }
        let l = scanned(&mut h);
        let show = |g: Vec<Group>| g.iter().map(|g| (g.name.clone(), g.sub.clone(), g.songs.iter().map(|&i| l.songs[i].title.clone()).collect::<Vec<_>>().join(" "))).collect::<Vec<_>>();
        let row = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(show(l.albums()), [row("Hits", "Various artists", "Caf\u{e9} Bee"), row("Live", "The Beats", "Zoo Ant")]);
        assert_eq!(show(l.artists()), [row("Ann", "1 song", "Caf\u{e9}"), row("The Beats", "2 songs", "Zoo Ant"), row("Bob", "1 song", "Bee")]);
        assert_eq!(l.filter(l.by_title(), "CAFE ann").len(), 1);
        assert_eq!(l.filter(l.by_title(), "beats li").len(), 2);
    }

    #[test]
    fn names_from_files() {
        for (f, t) in [("03 - Glass River.mp3", "Glass River"), ("07. Rings.mp3", "Rings"), ("7 Rings.mp3", "7 Rings"), ("1999.mp3", "1999"), ("a_b.mp3", "a b"), ("12-x.mp3", "x")] {
            assert_eq!(title_of(f), t);
        }
    }
}
