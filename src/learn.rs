//! Makes a rod from a recording of someone fishing by hand.
//!
//! The bar is whatever keeps its width and obeys the mouse: it speeds up to the
//! right while the button is held and to the left while it isn't. Its color
//! doesn't matter for that. What's found has to be there while reeling and gone
//! while the hotbar is on screen, or it's scenery.
use crate::{
    auto::Auto,
    designer::PLACES,
    profile::{Act, Extra, Look, Profile, Region, Rgb, Shape},
    vision::{count_fish, detect, find_fish, find_shape, line, reach, steps, Detection, Frame},
};

/// The part of the window kept sharp enough to find the bar in.
pub const BAND: Region = [0.24, 0.785, 0.76, 0.9];
/// Rows where the bar is drawn: its middle, its top edge and its bottom edge.
const ROWS: [(f32, f32); 3] = [(0.843, 0.863), (0.8365, 0.846), (0.861, 0.869)];
/// Where the fish shows: its line across the bar, the line's ends, and the fish above the
/// bar. Under the bar is the progress bar, which has the bar's colors and moves too.
const FISH: [(f32, f32); 6] = [(0.843, 0.863), (0.8365, 0.846), (0.861, 0.869), (0.826, 0.8355), (0.797, 0.812), (0.804, 0.811)];
/// The left and right ends of the tracks seen in the game so far.
const TRACKS: [(f32, f32); 3] = [(0.3016, 0.699), (0.2975, 0.7025), (0.246, 0.754)];

#[derive(Clone)]
pub struct Shot {
    pub t: f32,
    /// `BAND`, at most as sharp as in a 1280 pixel wide window.
    pub band: Frame,
    /// The whole window, small. Not kept for every shot.
    pub small: Option<Frame>,
    /// Which of `Auto`'s rods this frame looked like, if that was checked.
    pub look: Option<usize>,
    pub checked: bool,
    /// The share of the time since the last shot that the mouse was held.
    pub held: f32,
    /// The hotbar was gone. None if the hotbar can't be read.
    pub reeling: Option<bool>,
}

/// A key or the mouse going down, and where the cursor was.
#[derive(Clone, Debug)]
pub struct Press {
    pub t: f32,
    /// "CLICK" for the mouse.
    pub key: String,
    pub at: (f32, f32),
}

#[derive(Clone, Default)]
pub struct Recording {
    pub shots: Vec<Shot>,
    pub presses: Vec<Press>,
    /// A few full pictures, for setting colors by hand.
    pub pictures: Vec<Frame>,
    /// The rod's name, if the hotbar could be read.
    pub name: Option<String>,
}

#[derive(Clone)]
pub struct Learned {
    pub rod: Profile,
    /// What the person should know about it.
    pub notes: Vec<String>,
    /// Share of the reel in which the bar and the fish were found.
    pub sure: f32,
}

fn apart(a: Rgb, b: Rgb) -> u8 {
    (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0)
}

fn middle<T: Copy + PartialOrd>(v: &mut [T]) -> Option<T> {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    v.get(v.len() / 2).copied()
}

fn middle_color(v: &[Rgb]) -> Option<Rgb> {
    let one = |i: usize| middle(&mut v.iter().map(|c| c[i]).collect::<Vec<_>>());
    Some([one(0)?, one(1)?, one(2)?])
}

/// How well movement follows the mouse, -1 to 1. Takes time, place and mouse for each frame.
/// Some rods turn the controls around in the middle of a reel, which is following it too.
fn obeys(path: &[(f32, Option<f32>, f32)]) -> f32 {
    let (mut pushes, mut turns) = (vec![], vec![]);
    for k in path.windows(4) {
        let (Some(a), Some(b), Some(c), Some(d)) = (k[0].1, k[1].1, k[2].1, k[3].1) else { continue };
        let gap = k[3].0 - k[0].0;
        // Jumps are mistakes, and a bar that rests says nothing.
        let most = (b - a).abs().max((c - b).abs()).max((d - c).abs());
        if gap > 0.5 || most > 0.12 || most < 0.002 {
            continue;
        }
        turns.push(((d - c) - (b - a)) / (gap * gap));
        pushes.push((k[1].2 + k[2].2 + k[3].2) / 3.0);
    }
    let n = turns.len();
    if n < 12 {
        return 0.0;
    }
    // A bounce off the end is far stronger than any push.
    let mut size: Vec<f32> = turns.iter().map(|v| v.abs()).collect();
    let limit = middle(&mut size).unwrap_or(0.0) * 3.0;
    turns.iter_mut().for_each(|v| *v = v.clamp(-limit, limit));
    let whole = together(&pushes, &turns);
    let turned = (1..12).map(|i| i * n / 12).filter(|&i| i >= 30 && n - i >= 30).map(|i| {
        let (a, b) = (together(&pushes[..i], &turns[..i]), together(&pushes[i..], &turns[i..]));
        if a > 0.35 && b < -0.35 { (a * i as f32 - b * (n - i) as f32) / n as f32 } else { 0.0 }
    }).fold(0.0, f32::max);
    whole.max(turned)
}

/// How much two things go up and down together, -1 to 1.
fn together(pushes: &[f32], turns: &[f32]) -> f32 {
    let n = turns.len() as f32;
    let (mp, mt) = (pushes.iter().sum::<f32>() / n, turns.iter().sum::<f32>() / n);
    let (mut up, mut pp, mut tt) = (0.0, 0.0, 0.0);
    for (p, t) in pushes.iter().zip(turns) {
        up += (p - mp) * (t - mt);
        pp += (p - mp).powi(2);
        tt += (t - mt).powi(2);
    }
    if pp * tt > 0.0 { up / (pp * tt).sqrt() } else { 0.0 }
}

/// The bar in one strip: its width in pixels and where it is in each frame.
struct Track {
    width: usize,
    at: Vec<Span>,
    worth: f32,
}

/// Pairs of edges that keep their distance, best first by how they follow the mouse.
/// With `grows` the distance may also get steadily larger or smaller.
fn pairs(lines: &[Vec<Rgb>], shots: &[&Shot], reach: usize, least: f32, grows: bool) -> Option<Track> {
    let w = lines.first()?.len();
    let sizes: Vec<Vec<f32>> = lines.iter().map(|l| steps(l, reach).iter().map(|v| v.iter().fold(0.0, |a: f32, b| a.max(b.abs()))).collect()).collect();
    // What's drawn on the track never moves. The bar's edges may be much fainter.
    let fixed: Vec<bool> = (0..=w).map(|x| sizes.iter().filter(|s| s[x] >= least).count() * 10 > sizes.len() * 6).collect();
    let edges: Vec<Vec<usize>> = sizes.into_iter().map(|mut s| {
        s.iter_mut().zip(&fixed).for_each(|(v, &f)| if f { *v = v.min(least + *v * 0.01) });
        let mut out: Vec<usize> = (1..w).filter(|&x| s[x] >= least && s[x] >= s[x - 1] && s[x] > s[x + 1]).collect();
        out.sort_by(|&a, &b| s[b].total_cmp(&s[a]));
        out.truncate(26);
        out.sort_unstable();
        out
    }).collect();
    let (low, high) = (w * 6 / 100, w * 72 / 100);
    let middle_time = shots[shots.len() / 2].t;
    // How much wider than in the middle of the recording, in pixels, at this speed of growing.
    let more = |k: i32, i: usize| (k as f32 * 0.004 * w as f32 * (shots[i].t - middle_time)).round() as i32;
    let speeds = if grows { -18..=18 } else { 0..=0 };
    let mut widths: Vec<(usize, usize, i32)> = vec![];
    for k in speeds {
        let mut tally = vec![0usize; w + 2];
        for (i, e) in edges.iter().enumerate() {
            let (mut seen, by) = (vec![false; w + 2], more(k, i));
            for (n, a) in e.iter().enumerate() {
                for b in &e[n + 1..] {
                    let d = (b - a) as i32 - by;
                    if d > 0 && d < w as i32 { seen[d as usize] = true; }
                }
            }
            (1..=w).filter(|&d| seen[d - 1] || seen[d] || seen[d + 1]).for_each(|d| tally[d] += 1);
        }
        widths.extend((low..=high).filter(|&d| tally[d] * 4 >= lines.len() && tally[d] >= tally[d - 1] && tally[d] >= tally[d + 1]).map(|d| (tally[d], d, k)));
    }
    widths.sort_by_key(|&(n, _, k)| (std::cmp::Reverse(n), k.abs()));
    widths.truncate(50);
    let mut found: Vec<Track> = widths.into_iter().map(|(_, width, k)| {
        let wide: Vec<usize> = (0..edges.len()).map(|i| (width as i32 + more(k, i)).max(4) as usize).collect();
        let options: Vec<Vec<usize>> = edges.iter().zip(&wide).map(|(e, wide)| {
            e.iter().filter(|&&a| e.iter().any(|&b| b.abs_diff(a + wide) <= 1)).copied().collect()
        }).collect();
        let at: Vec<Span> = smooth(&options, w).into_iter().zip(&wide).map(|(a, wide)| a.map(|a| (a, a + wide))).collect();
        let path: Vec<_> = shots.iter().zip(&at).map(|(s, a)| (s.t, a.map(|a| (a.0 + a.1) as f32 / 2.0 / w as f32), s.held)).collect();
        let share = at.iter().flatten().count() as f32 / at.len() as f32;
        Track { width, at, worth: share * obeys(&path).max(0.0) }
    }).collect();
    let top = found.iter().map(|f| f.worth).fold(0.0, f32::max);
    // Steps inside the bar move with it, so the widest good one is the whole bar.
    found.retain(|f| f.worth >= top * 0.85 && f.worth > 0.12);
    found.into_iter().max_by_key(|f| f.width)
}

