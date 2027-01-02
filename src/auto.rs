//! Works out which rod is reeling from the reel itself, and plays Lullaby's metronome
//! whatever its melody.
use crate::{
    profile::{Profile, ReelStyle, Region},
    special::Metronome,
    vision::{detect, Frame},
};

/// The least score that names a rod, and how far ahead of the next one it must be.
const LEAST: f32 = 0.62;
const LEAD: f32 = 0.06;

pub struct Auto {
    /// One rod per look: rods that share every setting play the same way.
    pub rods: Vec<Profile>,
}

/// Everything but the name and glow color matches.
pub fn same_look(a: &Profile, b: &Profile) -> bool {
    let plain = |p: &Profile| Profile { name: String::new(), accent: [0; 3], strike_key: crate::profile::StrikeKey::Shift, melody: 0, made: 0, ..p.clone() };
    plain(a) == plain(b)
}

impl Auto {
    pub fn new(all: Vec<Profile>) -> Self {
        let mut rods: Vec<Profile> = vec![];
        for p in all {
            // It's white like the plain one, and only its name tells them apart.
            if p.reel_style == ReelStyle::Dreambreaker || p.block.is_some() { continue }
            if !rods.iter().any(|r| same_look(r, &p)) {
                rods.push(p);
            }
        }
        Self { rods }
    }

    /// The area `identify` needs, covering the reel of every rod.
    pub fn view(&self) -> Region {
        self.rods.iter()
            .flat_map(|p| [Some(p.track), p.bar_track, p.fish_track, p.fish_alt, p.bar_also.as_ref().map(|b| b.0)])
            .flatten()
            .fold(Metronome::VIEW, |a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
    }

    pub fn identify(&self, f: &Frame, have: Region) -> Option<usize> {
        let mut s: Vec<f32> = self.rods.iter().map(|p| score(f, have, p)).collect();
        // The white end of a gradient bar also looks like the plain white bar.
        let plain = |p: &Profile| p.bar_colors == [[255; 3]];
        if self.rods.iter().zip(&s).any(|(p, &v)| !plain(p) && v >= 0.85) {
            self.rods.iter().zip(&mut s).filter(|(p, _)| plain(p)).for_each(|(_, v)| *v = 0.0);
        }
        let best = (0..s.len()).max_by(|&a, &b| s[a].total_cmp(&s[b]))?;
        let next = (0..s.len()).filter(|&i| i != best).map(|i| s[i]).fold(0.0, f32::max);
        (s[best] >= LEAST && s[best] - next >= LEAD).then_some(best)
    }
}

/// 0 to 1. Needs the bar and the fish, and a gradient bar must show its gradient.
pub fn score(f: &Frame, have: Region, p: &Profile) -> f32 {
    let d = detect(f, have, p);
    let (Some((a, b)), Some(_)) = (d.bar, d.fish) else { return 0.0 };
    if !(0.05..=0.97).contains(&(b - a)) {
        return 0.0;
    }
    let Some(s) = f.crop(have, p.bar_track.unwrap_or(p.track)) else { return 0.0 };
    let (x0, x1) = ((a * s.w as f32) as usize, ((b * s.w as f32) as usize).min(s.w));
    let mut seen = vec![0usize; p.bar_colors.len()];
    for y in (0..s.h).step_by(2) {
        for x in (x0..x1).step_by(2) {
            let c = s.rgb(x, y);
            let far = |q: &[u8; 3]| (0..3).map(|i| c[i].abs_diff(q[i])).max().unwrap_or(255);
            if let Some((i, q)) = p.bar_colors.iter().enumerate().min_by_key(|(_, q)| far(q)) {
                seen[i] += (far(q) <= p.bar_tolerance) as usize;
            }
        }
    }
    let total = seen.iter().sum::<usize>().max(1);
    let wanted = seen.len().clamp(1, 8);
    let variety = (seen.iter().filter(|&&n| n * 100 > total).count() as f32 / wanted as f32).min(1.0);
    if wanted >= 5 && variety < 0.5 { 0.0 } else { 0.5 + 0.5 * variety }
}

/// Lullaby's metronome without a fixed melody: finds whichever parts of the arc
/// are sections, and clicks once each time one lights up.
/// Measured in screenshots: the bare arc is 0, a dim section 186 to 199, a lit one 230 to 254.
#[derive(Default)]
pub struct Arc {
    /// How steadily each step along the arc has been part of a section.
    steady: Vec<f32>,
    clicked: Vec<bool>,
    began: Option<f32>,
    last: f32,
    frames: u32,
}

impl Arc {
    const FROM: usize = 10; // degrees; the bar's glow covers the very ends
    const STEP: usize = 2;
    const COUNT: usize = (180 - 2 * Self::FROM) / Self::STEP + 1;

    /// Brightness along the arc, left end to right end.
    fn levels(f: &Frame, have: Region) -> Option<Vec<u8>> {
        let w = f.w as f32 / (have[2] - have[0]);
        let h = f.h as f32 / (have[3] - have[1]);
        (0..Self::COUNT).map(|i| {
            let t = (180.0 - (Self::FROM + i * Self::STEP) as f32).to_radians();
            let mut v = [0u8; 5];
            for (v, r) in v.iter_mut().zip([178.0, 186.0, 194.0, 202.0, 210.0]) {
                let r = r / 2560.0 * w;
                let x = (1281.0 / 2560.0 - have[0]) * w + r * t.cos();
                let y = (1204.0 / 1417.0 - have[1]) * h - r * t.sin();
                if x < 0.0 || y < 0.0 || x as usize >= f.w || y as usize >= f.h {
                    return None;
                }
                *v = f.rgb(x as usize, y as usize).into_iter().max().unwrap_or(0);
            }
            v.sort_unstable();
            Some(v[2])
        }).collect()
    }

    /// Sections as ranges of steps. Pieces a few degrees apart are one section
    /// with the pendulum in front of it.
    pub fn sections(&self) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = vec![];
        for (i, _) in self.steady.iter().enumerate().filter(|s| *s.1 > 0.6) {
            match out.last_mut() {
                Some(r) if i - r.1 <= 3 => r.1 = i + 1,
                _ => out.push((i, i + 1)),
            }
        }
        out.retain(|r| r.1 - r.0 >= 3);
        out
    }

    /// How many clicks to send for this frame.
    pub fn update(&mut self, now: f32, f: &Frame, have: Region) -> usize {
        let Some(v) = Self::levels(f, have) else { return 0 };
        let began = *self.began.get_or_insert(now);
        self.steady.resize(Self::COUNT, 0.0);
        self.clicked.resize(Self::COUNT, false);
        self.frames += 1;
        // An average of everything at first, then of about the last half second.
        let k = (1.0 / self.frames as f32).max(1.0 - (-(now - self.last).max(0.0) / 0.6).exp());
        self.last = now;
        for (s, &v) in self.steady.iter_mut().zip(&v) {
            *s += ((v > 110) as u8 as f32 - *s) * k;
        }
        if now - began < 0.25 {
            return 0;
        }
        let mut clicks = 0;
        for (a, b) in self.sections() {
            let lit = v[a..b].iter().filter(|&&v| v >= 216).count() as f32 / (b - a) as f32;
            let done = self.clicked[a..b].iter().filter(|&&c| c).count() * 2 > b - a;
            if lit >= 0.5 && !done {
                self.clicked[a..b].fill(true);
                clicks += 1;
            } else if lit <= 0.2 {
                self.clicked[a..b].fill(false);
            }
        }
        clicks
    }
}

pub fn is_lullaby(p: &Profile) -> bool {
    p.reel_style == ReelStyle::Lullaby
}
