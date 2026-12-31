use super::*;
use crate::fake::{Fake, HOME, tone};

/// Songs of 2 s: a, b (another rate), c.
fn start() -> (Fake, Library, Queue, Vec<Id>) {
    let mut h = Fake::new(10, 10);
    for (n, rate) in [("a", 44100), ("b", 44100), ("c", 48000)] {
        h.song(&format!("{n}.wav"), &tone(rate, 2, 2000, 440));
    }
    let mut l = Library::default();
    let v = ["a", "b", "c"].map(|n| l.take(&mut h, HOME, &format!("{n}.wav")).unwrap()).to_vec();
    (h, l, Queue::default(), v)
}

fn run(h: &mut Fake, l: &mut Library, q: &mut Queue, ms: u64) {
    for _ in 0..ms / 100 {
        q.feed(h, l).unwrap();
        h.pass(100);
    }
    q.feed(h, l).unwrap();
}

#[test]
fn songs_follow_each_other_without_a_gap() {
    let (mut h, mut l, mut q, v) = start();
    q.play(&mut h, &mut l, v, 0).unwrap();
    run(&mut h, &mut l, &mut q, 1500);
    assert_eq!((q.at, q.position(&mut h)), (0, 1500));
    run(&mut h, &mut l, &mut q, 1000);
    // (b is on, half a second in, and not a sample is missing.)
    assert_eq!((q.at, q.position(&mut h)), (1, 500));
    assert_eq!(h.heard.len(), 2 * 44100 * 25 / 10);
    run(&mut h, &mut l, &mut q, 1700);
    assert_eq!((q.at, h.rate), (2, 48000));
    run(&mut h, &mut l, &mut q, 2500);
    assert_eq!((q.playing, q.at, q.ms, h.heard.len()), (false, 0, 0, 2 * (4 * 44100 + 2 * 48000)));
    assert!(l.songs.iter().all(|s| s.plays == 1));
    // And once more.
    q.pause(&mut h, &mut l).unwrap();
    run(&mut h, &mut l, &mut q, 300);
    assert!(q.playing && q.at == 0);
}

#[test]
fn pause_seek_next_previous() {
    let (mut h, mut l, mut q, v) = start();
    q.play(&mut h, &mut l, v, 1).unwrap();
    run(&mut h, &mut l, &mut q, 400);
    q.pause(&mut h, &mut l).unwrap();
    h.pass(5000);
    assert_eq!(q.position(&mut h), 400);
    q.seek(&mut h, &mut l, 1200).unwrap();
    assert_eq!((q.position(&mut h), q.playing), (1200, false));
    q.pause(&mut h, &mut l).unwrap();
    run(&mut h, &mut l, &mut q, 100);
    assert_eq!(q.position(&mut h), 1300);
    q.previous(&mut h, &mut l).unwrap();
    assert_eq!((q.at, q.position(&mut h)), (0, 0));
    q.next(&mut h, &mut l).unwrap();
    q.next(&mut h, &mut l).unwrap();
    assert!(q.at == 2 && q.playing);
    q.next(&mut h, &mut l).unwrap();
    assert!(q.at == 0 && !q.playing);
}

#[test]
fn seeking_back_while_the_next_song_is_decoded() {
    let (mut h, mut l, mut q, v) = start();
    q.play(&mut h, &mut l, v, 0).unwrap();
    run(&mut h, &mut l, &mut q, 1500);
    q.seek(&mut h, &mut l, 200).unwrap();
    run(&mut h, &mut l, &mut q, 300);
    assert_eq!((q.at, q.position(&mut h)), (0, 500));
}

#[test]
fn repeat_and_shuffle() {
    let (mut h, mut l, mut q, v) = start();
    q.set_repeat(&mut h, &mut l, Repeat::One);
    q.play(&mut h, &mut l, v.clone(), 1).unwrap();
    run(&mut h, &mut l, &mut q, 2500);
    assert_eq!((q.at, q.position(&mut h), l.songs[v[1]].plays), (1, 500, 1));
    q.set_repeat(&mut h, &mut l, Repeat::All);
    q.set_shuffle(&mut h, &mut l, true);
    assert_eq!((q.song(), q.position(&mut h)), (Some(v[1]), 500));
    let mut all = q.songs.clone();
    all.sort();
    assert_eq!(all, v);
    run(&mut h, &mut l, &mut q, 500);
    q.set_shuffle(&mut h, &mut l, false);
    assert_eq!((q.position(&mut h), &q.songs, q.at), (1000, &v, 1));
    run(&mut h, &mut l, &mut q, 4000);
    assert_eq!(q.at, 0);
}

#[test]
fn songs_that_are_gone_are_left_out() {
    let (mut h, mut l, mut q, v) = start();
    h.files.remove(&format!("{HOME}b.wav"));
    q.play(&mut h, &mut l, v.clone(), 0).unwrap();
    let mut said = 0;
    for _ in 0..25 {
        said += q.feed(&mut h, &mut l).is_err() as u32;
        h.pass(100);
    }
    assert_eq!((said, q.at, l.songs[v[1]].gone), (1, 2, true));
    assert_eq!(h.heard.len(), 2 * (2 * 44100 + 48000 / 2));
    // All gone: it stops.
    h.files.clear();
    q.set_repeat(&mut h, &mut l, Repeat::All);
    for _ in 0..60 {
        let _ = q.feed(&mut h, &mut l);
        h.pass(100);
    }
    assert!(!q.playing);
}

#[test]
fn adding_and_taking_out() {
    let (mut h, mut l, mut q, v) = start();
    q.play(&mut h, &mut l, vec![v[0], v[1]], 0).unwrap();
    run(&mut h, &mut l, &mut q, 1500);
    q.add(&mut h, &mut l, &[v[2]], true);
    assert_eq!((q.position(&mut h), &q.songs[..]), (1500, &[v[0], v[2], v[1]][..]));
    run(&mut h, &mut l, &mut q, 1000);
    assert_eq!(q.song(), Some(v[2]));
    q.remove(&mut h, &mut l, 0);
    assert_eq!((q.song(), q.at), (Some(v[2]), 0));
    q.remove(&mut h, &mut l, 0);
    assert_eq!((q.song(), q.playing, q.position(&mut h)), (Some(v[1]), true, 0));
    q.remove(&mut h, &mut l, 0);
    assert_eq!((q.song(), q.playing), (None, false));
}
