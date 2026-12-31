use super::*;
use crate::fake::{Fake, HOME, sample};

const SRT: &str = "1\n00:00:00,000 --> 00:00:02,000\nWe should have brought the other boat.\n\n2\n00:00:02,500 --> 00:00:03,500\nNext time.\n";

fn desktop() -> (Fake, App) {
    let mut h = Fake::new(1200, 800);
    h.song("Videos/Lake.mp4", &sample("clip.mp4"));
    h.song("Videos/lake.srt", SRT.as_bytes());
    h.song("Videos/Porch.mkv", &sample("clip.mkv"));
    h.song("Camera/Dog.avi", &sample("clip.avi"));
    h.song("Old.avi", &sample("divx.mp4"));
    h.song("Music/a.mp3", &sample("tone.mp3"));
    let mut a = App::new(&mut h, 1200);
    a.resize(1200, 800);
    run(&mut h, &mut a, 400);
    (h, a)
}

fn run(h: &mut Fake, a: &mut App, ms: u64) {
    let end = h.now + ms;
    while h.now < end {
        a.tick(h);
        h.pass(4);
    }
}

fn line(a: &App, k: &str) -> String {
    a.report().lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(' ')).unwrap_or("").to_string()
}

fn card(a: &App, name: &str) -> Act {
    Act::Card(a.films.iter().position(|f| f.e.name == name).unwrap())
}

/// Tap at a place on the film.
fn touch(h: &mut Fake, a: &mut App, x: i32) {
    a.down(h, 0, x, 400, false, false);
    h.pass(20);
    a.up(h, 0);
}

#[test]
fn films_are_found_and_played() {
    let (mut h, mut a) = desktop();
    assert_eq!((line(&a, "films"), line(&a, "scanning")), ("4".into(), "0".into()));
    assert!(a.films.iter().all(|f| f.seen.as_ref().is_some_and(|s| s.1.is_some() == (f.e.name != "Old.avi"))));
    let k = card(&a, "Lake.mp4");
    a.tap(&mut h, k);
    run(&mut h, &mut a, 1000);
    assert_eq!((line(&a, "film"), line(&a, "playing"), line(&a, "words")), ("Lake.mp4".into(), "1".into(), "We should have brought the other boat.".into()));
    // The film's left side is grey, and its sound is heard.
    assert!(h.px[400 * 1200 + 100] & 255 > 20 && h.heard.len() > 40_000);
    a.tap(&mut h, Act::Do(Cmd::Play));
    let at = a.last.0;
    run(&mut h, &mut a, 3000);
    assert_eq!((line(&a, "playing"), a.last.0), ("0".into(), at));
    a.tap(&mut h, Act::Do(Cmd::Play));
    // The controls go by themselves, and it ends.
    run(&mut h, &mut a, 3600);
    assert_eq!((line(&a, "over"), line(&a, "controls")), ("1".into(), "1".into()));
    a.tap(&mut h, Act::Close);
    assert_eq!(line(&a, "film"), "");
    // What can't be played says so.
    let k = card(&a, "Old.avi");
    a.tap(&mut h, k);
    assert!(line(&a, "note").contains("MPEG-4"), "{}", line(&a, "note"));
}

