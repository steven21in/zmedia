use super::*;
use crate::fake::{Fake, HOME, sample, tagged, tone};

fn desk(w: i32, h: i32) -> (App, Fake) {
    let mut f = Fake::new(w, h);
    f.song("Music/one.wav", &tagged("Amber", "Lena Hart", "First Light", 1));
    f.song("Music/two.wav", &tagged("Boat", "Lena Hart", "First Light", 2));
    f.song("Music/three.wav", &tagged("Cinder", "Old Mill", "Dust", 1));
    f.song("Tones/long.wav", &tone(8000, 2, 60_000, 300));
    let mut a = App::new(&mut f, 1200);
    a.resize(w, h);
    settle(&mut a, &mut f);
    (a, f)
}

fn settle(a: &mut App, f: &mut Fake) {
    for _ in 0..40 {
        a.tick(f);
        f.pass(20);
    }
}

fn titles(a: &App) -> Vec<&str> {
    a.shown.songs.iter().map(|&i| a.lib.songs[i].title.as_str()).collect()
}

fn typed(a: &mut App, f: &mut Fake, t: &str) {
    t.chars().for_each(|c| a.key(f, c));
    settle(a, f);
}

#[test]
fn songs_play_by_a_tap() {
    let (mut a, mut f) = desk(1700, 930);
    assert_eq!(titles(&a), ["Amber", "Boat", "Cinder", "long"]);
    a.tap(&mut f, Act::Song(3));
    assert!(a.queue.playing && a.queue.songs.len() == 4);
    f.pass(1000);
    a.tick(&mut f);
    assert!(a.report().contains("song long\nartist Unknown artist\nposition 1\nlength 60\nplaying 1\nat 3\n"), "{}", a.report());
    // The same song again: it stops, and goes on.
    a.tap(&mut f, Act::Song(3));
    assert!(!a.queue.playing && f.paused);
    a.key(&mut f, ' ');
    assert!(a.queue.playing && !f.paused);
    // Half way on the bar.
    a.tap(&mut f, Act::Seek);
    assert!((29..31).contains(&(a.queue.position(&mut f) / 1000)));
    a.tap(&mut f, Act::Volume);
    assert_eq!(f.vol, (50, false));
    a.tap(&mut f, Act::Mute);
    assert!(f.vol.1);
}

