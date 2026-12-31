//! How close a film is looked at, and which part of it.

use crate::canvas::{Rect, rect, sqrt};

pub const MOST: f32 = 8.0;
/// Where the buttons and keys stop.
const STOPS: [f32; 9] = [1.0, 1.25, 1.5, 2.0, 2.5, 3.0, 4.0, 6.0, MOST];
/// Nearer than this is the whole picture.
const NEAR: f32 = 1.01;

/// A place: parts of the film from its left and top edge, or pixels of the window.
pub type Spot = (f32, f32);

pub struct Zoom {
    pub by: f32,
    /// The part of the film in the window's middle.
    at: Spot,
    /// On its way to a zoom, with a part of the film staying where it is.
    aim: Option<(f32, Spot, Spot)>,
    /// It slides on after a flick: pixels a second.
    glide: Option<Spot>,
    then: u64,
}

impl Default for Zoom {
    fn default() -> Zoom {
        Zoom { by: 1.0, at: (0.5, 0.5), aim: None, glide: None, then: 0 }
    }
}

/// Between two fingers: how far they are apart, and their middle.
pub fn between(a: Spot, b: Spot) -> (f32, Spot) {
    let (dx, dy) = (a.0 - b.0, a.1 - b.1);
    (sqrt(dx * dx + dy * dy).max(1.0), ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0))
}

impl Zoom {
    /// Is only a part of the film seen?
    pub fn on(&self) -> bool {
        self.by > NEAR
    }

    pub fn moving(&self) -> bool {
        self.aim.is_some() || self.glide.is_some()
    }

    pub fn stop(&mut self) {
        (self.aim, self.glide) = (None, None);
    }

    /// Where all of the film lies, also outside the window (`w` x `h`); `fit`: its place when
    /// it isn't zoomed.
    pub fn place(&self, fit: Rect, w: i32, h: i32) -> Rect {
        if !self.on() {
            return fit;
        }
        let one = |len: i32, at: f32, room: i32| {
            let n = (len as f32 * self.by) as i32;
            (if n <= room { (room - n) / 2 } else { (room / 2 - (at * n as f32) as i32).clamp(room - n, 0) }, n)
        };
        let ((x, rw), (y, rh)) = (one(fit.w, self.at.0, w), one(fit.h, self.at.1, h));
        rect(x, y, rw, rh)
    }

    /// The part of the film at `p` of the window.
    pub fn under(&self, fit: Rect, w: i32, h: i32, p: Spot) -> Spot {
        let r = self.place(fit, w, h);
        ((p.0 - r.x as f32) / r.w as f32, (p.1 - r.y as f32) / r.h as f32)
    }

    /// Zoom to `by`, with the film's part `film` at `p` of the window.
    pub fn hold(&mut self, fit: Rect, w: i32, h: i32, by: f32, film: Spot, p: Spot) {
        self.by = by.clamp(1.0, MOST);
        let one = |len: i32, room: i32, f: f32, p: f32| {
            let n = len as f32 * self.by;
            // (No further than the film's edge at the window's.)
            let half = (room as f32 / 2.0 / n).min(0.5);
            (f + (room as f32 / 2.0 - p) / n).clamp(half, 1.0 - half)
        };
        self.at = (one(fit.w, w, film.0, p.0), one(fit.h, h, film.1, p.1));
    }

    /// Move the film by so many pixels. False: it was at its edge.
    pub fn slide(&mut self, fit: Rect, w: i32, h: i32, by: Spot) -> bool {
        let (was, mid) = (self.at, (w as f32 / 2.0, h as f32 / 2.0));
        self.hold(fit, w, h, self.by, was, (mid.0 + by.0, mid.1 + by.1));
        self.at != was
    }

    /// Look at this part of the film.
    pub fn look(&mut self, fit: Rect, w: i32, h: i32, film: Spot) {
        self.hold(fit, w, h, self.by, film, (w as f32 / 2.0, h as f32 / 2.0));
    }

    pub fn fling(&mut self, speed: Spot, now: u64) {
        (self.glide, self.then) = (Some(speed), now);
    }