/// The smoothest way through the places something could be in each frame.
fn smooth(options: &[Vec<usize>], w: usize) -> Vec<Option<usize>> {
    let miss = w as f32 * 0.12;
    // Cost so far, and which option of which frame came before.
    let mut cost: Vec<Vec<(f32, Option<(usize, usize)>)>> = vec![];
    for (i, o) in options.iter().enumerate() {
        cost.push(o.iter().map(|&x| {
            let mut best = (i as f32 * miss, None);
            for back in 1..=4usize.min(i) {
                for (k, &q) in options[i - back].iter().enumerate() {
                    let c = cost[i - back][k].0 + x.abs_diff(q) as f32 + (back - 1) as f32 * miss;
                    if c < best.0 { best = (c, Some((i - back, k))); }
                }
            }
            best
        }).collect());
    }
    let n = options.len();
    let mut end: Option<(usize, usize)> = None;
    let mut best = f32::MAX;
    for (i, c) in cost.iter().enumerate() {
        for (k, v) in c.iter().enumerate() {
            let all = v.0 + (n - 1 - i) as f32 * miss;
            if all < best { (best, end) = (all, Some((i, k))); }
        }
    }
    let mut out = vec![None; n];
    while let Some((i, k)) = end {
        out[i] = Some(options[i][k]);
        end = cost[i][k].1;
    }
    out
}

const PARTS: usize = 32;

/// The bar from end to end in one frame.
fn slice(l: &[Rgb], a: usize, width: usize) -> Vec<Rgb> {
    (0..PARTS).map(|i| l[(a + (2 * i + 1) * width / (2 * PARTS)).min(l.len() - 1)]).collect()
}

/// How different two slices are. The fish and its line only cover a few parts.
fn unlike(a: &[Rgb], b: &[Rgb]) -> f32 {
    let mut off: Vec<u8> = a.iter().zip(b).map(|(&a, &b)| apart(a, b)).collect();
    off.sort_unstable();
    off[..PARTS * 3 / 4].iter().map(|&v| v as f32).sum::<f32>() / (PARTS * 3 / 4) as f32
}

/// Something that moves with the bar may only be a part of it, like the arrows on it.
/// The bar goes from the first to the last edge that's always at the same distance.
fn outer(all: &[Vec<[f32; 3]>], at: &[Option<usize>], width: usize, least: f32) -> Option<(i32, usize)> {
    let w = all.first()?.len() as i32;
    let strong = |m: usize, x: i32| (x - 1..=x + 1).filter(|x| (0..w).contains(x)).any(|x| all[m][x as usize].iter().any(|v| v.abs() >= least));
    let seen: Vec<(usize, i32)> = at.iter().enumerate().filter_map(|(m, a)| Some((m, (*a)? as i32))).collect();
    let share = |d: i32| -> f32 {
        // At the very ends the track's own edge is there too.
        let near: Vec<bool> = seen.iter().filter(|(_, a)| a + d > 4 && a + d < w - 5).map(|&(m, a)| strong(m, a + d)).collect();
        if near.len() * 4 < seen.len() || near.len() < 8 { 0.0 } else { near.iter().filter(|s| **s).count() as f32 / near.len() as f32 }
    };
    let (from, to) = (-(w * 2 / 5), width as i32 + w * 2 / 5);
    let shares: Vec<f32> = (from..=to).map(share).collect();
    let usual = middle(&mut shares.iter().copied().filter(|s| *s > 0.0).collect::<Vec<_>>()).unwrap_or(0.0);
    let edge = |i: &usize| shares[*i] >= (usual + 0.3).clamp(0.6, 0.92);
    let (first, last) = ((0..shares.len()).find(edge)?, (0..shares.len()).rev().find(edge)?);
    // The middle of each edge, which is a few pixels wide.
    let first = (first..shares.len()).take_while(edge).take(9).collect::<Vec<_>>();
    let last = (0..=last).rev().take_while(edge).take(9).collect::<Vec<_>>();
    let (a, b) = (from + first[first.len() / 2] as i32, from + last[last.len() / 2] as i32);
    (b - a >= width as i32 * 4 / 5 && b - a < w * 7 / 10).then_some((a, (b - a) as usize))
}

/// Where the bar was in one frame, in pixels.
type Span = Option<(usize, usize)>;

/// What the bar looks like in each of its states, from where it was in each frame.
fn shape_of(lines: &[Vec<Rgb>], all: &[Vec<[f32; 3]>], at: &[Span], width: usize, strict: bool) -> Option<Shape> {
    let w = lines.first()?.len();
    let seen: Vec<(usize, (usize, usize), Vec<Rgb>)> = at.iter().enumerate()
        .filter_map(|(i, a)| a.filter(|a| a.1 <= w && a.1 > a.0 + 7).map(|a| (i, a, slice(&lines[i], a.0, a.1 - a.0)))).collect();
    let typical = |g: &[usize]| -> Vec<Rgb> {
        (0..PARTS).map(|p| middle_color(&g.iter().map(|&i| seen[i].2[p]).collect::<Vec<_>>()).unwrap_or_default()).collect()
    };
    let mut centers: Vec<Vec<Rgb>> = vec![];
    for (_, _, v) in &seen {
        if centers.len() < 16 && centers.iter().all(|c| unlike(c, v) > 13.0) {
            centers.push(v.clone());
        }
    }
    let mut groups: Vec<Vec<usize>> = vec![];
    for _ in 0..3 {
        groups = vec![vec![]; centers.len()];
        for (i, (_, _, v)) in seen.iter().enumerate() {
            let near = (0..centers.len()).min_by(|&a, &b| unlike(&centers[a], v).total_cmp(&unlike(&centers[b], v)))?;
            groups[near].push(i);
        }
        groups.retain(|g| !g.is_empty());
        centers = groups.iter().map(|g| typical(g)).collect();
    }
    groups.sort_by_key(|g| std::cmp::Reverse(g.len()));
    let least = (seen.len() / 40).max(4);
    let looks: Vec<(Look, bool)> = groups.iter().take(5).filter(|g| g.len() >= least).map(|g| {
        let colors = typical(g);
        let spread = (0..PARTS).map(|p| {
            let mut off: Vec<u8> = g.iter().map(|&i| apart(seen[i].2[p], colors[p])).collect();
            off.sort_unstable();
            off[off.len() * 6 / 10]
        }).collect();
        let mut sure = true;
        let mut end = |right: bool| -> [f32; 3] {
            // Against the end of the track there's no edge to see.
            let free = |x: usize| x > reach(w) + 1 && x + reach(w) + 1 < w;
            let at = |i: usize| if right { seen[i].1.1 } else { seen[i].1.0 };
            let some: Vec<usize> = g.iter().copied().filter(|&i| free(at(i))).collect();
            let known = some.len() >= 4;
            let some = if known { &some } else { g };
            let e: [f32; 3] = std::array::from_fn(|c| middle(&mut some.iter().map(|&i| all[seen[i].0][at(i)][c]).collect::<Vec<_>>()).unwrap_or(0.0));
            // Behind a see-through track anything can be next to the bar, but there's always a step.
            let mut size: Vec<f32> = some.iter().map(|&i| all[seen[i].0][at(i)].iter().fold(0.0, |a: f32, v| a.max(v.abs()))).collect();
            sure &= !known || middle(&mut size).is_none_or(|v| v >= 4.0);
            e
        };
        let (left, right) = (end(false), end(true));
        (Look { colors, spread, left, right }, sure)
    }).collect();
    // The bar ends somewhere. A look without an edge at one end has some of the track in it.
    let any = strict && looks.iter().any(|k| k.1);
    let looks: Vec<Look> = looks.into_iter().filter(|k| k.1 || !any).map(|k| k.0).collect();
    (!looks.is_empty()).then(|| Shape { width: width as f32 / w as f32, looks })
}