#[test]
fn radio_and_songs_take_turns() {
    let (mut a, mut f) = desk(1700, 930);
    f.radio(sample("tone.mp3"));
    a.tap(&mut f, Act::Song(3));
    f.pass(5000);
    settle(&mut a, &mut f);
    a.tap(&mut f, Act::Page(5));
    settle(&mut a, &mut f);
    assert_eq!(a.shown.stations.len(), 8);
    assert!(a.queue.playing);
    // A station: the song stops where it is.
    a.tap(&mut f, Act::Station(0));
    let at = a.queue.ms;
    for _ in 0..5 {
        settle(&mut a, &mut f);
    }
    assert!(!a.queue.playing && a.radio.on == On::Air && at > 2000, "{at}");
    assert!(a.report().contains("song Ada Brook - Morning Freight\nartist Tide FM\nradio Air\nstation Tide FM\nplaying 1\n"), "{}", a.report());
    // Kept, stopped, and on again.
    a.tap(&mut f, Act::Do(Cmd::Favourite));
    a.key(&mut f, ' ');
    assert!(!a.playing() && f.queue.is_empty());
    a.command(&mut f, Cmd::Play);
    assert_eq!(a.radio.on, On::Tuning);
    a.tap(&mut f, Act::Chip(MINE));
    assert_eq!(a.shown.stations.len(), 1);
    // Words, once no more letters come.
    typed(&mut a, &mut f, "lantern");
    assert_eq!(a.shown.stations.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Radio Lantern"]);
    a.key(&mut f, '\u{1b}');
    // An address of one's own.
    typed(&mut a, &mut f, "http://live0.test/");
    assert_eq!(a.shown.stations[0].name, "live0.test");
    // The song goes on where it was.
    a.tap(&mut f, Act::Page(0));
    settle(&mut a, &mut f);
    a.tap(&mut f, Act::Song(3));
    assert!(a.queue.playing && !a.radio.playing() && a.queue.ms >= at, "{} {at}", a.queue.ms);
    settle(&mut a, &mut f);
    assert!(a.report().starts_with("song long\n") && f.rate == 8000);
    // All that is kept for the next time.
    a.tap(&mut f, Act::Page(5));
    a.command(&mut f, Cmd::Pause);
    settle(&mut a, &mut f);
    f.pass(2000);
    settle(&mut a, &mut f);
    let b = App::new(&mut f, 1200);
    assert_eq!((b.mine.len(), b.band, b.on_air), (1, MINE, false));
}

#[test]
fn pages_groups_and_search() {
    let (mut a, mut f) = desk(1700, 930);
    a.tap(&mut f, Act::Page(1));
    assert!(a.shown.groups.iter().any(|g| g.name == "First Light" && g.songs.len() == 2));
    let k = a.shown.groups.iter().position(|g| g.name == "First Light").unwrap();
    a.tap(&mut f, Act::Group(k));
    assert_eq!(titles(&a), ["Amber", "Boat"]);
    a.tap(&mut f, Act::PlayAll);
    assert!(a.queue.playing && a.queue.songs.len() == 2);
    a.tap(&mut f, Act::Back);
    assert_eq!(a.page, Page::Albums);
    a.tap(&mut f, Act::Page(0));
    typed(&mut a, &mut f, "mill");
    assert_eq!(titles(&a), ["Cinder"]);
    a.tap(&mut f, Act::ClearSearch);
    assert_eq!(titles(&a).len(), 4);
}

#[test]
fn a_playlist_is_made_and_kept() {
    let (mut a, mut f) = desk(1700, 930);
    a.tap_long(&mut f, Act::Song(1));
    let row = |a: &App, t: &str| Act::Item(a.menu.as_ref().unwrap().items.iter().position(|i| i.0 == t).unwrap());
    let k = row(&a, "Add to a playlist...");
    a.tap(&mut f, k);
    let k = row(&a, "New playlist...");
    a.tap(&mut f, k);
    typed(&mut a, &mut f, "Evening\r");
    assert_eq!(a.lib.playlists[0].name, "Evening");
    a.tap(&mut f, Act::List(0));
    assert_eq!(titles(&a), ["Boat"]);
    f.pass(6000);
    a.tick(&mut f);
    let mut b = App::new(&mut f, 1200);
    b.resize(1700, 930);
    settle(&mut b, &mut f);
    b.tap(&mut f, Act::List(0));
    assert_eq!(titles(&b), ["Boat"]);
    b.tap(&mut f, Act::PageMenu);
    let k = row(&b, "Delete the playlist...");
    b.tap(&mut f, k);
    b.tap(&mut f, Act::Yes);
    assert!(b.lib.playlists.is_empty() && b.page == Page::Songs);
}

#[test]
fn what_played_last_goes_on_after_a_new_start() {
    let (mut a, mut f) = desk(1700, 930);
    a.tap(&mut f, Act::Song(3));
    for _ in 0..50 {
        f.pass(200);
        a.tick(&mut f);
    }
    a.tap(&mut f, Act::Do(Cmd::Play));
    f.pass(6000);
    a.tick(&mut f);
    let mut b = App::new(&mut f, 1200);
    b.resize(1700, 930);
    settle(&mut b, &mut f);
    assert_eq!(b.queue.songs.len(), 4);
    assert!(!b.queue.playing);
    b.tap(&mut f, Act::Do(Cmd::Play));
    assert!(b.queue.playing && (9..12).contains(&(b.queue.position(&mut f) / 1000)), "{}", b.queue.ms);
}

#[test]
fn every_window_size_is_drawn() {
    for (w, h) in [(1700, 930), (1080, 700), (900, 1000), (520, 700), (420, 360), (300, 200)] {
        let (mut a, mut f) = desk(w, h);
        a.command(&mut f, Cmd::Play);
        for p in 0..5 {
            a.go(PAGES[p].2.clone());
            settle(&mut a, &mut f);
        }
        a.command(&mut f, Cmd::Queue);
        a.tick(&mut f);
        a.command(&mut f, Cmd::NewPlaylist);
        a.keys = true;
        a.tick(&mut f);
        assert!(!f.shown.is_empty());
    }
}

#[test]
fn a_file_from_files_plays_with_its_folder() {
    let (mut a, mut f) = desk(1700, 930);
    f.given.push((format!("{HOME}Music"), "three.wav".into()));
    a.given(&mut f);
    assert!(a.queue.playing);
    let names: Vec<_> = a.queue.songs.iter().map(|&i| a.lib.songs[i].file.clone()).collect();
    assert_eq!((names.len(), names[a.queue.at].as_str()), (3, "three.wav"));
}

#[test]
fn a_finger_scrolls_and_does_not_play() {
    let mut f = Fake::new(900, 600);
    for i in 0..40 {
        f.song(&format!("Music/{i:02}.wav"), &tagged(&format!("Song {i:02}"), "A", "B", i));
    }
    let mut a = App::new(&mut f, 1200);
    a.resize(900, 600);
    for _ in 0..5 {
        settle(&mut a, &mut f);
    }
    a.down(&mut f, 0, 400, 400, false, false);
    for k in 1..10 {
        f.pass(16);
        a.moved(&mut f, 0, 400, 400 - k * 20);
    }
    a.up(&mut f, 0);
    let at = a.scroll;
    assert!(at > 100 && !a.queue.playing);
    f.pass(50);
    a.tick(&mut f);
    assert!(a.scroll > at, "it glides on");
}

#[test]
fn the_volume_booster() {
    let (mut a, mut h) = desk(1700, 930);
    let set = |a: &mut App, h: &mut Fake, part: i32| {
        let b = a.volume_bar;
        a.down(h, 0, b.x + b.w * part / 100, b.y + b.h / 2, false, false);
        a.up(h, 0);
        h.vol.0
    };
    assert!(set(&mut a, &mut h, 100) >= 99);
    h.loudest = 200;
    settle(&mut a, &mut h);
    // (98 of 200 is taken for the middle.)
    assert_eq!((set(&mut a, &mut h, 49), set(&mut a, &mut h, 75)), (100, 150));
    let b = a.volume_bar;
    a.wheel(&mut h, b.x + 5, b.y + 5, -100);
    assert_eq!(h.vol.0, 200);
}