#[test]
fn taps_on_the_film() {
    let (mut h, mut a) = desktop();
    // (A longer film: the same one, slower.)
    let k = card(&a, "Lake.mp4");
    a.tap(&mut h, k);
    a.go(&mut h, Cmd::Slower);
    a.go(&mut h, Cmd::Slower);
    assert_eq!(line(&a, "speed"), "50");
    run(&mut h, &mut a, 4000);
    assert_eq!((line(&a, "controls"), line(&a, "playing")), ("0".into(), "1".into()));
    // Once: the controls come, once more: they go.
    touch(&mut h, &mut a, 600);
    run(&mut h, &mut a, 400);
    assert_eq!(line(&a, "controls"), "1");
    touch(&mut h, &mut a, 600);
    run(&mut h, &mut a, 400);
    assert_eq!(line(&a, "controls"), "0");
    // Twice on the left: back to the start.
    for _ in 0..2 {
        touch(&mut h, &mut a, 100);
        run(&mut h, &mut a, 60);
    }
    assert!(a.sign.is_some_and(|s| s.0 == -JUMP));
    run(&mut h, &mut a, 200);
    assert_eq!(line(&a, "position"), "0");
    run(&mut h, &mut a, 1000);
    assert!(a.sign.is_none());
    // Twice in the middle: the whole screen, and Esc back.
    for _ in 0..2 {
        touch(&mut h, &mut a, 600);
        run(&mut h, &mut a, 60);
    }
    assert!(h.whole && a.full);
    a.key(&mut h, '\u{1b}');
    assert!(!h.whole && a.show.is_some());
    // Small keyboards send ` for Esc.
    a.set_full(&mut h, true);
    a.key(&mut h, '`');
    assert!(!h.whole && a.show.is_some());
    // Locked, only the lock can be used.
    a.go(&mut h, Cmd::Lock);
    run(&mut h, &mut a, 100);
    assert_eq!(a.hits.len(), 2);
    a.tap(&mut h, Act::Do(Cmd::Lock));
    assert!(!a.locked);
}

#[test]
fn the_slider_and_the_place() {
    let (mut h, mut a) = desktop();
    let k = card(&a, "Porch.mkv");
    a.tap(&mut h, k);
    run(&mut h, &mut a, 200);
    let b = a.seek_bar;
    a.down(&mut h, 0, b.x, b.y + b.h / 2, false, false);
    for k in 1..=10 {
        a.moved(&mut h, 0, b.x + b.w * k / 20, b.y + b.h / 2);
        run(&mut h, &mut a, 30);
    }
    assert_eq!(line(&a, "position"), "2");
    a.up(&mut h, 0);
    run(&mut h, &mut a, 200);
    assert_eq!((line(&a, "position"), line(&a, "playing")), ("2".into(), "1".into()));
    // Where a long film was left is known the next time, also when the desktop ended us.
    a.places.insert(0, (format!("{HOME}Videos"), "Long.mp4".into(), 700_000_000));
    a.show = None;
    a.keep(&mut h);
    h.kept += "last\t900000000\n";
    let mut b = App::new(&mut h, 1200);
    assert_eq!(b.place(&format!("{HOME}Videos"), "Long.mp4"), 900_000_000);
    b.resize(1200, 800);
    // Files gives it one.
    h.given.push((format!("{HOME}Camera"), "Dog.avi".into()));
    b.given(&mut h);
    run(&mut h, &mut b, 100);
    assert_eq!((line(&b, "film"), line(&b, "length")), ("Dog.avi".into(), "2".into()));
}