/// A color that could be the fish in one strip, and its greatest width.
fn markers(lines: &[Vec<Rgb>], times: &[f32], at: &[Option<(f32, f32)>]) -> Vec<(f32, Rgb, f32)> {
    let Some(w) = lines.first().map(Vec::len) else { return vec![] };
    // Everything narrow of one color, whatever is around it: frame, middle, place in the bar, color, width.
    let mut runs: Vec<(usize, f32, f32, Rgb, usize)> = vec![];
    for (i, (l, a)) in lines.iter().zip(at).enumerate() {
        let mut x = 0;
        while x < w {
            let start = x;
            while x < w && apart(l[x], l[start]) <= 12 {
                x += 1;
            }
            // Blurry ends aren't things.
            if x - start >= 2 && (x - start) * 1000 <= w * 85 {
                let mid = (start + x) as f32 / 2.0 / w as f32;
                let place = a.map_or(9.0, |a| (mid - a.0) / (a.1 - a.0).max(0.01));
                runs.push((i, mid, place, l[(start + x) / 2], x - start));
            }
            x = x.max(start + 1);
        }
    }
    let spread = |v: &mut Vec<f32>| {
        v.sort_by(f32::total_cmp);
        if v.len() < 8 { 9.0 } else { v[v.len() * 9 / 10] - v[v.len() / 10] }
    };
    let frames = lines.len().max(1) as f32;
    let mut left = runs;
    let mut out: Vec<(f32, Rgb, f32)> = vec![];
    for _ in 0..24 {
        // Once per frame is what makes a marker, so more than that doesn't count.
        let worth = |c: Rgb| {
            let (mut n, mut extra, mut last) = (0usize, 0usize, usize::MAX);
            for r in left.iter().filter(|r| apart(r.3, c) <= 12) {
                if r.0 == last { extra += 1 } else { n += 1 }
                last = r.0;
            }
            n.saturating_sub(extra)
        };
        let Some((n, c)) = left.iter().step_by(left.len() / 250 + 1).map(|r| (worth(r.3), r.3)).max_by_key(|m| m.0).filter(|m| m.0 >= 8) else { break };
        let m: Vec<_> = left.iter().filter(|r| apart(r.3, c) <= 12).copied().collect();
        left.retain(|r| apart(r.3, c) > 12);
        let Some(color) = middle_color(&m.iter().map(|r| r.3).collect::<Vec<_>>()) else { break };
        // Parts of the bar never leave their place in it; decorations never move at all.
        if spread(&mut m.iter().map(|r| r.1).collect()) < 0.05 || spread(&mut m.iter().filter(|r| r.2 > 0.0 && r.2 < 1.0).map(|r| r.2).collect()) < 0.08 {
            continue;
        }
        let steps: Vec<bool> = m.windows(2).filter(|q| times[q[1].0] - times[q[0].0] < 0.2)
            .map(|q| q[1].0 != q[0].0 && (q[1].1 - q[0].1).abs() < 0.02 + (times[q[1].0] - times[q[0].0]) * 1.2).collect();
        let steady = steps.iter().filter(|s| **s).count() as f32 / steps.len().max(4) as f32;
        let wide = m.iter().map(|r| r.4).sum::<usize>() as f32 / m.len() as f32;
        out.push(((n as f32 / frames).min(1.0) * steady, color, (wide * 1.9 / w as f32).clamp(0.02, 0.09)));
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.truncate(4);
    out
}

/// How well a rod's settings explain the recording.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fit {
    /// Shares of the reel with the bar, and with both the bar and the fish.
    pub bar: f32,
    pub both: f32,
    /// How well the found bar follows the mouse.
    pub obeys: f32,
    /// Share of the found fish that are in the bar or close to it.
    pub inside: f32,
    /// How often the fish moves on from where it was instead of jumping.
    pub steady: f32,
    /// The fish moves about in the bar. What doesn't is a part of the bar.
    pub free: bool,
    /// Share of the pictures without a reel in which it still sees one.
    pub wrong: f32,
    /// Share of the reel in which nothing else looks like the fish.
    pub alone: f32,
    /// How close the bar's width is to what the wiki says.
    pub near: f32,
}

impl Fit {
    fn good(&self) -> bool {
        self.both >= 0.55 && self.obeys >= 0.15 && self.steady >= 0.7 && self.alone >= 0.6 && self.free && self.wrong <= 0.1
    }
    fn worth(&self) -> f32 {
        if !self.free {
            return 0.0;
        }
        self.both * self.obeys.max(0.0).sqrt() * (0.6 + 0.4 * self.inside) * self.steady.powi(2) * self.alone.powi(2) * self.near * (1.0 - self.wrong).powi(3)
    }
}

/// Share of the strips with no more than one thing in the fish's color.
fn alone<'a>(strips: impl Iterator<Item = &'a Frame>, p: &Profile) -> f32 {
    let (mut one, mut all) = (0, 0);
    // A few of them say enough.
    for f in strips.step_by(3).filter(|f| f.w >= 20) {
        all += 1;
        one += (count_fish(f, p) <= 1) as usize;
    }
    one as f32 / all.max(1) as f32
}

pub fn fit(p: &Profile, reel: &[&Shot], rest: &[&Shot]) -> Fit {
    let look = |s: &&Shot| detect(&s.band, BAND, p);
    grade(&reel.iter().map(look).collect::<Vec<_>>(), &rest.iter().map(look).collect::<Vec<_>>(), reel)
}

fn grade(seen: &[Detection], calm: &[Detection], reel: &[&Shot]) -> Fit {
    let n = reel.len().max(1) as f32;
    let share = |f: &dyn Fn(&Detection) -> bool| seen.iter().filter(|d| f(d)).count() as f32 / n;
    let both: Vec<(f32, f32, f32)> = seen.iter().filter_map(|d| { let b = d.bar?; Some((b.0, b.1, d.fish?)) }).collect();
    let of = |k: usize, all: usize| k as f32 / all.max(1) as f32;
    let path: Vec<_> = reel.iter().zip(seen).map(|(s, d)| (s.t, d.bar.map(|b| (b.0 + b.1) / 2.0), s.held)).collect();
    let near = both.iter().filter(|(a, b, f)| *f > a - 0.03 && *f < b + 0.03).count();
    let moves: Vec<(f32, f32)> = reel.windows(2).zip(seen.windows(2)).filter(|(s, _)| s[1].t - s[0].t < 0.2)
        .filter_map(|(s, d)| Some((s[1].t - s[0].t, (d[1].fish? - d[0].fish?).abs()))).collect();
    let still = moves.iter().filter(|(dt, by)| *by < 0.02 + dt * 1.2).count();
    let mut places: Vec<f32> = both.iter().map(|(a, b, f)| (f - a) / (b - a).max(0.01)).filter(|p| (0.0..1.0).contains(p)).collect();
    places.sort_by(f32::total_cmp);
    // Nor does the fish go exactly where the bar goes.
    let pairs: Vec<(f32, f32)> = seen.windows(2).filter_map(|d| Some(((d[1].bar?.0 - d[0].bar?.0), (d[1].fish? - d[0].fish?)))).filter(|m| m.0.abs() > 0.004 && m.0.abs() < 0.1).collect();
    let tied = pairs.iter().filter(|m| (m.0 - m.1).abs() < m.0.abs() * 0.35).count() * 10 > pairs.len() * 6 && pairs.len() > 10;
    let free = !tied && (places.len() < 8 || places[places.len() * 9 / 10] - places[places.len() / 10] > 0.08);
    Fit {
        bar: share(&|d| d.bar.is_some()), both: share(&Detection::complete), obeys: obeys(&path), free,
        inside: of(near, both.len()), steady: of(still, moves.len()), alone: 1.0, near: 1.0, wrong: of(calm.iter().filter(|d| d.complete()).count(), calm.len()),
    }
}

