//! Dreambreaker, measured from a recording of it at 240 frames a second.
//!
//! How hard the bar is pushed depends on how far the catch is: full at the start, hardly at all
//! around 40%, and growing again after that, with the controls turned around. When progress falls
//! back, so do the controls. Black slashes cover parts of the reel, the bar turns brown and red
//! without the fish, and the screen gets darker, so nothing here goes by the bar's own color.
use crate::{profile::Region, vision::{Detection, Frame}};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    /// Ends of the bar and the fish, as shares of the track.
    pub bar: (f32, f32),
    pub fish: f32,
    /// Where the bar's arrow points: right is true. None if both or neither show.
    pub arrow: Option<bool>,
    /// How far the catch is, if the progress bar could be read.
    pub progress: Option<f32>,
}

impl Seen {
    pub fn detection(&self) -> Detection {
        Detection { bar: Some(self.bar), fish: Some(self.fish) }
    }
}

/// Finds everything by its shape. Sizes are in pixels of a 1440 high window, which the reel grows with.
#[derive(Default)]
pub struct Reader {
    widths: VecDeque<f32>,
    middle: Option<f32>,
    /// Where the fish was last, and how many looks ago. A slash can hide it.
    fish: (usize, u32),
}

const HALF: f32 = 517.5;
/// How far the catch is when the controls turn around: the bar can't be pushed at all there.
const TURN: f32 = 0.4;

impl Reader {
    pub const VIEW: Region = [0.2, 0.8, 0.8, 0.95];

    /// The track in this window.
    pub fn track(f: &Frame, have: Region) -> Region {
        let (w, h) = (f.w as f32 / (have[2] - have[0]), f.h as f32 / (have[3] - have[1]));
        let half = HALF * h / 1440.0 / w;
        [0.5 - half, 0.846, 0.5 + half, 0.875]
    }

    pub fn read(&mut self, f: &Frame, have: Region) -> Option<Seen> {
        let unit = f.h as f32 / (have[3] - have[1]) / 1440.0;
        let t = Self::track(f, have);
        let wide = f.w as f32 / (have[2] - have[0]);
        let (x0, n) = ((t[0] - have[0]) * wide, (2.0 * HALF * unit) as usize);
        if n < 200 || x0 < 0.0 || x0 as usize + n > f.w {
            return None;
        }
        let x0 = x0 as usize;
        let at = |x: usize, y: f32| f.rgb(x.min(f.w - 1), (y.max(0.0) as usize).min(f.h - 1));
        // The fish's line is taller than the bar, and always the same color.
        let line = |x: usize, y: f32| (0..14).filter(|i| {
            let c = at(x, y + (*i as f32 - 6.5) * 6.0 * unit);
            (0..3).all(|i| c[i].abs_diff([67, 75, 91][i]) < 17)
        }).count();
        let find = |y: f32| {
            let all: Vec<usize> = (0..n).map(|x| line(x0 + x, y)).collect();
            let most = *all.iter().max().unwrap_or(&0);
            let best: Vec<usize> = (0..n).filter(|&x| all[x] == most).collect();
            (most, best[best.len() / 2])
        };
        let (top, tall) = (have[1], f.h as f32 / (have[3] - have[1]));
        let mut y = self.middle.unwrap_or((0.861 - top) * tall);
        let (mut share, fish) = find(y);
        if share >= 5 {
            // The reel slides into place when it opens, so its height is checked every time. The
            // line fits at a few heights, and the middle of them is the middle of the bar.
            let tried: Vec<(usize, f32)> = (0..50).map(|i| (0.843 + 0.001 * i as f32 - top) * tall).map(|y| (line(x0 + fish, y), y)).collect();
            let most = tried.iter().map(|t| t.0).max().unwrap_or(0);
            let best: Vec<f32> = tried.iter().filter(|t| t.0 == most).map(|t| t.1).collect();
            // A slash can hide a part of it, and then this says nothing.
            if most >= 13 && best.len() < 14 {
                (share, y) = (most, best[best.len() / 2]);
                self.middle = Some(y);
            }
        }
        let fish = if share >= 6 {
            self.fish = (fish, 0);
            fish
        } else {
            self.fish.1 += 1;
            // Gone for longer than a slash lasts: so is the reel.
            if self.middle.is_none() || self.fish.1 > 40 || self.widths.len() < 8 { return None }
            self.fish.0.min(n - 1)
        };
        // How light each column is. The arrows and most slashes are too thin to matter.
        let light: Vec<u8> = (0..n).map(|x| {
            let mut v: Vec<u8> = (0..13).map(|i| *at(x0 + x, y + (i as f32 - 6.0) * 3.2 * unit).iter().max().unwrap_or(&0)).collect();
            v.sort_unstable();
            v[6]
        }).collect();
        let cut = split(&light)?;
        // The bar is the one piece that's lighter than the track beside it.
        let mut sums = vec![0i32; n + 1];
        for (x, v) in light.iter().enumerate() { sums[x + 1] = sums[x] + if *v > cut { 1 } else { -1 }; }
        let usual = (self.widths.len() >= 8).then(|| {
            let mut w: Vec<f32> = self.widths.iter().copied().collect();
            w.sort_by(f32::total_cmp);
            (w[w.len() / 2] * n as f32).round() as usize
        });
        let (mut low, mut free) = (0, (0, 0, i32::MIN));
        for x in 1..=n {
            if sums[x - 1] < sums[low] { low = x - 1; }
            if sums[x] - sums[low] > free.2 { free = (low, x, sums[x] - sums[low]); }
        }
        // Whatever covers one end of it, it keeps its width.
        let (l, r) = match usual {
            Some(w) if w < n => (0..=n - w).max_by_key(|&l| sums[l + w] - sums[l]).map(|l| (l, l + w))?,
            _ => (free.0, free.1),
        };
        let inside = sums[r] - sums[l];
        // Columns that are as they should be.
        let right = (n as i32 + 2 * inside - sums[n]) as f32 / 2.0 / n as f32;
        let width = (free.1 - free.0) as f32 / n as f32;
        if right < 0.86 || !(0.15..0.97).contains(&width) {
            return None;
        }
        if (n as i32 + 2 * free.2 - sums[n]) as f32 / 2.0 / n as f32 > 0.97 {
            self.widths.push_back(width);
            if self.widths.len() > 41 { self.widths.pop_front(); }
        }
        let ink = |from: f32, to: f32| {
            let (mut k, mut all) = (0, 0);
            for i in 0..25 {
                for j in 0..10 {
                    let c = at((x0 as f32 + from + (to - from) * i as f32 / 25.0) as usize, y + (j as f32 - 4.5) * 2.0 * unit);
                    let (lo, hi) = (*c.iter().min().unwrap_or(&0), *c.iter().max().unwrap_or(&0));
                    (k, all) = (k + (hi - lo < 14 && (100..170).contains(&hi)) as u32, all + 1);
                }
            }
            k as f32 / all as f32
        };
        let (a, b) = (ink(l as f32 + 30.0 * unit, l as f32 + 80.0 * unit), ink(r as f32 - 80.0 * unit, r as f32 - 30.0 * unit));
        let arrow = (a.max(b) > 0.14 && a.min(b) < a.max(b) * 0.35).then_some(b > a);
        Some(Seen { bar: (l as f32 / n as f32, r as f32 / n as f32), fish: fish as f32 / n as f32, arrow, progress: progress(f, wide * (0.5 - have[0]), y, unit) })
    }
}

