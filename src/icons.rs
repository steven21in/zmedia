//! The players' icons: lines, circles and filled shapes in a 24 x 24 box.

use crate::canvas::{Canvas, Rect, Seg, rect, sqrt};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sign {
    Note,
    Disc,
    Person,
    Folder,
    Heart,
    HeartFull,
    Lines,
    Plus,
    Find,
    Close,
    Back,
    More,
    Play,
    Pause,
    Next,
    Previous,
    Shuffle,
    Repeat,
    RepeatOne,
    Speaker,
    Muted,
    Radio,
    /// Round arrows: some seconds back, and forward.
    Rewind,
    Forward,
    Lock,
    Subtitles,
    /// Four corners: the whole screen, and back to a window.
    Full,
    Small,
    Film,
    Minus,
    Sun,
    /// A small window in a corner of a big one.
    Pip,
}

const HEART: [(f32, f32); 14] =
    [(12., 20.), (6.5, 15.2), (4., 11.8), (3.6, 8.6), (5., 5.8), (7.6, 4.6), (10.2, 5.2), (12., 7.4), (13.8, 5.2), (16.4, 4.6), (19., 5.8), (20.4, 8.6), (20., 11.8), (17.5, 15.2)];

type Circle = (f32, f32, f32, bool);

/// A 24 x 24 drawing of `s`: lines, circles, and shapes to fill.
fn shape(s: Sign) -> (Vec<Seg>, Vec<Circle>, Vec<Vec<(f32, f32)>>) {
    let around = |p: &[(f32, f32)]| (0..p.len()).map(|i| (p[i].0, p[i].1, p[(i + 1) % p.len()].0, p[(i + 1) % p.len()].1)).collect::<Vec<Seg>>();
    let speaker: Vec<Seg> = around(&[(3.5, 9.), (7., 9.), (11.5, 5.), (11.5, 19.), (7., 15.), (3.5, 15.)]);
    let repeat: Vec<Seg> = vec![(4., 11., 4., 7.), (4., 7., 19., 7.), (19., 7., 15.8, 3.8), (19., 7., 15.8, 10.2), (20., 13., 20., 17.), (20., 17., 5., 17.), (5., 17., 8.2, 13.8), (5., 17., 8.2, 20.2)];
    let joined = |mut a: Vec<Seg>, b: &[Seg]| {
        a.extend(b);
        a
    };
    match s {
        Sign::Note => (vec![(9., 17., 9., 6.), (9., 6., 19., 4.), (19., 4., 19., 15.)], vec![(6.5, 17.5, 2.6, false), (16.5, 15.5, 2.6, false)], vec![]),
        Sign::Disc => (vec![], vec![(12., 12., 8.5, false), (12., 12., 2.4, false)], vec![]),
        Sign::Person => (vec![(5., 20., 5.6, 17.), (5.6, 17., 8., 14.8), (8., 14.8, 12., 14.2), (12., 14.2, 16., 14.8), (16., 14.8, 18.4, 17.), (18.4, 17., 19., 20.)], vec![(12., 7.8, 3.8, false)], vec![]),
        Sign::Folder => (around(&[(3.5, 6.), (9., 6.), (11., 8.), (20.5, 8.), (20.5, 18.5), (3.5, 18.5)]), vec![], vec![]),
        Sign::Heart => (around(&HEART), vec![], vec![]),
        Sign::HeartFull => (around(&HEART), vec![], vec![HEART.to_vec()]),
        Sign::Lines => (vec![(4., 6., 20., 6.), (4., 12., 20., 12.), (4., 18., 14., 18.)], vec![], vec![]),
        Sign::Plus => (vec![(12., 5., 12., 19.), (5., 12., 19., 12.)], vec![], vec![]),
        Sign::Find => (vec![(15.5, 15.5, 20.5, 20.5)], vec![(10.5, 10.5, 6.5, false)], vec![]),
        Sign::Close => (vec![(7., 7., 17., 17.), (17., 7., 7., 17.)], vec![], vec![]),
        Sign::Back => (vec![(15., 5., 8., 12.), (8., 12., 15., 19.)], vec![], vec![]),
        Sign::More => (vec![(5., 12., 5.6, 12.), (11.7, 12., 12.3, 12.), (18.4, 12., 19., 12.)], vec![], vec![]),
        Sign::Play => (vec![], vec![], vec![vec![(7., 4.), (20., 12.), (7., 20.)]]),
        Sign::Pause => (vec![], vec![], vec![vec![(6.5, 4.5), (10., 4.5), (10., 19.5), (6.5, 19.5)], vec![(14., 4.5), (17.5, 4.5), (17.5, 19.5), (14., 19.5)]]),
        Sign::Next => (vec![(18.5, 5.5, 18.5, 18.5)], vec![], vec![vec![(5., 5.), (16., 12.), (5., 19.)]]),
        Sign::Previous => (vec![(5.5, 5.5, 5.5, 18.5)], vec![], vec![vec![(19., 5.), (8., 12.), (19., 19.)]]),
        Sign::Shuffle => (
            vec![(3., 7., 7., 7.), (7., 7., 16., 17.), (16., 17., 20.5, 17.), (20.5, 17., 17.8, 14.3), (20.5, 17., 17.8, 19.7), (3., 17., 7., 17.), (7., 17., 10., 13.6), (13., 10.4, 16., 7.), (16., 7., 20.5, 7.), (20.5, 7., 17.8, 4.3), (20.5, 7., 17.8, 9.7)],
            vec![],
            vec![],
        ),
        Sign::Repeat => (repeat, vec![], vec![]),
        Sign::RepeatOne => (joined(repeat, &[(12.4, 9.8, 12.4, 14.4), (12.4, 9.8, 11., 10.8)]), vec![], vec![]),
        Sign::Speaker => (joined(speaker, &[(14.8, 9., 16., 12.), (16., 12., 14.8, 15.), (17.6, 6.6, 19.8, 12.), (19.8, 12., 17.6, 17.4)]), vec![], vec![]),
        // (A mast with waves on both sides.)
        Sign::Radio => (
            vec![
                (12., 12.5, 12., 20.5), (8.6, 8.2, 7.8, 10.5), (7.8, 10.5, 8.6, 12.8), (15.4, 8.2, 16.2, 10.5), (16.2, 10.5, 15.4, 12.8),
                (5.6, 5.4, 4., 10.5), (4., 10.5, 5.6, 15.6), (18.4, 5.4, 20., 10.5), (20., 10.5, 18.4, 15.6),
            ],
            vec![(12., 10.5, 1.4, false)],
            vec![],
        ),
        Sign::Rewind | Sign::Forward => {
            // Most of a circle, from the arrow's head round to its left (or right).
            let at = |k: usize| {
                let a = (-60. + 300. * k as f32 / 20.) * std::f32::consts::PI / 180.;
                let x = 7.6 * libm::cosf(a);
                (if s == Sign::Forward { 12. - x } else { 12. + x }, 13. + 7.6 * libm::sinf(a))
            };
            let mut v: Vec<Seg> = (0..20).map(|k| (at(k).0, at(k).1, at(k + 1).0, at(k + 1).1)).collect();
            // (The arrow stands at the far end.)
            let (x, y) = at(20);
            let way = if s == Sign::Forward { -1. } else { 1. };
            v.extend([(x, y, x - way * 0.3, y - 4.4), (x, y, x + way * 4.2, y + 0.9)]);
            (v, vec![], vec![])
        }
        Sign::Lock => (joined(around(&[(5.5, 11.), (18.5, 11.), (18.5, 20.), (5.5, 20.)]), &[(8., 11., 8., 7.6), (8., 7.6, 9.4, 5.), (9.4, 5., 12., 4.), (12., 4., 14.6, 5.), (14.6, 5., 16., 7.6), (16., 7.6, 16., 11.)]), vec![], vec![]),
        Sign::Subtitles => (joined(around(&[(3.5, 5.5), (20.5, 5.5), (20.5, 18.5), (3.5, 18.5)]), &[(7., 14.8, 10.5, 14.8), (13., 14.8, 17., 14.8)]), vec![], vec![]),
        Sign::Full => (vec![(4., 9., 4., 4.), (4., 4., 9., 4.), (15., 4., 20., 4.), (20., 4., 20., 9.), (20., 15., 20., 20.), (20., 20., 15., 20.), (9., 20., 4., 20.), (4., 20., 4., 15.)], vec![], vec![]),
        Sign::Small => (vec![(4., 9., 9., 9.), (9., 9., 9., 4.), (15., 4., 15., 9.), (15., 9., 20., 9.), (20., 15., 15., 15.), (15., 15., 15., 20.), (9., 20., 9., 15.), (9., 15., 4., 15.)], vec![], vec![]),
        Sign::Minus => (vec![(5., 12., 19., 12.)], vec![], vec![]),
        Sign::Sun => (
            vec![(12., 2.5, 12., 4.5), (12., 19.5, 12., 21.5), (2.5, 12., 4.5, 12.), (19.5, 12., 21.5, 12.), (5.3, 5.3, 6.7, 6.7), (17.3, 17.3, 18.7, 18.7), (5.3, 18.7, 6.7, 17.3), (17.3, 6.7, 18.7, 5.3)],
            vec![(12., 12., 4.2, false)],
            vec![],
        ),
        Sign::Pip => (vec![(10., 18.5, 3.5, 18.5), (3.5, 18.5, 3.5, 5.), (3.5, 5., 20.5, 5.), (20.5, 5., 20.5, 10.)], vec![], vec![vec![(12.5, 12.5), (21.5, 12.5), (21.5, 19.5), (12.5, 19.5)]]),
        Sign::Film => (joined(around(&[(3.5, 5.), (20.5, 5.), (20.5, 19.), (3.5, 19.)]), &[(8., 5., 8., 19.), (16., 5., 16., 19.), (3.5, 9.7, 8., 9.7), (3.5, 14.3, 8., 14.3), (16., 9.7, 20.5, 9.7), (16., 14.3, 20.5, 14.3)]), vec![], vec![]),
        Sign::Muted => (joined(speaker, &[(15.5, 9.5, 20.5, 14.5), (20.5, 9.5, 15.5, 14.5)]), vec![], vec![]),
    }
}