/// The track from where the bar has been.
fn track_of(from: f32, to: f32) -> (f32, f32) {
    TRACKS.into_iter().filter(|t| from >= t.0 - 0.004 && to <= t.1 + 0.004).min_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0))).unwrap_or((from, to))
}

/// A bar that was found in one strip: how good it is, the rod so far, and where the bar was in each picture.
struct Bar {
    worth: f32,
    /// Share of the frames where it was found with a width that fits.
    share: f32,
    /// 1 if its width is what the wiki says, less if it isn't.
    near: f32,
    /// How many other rows see it too.
    rows: usize,
    rod: Profile,
    reel: Vec<Option<(f32, f32)>>,
    rest: Vec<Option<(f32, f32)>>,
}

impl Bar {
    /// Both ends are in the same place as this one's in most frames.
    fn same(&self, other: &Bar) -> bool {
        let real = |b: &Bar, v: f32| b.rod.track[0] + v * (b.rod.track[2] - b.rod.track[0]);
        let both: Vec<bool> = self.reel.iter().zip(&other.reel).filter_map(|(a, b)| {
            let (a, b) = ((*a)?, (*b)?);
            Some((real(self, a.0) - real(other, b.0)).abs() < 0.004 && (real(self, a.1) - real(other, b.1)).abs() < 0.004)
        }).collect();
        both.len() * 3 > self.reel.len() && both.iter().filter(|b| **b).count() * 10 > both.len() * 7
    }

    /// `small` sits in the same place inside this one all the time.
    fn around(&self, small: &Bar) -> bool {
        let real = |b: &Bar, v: f32| b.rod.track[0] + v * (b.rod.track[2] - b.rod.track[0]);
        let mut by: Vec<(f32, f32)> = self.reel.iter().zip(&small.reel).filter_map(|(a, b)| {
            let (a, b) = ((*a)?, (*b)?);
            Some((real(small, b.0) - real(self, a.0), real(self, a.1) - real(small, b.1)))
        }).collect();
        if by.len() * 2 < self.reel.len() {
            return false;
        }
        let mut spread = |left: bool| {
            by.sort_by(|a, b| if left { a.0.total_cmp(&b.0) } else { a.1.total_cmp(&b.1) });
            let at = |k: usize| if left { by[by.len() * k / 10].0 } else { by[by.len() * k / 10].1 };
            let m = at(5);
            (m, by.iter().filter(|v| ((if left { v.0 } else { v.1 }) - m).abs() < 0.005).count() as f32 / by.len() as f32)
        };
        let (l, r) = (spread(true), spread(false));
        l.1 > 0.6 && r.1 > 0.6 && l.0 > -0.004 && r.0 > -0.004 && l.0 + r.0 > 0.012
    }
}

fn lines_of(shots: &[&Shot], strip: Region) -> Option<Vec<Vec<Rgb>>> {
    shots.iter().map(|s| Some(line(&s.band.crop(BAND, strip)?))).collect()
}

/// The bar in one strip, learned from how it moves and then checked against the recording.
fn bars(row: (f32, f32), least: f32, reel: &[&Shot], rest: &[&Shot], hint: Option<f32>) -> Option<Bar> {
    let wide = lines_of(reel, [BAND[0], row.0, BAND[2], row.1])?;
    let w = wide.first()?.len();
    let all: Vec<Vec<[f32; 3]>> = wide.iter().map(|l| steps(l, reach(w))).collect();
    let n = reel.len();
    let plain = without_track(&wide);
    let seed = |from: usize, to: usize, grows: bool, plain: Option<&Vec<Vec<Rgb>>>| -> Option<(f32, Vec<Span>, usize)> {
        let mut t = pairs(&plain.unwrap_or(&wide)[from..to], &reel[from..to], (w / 220).max(2), least, grows)?;
        let lefts: Vec<Option<usize>> = t.at.iter().map(|a| a.map(|a| a.0)).collect();
        // Only if its width stays the same.
        let steady = t.at.iter().flatten().all(|a| a.1 - a.0 == t.width);
        if let Some((by, whole)) = outer(&all[from..to], &lefts, t.width, least * 0.7).filter(|_| steady) {
            t.at = lefts.iter().map(|a| a.map(|a| { let a = (a as i32 + by).clamp(0, w as i32 - whole as i32) as usize; (a, a + whole) })).collect();
            t.width = whole;
        }
        Some((t.worth, [vec![None; from], t.at, vec![None; n - to]].concat(), t.width))
    };
    let make = |(_, at, width): (f32, Vec<Span>, usize)| {
        let b = refine(row, w, at, width, reel, rest, hint)?;
        // Now that it's known where that was all the time, is there more that moves along with it?
        let px = |v: f32| ((b.rod.track[0] + v * (b.rod.track[2] - b.rod.track[0]) - BAND[0]) / (BAND[2] - BAND[0]) * w as f32).round();
        let now: Vec<Option<(f32, f32)>> = b.reel.iter().map(|s| s.map(|s| (px(s.0), px(s.1)))).collect();
        let wide = middle(&mut now.iter().flatten().map(|s| s.1 - s.0).collect::<Vec<_>>())?;
        let lefts: Vec<Option<usize>> = now.iter().map(|s| s.filter(|s| (s.1 - s.0 - wide).abs() < 4.0).map(|s| s.0.max(0.0) as usize)).collect();
        let more = [6.0, 15.0].into_iter().filter_map(|least| {
            let (by, whole) = outer(&all, &lefts, wide as usize, least)?;
            if by > 2 || (whole as f32) < wide * 1.08 { return None; }
            let at = lefts.iter().map(|a| a.map(|a| { let a = (a as i32 + by).clamp(0, w as i32 - whole as i32) as usize; (a, a + whole) })).collect();
            refine(row, w, at, whole, reel, rest, hint)
        }).max_by(|a, b| a.worth.total_cmp(&b.worth));
        Some(match more { Some(m) if m.worth > b.worth * 0.6 => m, _ => b })
    };
    let better = |a: Option<Bar>, b: Option<Bar>| match (a, b) { (Some(a), Some(b)) => Some(if b.worth > a.worth * 1.04 { b } else { a }), (a, b) => a.or(b) };
    let whole = better(seed(0, n, false, None).and_then(make), plain.as_ref().and_then(|p| seed(0, n, false, Some(p))).and_then(make));
    if whole.as_ref().is_some_and(|b| b.worth > 0.6) || n < 70 {
        return whole;
    }
    // A bar that grows or shrinks only keeps its width for a moment, so look at a moment.
    let part = 40;
    let mut moments: Vec<_> = (0..6).filter_map(|i| { let from = (n - part) * i / 5; seed(from, from + part, true, plain.as_ref()) }).collect();
    moments.sort_by(|a, b| b.0.total_cmp(&a.0));
    moments.truncate(2);
    // The plain explanation wins unless the other one is clearly better.
    moments.into_iter().filter_map(make).max_by(|a, b| a.worth.total_cmp(&b.worth)).filter(|m| whole.as_ref().is_none_or(|w| m.worth > w.worth * 1.08)).or(whole)
}

/// The same lines with only what isn't the track itself, if the track is solid. Drawings on it
/// and a color like the bar's don't matter then.
fn without_track(lines: &[Vec<Rgb>]) -> Option<Vec<Vec<Rgb>>> {
    let (w, n) = (lines.first()?.len(), lines.len());
    // The color each place has most of the time, from a few of the frames.
    let some: Vec<&Vec<Rgb>> = lines.iter().step_by((n / 40).max(1)).collect();
    let usual: Vec<(Rgb, usize)> = (0..w).map(|x| {
        some.iter().map(|l| (l[x], some.iter().filter(|q| apart(q[x], l[x]) <= 6).count())).max_by_key(|c| c.1).unwrap_or_default()
    }).collect();
    let solid = usual.iter().filter(|u| u.1 * 100 >= some.len() * 42).count();
    (solid * 100 >= w * 60).then(|| lines.iter().map(|l| l.iter().zip(&usual).map(|(&c, u)| {
        if apart(c, u.0) <= 7 { [0; 3] } else { std::array::from_fn(|i| c[i].abs_diff(u.0[i]).saturating_mul(2)) }
    }).collect()).collect())
}