/// White from the left up to somewhere, and dark behind it, in several rows under the bar.
fn progress(f: &Frame, middle: f32, y: f32, unit: f32) -> Option<f32> {
    let (x0, x1) = (middle - 276.0 * unit, middle + 274.0 * unit);
    let mut found: Vec<f32> = vec![];
    for row in (y + 60.0 * unit) as usize..((y + 95.0 * unit) as usize).min(f.h) {
        const N: usize = 180;
        let (mut sum, mut best, mut white) = (0i32, (0i32, 0usize), 0);
        for i in 0..N {
            let on = *f.rgb((x0 + (x1 - x0) * (i as f32 + 0.5) / N as f32) as usize, row).iter().min().unwrap_or(&0) > 175;
            white += on as i32;
            sum += if on { 1 } else { -1 };
            if sum > best.0 { best = (sum, i + 1); }
        }
        // How many are as they should be, with white up to there.
        let right = best.0 + (N as i32 - white) - (best.1 as i32 - best.0) / 2;
        if best.1 >= 4 && right as f32 > N as f32 * 0.9 - (best.1 as i32 - best.0) as f32 { found.push(best.1 as f32 / N as f32); }
    }
    found.sort_by(f32::total_cmp);
    (found.len() as f32 >= (3.0 * unit).max(2.0)).then(|| found[found.len() / 2])
}

/// The brightness between the two kinds of columns, if there are two.
fn split(v: &[u8]) -> Option<u8> {
    let mut count = [0f32; 256];
    v.iter().for_each(|&x| count[x as usize] += 1.0);
    let (all, total) = (v.len() as f32, v.iter().map(|&x| x as f32).sum::<f32>());
    let (mut n, mut s, mut best) = (0.0, 0.0, (0.0, 0u8));
    for (x, c) in count.iter().enumerate() {
        (n, s) = (n + c, s + c * x as f32);
        if n == 0.0 || n == all { continue }
        let (a, b) = (s / n, (total - s) / (all - n));
        let apart = n * (all - n) * (b - a) * (b - a);
        if apart > best.0 && b - a > 22.0 { best = (apart, ((a + b) / 2.0) as u8); }
    }
    (best.0 > 0.0).then_some(best.1)
}

