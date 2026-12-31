//! How long a film's pictures take: cargo run --release --example reel -- FILE...
use playcore::canvas::rect;
use playcore::film::Film;
use playcore::picture::{Eye, Painter, fit};
use std::time::{Duration, Instant};

fn main() {
    for f in std::env::args().skip(1) {
        let mut film = Film::open(Box::new(std::fs::File::open(&f).unwrap())).unwrap();
        let mut eye = Eye::new(&film.about);
        let (mut paint, mut px) = (Painter::default(), vec![0u32; 1800 * 1200]);
        let r = fit(film.about.w, film.about.h, rect(0, 0, 1800, 1200));
        let (mut n, mut see, mut draw, mut most) = (0, Duration::ZERO, Duration::ZERO, Duration::ZERO);
        while let Some(c) = film.next().unwrap() {
            let t = Instant::now();
            let p = eye.see(&c).unwrap();
            see += t.elapsed();
            most = most.max(t.elapsed());
            if let Some(p) = p {
                let t = Instant::now();
                paint.paint(&p, &mut px, 1800, r);
                draw += t.elapsed();
                eye.back(p);
                n += 1;
            }
        }
        println!("{f}: {n} pictures of {} x {}, {:?} each to decode ({most:?} at most), {:?} to draw", film.about.w, film.about.h, see / n, draw / n);
    }
}
