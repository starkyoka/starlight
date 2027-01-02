use crate::profile::{BarMode, Ends, Profile, Shape, Region, Rgb};

/// BGRA pixels, top row first.
#[derive(Clone, Default)]
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

impl Frame {
    pub fn rgb(&self, x: usize, y: usize) -> Rgb {
        let i = (y * self.w + x) * 4;
        [self.data[i + 2], self.data[i + 1], self.data[i]]
    }

    /// A copy at most `w` pixels wide. Takes whole pixels, so colors stay exact.
    pub fn sized(&self, w: usize) -> Frame {
        if self.w <= w || w == 0 {
            return self.clone();
        }
        let h = (self.h * w / self.w).max(1);
        let mut data = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let i = (y * self.h / h * self.w + x * self.w / w) * 4;
                data.extend_from_slice(&self.data[i..i + 4]);
            }
        }
        Frame { w, h, data }
    }

    /// Cuts out `want`, where this frame itself covers `have` of the window.
    pub fn crop(&self, have: Region, want: Region) -> Option<Frame> {
        let px = |v: f32, lo: f32, hi: f32, n: usize| {
            (((v - lo) / (hi - lo)).clamp(0.0, 1.0) * n as f32).round() as usize
        };
        let (x0, x1) = (px(want[0], have[0], have[2], self.w), px(want[2], have[0], have[2], self.w));
        let (y0, y1) = (px(want[1], have[1], have[3], self.h), px(want[3], have[1], have[3], self.h));
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let mut data = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
        for y in y0..y1 {
            data.extend_from_slice(&self.data[(y * self.w + x0) * 4..(y * self.w + x1) * 4]);
        }
        Some(Frame { w: x1 - x0, h: y1 - y0, data })
    }
}

/// Positions are fractions of the track width.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Detection {
    pub bar: Option<(f32, f32)>,
    pub fish: Option<f32>,
}

impl Detection {
    pub fn complete(&self) -> bool {
        self.bar.is_some() && self.fish.is_some()
    }
}

fn close(p: Rgb, colors: &[Rgb], tol: u8) -> bool {
    colors.iter().any(|c| (0..3).all(|i| p[i].abs_diff(c[i]) <= tol))
}

/// Runs of matching columns as [start, end), joining gaps of up to `gap`.
fn runs(cols: &[bool], gap: usize) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = vec![];
    for (x, _) in cols.iter().enumerate().filter(|c| *c.1) {
        match out.last_mut() {
            Some(r) if x - r.1 <= gap => r.1 = x + 1,
            _ => out.push((x, x + 1)),
        }
    }
    out
}

/// Columns where at least `rows` of the pixels match.
fn columns(f: &Frame, colors: &[Rgb], tol: u8, rows: f32) -> Vec<bool> {
    let need = ((f.h as f32 * rows).ceil() as usize).max(1);
    (0..f.w).map(|x| (0..f.h).filter(|&y| close(f.rgb(x, y), colors, tol)).count() >= need).collect()
}

fn find_bar(f: &Frame, also: Option<(Frame, &[Rgb])>, p: &Profile) -> Option<(f32, f32)> {
    let w = f.w as f32;
    let widest = |r: &(usize, usize)| r.1 - r.0;
    let (l, r) = match p.bar_mode {
        // The fish marker and the arrow can split the bar, so bridge small gaps.
        BarMode::Fill => {
            let mut hit = columns(f, &p.bar_colors, p.bar_tolerance, p.bar_rows);
            if let Some((f2, colors)) = also {
                let hit2 = columns(&f2, colors, p.bar_tolerance, p.bar_rows);
                hit.iter_mut().zip(hit2).for_each(|(a, b)| *a &= b);
            }
            runs(&hit, (w * p.bar_gap) as usize).into_iter().max_by_key(widest)?
        }
        BarMode::Edges => {
            let side = |c: Rgb| runs(&columns(f, &[c], p.bar_tolerance, p.bar_rows), 1);
            let left = side(*p.bar_colors.first()?).into_iter().next()?;
            let right = side(*p.bar_colors.last()?).into_iter().next_back()?;
            (left.0, right.1)
        }
        BarMode::Box => {
            let reach = (w * 0.0065).ceil() as usize;
            let (mut l, mut r): (Vec<(usize, usize)>, Vec<(usize, usize)>) = (vec![], vec![]);
            let strips = [Some((f, p.bar_colors.as_slice())), also.as_ref().map(|a| (&a.0, a.1))];
            for (f, colors) in strips.into_iter().flatten() {
                // Something thin, with the dark inside of the bar right next to it.
                let dark = |a: usize, b: usize| {
                    (a..b.min(f.w)).all(|x| (0..f.h).filter(|&y| f.rgb(x, y)[1] < 70).count() * 2 >= f.h)
                };
                let sides = runs(&columns(f, colors, p.bar_tolerance, p.bar_rows), 0);
                let sides = || sides.iter().filter(|r| r.1 - r.0 <= reach);
                l.extend(sides().find(|r| r.1 + reach < f.w && dark(r.1 + 1, r.1 + reach)));
                r.extend(sides().rfind(|r| r.0 > reach && dark(r.0 - reach, r.0 - 1)));
            }
            let (left, right) = (l.into_iter().min()?, r.into_iter().max()?);
            (left.0, right.1)
        }
    };
    (r > l && (r - l) as f32 >= w * p.bar_min_width).then_some((l as f32 / w, r as f32 / w))
}

