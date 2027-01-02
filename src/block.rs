//! Finds a bar of one color without knowing the color or the width: the one block on the track
//! that isn't track. Bars that shrink, or fade from white to dark blue, stay just that.
use crate::profile::Rgb;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    /// Ends of the bar in pixels.
    pub at: (usize, usize),
    pub color: Rgb,
    pub ground: Rgb,
    /// How far the bar's color is from the track's.
    pub apart: f32,
}

/// Each color's usual value around every pixel. Takes the arrows, the fish and slashes away,
/// and leaves the bar's ends where they are.
fn calm(l: &[Rgb], reach: usize) -> Vec<Rgb> {
    let n = l.len();
    let mut out = vec![[0u8; 3]; n];
    for c in 0..3 {
        let mut count = [0u32; 256];
        let (mut from, mut to) = (0, 0);
        for (x, o) in out.iter_mut().enumerate() {
            // The same reach on both sides, or the ends of the track would pull at it.
            let r = reach.min(x).min(n - 1 - x);
            while to <= x + r { count[l[to][c] as usize] += 1; to += 1; }
            while to > x + r + 1 { to -= 1; count[l[to][c] as usize] -= 1; }
            while from < x - r { count[l[from][c] as usize] -= 1; from += 1; }
            let (half, mut sum) = (r as u32 + 1, 0);
            o[c] = count.iter().position(|k| { sum += k; sum >= half }).unwrap_or(0) as u8;
        }
    }
    out
}

/// `l` is the track from end to end. `ground` is the track's own color if that's known;
/// otherwise the darker part is the track.
pub fn find(l: &[Rgb], ground: Option<Rgb>) -> Option<Block> {
    let n = l.len();
    if n < 100 {
        return None;
    }
    let q = calm(l, n * 4 / 100);
    let mut sums = vec![([0f64; 3], 0f64); n + 1];
    for (x, c) in q.iter().enumerate() {
        let (mut s, mut all) = sums[x];
        for i in 0..3 {
            s[i] += c[i] as f64;
            all += (c[i] as f64).powi(2);
        }
        sums[x + 1] = (s, all);
    }
    let whole = sums[n];
    // How far everything is from its own part's color, with the bar from a to b.
    let off = |a: usize, b: usize| -> f64 {
        let (m, k) = ((b - a) as f64, (n - (b - a)) as f64);
        let inside: f64 = (0..3).map(|i| (sums[b].0[i] - sums[a].0[i]).powi(2)).sum::<f64>() / m;
        let outside: f64 = if k > 0.0 { (0..3).map(|i| (whole.0[i] - sums[b].0[i] + sums[a].0[i]).powi(2)).sum::<f64>() / k } else { 0.0 };
        whole.1 - inside - outside
    };
    let (least, most, step) = (n * 7 / 100, n * 88 / 100, (n / 110).max(1));
    let mut best = (f64::MAX, 0, 0);
    let mut stops: Vec<usize> = (0..n).step_by(step).collect();
    stops.push(n);
    for (i, &a) in stops.iter().enumerate() {
        for &b in stops[i + 1..].iter().filter(|b| (least..=most).contains(&(*b - a))) {
            let v = off(a, b);
            if v < best.0 { best = (v, a, b); }
        }
    }
    let (_, a0, b0) = best;
    for a in a0.saturating_sub(step)..=a0 + step {
        for b in b0.saturating_sub(step)..=(b0 + step).min(n) {
            if b > a + least {
                let v = off(a, b);
                if v < best.0 { best = (v, a, b); }
            }
        }
    }
    let (_, mut a, mut b) = best;
    if b <= a + least {
        return None;
    }
    let part = |ranges: &[(usize, usize)]| -> ([f32; 3], f32) {
        let m = ranges.iter().map(|r| r.1 - r.0).sum::<usize>().max(1) as f64;
        let mean: [f64; 3] = std::array::from_fn(|i| ranges.iter().map(|r| sums[r.1].0[i] - sums[r.0].0[i]).sum::<f64>() / m);
        let all = ranges.iter().map(|r| sums[r.1].1 - sums[r.0].1).sum::<f64>() / m;
        (mean.map(|v| v as f32), ((all - mean.iter().map(|v| v * v).sum::<f64>()).max(0.0) / 3.0).sqrt() as f32)
    };
    let (mut bar, mut track) = (part(&[(a, b)]), part(&[(0, a), (b, n)]));
    let far = |p: [f32; 3], q: [f32; 3]| (0..3).map(|i| (p[i] - q[i]).abs()).fold(0.0, f32::max);
    // With the bar against an end there are two blocks, and one of them is the track.
    if a == 0 || b == n {
        let swap = match ground {
            Some(g) => { let g = g.map(f32::from); far(bar.0, g) < far(track.0, g) }
            None => bar.0.iter().sum::<f32>() < track.0.iter().sum::<f32>(),
        };
        if swap {
            (a, b) = if a == 0 { (b, n) } else { (0, a) };
            std::mem::swap(&mut bar, &mut track);
        }
    } else if ground.is_some_and(|g| far(track.0, g.map(f32::from)) > 32.0) {
        return None;
    }
    let apart = far(bar.0, track.0);
    // One color each, and clearly not the same. Gradients and patterns are for the other ways.
    if apart < 7.0 || bar.1 > (apart * 0.11).max(3.0) || track.1 > (apart * 0.2).max(3.0) || b - a < least || b - a > most {
        return None;
    }
    // Exactly where it ends: where the real pixels go from one color to the other.
    let near = |x: usize| { let c = l[x].map(f32::from); far(c, bar.0) < far(c, track.0) };
    let end = |x: usize, left: bool| -> Option<usize> {
        if x == 0 || x == n { return Some(x); }
        let reach = (n / 60).max(4);
        (x.saturating_sub(reach).max(1)..=(x + reach).min(n - 1)).filter(|&e| (1..=3).all(|i| {
            (e < i || near(e - i) != left) && (e + i > n || near(e + i - 1) == left)
        })).min_by_key(|e| e.abs_diff(x))
    };
    // Not a slow change: that's light, or scenery.
    let (a, b) = match (end(a, true), end(b, false)) {
        (Some(a), Some(b)) => (a, b),
        // The fish or a slash can be right on one end.
        (Some(a), None) => (a, b),
        (None, Some(b)) => (a, b),
        _ => return None,
    };
    let of = |c: [f32; 3]| c.map(|v| v.round() as u8);
    (b > a + 8).then_some(Block { at: (a, b), color: of(bar.0), ground: of(track.0), apart })
}