/// From a first idea of where the bar was to everything about it. `w` is the width of `BAND` in pixels.
fn refine(row: (f32, f32), w: usize, at: Vec<Span>, width: usize, reel: &[&Shot], rest: &[&Shot], hint: Option<f32>) -> Option<Bar> {
    let (mut lefts, mut rights): (Vec<usize>, Vec<usize>) = at.iter().flatten().copied().unzip();
    lefts.sort_unstable();
    rights.sort_unstable();
    if lefts.len() < 8 {
        return None;
    }
    let real = |x: usize| BAND[0] + x as f32 / w as f32 * (BAND[2] - BAND[0]);
    let (x0, x1) = track_of(real(lefts[lefts.len() / 25]), real(rights[rights.len() - 1 - rights.len() / 25]));
    let track = [x0, row.0, x1, row.1];
    // From here on only the track itself counts.
    let (lines, calm) = (lines_of(reel, track)?, lines_of(rest, track)?);
    let w = lines.first()?.len();
    let all: Vec<Vec<[f32; 3]>> = lines.iter().map(|l| steps(l, reach(w))).collect();
    let scale = w as f32 / (x1 - x0);
    let width = ((real(width) - BAND[0]) * scale).round() as usize;
    let place = |x: usize| (((real(x) - x0) * scale).round().max(0.0) as usize).min(w);
    let mut at: Vec<Span> = at.iter().map(|a| a.map(|a| (place(a.0), place(a.1)))).collect();
    let mut shape = shape_of(&lines, &all, &at, width, false)?;
    for turn in 0..2 {
        // Where the bar wasn't recognised it was between where it was before and after,
        // in a state that hasn't been learned yet.
        at = lines.iter().zip(&all).map(|(l, s)| find_shape(l, s, &shape).filter(|f| (f.1 - f.0).abs_diff(width) <= width / 20 + 2 || f.2 > 0.78).map(|f| (f.0, f.1))).collect();
        // A width that's only there for one frame is a mistake.
        let sizes: Vec<Option<f32>> = (0..at.len()).map(|i| usual(&at, i)).collect();
        at.iter_mut().zip(&sizes).for_each(|(a, u)| if let (Some(s), Some(u)) = (*a, u) { if ((s.1 - s.0) as f32 - u).abs() > w as f32 * 0.03 { *a = None; } });
        let known: Vec<usize> = (0..at.len()).filter(|&i| at[i].is_some()).collect();
        for k in known.windows(2) {
            let (i, j) = (k[0], k[1]);
            let (p, q) = (at[i]?, at[j]?);
            let (a, b) = (p.0 as f32, q.0 as f32);
            if j - i > 1 && reel[j].t - reel[i].t < 0.6 && (a - b).abs() < w as f32 * 0.25 {
                for m in i + 1..j {
                    let u = (reel[m].t - reel[i].t) / (reel[j].t - reel[i].t);
                    let guess = (a + (b - a) * u).round() as usize;
                    let wide = ((p.1 - p.0) as f32 * (1.0 - u) + (q.1 - q.0) as f32 * u).round() as usize;
                    // The edges say exactly where.
                    let strong = |x: usize| all[m].get(x).map_or(0.0, |v| v.iter().map(|c| c.abs()).sum::<f32>());
                    at[m] = (guess.saturating_sub(w / 40)..=(guess + w / 40).min(w.saturating_sub(wide))).max_by(|&p, &q| (strong(p).min(60.0) + strong(p + wide).min(60.0)).total_cmp(&(strong(q).min(60.0) + strong(q + wide).min(60.0)))).map(|a| (a, a + wide));
                }
            }
        }
        // For longer it can be in its other state, so follow two edges that are as far apart
        // from one place where it's known to the next.
        if known.len() >= 8 && known.len() < at.len() {
            let wide = |i: usize| -> usize {
                let near = known.iter().min_by_key(|k| k.abs_diff(i)).expect("there are some");
                at[*near].map_or(width, |s| s.1 - s.0)
            };
            let wides: Vec<usize> = (0..at.len()).map(wide).collect();
            let options: Vec<Vec<usize>> = (0..at.len()).map(|i| {
                if let Some(s) = at[i] { return vec![s.0]; }
                let size: Vec<f32> = all[i].iter().map(|v| v.iter().fold(0.0, |a: f32, b| a.max(b.abs()))).collect();
                let edges: Vec<usize> = (1..w).filter(|&x| size[x] >= 5.0 && size[x] >= size[x - 1] && size[x] > size[x + 1]).collect();
                let mut out: Vec<usize> = edges.iter().copied().filter(|&a| edges.iter().any(|&b| b.abs_diff(a + wides[i]) <= 2)).collect();
                // One end can be against the end of the track.
                if edges.iter().any(|&b| b.abs_diff(wides[i]) <= 2) { out.push(0); }
                if edges.iter().any(|&a| (a + wides[i]).abs_diff(w) <= 2) { out.push(w.saturating_sub(wides[i])); }
                out
            }).collect();
            at = smooth(&options, w).into_iter().zip(&wides).map(|(a, &wide)| a.map(|a| (a, a + wide)).filter(|s| s.1 <= w)).collect();
        }
        shape = shape_of(&lines, &all, &at, width, turn == 1)?;
    }
    // A look that's really the bar plus some track makes it jump about, and then it's better without.
    let times: Vec<(f32, f32)> = reel.iter().map(|s| (s.t, s.held)).collect();
    let quality = |shape: &Shape| {
        let found: Vec<_> = lines.iter().zip(&all).map(|(l, s)| find_shape(l, s, shape)).collect();
        let path: Vec<_> = times.iter().zip(&found).map(|(s, f)| (s.0, f.map(|f| (f.0 + f.1) as f32 / 2.0 / w as f32), s.1)).collect();
        (found.iter().flatten().count(), found.iter().flatten().map(|f| f.2.min(1.0)).sum::<f32>() / found.len() as f32 * obeys(&path).max(0.0).sqrt())
    };
    while shape.looks.len() > 1 {
        let now = quality(&shape);
        let less = (0..shape.looks.len()).map(|i| {
            let mut s = shape.clone();
            s.looks.remove(i);
            (quality(&s), s)
        }).max_by(|a, b| a.0.1.total_cmp(&b.0.1));
        match less {
            Some((q, s)) if q.1 > now.1 * 1.06 && q.0 * 100 >= now.0 * 60 => shape = s,
            _ => break,
        }
    }
    let find = |l: &Vec<Rgb>| find_shape(l, &steps(l, reach(w)), &shape);
    let found: Vec<_> = lines.iter().map(find).collect();
    let share = |f: &(usize, usize, f32)| (f.0 as f32 / w as f32, f.1 as f32 / w as f32);
    let spans: Vec<Span> = found.iter().map(|f| f.map(|f| (f.0, f.1))).collect();
    let (seen, calm): (Vec<_>, Vec<_>) = (found.iter().map(|f| f.as_ref().map(share)).collect(), calm.iter().map(|l| find(l).as_ref().map(share)).collect());
    let path: Vec<_> = reel.iter().zip(&seen).map(|(s, b)| (s.t, b.map(|b: (f32, f32)| (b.0 + b.1) / 2.0), s.held)).collect();
    let right = (0..spans.len()).filter(|&i| spans[i].zip(usual(&spans, i)).is_some_and(|(s, u)| ((s.1 - s.0) as f32 - u).abs() < w as f32 * 0.03)).count() as f32 / reel.len() as f32;
    let wrong = calm.iter().flatten().count() as f32 / calm.len().max(1) as f32;
    // The bar always looks like one of its looks, and a piece of it with some track doesn't.
    let like = found.iter().flatten().map(|f| f.2.min(1.0)).sum::<f32>() / found.iter().flatten().count().max(1) as f32;
    // Both ends move smoothly. What only looks like the bar jumps about.
    let even = |f: &dyn Fn((f32, f32)) -> f32| {
        let off: Vec<f32> = seen.windows(3).filter_map(|q| Some((f(q[1]?) - (f(q[0]?) + f(q[2]?)) / 2.0).abs())).collect();
        off.iter().filter(|v| **v < 0.012).count() as f32 / off.len().max(1) as f32
    };
    let smooth = even(&|b| b.0).min(even(&|b| b.1));
    // And there's an edge at both ends nearly all the time, not just now and then.
    let clear = {
        let (mut yes, mut all_of) = (0, 0);
        for (i, f) in found.iter().enumerate() {
            let Some((a, b, _)) = *f else { continue };
            for x in [a, b] {
                if x <= reach(w) + 1 || x + reach(w) + 1 >= w { continue }
                all_of += 1;
                yes += all[i][x].iter().any(|v| v.abs() >= 4.0) as usize;
            }
        }
        yes as f32 / all_of.max(1) as f32
    };
    // The wiki says how much control the rod has, and so how wide its bar is. Enchants change it a little.
    let real = (x1 - x0) / (TRACKS[0].1 - TRACKS[0].0);
    let near = hint.map_or(1.0, |h| 1.0 - ((shape.width - h).abs().min((shape.width * real - h).abs()) - 0.04).clamp(0.0, 0.15) * 3.0);
    let rod = Profile { track, bar_track: Some(track), made: 3, bar_colors: shape.looks.iter().max_by_key(|k| {
        // The one to show: the most colorful.
        k.colors.iter().map(|c| (c.iter().max().unwrap_or(&0) - c.iter().min().unwrap_or(&0)) as u32 + c.iter().map(|&v| v as u32).sum::<u32>() / 6).sum::<u32>()
    })?.colors.iter().step_by(3).copied().collect(), shape: Some(shape), ..Profile::default() };
    Some(Bar { worth: right * obeys(&path).max(0.0).sqrt() * (1.0 - wrong * 0.5) * like * smooth * (0.4 + 0.6 * clear) * near, share: right, near, rows: 0, rod, reel: seen, rest: calm })
}