/// The usual color of each column, from up to 15 rows.
pub fn line(f: &Frame) -> Vec<Rgb> {
    let step = (f.h / 15).max(1);
    let mut v: [Vec<u8>; 3] = Default::default();
    (0..f.w).map(|x| {
        v.iter_mut().for_each(Vec::clear);
        for y in (step / 2..f.h).step_by(step) {
            let c = f.rgb(x, y);
            (0..3).for_each(|i| v[i].push(c[i]));
        }
        std::array::from_fn(|i| { v[i].sort_unstable(); v[i].get(v[i].len() / 2).copied().unwrap_or(0) })
    }).collect()
}

/// How the color changes across each column: right of it minus left of it.
pub fn steps(l: &[Rgb], reach: usize) -> Vec<[f32; 3]> {
    let w = l.len();
    let mut sums = vec![[0f32; 3]; w + 1];
    for x in 0..w {
        sums[x + 1] = std::array::from_fn(|i| sums[x][i] + l[x][i] as f32);
    }
    // A pixel of blur on each side of the edge is left out.
    (0..=w).map(|x| {
        if x < reach + 1 || x + reach + 1 > w {
            return [0.0; 3];
        }
        std::array::from_fn(|i| ((sums[x + 1 + reach][i] - sums[x + 1][i]) - (sums[x - 1][i] - sums[x - 1 - reach][i])) / reach as f32)
    }).collect()
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

pub fn find_ends(f: &Frame, e: &Ends) -> Option<(f32, f32)> {
    let (w, l) = (f.w, line(f));
    let s = steps(&l, (w / 170).max(2));
    let (ll, rr) = (dot(e.left, e.left).max(1.0), dot(e.right, e.right).max(1.0));
    let (wide, slack) = ((e.width * w as f32).round() as usize, (w / 130).max(1));
    // 1 is exactly the change that's expected. More isn't better.
    let like = |v: [f32; 3], want: [f32; 3], n: f32| {
        let off: [f32; 3] = std::array::from_fn(|i| v[i] - want[i]);
        1.0 - (dot(off, off) / n).sqrt()
    };
    let left: Vec<f32> = s.iter().map(|&v| like(v, e.left, ll)).collect();
    let right: Vec<f32> = s.iter().map(|&v| like(v, e.right, rr)).collect();
    let mut best = (0.0, 0, 0);
    for a in 0..w {
        if left[a] < 0.15 {
            continue;
        }
        for b in (a + wide).saturating_sub(slack)..=(a + wide + slack).min(w) {
            let v = left[a] + right[b];
            if right[b] > 0.15 && v > best.0 {
                best = (v, a, b);
            }
        }
    }
    (best.0 > 0.8).then_some((best.1 as f32 / w as f32, best.2 as f32 / w as f32))
}

/// How far the edges of `steps` reach in a strip this wide.
pub fn reach(w: usize) -> usize {
    (w / 170).max(2)
}

/// Where the bar is by everything known about it: its width, its colors from end to
/// end in any of its states, and its two edges. Also how good the match is, 0 to 1.
pub fn find_shape(l: &[Rgb], st: &[[f32; 3]], shape: &Shape) -> Option<(usize, usize, f32)> {
    let w = l.len();
    let wide = (shape.width * w as f32).round() as usize;
    let edge = |v: [f32; 3], want: [f32; 3]| {
        // A weak edge can't be told from noise, so it says little either way.
        let off: [f32; 3] = std::array::from_fn(|i| v[i] - want[i]);
        (1.0 - (dot(off, off) / dot(want, want).max(100.0)).sqrt()).max(0.0)
    };
    let sure: Vec<(Vec<f32>, f32)> = shape.looks.iter().map(|k| {
        let sure: Vec<f32> = k.spread.iter().map(|&s| 1.0 / (1.0 + (s as f32 / 14.0).powi(2))).collect();
        let all = sure.iter().sum::<f32>().max(0.01);
        (sure, all)
    }).collect();
    let score = |a: usize, wide: usize| -> f32 {
        let mut best = 0f32;
        for (k, (sure, all)) in shape.looks.iter().zip(&sure) {
            let ends = (edge(st[a], k.left) + edge(st[a + wide], k.right)) / 2.0;
            let n = k.colors.len();
            let weight = 1.6 * all / n as f32;
            // Nothing the colors say could still make it the best.
            if (weight + ends) / (weight + 1.0) <= best {
                continue;
            }
            let mut like = 0.0;
            for (i, (c, &s)) in k.colors.iter().zip(sure).enumerate() {
                let q = l[a + (2 * i + 1) * wide / (2 * n)];
                let off = (0..3).map(|i| q[i].abs_diff(c[i])).max().unwrap_or(0) as f32;
                like += s * (1.0 - off / (k.spread[i] as f32 + 18.0)).max(0.0);
            }
            best = best.max((weight * like / all + ends) / (weight + 1.0));
        }
        best
    };
    let try_all = |wide: usize, step: usize| {
        (0..(w + 1).saturating_sub(wide)).step_by(step).map(|a| (a, a + wide, score(a, wide))).max_by(|a, b| a.2.total_cmp(&b.2))
    };
    if wide < 8 || wide >= w {
        return None;
    }
    let found = try_all(wide, 1)?;
    if found.2 > 0.86 {
        return Some(found);
    }
    // When the game shows through the bar there's little more than its edges to go by.
    let solid = sure.iter().map(|s| s.1).fold(0.0, f32::max) > shape.looks[0].colors.len() as f32 * 0.5;
    if !solid {
        return (found.2 > 0.4).then_some(found);
    }
    // Some bars grow or shrink while reeling, get squeezed for a moment, or are another
    // width because of an enchant. They keep their colors and edges.
    let ends = |right: bool| -> Vec<usize> {
        let like: Vec<f32> = (0..=w).map(|x| shape.looks.iter().map(|k| edge(st[x], if right { k.right } else { k.left })).fold(0.0, f32::max)).collect();
        let mut top: Vec<usize> = (1..w).filter(|&x| like[x] > 0.25 && like[x] >= like[x - 1] && like[x] > like[x + 1]).collect();
        top.sort_by(|&a, &b| like[b].total_cmp(&like[a]));
        top.truncate(22);
        // Against the end of the track there's no edge to see.
        top.push(if right { w } else { 0 });
        top
    };
    let (mut best, lefts) = ((0, 0, 0f32), ends(false));
    for b in ends(true) {
        for &a in lefts.iter().filter(|&&a| a + w / 20 + 8 < b) {
            let v = score(a, b - a);
            if v > best.2 { best = (a, b, v); }
        }
    }
    let (a0, b0, _) = best;
    for a in a0.saturating_sub(2)..=a0 + 2 {
        for b in b0.saturating_sub(2)..=(b0 + 2).min(w) {
            if b > a + 8 {
                let v = score(a, b - a);
                if v > best.2 { best = (a, b, v); }
            }
        }
    }
    // The usual width needs less proof.
    if best.2 > 0.68 && best.2 > found.2 + 0.05 {
        return Some(best);
    }
    (found.2 > 0.55).then_some(found)
}

/// How many things in the strip could be the fish. More than one means the color is a bad choice.
pub fn count_fish(f: &Frame, p: &Profile) -> usize {
    runs(&columns(f, &p.fish_colors, p.fish_tolerance, p.fish_rows), 1).into_iter().filter(|r| r.1 - r.0 >= 2).count()
}

pub fn find_fish(f: &Frame, p: &Profile) -> Option<f32> {
    let w = f.w as f32;
    runs(&columns(f, &p.fish_colors, p.fish_tolerance, p.fish_rows), 1).into_iter()
        .filter(|r| r.1 - r.0 >= 2 && (r.1 - r.0) as f32 <= w * p.fish_max_width)
        .max_by_key(|r| r.1 - r.0)
        .map(|r| (r.0 + r.1) as f32 / 2.0 / w)
}

/// `f` covers `have` of the window, which must include the rod's tracks.
pub fn detect(f: &Frame, have: Region, p: &Profile) -> Detection {
    let strip = |r: Option<Region>| f.crop(have, r.unwrap_or(p.track)).filter(|s| s.w >= 20);
    Detection {
        bar: strip(p.bar_track).and_then(|s| {
            if p.block.is_some() || p.shape.is_some() {
                // A learned bar can take on colors and widths it didn't have while it was learned.
                let l = line(&s);
                if let Some(b) = crate::block::find(&l, p.block) {
                    return Some((b.at.0 as f32 / s.w as f32, b.at.1 as f32 / s.w as f32));
                }
            }
            if let Some(shape) = &p.shape {
                let l = line(&s);
                let (a, b, _) = find_shape(&l, &steps(&l, reach(s.w)), shape)?;
                return Some((a as f32 / s.w as f32, b as f32 / s.w as f32));
            }
            if p.block.is_some() {
                return None;
            }
            if let Some(e) = &p.bar_ends {
                return find_ends(&s, e);
            }
            let also = p.bar_also.as_ref().and_then(|(r, c)| Some((strip(Some(*r))?, c.as_slice())));
            find_bar(&s, also, p).or_else(|| {
                let (colors, least) = p.bar_alt.as_ref()?;
                let hit = columns(&s, colors, p.bar_tolerance, p.bar_rows);
                let r = runs(&hit, (s.w as f32 * p.bar_gap) as usize).into_iter().max_by_key(|r| r.1 - r.0)?;
                let w = s.w as f32;
                ((r.1 - r.0) as f32 >= w * least).then_some((r.0 as f32 / w, r.1 as f32 / w))
            })
        }),
        fish: strip(p.fish_track).and_then(|s| find_fish(&s, p))
            .or_else(|| find_fish(&strip(Some(p.fish_alt?))?, p)),
    }
}

/// Centre of a button-sized white blob, as fractions of the frame.
pub fn find_shake(f: &Frame) -> Option<(f32, f32)> {
    const CELL: usize = 8;
    let (cw, ch) = (f.w / CELL, f.h / CELL);
    let mut on = vec![false; cw * ch];
    for cy in 0..ch {
        for cx in 0..cw {
            let hits = (0..CELL * CELL)
                .filter(|i| close(f.rgb(cx * CELL + i % CELL, cy * CELL + i / CELL), &[[255; 3]], 4))
                .count();
            on[cy * cw + cx] = hits >= 10;
        }
    }
    let mid = |a: usize, b: usize, n: usize| ((a + b + 1) * CELL) as f32 / 2.0 / n as f32;
    blobs(on, cw).into_iter()
        .filter(|b| (4..=30).contains(&(b.x1 - b.x0 + 1)) && b.y1 - b.y0 < 30)
        .max_by_key(|b| b.n)
        .map(|b| (mid(b.x0, b.x1, f.w), mid(b.y0, b.y1, f.h)))
}

/// A connected group of cells and its box, edges included.
pub struct Blob {
    pub n: usize,
    pub x0: usize,
    pub x1: usize,
    pub y0: usize,
    pub y1: usize,
}

/// Groups touching cells of a grid that is `w` wide.
pub fn blobs(mut on: Vec<bool>, w: usize) -> Vec<Blob> {
    let h = on.len() / w.max(1);
    let mut out = vec![];
    for start in 0..on.len() {
        if !std::mem::take(&mut on[start]) {
            continue;
        }
        let mut stack = vec![start];
        let mut b = Blob { n: 0, x0: w, x1: 0, y0: h, y1: 0 };
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            b.n += 1;
            (b.x0, b.x1, b.y0, b.y1) = (b.x0.min(x), b.x1.max(x), b.y0.min(y), b.y1.max(y));
            for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    if std::mem::take(&mut on[ny * w + nx]) {
                        stack.push(ny * w + nx);
                    }
                }
            }
        }
        out.push(b);
    }
    out
}
