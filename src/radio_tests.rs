use super::*;
use crate::fake::{Call, Fake, sample};

/// A station at "live.test" that repeats `d` for ever, 16 KB a second, with a title in it.
fn on_air(f: &mut Fake, kind: &'static str, d: Vec<u8>) {
    let every = 1000;
    let serve = move |c: &mut Call, said: &[u8]| {
        if !said.is_empty() {
            c.say = format!("HTTP/1.0 200 OK\r\nContent-Type: {kind}\r\nicy-name: Tide FM\r\nicy-metaint: {every}\r\n\r\n").into_bytes();
        } else if c.say.len() < 64 << 10 && !c.ended {
            for _ in 0..4 {
                for _ in 0..every {
                    c.say.push(d[c.note % d.len()]);
                    c.note += 1;
                }
                let t = b"StreamTitle='Ada Brook - Lines';";
                c.say.push(2);
                c.say.extend(t);
                c.say.extend(vec![0; 32 - t.len()]);
            }
        }
    };
    f.servers.insert("live.test:80".into(), Box::new(serve));
}

/// The sound of an MP3 file, without its tags; AAC as stations send it.
fn mp3() -> Vec<u8> {
    let d = sample("tone.mp3");
    let at = (0..d.len()).find(|&i| frame(&d[i..]).is_ok_and(|(n, _, k)| frame(&d[i + n..]).is_ok_and(|f| f.2 == k))).unwrap();
    d[at..].to_vec()
}

fn run(r: &mut Radio, f: &mut Fake, ms: u64) -> Result<(), String> {
    for _ in 0..ms / 20 {
        r.feed(f)?;
        f.pass(20);
    }
    Ok(())
}

fn hertz(v: &[i16], rate: u32) -> usize {
    let l: Vec<i16> = v.chunks(2).map(|c| c[0]).collect();
    l.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count() * rate as usize / l.len()
}

#[test]
fn a_station_plays() {
    for (kind, d) in [("audio/mpeg", mp3()), ("audio/aac", sample("tone.aac"))].into_iter().take(1 + LICENSED as usize) {
        let mut f = Fake::new(1, 1);
        on_air(&mut f, kind, d);
        let mut r = Radio::default();
        r.play(&mut f, Station::typed("http://live.test/x").unwrap()).unwrap();
        assert_eq!(r.on, On::Tuning);
        run(&mut r, &mut f, 4000).unwrap();
        assert_eq!((r.on, r.title.as_str(), f.rate), (On::Air, "Ada Brook - Lines", 44100), "{kind}");
        assert_eq!(r.station.as_ref().unwrap().name, "Tide FM");
        assert!(f.heard.len() > 3 * 88200, "{kind}: {}", f.heard.len());
        let hz = hertz(&f.heard[88200..3 * 88200], 44100);
        assert!((425..455).contains(&hz), "{kind}: {hz} Hz");
        // It holds no more than it needs, however fast the station sends.
        assert!(r.live.bytes.len() < AHEAD + (80 << 10));
        r.stop(&mut f);
        assert!(!r.playing() && f.queue.is_empty() && f.calls[0].closed);
    }
}

#[test]
fn a_lost_station_comes_back() {
    let mut f = Fake::new(1, 1);
    on_air(&mut f, "audio/mpeg", mp3());
    let mut r = Radio::default();
    r.play(&mut f, Station::typed("http://live.test/").unwrap()).unwrap();
    run(&mut r, &mut f, 2000).unwrap();
    f.calls[0].ended = true;
    f.calls[0].say.clear();
    // (What came already plays first.)
    run(&mut r, &mut f, 45_000).unwrap();
    assert_eq!((r.on, f.calls.len()), (On::Air, 2));
    // Gone for good.
    f.servers.clear();
    assert!(run(&mut r, &mut f, 60_000).is_err());
    assert_eq!(r.on, On::Off);
}

#[test]
fn lists_of_addresses_are_followed() {
    let mut f = Fake::new(1, 1);
    on_air(&mut f, "audio/mpeg", mp3());
    let list = |kind: &'static str, t: &'static str| {
        move |c: &mut Call, said: &[u8]| {
            if !said.is_empty() {
                c.say = format!("HTTP/1.0 200 OK\r\nContent-Type: {kind}\r\n\r\n{t}").into_bytes();
                c.ended = true;
            }
        }
    };
    f.servers.insert("m3u.test:80".into(), Box::new(list("audio/x-mpegurl", "#EXTM3U\r\n#EXTINF:-1,Tide\r\nhttp://live.test/\r\n")));
    f.servers.insert("pls.test:80".into(), Box::new(list("audio/x-scpls", "[playlist]\nFile1=http://live.test/\n")));
    f.servers.insert("page.test:80".into(), Box::new(list("text/html", "<html>")));
    f.servers.insert("odd.test:80".into(), Box::new(list("audio/mpeg", "not a sound")));
    for (at, good) in [("m3u", true), ("pls", true), ("page", false), ("odd", false)] {
        let mut r = Radio::default();
        r.play(&mut f, Station::typed(&format!("http://{at}.test/")).unwrap()).unwrap();
        assert_eq!(run(&mut r, &mut f, 3000).is_ok(), good, "{at}");
        assert_eq!(r.on == On::Air, good, "{at}");
        r.stop(&mut f);
    }
}

#[test]
fn what_the_directory_says() {
    let t = r#" [{"stationuuid":"1-a","name":" Tide \"FM\" \u00e4\ud83d\ude00","url":"http://x/","url_resolved":"http://live.test/","country":"The Netherlands","tags":"jazz,soul","codec":"MP3","bitrate":128,"hls":0,"geo_lat":null},
        {"stationuuid":"2","name":"Later","url":"http://y.z/","url_resolved":"","codec":"AAC+","bitrate":48,"hls":0,"tags":"","country":""},
        {"name":"Pieces","url":"http://y.z/2","codec":"AAC","hls":1}, {"name":"Opus","url":"http://y.z/3","codec":"OGG","hls":0},
        {"name":"later","url":"http://y.z/4","codec":"MP3","hls":0}] "#;
    let v = stations(t).unwrap();
    assert_eq!(v.len(), 2);
    let aac = v.iter().any(|s| s.codec != "MP3");
    assert_eq!(aac, LICENSED);
    assert_eq!((v[0].name.as_str(), v[0].url.as_str(), v[0].about().as_str()), ("Tide \"FM\" ä😀", "http://live.test/", "Netherlands · MP3 128 kbps · jazz"));
    assert_eq!(v[1].url, if LICENSED { "http://y.z/" } else { "http://y.z/4" });
    assert_eq!(from_text(&to_text(&v)), v);
    assert_eq!(stations("[]").unwrap(), []);
    // Cut short, or something else.
    for n in 0..t.trim_end().len() {
        if t.is_char_boundary(n) {
            assert!(stations(&t[..n]).is_none(), "{n}");
        }
    }
    assert!(stations("<html>").is_none() && stations("{}").is_none());
}

#[test]
fn rubbish_makes_no_noise() {
    let mut l = Live::default();
    let mut seed = 7u32;
    l.bytes = (0..100_000).map(|_| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 24) as u8
    }).collect();
    let mut out = vec![];
    while l.next(&mut out) == Ok(true) {}
    assert!(out.len() < 20_000, "{}", out.len());
}