/// The bar's usual width around one frame.
fn usual(at: &[Span], i: usize) -> Option<f32> {
    middle(&mut at[i.saturating_sub(4)..(i + 5).min(at.len())].iter().flatten().map(|s| (s.1 - s.0) as f32).collect::<Vec<_>>())
}

/// A bar of one color at a time, if that explains the whole reel: whatever isn't track.
fn block(reel: &[&Shot], rest: &[&Shot], hint: Option<f32>) -> Option<Bar> {
    let (x0, x1) = TRACKS[0];
    ROWS.iter().filter_map(|row| {
        let track = [x0, row.0, x1, row.1];
        let (lines, calm) = (lines_of(reel, track)?, lines_of(rest, track)?);
        let w = lines.first()?.len() as f32;
        // What the track itself looks like, from when it's on both sides of the bar.
        let first: Vec<_> = lines.iter().map(|l| crate::block::find(l, None)).collect();
        let sides: Vec<Rgb> = first.iter().flatten().filter(|b| b.at.0 > 0 && (b.at.1 as f32) < w).map(|b| b.ground).collect();
        if sides.len() < 12 { return None; }
        let ground = middle_color(&sides)?;
        let found: Vec<_> = lines.iter().map(|l| crate::block::find(l, Some(ground))).collect();
        let share = |b: &crate::block::Block| (b.at.0 as f32 / w, b.at.1 as f32 / w);
        let seen: Vec<Option<(f32, f32)>> = found.iter().map(|b| b.as_ref().map(share)).collect();
        let calm: Vec<Option<(f32, f32)>> = calm.iter().map(|l| crate::block::find(l, Some(ground)).as_ref().map(share)).collect();
        let n = seen.iter().flatten().count() as f32 / seen.len() as f32;
        let path: Vec<_> = reel.iter().zip(&seen).map(|(s, b)| (s.t, b.map(|b| (b.0 + b.1) / 2.0), s.held)).collect();
        let follows = obeys(&path);
        let even = |f: &dyn Fn((f32, f32)) -> f32| {
            let off: Vec<f32> = seen.windows(3).filter_map(|q| Some((f(q[1]?) - (f(q[0]?) + f(q[2]?)) / 2.0).abs())).collect();
            off.iter().filter(|v| **v < 0.012).count() as f32 / off.len().max(1) as f32
        };
        let smooth = even(&|b| b.0).min(even(&|b| b.1));
        let wrong = calm.iter().flatten().count() as f32 / calm.len().max(1) as f32;
        if std::env::var_os("STARLIGHT_LOOK").is_some() { println!("block {row:?} ground {ground:?} found {n:.2} obeys {follows:.2} smooth {smooth:.2} wrong {wrong:.2}"); }
        if n < 0.85 || follows < 0.3 || smooth < 0.85 || wrong > 0.35 { return None; }
        let mut colors: Vec<Rgb> = vec![];
        for b in found.iter().flatten() {
            if colors.len() < 8 && colors.iter().all(|c| apart(*c, b.color) > 24) { colors.push(b.color); }
        }
        let rod = Profile { track, bar_track: Some(track), made: 3, bar_colors: colors, block: Some(ground), ..Profile::default() };
        Some(Bar { worth: n * follows.sqrt() * smooth * (1.0 - wrong * 0.5), share: n, near: 1.0, rows: 2, rod, reel: seen, rest: calm })
    }).max_by(|a, b| a.worth.total_cmp(&b.worth)).filter(|_| hint.is_none_or(|h| h < 0.88))
}

