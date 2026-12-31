//! Draws the Music and Video windows on a PC into PPM pictures, to look at a change without Zarus OS:
//! `cargo run --example preview --target x86_64-unknown-linux-gnu -- OUT_DIR [FILM]`

use playcore::music::{Act, App, Cmd};
use playcore::{Window, video, Entry, Host, Link, canvas, library};
use std::io::Write;

#[path = "../src/fake.rs"]
mod fake;
use fake::{Fake, sample, tagged};

const SONGS: [(&str, &str, &str); 12] = [
    ("Harbour Lights", "Nora Vale", "Tidewater"),
    ("Low Tide", "Nora Vale", "Tidewater"),
    ("Salt and Rope", "Nora Vale", "Tidewater"),
    ("Paper Lanterns", "The Quiet Mill", "Evening Post"),
    ("Second Letter", "The Quiet Mill", "Evening Post"),
    ("Morning Freight", "Ada Brook", "Lines"),
    ("Signal Box", "Ada Brook", "Lines"),
    ("Glass Orchard", "Emil Stone", "Orchard"),
    ("Windfall", "Emil Stone", "Orchard"),
    ("North Window", "Juno Park", "Rooms"),
    ("A very long name for a song that surely does not fit into the row it is in, not even here", "Juno Park", "Rooms"),
    ("Kettle", "Juno Park", "Rooms"),
];

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let shot = |name: &str, (w, h): (i32, i32), f: &dyn Fn(&mut App, &mut Fake)| {
        let mut host = Fake::new(w, h);
        host.song("Music/tone.flac", &sample("tone.flac"));
        for (k, (t, by, al)) in SONGS.iter().enumerate() {
            host.song(&format!("Music/{al}/{k:02}.wav"), &tagged(t, by, al, k as u32));
        }
        let mut a = App::new(&mut host, 1200);
        a.resize(w, h);
        let settle = |a: &mut App, host: &mut Fake| {
            for _ in 0..60 {
                a.tick(host);
                host.now += 20;
            }
        };
        settle(&mut a, &mut host);
        let k = a.lib.new_playlist("Evening drive");
        a.lib.add_to(k, &[1, 3, 5]);
        a.lib.new_playlist("Focus");
        a.command(&mut host, Cmd::Play);
        a.command(&mut host, Cmd::Favourite);
        f(&mut a, &mut host);
        settle(&mut a, &mut host);
        let mut b = format!("P6 {w} {h} 255\n").into_bytes();
        host.px.iter().for_each(|p| b.extend_from_slice(&p.to_be_bytes()[1..]));
        std::fs::File::create(format!("{out}/{name}.ppm")).unwrap().write_all(&b).unwrap();
    };
    let big = (1760, 960);
    shot("songs", big, &|_, _| {});
    shot("louder", big, &|_, h| (h.loudest, h.vol.0) = (200, 150));
    shot("albums", big, &|a, h| a.command(h, Cmd::Albums));
    shot("list", big, &|a, h| a.tap(h, Act::List(0)));
    let radio = |a: &mut App, h: &mut Fake| {
        h.radio(sample("tone.mp3"));
        a.command(h, Cmd::Radio);
        (0..20).for_each(|_| {
            a.tick(h);
            h.pass(20);
        });
        a.tap(h, Act::Keep(2));
        a.tap(h, Act::Station(0));
        (0..200).for_each(|_| {
            a.tick(h);
            h.pass(20);
        });
        a.command(h, Cmd::Favourite);
    };
    shot("radio", big, &radio);
    shot("radio_small", (900, 760), &radio);
    shot("radio_none", big, &|a, h| a.command(h, Cmd::Radio));
    shot("menu", big, &|a, h| a.tap_long(h, Act::Song(3)));
    shot("name", big, &|a, h| a.command(h, Cmd::NewPlaylist));
    shot("small", (900, 760), &|_, _| {});
    shot("tiny", (520, 640), &|a, h| a.command(h, Cmd::Artists));
    // Video: the list, and a film (a file of yours, or a test clip).
    let film = std::env::args().nth(2).map_or_else(|| sample("clip.mp4"), |f| std::fs::read(f).unwrap());
    let show = |name: &str, (w, h): (i32, i32), f: &dyn Fn(&mut video::App, &mut Fake)| {
        let mut host = Fake::new(w, h);
        for n in ["Evening on the lake.mp4", "Porch in the rain.mkv", "A very long name for a film that surely does not fit below its picture.mov"] {
            host.song(&format!("Videos/{n}"), &film);
        }
        host.song("Camera/VID_0012.avi", &sample("clip.avi"));
        host.song("Old.avi", &sample("divx.mp4"));
        host.song("Videos/Evening on the lake.srt", b"1\n00:00:00,000 --> 00:01:00,000\nWe should have brought the other boat.");
        let mut a = video::App::new(&mut host, 1200);
        a.resize(w, h);
        let settle = |a: &mut video::App, host: &mut Fake| {
            for _ in 0..80 {
                a.tick(host);
                host.pass(5);
            }
        };
        settle(&mut a, &mut host);
        f(&mut a, &mut host);
        settle(&mut a, &mut host);
        let mut b = format!("P6 {w} {h} 255\n").into_bytes();
        host.px.iter().for_each(|p| b.extend_from_slice(&p.to_be_bytes()[1..]));
        std::fs::File::create(format!("{out}/{name}.ppm")).unwrap().write_all(&b).unwrap();
    };
    let play = |a: &mut video::App, h: &mut Fake| {
        h.given.push((format!("{}Videos", fake::HOME), "Evening on the lake.mp4".into()));
        a.given(h);
        (0..100).for_each(|_| {
            a.tick(h);
            h.pass(10);
        });
    };
    show("films", big, &|_, _| {});
    show("film", (1920, 1200), &|a, h| {
        play(a, h);
        a.go(h, video::Cmd::Forward);
    });
    show("film_zoomed", (1920, 1200), &|a, h| {
        play(a, h);
        a.go(h, video::Cmd::Play);
        a.zoom_wheel(h, 500, 500, -6);
    });
    show("film_brighter", big, &|a, h| {
        play(a, h);
        a.down(h, 0, 200, 700, false, false);
        (0..10).for_each(|k| a.moved(h, 0, 200, 690 - 30 * k));
    });
    show("film_small", (820, 620), &play);
    show("film_small_zoomed", (820, 620), &|a, h| {
        play(a, h);
        a.zoom_wheel(h, 500, 300, -6);
    });
    show("film_floating", (490, 276), &|a, h| {
        play(a, h);
        a.small(h, true);
        a.down(h, 0, 240, 200, false, false);
        a.up(h, 0);
    });
    show("film_locked", big, &|a, h| {
        play(a, h);
        a.go(h, video::Cmd::Lock);
    });
}