/// Draw `s` in the middle of `r`, `size` pixels wide.
pub fn draw(c: &mut Canvas, r: Rect, s: Sign, size: i32, ink: u32) {
    let (lines, circles, fills) = shape(s);
    let ink = crate::look::pen(ink, c.under(r.x + r.w / 2, r.y + r.h / 2));
    for f in &fills {
        fill(c, r, f, size, ink);
    }
    if !lines.is_empty() || circles.len() < 2 {
        c.strokes(r, &lines, circles.first().copied(), size, ink);
    } else {
        c.strokes(r, &[], Some(circles[0]), size, ink);
    }
    circles.iter().skip(1).for_each(|&k| c.strokes(r, &[], Some(k), size, ink));
}

/// A shape with straight sides, smooth at its edge.
fn fill(c: &mut Canvas, r: Rect, p: &[(f32, f32)], size: i32, ink: u32) {
    let (x0, y0) = (r.x + (r.w - size) / 2, r.y + (r.h - size) / 2);
    let k = size as f32 / 24.0;
    let sides: Vec<((f32, f32), (f32, f32))> = (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).collect();
    for y in 0..size {
        for x in 0..size {
            let (px, py) = ((x as f32 + 0.5) / k, (y as f32 + 0.5) / k);
            let mut inside = false;
            let mut near = 99.0f32;
            for &((ax, ay), (bx, by)) in &sides {
                if (ay > py) != (by > py) && px < (bx - ax) * (py - ay) / (by - ay) + ax {
                    inside = !inside;
                }
                let (dx, dy, qx, qy) = (bx - ax, by - ay, px - ax, py - ay);
                let t = ((qx * dx + qy * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                let (ex, ey) = (qx - dx * t, qy - dy * t);
                near = near.min(sqrt(ex * ex + ey * ey));
            }
            let a = (if inside { near } else { -near }) * k + 0.5;
            c.wash(rect(x0 + x, y0 + y, 1, 1), ink, (a.clamp(0.0, 1.0) * 256.0) as u32);
        }
    }
}
