//! Sound faster or slower, at the pitch it has: pieces of it are taken closer together or
//! further apart than they were, each where it fits best what came before.

/// A piece, how far around its place one is looked for, and how far to look at once (ms).
const PIECE_MS: usize = 20;
const AROUND_MS: usize = 8;

#[derive(Default)]
pub struct Stretch {
    /// Left and right, not used up yet.
    held: Vec<i16>,
    /// Where the next piece should come from, in frames of `held`.
    at: f64,
    /// What would have followed the last piece: the next one is faded in over it.
    tail: Vec<i16>,
}

impl Stretch {
    pub fn clear(&mut self) {
        *self = Stretch::default();
    }

    /// `from` (left and right), played at `speed`, added to `out`.
    pub fn go(&mut self, from: &[i16], rate: u32, speed: f64, out: &mut Vec<i16>) {
        let n = rate as usize * PIECE_MS / 1000;
        let around = rate as usize * AROUND_MS / 1000;
        self.held.extend_from_slice(from);
        loop {
            let at = self.at as usize;
            if self.held.len() < (at + around + 2 * n) * 2 {
                break;
            }
            let k = if self.tail.is_empty() { at } else { self.best(at, around, n) };
            let new = &self.held[k * 2..(k + n) * 2];
            if self.tail.is_empty() {
                out.extend_from_slice(new);
            } else {
                out.extend(new.chunks_exact(2).zip(self.tail.chunks_exact(2)).enumerate().flat_map(|(i, (a, b))| {
                    let mix = |a: i16, b: i16| ((a as i64 * i as i64 + b as i64 * (n - i) as i64) / n as i64) as i16;
                    [mix(a[0], b[0]), mix(a[1], b[1])]
                }));
            }
            self.tail.clear();
            self.tail.extend_from_slice(&self.held[(k + n) * 2..(k + 2 * n) * 2]);
            self.at += n as f64 * speed;
            // (Kept: what the search for the next piece may look back at.)
            let used = (self.at as usize).saturating_sub(around).min(self.held.len() / 2);
            if used > 8 * n {
                self.held.drain(..used * 2);
                self.at -= used as f64;
            }
        }
    }

    /// The place near `at` where the sound is most like the tail.
    fn best(&self, at: usize, around: usize, n: usize) -> usize {
        let like = |k: usize, step: usize| {
            let (mut dot, mut own) = (0i64, 1i64);
            for i in (0..n).step_by(step) {
                let a = (self.held[(k + i) * 2] as i64 + self.held[(k + i) * 2 + 1] as i64) / 2;
                let b = (self.tail[i * 2] as i64 + self.tail[i * 2 + 1] as i64) / 2;
                (dot, own) = (dot + a * b, own + a * a);
            }
            dot as f64 / libm::sqrt(own as f64)
        };
        let find = |v: &mut dyn Iterator<Item = usize>, step: usize| v.map(|k| (like(k, step), k)).fold((f64::MIN, at), |a, b| if b.0 > a.0 { b } else { a }).1;
        let near = find(&mut (at.saturating_sub(around)..=at + around).step_by(6), 6);
        find(&mut (near.saturating_sub(5).max(at.saturating_sub(around))..=(near + 5).min(at + around)), 3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faster_and_slower_at_the_same_pitch() {
        let rate = 44100u32;
        let from: Vec<i16> = (0..rate * 2).flat_map(|i| [((i as f64 * 440. * std::f64::consts::TAU / rate as f64).sin() * 9000.) as i16; 2]).collect();
        for speed in [0.5, 1.25, 2.0] {
            let (mut s, mut out) = (Stretch::default(), vec![]);
            from.chunks(3000).for_each(|p| s.go(p, rate, speed, &mut out));
            let n = out.len() / 2;
            let want = 2. * rate as f64 / speed;
            assert!((n as f64 - want).abs() < 4000., "{speed}: {n} for {want}");
            let l: Vec<i16> = out.chunks(2).map(|f| f[0]).collect();
            let ups = l.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count() as f64 * rate as f64 / n as f64;
            assert!((438. ..=442.).contains(&ups), "{speed}: {ups} Hz");
            // No piece begins with a jump.
            let most = l.windows(2).map(|w| (w[1] as i32 - w[0] as i32).abs()).max().unwrap();
            assert!(most < 900, "{speed}: {most}");
        }
    }
}