/// The best rod the recording supports, made from nothing but the recording.
fn measure(reel: &[&Shot], rest: &[&Shot], hint: Option<f32>) -> Option<(Fit, Profile)> {
    let simple = block(reel, rest, hint);
    // A gradient can look like one color while it's dim, so this has to explain nearly everything.
    let (sure, maybe) = match simple { Some(b) if b.share >= 0.95 => (Some(b), None), b => (None, b) };
    let mut found: Vec<Bar> = if let Some(b) = sure { vec![b] } else { std::thread::scope(|s| {
        let jobs: Vec<_> = ROWS.iter().flat_map(|&row| [(row, 22.0), (row, 7.0)])
            .map(|(row, least)| s.spawn(move || bars(row, least, reel, rest, hint))).collect();
        jobs.into_iter().filter_map(|j| j.join().ok()).flatten().chain(maybe).collect()
    }) };
    // A bar is as high as the track, so other rows see it in the same place. A step inside
    // a gradient, or scenery behind a see-through track, is rarely in all of them.
    let rows: Vec<usize> = found.iter().map(|b| {
        ROWS.iter().filter(|r| r.0 != b.rod.track[1] && found.iter().any(|o| o.rod.track[1] == r.0 && b.same(o))).count()
    }).collect();
    for (b, n) in found.iter_mut().zip(rows).filter(|(b, _)| b.rod.block.is_none()) {
        b.worth *= 1.0 + 0.4 * n as f32;
        b.rows = n;
    }
    found.sort_by(|a, b| b.worth.total_cmp(&a.worth));
    if std::env::var_os("STARLIGHT_LOOK").is_some() {
        for b in &found { println!("bar worth {:.3} share {:.2} near {:.2} {:?} around {} width {:?} looks {:?}", b.worth, b.share, b.near, b.rod.track, b.around(&found[0]), b.rod.shape.as_ref().map(|s| s.width), b.rod.shape.as_ref().map(|s| s.looks.iter().map(|k| (k.colors[2], k.colors[16], k.colors[29], k.left, k.right)).collect::<Vec<_>>())); }
    }
    // What moves with the bar may be a part of it, like its arrows. The whole bar has it inside.
    let whole = (1..found.len()).filter(|&i| found[i].worth > found[0].worth * 0.45 && found[i].around(&found[0])).max_by(|&a, &b| found[a].worth.total_cmp(&found[b].worth));
    if let Some(i) = whole {
        let b = found.remove(i);
        found.insert(0, b);
        found.truncate(1);
    }
    found.truncate(2);
    if found.len() == 2 && (found[1].worth < found[0].worth * 0.6 || (found[0].rows == 2 && found[1].rows == 0)) {
        found.truncate(1);
    }
    let times: Vec<f32> = reel.iter().map(|s| s.t).collect();
    let times = &times;
    let most = found.iter().map(|b| b.worth).fold(0.001, f32::max);
    let all: Vec<(Fit, Profile)> = std::thread::scope(|s| {
        let jobs: Vec<_> = found.iter().flat_map(|b| FISH.map(|row| (b, row))).map(|(b, row)| s.spawn(move || {
            let track = [b.rod.track[0], row.0, b.rod.track[2], row.1];
            let cut = |shots: &[&Shot]| shots.iter().map(|s| s.band.crop(BAND, track).unwrap_or_default()).collect::<Vec<Frame>>();
            let (strips, calm) = (cut(reel), cut(rest));
            let lines: Vec<Vec<Rgb>> = strips.iter().map(line).collect();
            let mut fish = markers(&lines, times, &b.reel);
            // The marker most rods have.
            fish.push((0.0, [67, 75, 91], 0.05));
            let mut out: Vec<(Fit, Profile)> = vec![];
            for (_, color, wide) in fish {
                for tolerance in [8, 15] {
                    let p = Profile { fish_track: Some(track), fish_colors: vec![color], fish_max_width: wide, fish_tolerance: tolerance, fish_rows: if row.1 < 0.82 { 0.35 } else { 0.5 }, ..b.rod.clone() };
                    let see = |f: &[Frame], bar: &[Option<(f32, f32)>]| f.iter().zip(bar).map(|(f, &bar)| Detection { bar, fish: if f.w < 20 { None } else { find_fish(f, &p) } }).collect::<Vec<_>>();
                    out.push((Fit { alone: alone(strips.iter(), &p), near: b.near * (b.worth / most).sqrt(), ..grade(&see(&strips, &b.reel), &see(&calm, &b.rest), reel) }, p));
                }
            }
            out.sort_by(|a, b| b.0.worth().total_cmp(&a.0.worth()));
            // Some lines change color when they leave the bar.
            let first = out[0].clone();
            for (_, q) in out.clone().iter().skip(1).filter(|q| apart(q.1.fish_colors[0], first.1.fish_colors[0]) > 14).take(4) {
                let p = Profile { fish_colors: vec![first.1.fish_colors[0], q.fish_colors[0]], fish_max_width: first.1.fish_max_width.max(q.fish_max_width), ..first.1.clone() };
                let see = |f: &[Frame], bar: &[Option<(f32, f32)>]| f.iter().zip(bar).map(|(f, &bar)| Detection { bar, fish: if f.w < 20 { None } else { find_fish(f, &p) } }).collect::<Vec<_>>();
                let f = Fit { alone: alone(strips.iter(), &p), near: b.near * (b.worth / most).sqrt(), ..grade(&see(&strips, &b.reel), &see(&calm, &b.rest), reel) };
                if f.worth() > first.0.worth() * 1.05 {
                    out.push((f, p));
                }
            }
            out
        })).collect();
        jobs.into_iter().filter_map(|j| j.join().ok()).flatten().collect()
    });
    all.into_iter().max_by(|a, b| a.0.worth().total_cmp(&b.0.worth()))
}

pub fn learn(r: &Recording, auto: &Auto, name: &str) -> Result<Learned, String> {
    learn_as(r, auto, name, None)
}

/// `hint` is how wide the wiki says the bar is, as a share of the track.
pub fn learn_as(r: &Recording, auto: &Auto, name: &str, hint: Option<f32>) -> Result<Learned, String> {
    let known = r.shots.iter().any(|s| s.reeling.is_some());
    let mut reel: Vec<&Shot> = r.shots.iter().filter(|s| s.reeling.unwrap_or(true)).collect();
    let rest: Vec<&Shot> = r.shots.iter().filter(|s| s.reeling == Some(false)).collect();
    if reel.len() < 40 {
        return Err(if known { "I didn't see you reel.".into() } else { "That was too short. Reel in one whole fish.".into() });
    }
    // Plenty is plenty, and this keeps it quick.
    if reel.len() > 700 {
        reel.drain(..reel.len() - 700);
    }
    let made = measure(&reel, &rest, hint);
    if std::env::var_os("STARLIGHT_LOOK").is_some() {
        if let Some((f, p)) = &made { println!("best: {f:?} worth {} {:?} width {:?} looks {} bar {:?} fish {:?} {:?} {}", f.worth(), p.track, p.shape.as_ref().map(|s| s.width), p.shape.as_ref().map_or(0, |s| s.looks.len()), p.bar_colors, p.fish_track, p.fish_colors, p.fish_tolerance); }
    }
    // A rod that's drawn like one of ours also plays like it.
    let mut votes = vec![0; auto.rods.len()];
    reel.iter().filter_map(|s| s.look).for_each(|i| votes[i] += 1);
    let checked = reel.iter().filter(|s| s.checked).count();
    let like = (0..votes.len()).max_by_key(|&i| votes[i]).filter(|&i| votes[i] * 10 >= checked * 6 && votes[i] >= 8).map(|i| auto.rods[i].clone());
    let mut notes = vec![];
    let (f, mut rod) = match (like, made) {
        (Some(p), made) => {
            let f = fit(&p, &reel, &rest);
            // Rods with their own mechanics can't be judged by the plain bar.
            let special = p.reel_style != crate::profile::ReelStyle::Standard;
            match made {
                // One that's found in any color still works when this one's color changes.
                Some((m, q)) if !special && m.good() && (m.worth() > f.worth() * 1.15 || (q.block.is_some() && p.bar_colors == [[255; 3]])) => (m, q),
                _ => {
                    notes.push(format!("Its reel looks like {}, so it plays the same way.", p.name));
                    (Fit { both: f.both.max(0.6), ..f }, p)
                }
            }
        }
        (None, Some((f, p))) if f.good() => (f, p),
        (None, Some((f, _))) if f.obeys < 0.15 || f.bar < 0.5 => return Err("I couldn't find a bar that follows your mouse.".into()),
        (None, Some(_)) => return Err("I found the bar, but not the fish marker.".into()),
        (None, None) => return Err("I couldn't find a bar that follows your mouse.".into()),
    };
    rod.name = name.into();
    rod.accent = rod.bar_colors.iter().copied().max_by_key(|c| c.iter().max().unwrap_or(&0) - c.iter().min().unwrap_or(&0)).unwrap_or(rod.accent);
    let times: Vec<f32> = reel.iter().map(|s| s.t).collect();
    // The first moments still have the last shake clicks in them.
    let reeling = |t: f32| times.iter().any(|q| (q - t).abs() < 0.15) && times.iter().any(|q| (t - q - 0.6).abs() < 0.15);
    extras(r, &reeling, &mut rod, &mut notes);
    Ok(Learned { rod, notes, sure: f.both })
}

/// Share of a place that has each coarse color, and the small frame's pixels in it.
fn shares(s: &Shot, place: Region) -> Option<(Vec<f32>, Frame)> {
    let f = s.small.as_ref()?.crop([0.0, 0.0, 1.0, 1.0], place)?;
    let mut n = vec![0f32; 512];
    for y in 0..f.h {
        for x in 0..f.w {
            n[coarse(f.rgb(x, y))] += 1.0;
        }
    }
    let all = (f.w * f.h) as f32;
    n.iter_mut().for_each(|v| *v /= all);
    Some((n, f))
}

fn coarse(c: Rgb) -> usize {
    (c[0] as usize >> 5) << 6 | (c[1] as usize >> 5) << 3 | c[2] as usize >> 5
}