/// Plays it. Progress says how hard the bar gets pushed, and the arrow which way.
#[derive(Default)]
pub struct Steer {
    last: Option<(f32, f32, f32)>, // time, middle of the bar, target
    speed: f32,
    drift: f32,
    done: VecDeque<f32>,
    /// What the mouse did lately: since when, and whether it was down.
    mouse: VecDeque<(f32, bool)>,
    /// The mouse pushes the other way now, as the arrow shows.
    pub turned: bool,
    /// The catch is past the point where the controls turn around.
    past: bool,
    against: u8,
    want: bool,
    /// The bar goes against its own arrow after 40%, as it did in an older version of the game.
    pub old: bool,
    proof: f32,
    /// Since when the arrow couldn't be compared with the mouse.
    unsure: f32,
    steady: (f32, Option<bool>, f32), // since when the arrow is like this, and the speed then
}

impl Steer {
    /// Progress, without what the slashes do to it.
    pub fn progress(&self) -> Option<f32> {
        let mut v: Vec<f32> = self.done.iter().copied().collect();
        v.sort_by(f32::total_cmp);
        (!v.is_empty()).then(|| v[v.len() / 2])
    }

    /// How hard the bar gets pushed with the catch this far.
    pub fn push(done: f32) -> f32 {
        ((done - 0.4).abs() * 3.5).clamp(0.05, 0.75)
    }

    /// Whether the mouse should be down.
    pub fn update(&mut self, now: f32, s: &Seen) -> bool {
        if let Some(p) = s.progress {
            self.done.push_back(p);
            if self.done.len() > 9 { self.done.pop_front(); }
        }
        let done = self.progress().unwrap_or(0.2);
        let (half, middle) = ((s.bar.1 - s.bar.0) / 2.0, (s.bar.0 + s.bar.1) / 2.0);
        let target = s.fish.clamp(half.min(0.5), (1.0 - half).max(0.5));
        let wall = s.bar.0 < 0.006 || s.bar.1 > 0.994;
        if let Some((t, m, g)) = self.last {
            let dt = now - t;
            if dt > 0.25 {
                (self.speed, self.drift) = (0.0, 0.0);
            } else if dt > 0.001 {
                let v = (middle - m) / dt;
                // Faster than it can be is a slip in reading it, or a bounce.
                if v.abs() < 1.5 { self.speed += (dt / 0.04).min(1.0) * (v - self.speed); }
                let g = (target - g) / dt;
                if g.abs() < 1.5 { self.drift += (dt / 0.12).min(1.0) * (g - self.drift); }
            }
        }
        self.last = Some((now, middle, target));
        // Past this point the controls are inverted, and before it they're normal. Nobody has to
        // see that first; the arrow only corrects it.
        if self.past != (done > if self.past { TURN - 0.01 } else { TURN + 0.01 }) {
            self.past = !self.past;
            (self.turned, self.against) = (self.past, 0);
        }
        self.compare(now, s, done, wall);

        // Around 40% the bar just keeps rolling, so it has to be slow before it gets there.
        let push = Self::push(done).min(Self::push(done + 0.05)) * 0.8;
        let v = self.speed - self.drift * 0.7;
        let error = target - middle - v * 0.12 - (v * v.abs() / (2.0 * push)).clamp(-0.6, 0.6);
        let (since, down) = self.mouse.back().copied().unwrap_or((now - 1.0, false));
        // Now and then it holds still for long enough to compare the arrow with it.
        let least = if now - self.unsure > 0.5 && error.abs() < half * 0.5 { 0.17 } else { 0.03 };
        if error.abs() > 0.012 && now - since >= least { self.want = error > 0.0; }
        let turned = if self.old { self.past } else { self.turned };
        let mouse = self.want ^ turned;
        if mouse != down || self.mouse.is_empty() {
            self.mouse.push_back((now, mouse));
            if self.mouse.len() > 8 { self.mouse.pop_front(); }
        }
        mouse
    }

    fn compare(&mut self, now: f32, s: &Seen, done: f32, wall: bool) {
        let Some(arrow) = s.arrow else { return };
        if let Some((since, down)) = self.mouse.back().copied() {
            // The game needs a moment to show what the mouse did.
            if now - since > 0.11 {
                self.unsure = now;
                if (arrow != down) == self.turned { self.against = 0 } else { self.against += 1 }
                if self.against >= 2 { (self.turned, self.against) = (!self.turned, 0); }
            }
        }
        // Where the push is strong, the bar has to speed up the way the arrow points.
        if self.steady.1 != Some(arrow) || wall || now < self.steady.0 {
            self.steady = (now, Some(arrow), self.speed);
        } else if now - self.steady.0 > 0.25 {
            let gained = (self.speed - self.steady.2) * if arrow { 1.0 } else { -1.0 };
            if done > 0.5 && gained.abs() > 0.03 {
                self.proof = (self.proof + gained.signum()).clamp(-3.0, 3.0);
                if self.proof <= -3.0 { self.old = true }
                if self.proof >= 3.0 { self.old = false }
            }
            self.steady = (now, Some(arrow), self.speed);
        }
    }
}