#[test]
fn two_fingers_zoom_and_one_moves_it() {
    let (mut h, mut a) = desktop();
    let k = card(&a, "Lake.mp4");
    a.tap(&mut h, k);
    run(&mut h, &mut a, 200);
    a.go(&mut h, Cmd::Play);
    let whole = a.whole();
    let place = |a: &App| a.zoom.place(a.whole(), 1200, 800);
    a.down(&mut h, 3, 500, 400, false, false);
    a.down(&mut h, 4, 700, 400, false, false);
    for k in 1..=10 {
        a.moved(&mut h, 3, 500 - 10 * k, 400);
        a.moved(&mut h, 4, 700 + 10 * k, 400);
        run(&mut h, &mut a, 16);
    }
    assert_eq!((line(&a, "zoom"), place(&a).w), ("200".into(), whole.w * 2));
    // One finger up: the other one goes on moving the film.
    a.up(&mut h, 4);
    let x = place(&a).x;
    a.moved(&mut h, 3, 450, 400);
    run(&mut h, &mut a, 100);
    assert_eq!(place(&a).x, x + 50);
    a.up(&mut h, 3);
    run(&mut h, &mut a, 400);
    // No tap came of it, and the map is there; a tap in its corner shows that corner.
    assert_eq!(line(&a, "playing"), "0");
    let m = a.map;
    assert!(m.w > 50);
    a.down(&mut h, 0, m.x + 2, m.y + 2, false, false);
    a.up(&mut h, 0);
    run(&mut h, &mut a, 100);
    assert_eq!((place(&a).x, place(&a).y), (0, 0));
    // Ctrl and the wheel, then the buttons.
    let film = a.zoom.under(whole, 1200, 800, (300.0, 300.0));
    a.zoom_wheel(&mut h, 300, 300, -2);
    run(&mut h, &mut a, 800);
    let now = a.zoom.under(whole, 1200, 800, (300.0, 300.0));
    assert!(a.zoom.by > 2.6 && (film.0 - now.0).abs() < 0.01, "{} {film:?} {now:?}", a.zoom.by);
    a.tap(&mut h, Act::Do(Cmd::ZoomIn));
    run(&mut h, &mut a, 800);
    assert_eq!(line(&a, "zoom"), "300");
    a.tap(&mut h, Act::Do(Cmd::Whole));
    run(&mut h, &mut a, 1000);
    assert_eq!((line(&a, "zoom"), place(&a)), ("100".into(), whole));
    run(&mut h, &mut a, 1500);
    assert_eq!(a.map.w, 0);
}

#[test]
fn up_and_down_on_the_sides() {
    let (mut h, mut a) = desktop();
    let k = card(&a, "Lake.mp4");
    a.tap(&mut h, k);
    run(&mut h, &mut a, 100);
    let slide = |h: &mut Fake, a: &mut App, x: i32, to: i32| {
        a.down(h, 0, x, 400, false, false);
        for k in 1..=10 {
            a.moved(h, 0, x, 400 + (to - 400) * k / 10);
            run(h, a, 16);
        }
        a.up(h, 0);
        run(h, a, 50);
    };
    slide(&mut h, &mut a, 100, 300);
    assert!((60..75).contains(&h.light.unwrap()) && h.vol.0 == 50 && a.level.is_some_and(|l| l.0));
    slide(&mut h, &mut a, 1000, 500);
    assert!((25..40).contains(&h.vol.0), "{}", h.vol.0);
    // With the volume booster past 100, but not the brightness.
    (h.loudest, h.vol, h.light) = (200, (90, false), Some(90));
    run(&mut h, &mut a, 200);
    slide(&mut h, &mut a, 1000, 200);
    slide(&mut h, &mut a, 100, 200);
    assert!((115..130).contains(&h.vol.0) && h.light == Some(100), "{:?} {:?}", h.vol, h.light);
    // Not in the middle, and not where it is locked.
    let was = (h.light, h.vol);
    slide(&mut h, &mut a, 600, 200);
    a.go(&mut h, Cmd::Lock);
    slide(&mut h, &mut a, 100, 200);
    assert_eq!((h.light, h.vol), was);
    run(&mut h, &mut a, 1000);
    assert!(a.level.is_none());
}

#[test]
fn the_small_window_has_a_few_buttons() {
    let (mut h, mut a) = desktop();
    let k = card(&a, "Lake.mp4");
    a.tap(&mut h, k);
    run(&mut h, &mut a, 100);
    a.tap(&mut h, Act::Do(Cmd::Small));
    assert_eq!(h.small, Some(true));
    // What the desktop does then.
    a.small(&mut h, true);
    a.resize(480, 270);
    h.px = vec![0; 480 * 270];
    run(&mut h, &mut a, 100);
    assert_eq!((line(&a, "small"), line(&a, "controls"), a.hits.len()), ("1".into(), "0".into(), 1));
    a.down(&mut h, 0, 200, 200, false, false);
    a.up(&mut h, 0);
    a.tick(&mut h);
    assert_eq!((line(&a, "controls"), a.hits.len()), ("1".into(), 4));
    a.tap(&mut h, Act::Do(Cmd::Play));
    assert_eq!(line(&a, "playing"), "0");
    a.tap(&mut h, Act::Do(Cmd::Small));
    assert_eq!(h.small, Some(false));
    // Closed: the film is over, and the window gone.
    a.tap(&mut h, Act::Close);
    assert!(h.small.is_none() && a.show.is_none());
}