/// Other keys pressed while reeling, each tied to the color that shows up just before.
fn extras(r: &Recording, reeling: &dyn Fn(f32) -> bool, rod: &mut Profile, notes: &mut Vec<String>) {
    let shots: Vec<&Shot> = r.shots.iter().filter(|s| reeling(s.t)).collect();
    // Reeling is clicking too, so only clicks away from where the cursor rests count.
    let home = (
        middle(&mut r.presses.iter().filter(|p| p.key == "CLICK").map(|p| p.at.0).collect::<Vec<_>>()).unwrap_or(0.5),
        middle(&mut r.presses.iter().filter(|p| p.key == "CLICK").map(|p| p.at.1).collect::<Vec<_>>()).unwrap_or(0.5),
    );
    let presses: Vec<&Press> = r.presses.iter().filter(|p| reeling(p.t))
        .filter(|p| p.key != "CLICK" || (p.at.0 - home.0).hypot(p.at.1 - home.1) > 0.06).collect();
    let mut keys: Vec<&str> = presses.iter().map(|p| p.key.as_str()).collect();
    keys.sort_unstable();
    keys.dedup();
    for key in keys {
        let times: Vec<f32> = presses.iter().filter(|p| p.key == key).map(|p| p.t).collect();
        let what = if key == "CLICK" { "clicked something".to_string() } else { format!("pressed {key}") };
        if times.len() < 2 && key == "CLICK" {
            continue;
        }
        if times.len() < 2 {
            notes.push(format!("You {what} once. Do it at least twice in a recording if the rod needs it."));
            continue;
        }
        let quiet = |t: f32| times.iter().all(|p| t < p - 1.2 || t > p + 1.0);
        let mut best: Option<(f32, Extra)> = None;
        for (place, region) in PLACES.iter().filter(|p| p.0 != "on_bar") {
            let series: Vec<(f32, Vec<f32>, Frame)> = shots.iter().filter_map(|s| shares(s, *region).map(|(n, f)| (s.t, n, f))).collect();
            for c in 0..512 {
                let mut calm: Vec<f32> = series.iter().filter(|s| quiet(s.0)).map(|s| s.1[c]).collect();
                if calm.len() < 8 {
                    continue;
                }
                calm.sort_by(f32::total_cmp);
                let usual = calm[calm.len() * 95 / 100];
                let mut shown: Vec<f32> = times.iter().map(|p| {
                    series.iter().filter(|s| s.0 > p - 1.0 && s.0 < p + 0.1).map(|s| s.1[c]).fold(0.0, f32::max)
                }).collect();
                shown.sort_by(f32::total_cmp);
                // Nearly every press must have had it.
                let low = shown[shown.len() / 5];
                let score = (low - usual) / (usual + 0.002) * if *place == "anywhere" { 0.5 } else { 1.0 };
                if low < usual * 3.0 + 0.0015 || best.as_ref().is_some_and(|b| b.0 >= score) {
                    continue;
                }
                let brightest = series.iter().filter(|s| !quiet(s.0)).max_by(|a, b| a.1[c].total_cmp(&b.1[c]));
                let Some((_, _, f)) = brightest else { continue };
                let pixels: Vec<Rgb> = (0..f.w * f.h).map(|i| f.rgb(i % f.w, i / f.w)).filter(|&q| coarse(q) == c).collect();
                let Some(color) = middle_color(&pixels) else { continue };
                if key == "CLICK" {
                    // What was clicked has to be under the cursor.
                    let on = presses.iter().filter(|p| p.key == key).filter(|p| {
                        let near = series.iter().filter(|s| s.0 <= p.t + 0.05).max_by(|a, b| a.0.total_cmp(&b.0));
                        near.is_some_and(|(_, _, f)| {
                            let (x, y) = ((p.at.0 - region[0]) / (region[2] - region[0]) * f.w as f32, (p.at.1 - region[1]) / (region[3] - region[1]) * f.h as f32);
                            (0..f.w * f.h).any(|i| coarse(f.rgb(i % f.w, i / f.w)) == c && ((i % f.w) as f32 - x).hypot((i / f.w) as f32 - y) < 7.0)
                        })
                    }).count();
                    if on * 10 < times.len() * 8 {
                        continue;
                    }
                }
                best = Some((score, Extra {
                    name: "What you reacted to".into(), watch: *region, colors: vec![color], tolerance: 18,
                    share: (low * 0.4).max(usual * 1.5).max(0.0008),
                    act: if key == "CLICK" { Act::Click } else { Act::Press(key.into()) }, ..Extra::default()
                }));
            }
        }
        match best {
            Some((_, e)) => rod.extras.push(e),
            None if key == "CLICK" => {}
            None => notes.push(format!("You {what} {} times, but I couldn't tell what for.", times.len())),
        }
    }
}

/// Whether a picture of the reel agrees with what the rod's macro sees in it: the bar has to end
/// where something in the picture ends, whatever its colors are. None if this can't be told.
pub fn agrees(f: &Frame, have: Region, rod: &Profile) -> (Detection, Option<bool>) {
    let d = detect(f, have, rod);
    let (Some((l, r)), Some(_)) = (d.bar, d.fish) else { return (d, Some(false)) };
    let Some(s) = f.crop(have, rod.bar_track.unwrap_or(rod.track)).filter(|s| s.w >= 60 && s.h >= 4) else { return (d, None) };
    let line: Vec<[f32; 3]> = (0..s.w).map(|x| {
        let rows = s.h / 4..(s.h * 3 / 4).max(s.h / 4 + 1);
        let n = rows.len() as f32;
        rows.map(|y| s.rgb(x, y)).fold([0.0; 3], |a, c| std::array::from_fn(|i| a[i] + c[i] as f32 / n))
    }).collect();
    let gap = (s.w / 250).max(2);
    let jump = |x: usize| if x < gap || x + gap >= s.w { 0.0 } else { (0..3).map(|i| (line[x + gap][i] - line[x - gap][i]).abs()).fold(0.0, f32::max) };
    let mut all: Vec<f32> = (0..s.w).map(jump).collect();
    all.sort_by(f32::total_cmp);
    let usual = all[all.len() / 2];
    let ends = |v: f32| {
        let (x, near) = ((v * s.w as f32) as usize, (s.w / 80).max(3));
        (x.saturating_sub(near)..=(x + near).min(s.w - 1)).map(jump).fold(0.0, f32::max) > (usual * 1.5).max(8.0)
    };
    (d, Some((l < 0.015 || ends(l)) && (r > 0.985 || ends(r))))
}

/// Where to keep the last recording, to look into a rod that came out wrong. Only if the
/// person made a `recordings` folder beside the program; otherwise it's thrown away.
pub fn keep_at() -> Option<std::path::PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.join("recordings");
    dir.is_dir().then(|| dir.join("last.bin"))
}

type Head = (f32, [usize; 2], Option<[usize; 2]>, Option<usize>, bool, f32, Option<bool>);

impl Recording {
    pub fn save(&self, to: &std::path::Path) -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::io::BufWriter::new(std::fs::File::create(to)?);
        let heads: Vec<Head> = self.shots.iter().map(|s| (s.t, [s.band.w, s.band.h], s.small.as_ref().map(|q| [q.w, q.h]), s.look, s.checked, s.held, s.reeling)).collect();
        let presses: Vec<(f32, &str, (f32, f32))> = self.presses.iter().map(|p| (p.t, p.key.as_str(), p.at)).collect();
        let text = serde_json::to_vec(&(heads, presses, &self.name))?;
        f.write_all(&(text.len() as u64).to_le_bytes())?;
        f.write_all(&text)?;
        for s in &self.shots {
            f.write_all(&s.band.data)?;
            if let Some(q) = &s.small { f.write_all(&q.data)?; }
        }
        f.flush()
    }

    pub fn load(from: &std::path::Path) -> std::io::Result<Self> {
        let all = std::fs::read(from)?;
        let short = || std::io::Error::other("cut short");
        let n = u64::from_le_bytes(all.get(..8).ok_or_else(short)?.try_into().expect("8 bytes")) as usize;
        let (heads, presses, name): (Vec<Head>, Vec<(f32, String, (f32, f32))>, Option<String>) = serde_json::from_slice(all.get(8..8 + n).ok_or_else(short)?)?;
        let mut at = 8 + n;
        let mut take = |[w, h]: [usize; 2]| -> std::io::Result<Frame> {
            let data = all.get(at..at + w * h * 4).ok_or_else(short)?.to_vec();
            at += w * h * 4;
            Ok(Frame { w, h, data })
        };
        let mut shots = vec![];
        for (t, band, small, look, checked, held, reeling) in heads {
            shots.push(Shot { t, band: take(band)?, small: small.map(&mut take).transpose()?, look, checked, held, reeling });
        }
        Ok(Recording { shots, presses: presses.into_iter().map(|(t, key, at)| Press { t, key, at }).collect(), pictures: vec![], name })
    }
}