    /// The next stop in (1) or out (-1); 0: the whole picture.
    pub fn next(&self, way: i32) -> f32 {
        let from = self.aim.map_or(self.by, |a| a.0);
        match way {
            1.. => STOPS.into_iter().find(|&s| s > from + 0.01).unwrap_or(MOST),
            0 => 1.0,
            _ => STOPS.into_iter().rfind(|&s| s < from - 0.01).unwrap_or(1.0),
        }
    }

    /// Go to a zoom in a moment, around `p` of the window.
    pub fn go(&mut self, fit: Rect, w: i32, h: i32, by: f32, p: Spot, now: u64) {
        let film = self.under(fit, w, h, p);
        (self.aim, self.glide, self.then) = (Some((by.clamp(1.0, MOST), film, p)), None, now);
    }

    /// The zoom it is on its way to.
    pub fn goal(&self) -> f32 {
        self.aim.map_or(self.by, |a| a.0)
    }

    /// A step on the way. True: it moved.
    pub fn tick(&mut self, fit: Rect, w: i32, h: i32, now: u64) -> bool {
        let dt = now.saturating_sub(self.then).min(50) as f32 / 1000.0;
        if dt <= 0.0 || !self.moving() {
            return false;
        }
        self.then = now;
        if let Some((to, film, p)) = self.aim {
            let by = self.by + (to - self.by) * (dt * 14.0).min(1.0);
            let there = (by - to).abs() < 0.004 * to;
            self.hold(fit, w, h, if there { to } else { by }, film, p);
            if there {
                self.aim = None;
            }
        } else if let Some((x, y)) = self.glide {
            let on = self.slide(fit, w, h, (x * dt, y * dt));
            let less = (1.0 - 4.0 * dt).max(0.0);
            self.glide = (on && x.abs() + y.abs() > 40.0).then_some((x * less, y * less));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIT: Rect = Rect { x: 0, y: 100, w: 1600, h: 900 };

    #[test]
    fn a_part_stays_under_the_finger() {
        let mut z = Zoom::default();
        assert_eq!(z.place(FIT, 1600, 1100), FIT);
        let p = (400.0, 400.0);
        let film = z.under(FIT, 1600, 1100, p);
        z.hold(FIT, 1600, 1100, 2.0, film, p);
        let r = z.place(FIT, 1600, 1100);
        assert_eq!((r.w, r.h), (3200, 1800));
        let now = z.under(FIT, 1600, 1100, p);
        assert!((now.0 - film.0).abs() < 0.002 && (now.1 - film.1).abs() < 0.002, "{now:?} {film:?}");
    }

    #[test]
    fn no_black_beside_a_large_film() {
        let mut z = Zoom::default();
        z.hold(FIT, 1600, 1100, 3.0, (0.5, 0.5), (800.0, 550.0));
        assert!(z.slide(FIT, 1600, 1100, (1e5, 1e5)));
        assert_eq!((z.place(FIT, 1600, 1100).x, z.place(FIT, 1600, 1100).y), (0, 0));
        assert!(!z.slide(FIT, 1600, 1100, (50.0, 0.0)));
        z.slide(FIT, 1600, 1100, (-1e5, -1e5));
        let r = z.place(FIT, 1600, 1100);
        assert!((r.right() - 1600).abs() <= 1 && (r.bottom() - 1100).abs() <= 1);
        // Where it is still less high than the window it stays in the middle.
        z.hold(FIT, 1600, 1100, 1.1, (0.1, 0.1), (0.0, 0.0));
        let r = z.place(FIT, 1600, 1100);
        assert_eq!((r.y, r.h), (55, 990));
    }

    #[test]
    fn stops_and_the_way_there() {
        let mut z = Zoom::default();
        assert_eq!((z.next(1), z.next(-1)), (1.25, 1.0));
        z.go(FIT, 1600, 1100, 2.0, (800.0, 550.0), 0);
        assert_eq!(z.next(1), 2.5);
        let mut now = 0;
        while z.moving() {
            now += 16;
            z.tick(FIT, 1600, 1100, now);
            assert!(now < 1500);
        }
        assert_eq!(z.by, 2.0);
        z.fling((3000.0, 0.0), now);
        while z.moving() {
            now += 16;
            z.tick(FIT, 1600, 1100, now);
            assert!(now < 5000);
        }
        assert!(z.at.0 < 0.45);
    }
}