#[test]
fn two_fingers_zoom_out_from_wherever_they_land() {
    let (mut h, mut a) = desktop();
    let k = card(&a, "Lake.mp4");
    a.tap(&mut h, k);
    run(&mut h, &mut a, 100);
    a.tap(&mut h, Act::Do(Cmd::Play));
    let mid = |r: Rect| (r.x + r.w / 2, r.y + r.h / 2);
    let on = |a: &App, act: Act| a.hits.iter().rev().find(|h| h.1 == act).map(|h| mid(h.0)).unwrap();
    let (at, vol) = (a.show.as_ref().unwrap().reel.now(&mut h), h.vol);
    // (The film is paused, so its buttons stay: fingers far apart land on them.)
    for act in [Act::Map, Act::Do(Cmd::ZoomIn), Act::Nothing, Act::Seek, Act::Volume, Act::Do(Cmd::Play)] {
        for first in [false, true] {
            a.go(&mut h, Cmd::Whole);
            run(&mut h, &mut a, 900);
            a.zoom_wheel(&mut h, 600, 400, -5);
            run(&mut h, &mut a, 900);
            assert!(a.zoom.by > 1.9);
            let (p, q) = (on(&a, act), (300, 200));
            let (p, q) = if first { (p, q) } else { (q, p) };
            a.down(&mut h, 0, p.0, p.1, false, false);
            run(&mut h, &mut a, 40);
            a.down(&mut h, 1, q.0, q.1, false, false);
            for k in 1..=10 {
                let to = |v: (i32, i32)| (v.0 + (600 - v.0) * k / 12, v.1 + (350 - v.1) * k / 12);
                a.moved(&mut h, 0, to(p).0, to(p).1);
                a.moved(&mut h, 1, to(q).0, to(q).1);
                run(&mut h, &mut a, 16);
            }
            a.up(&mut h, 1);
            a.up(&mut h, 0);
            run(&mut h, &mut a, 100);
            assert_eq!(line(&a, "zoom"), "100", "{act:?}, first {first}");
            let now = a.show.as_ref().unwrap().reel.now(&mut h);
            assert!((now - at).abs() < 60_000 && line(&a, "playing") == "0" && h.vol == vol, "{act:?}: {now} {at}");
        }
    }
}

#[test]
fn a_pinch_goes_on_when_the_panel_changes_a_finger() {
    let (mut h, mut a) = desktop();
    let k = card(&a, "Lake.mp4");
    a.tap(&mut h, k);
    run(&mut h, &mut a, 100);
    a.go(&mut h, Cmd::Play);
    a.zoom_wheel(&mut h, 600, 400, -5);
    run(&mut h, &mut a, 900);
    a.down(&mut h, 0, 100, 400, false, false);
    a.down(&mut h, 1, 1100, 400, false, false);
    for k in 1..=10 {
        if k == 5 {
            a.up(&mut h, 1);
            a.down(&mut h, 2, 1100 - 40 * k, 400, false, false);
        }
        a.moved(&mut h, 0, 100 + 40 * k, 400);
        a.moved(&mut h, if k < 5 { 1 } else { 2 }, 1100 - 40 * k, 400);
        run(&mut h, &mut a, 16);
    }
    assert_eq!(line(&a, "zoom"), "100");
}
