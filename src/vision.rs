use crate::profile::{BarMode, Profile, Region, Rgb};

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

fn find_fish(f: &Frame, p: &Profile) -> Option<f32> {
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
