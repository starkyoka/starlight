//! Extra minigames that sit on top of the normal reel.
use crate::{profile::{Region, Rgb, StrikeKey}, vision::{blobs, Detection, Frame}};

/// Black Fairy's strike, measured from 1080p footage: a marker slides right
/// along a blade at constant speed and must be stopped in the middle.
pub struct Strike {
    label: Region,
    onset: Option<f32>,
    gone: f32,
    offsets: Vec<f32>,
    fired: bool,
}

impl Strike {
    /// Where the marker's tip hangs below the blade.
    const TIP: Region = [0.36, 0.6083, 0.53, 0.6140];
    pub const VIEW: Region = [0.3016, 0.60, 0.6990, 0.88];
    const CENTRE: f32 = 0.4974;
    const SPEED: f32 = 0.1755;
    /// Seconds from the label appearing to the marker reaching the centre.
    const TRAVEL: f32 = 0.675;
    /// Press this early to cover input delay.
    const LEAD: f32 = 0.018;

    pub fn new(key: StrikeKey) -> Self {
        // The white key label under the blade. Only Shift has been measured;
        // the others are scaled by the length of their name.
        let half = match key {
            StrikeKey::Shift => 0.0190,
            StrikeKey::Ctrl => 0.0160,
            StrikeKey::Alt => 0.0130,
            StrikeKey::Space => 0.0215,
            StrikeKey::F => 0.0060,
        };
        Self { label: [0.5008 - half, 0.6613, 0.5008 + half, 0.6831], onset: None, gone: 0.0, offsets: vec![], fired: false }
    }

    fn reset(&mut self) {
        (self.onset, self.fired) = (None, false);
        self.offsets.clear();
    }

    pub fn label(&self, f: &Frame, have: Region) -> f32 {
        let Some(s) = f.crop(have, self.label) else { return 0.0 };
        s.data.chunks_exact(4).filter(|p| p[..3].iter().all(|&v| v > 225)).count() as f32 / (s.w * s.h) as f32
    }

    /// How far right of `expected` the marker is, if it can be seen nearby.
    fn marker(f: &Frame, have: Region, expected: f32) -> Option<f32> {
        let s = f.crop(have, Self::TIP)?;
        let span = Self::TIP[2] - Self::TIP[0];
        let px = s.w as f32 / span; // pixels per window width
        let col: Vec<f32> = (0..s.w)
            .map(|x| (0..s.h).map(|y| s.rgb(x, y).iter().map(|&v| v as f32).sum::<f32>() / 3.0).sum::<f32>() / s.h as f32)
            .collect();
        let unit = (px / 1920.0).max(0.4);
        let (r, far, near) = ((2.0 * unit).round() as usize, (12.0 * unit).round() as usize, (6.0 * unit).round() as usize);
        let mean = |a: usize, b: usize| col[a..b].iter().sum::<f32>() / (b - a) as f32;
        let at = (expected - Self::TIP[0]) * px;
        let reach = 28.0 * unit;
        let (lo, hi) = (((at - reach).max(far as f32)) as usize, ((at + reach).max(0.0) as usize).min(s.w.saturating_sub(far + 1)));
        (lo..hi)
            .map(|x| (x, mean(x - r, x + r + 1) - mean(x - far, x - near).max(mean(x + near, x + far))))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|b| b.1 > 15.0)
            .map(|b| (b.0 as f32 - at) / px)
    }

    /// True once per prompt, at the moment to press.
    pub fn update(&mut self, now: f32, f: &Frame, have: Region) -> bool {
        let label = self.label(f, have);
        let shown = (0.25..0.9).contains(&label);
        let Some(t0) = self.onset else {
            if shown {
                self.reset();
                (self.onset, self.gone) = (Some(now), now);
            }
            return false;
        };
        if shown {
            self.gone = now;
        } else if now - self.gone > 0.15 {
            self.reset();
            return false;
        }
        let t = now - t0;
        if self.fired {
            return false;
        }
        let expected = Self::CENTRE - Self::SPEED * (Self::TRAVEL - t);
        if (0.2..0.62).contains(&t) {
            self.offsets.extend(Self::marker(f, have, expected));
        }
        // A few agreeing sightings correct for when the label was noticed.
        let mut o = self.offsets.clone();
        o.sort_by(f32::total_cmp);
        let shift = if o.len() >= 5 { (o[o.len() / 2] / Self::SPEED).clamp(-0.08, 0.08) } else { 0.0 };
        self.fired = t >= Self::TRAVEL - shift - Self::LEAD;
        self.fired
    }
}

const SIDE: usize = 32;
type Thumb = Vec<f32>;

/// Port of the Lullaby Python macro: compares screen patches with saved
/// dim and lit pictures, and clicks each section once per lighting.
pub struct Metronome {
    refs: Vec<Thumb>, // off, on, then dim/bright per section
    sections: Vec<Region>,
    sensitivity: f32,
    clicked: [bool; 3],
}

pub const MELODIES: [&str; 6] = ["Resistant", "Quickening", "Strengthening", "Fortuitous", "Prismatic", "Serenity"];

impl Metronome {
    pub const REEL: Region = [0.3473, 0.8398, 0.652, 0.880];
    pub const VIEW: Region = [0.34, 0.68, 0.66, 0.89];
    /// How much lower the sections sit if the pictures had no title bar.
    pub const NO_TITLE_BAR: f32 = 0.0032;

    /// Saved in the Python presets on a 2560x1440 screen: left, top, width, height.
    const PRESETS: [(&'static [[f32; 4]], f32); 6] = [
        (&[[1064., 1163., 51., 43.], [1243., 1007., 66., 49.], [1444., 1162., 50., 47.]], 54.),
        (&[[1196., 1025., 39., 39.]], 70.),
        (&[[1237., 1003., 83., 53.]], 70.),
        (&[[1293., 1014., 62., 44.]], 70.),
        (&[[1070., 1162., 45., 33.], [1443., 1159., 45., 34.]], 70.),
        (&[[1071., 1163., 41., 14.], [1441., 1159., 48., 36.]], 70.),
    ];

    pub fn new(melody: usize) -> Self {
        let m = melody.min(5);
        let all = include_bytes!("../rods-builtin/lullaby.bin");
        let size = SIDE * SIDE * 3;
        let refs = all[m * 8 * size..(m + 1) * 8 * size]
            .chunks_exact(size).map(|c| c.iter().map(|&v| v as f32).collect()).collect();
        let (areas, sensitivity) = Self::PRESETS[m];
        // Same maximized window as the 1080p footage: a 23 px title bar on top.
        let y = |v: f32| (v - 23.0) / 1417.0;
        let sections = areas.iter()
            .map(|a| [a[0] / 2560.0, y(a[1]), (a[0] + a[2]) / 2560.0, y(a[1] + a[3])]).collect();
        Self { refs, sections, sensitivity, clicked: [false; 3] }
    }

    pub fn sections(&self) -> &[Region] {
        &self.sections
    }

    fn difference(a: &Thumb, b: &Thumb) -> f32 {
        a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum::<f32>() / a.len() as f32
    }

    /// The Lullaby reel is on screen.
    pub fn active(&self, f: &Frame, have: Region) -> bool {
        let Some(now) = f.crop(have, Self::REEL).map(|s| thumb(&s)) else { return false };
        let need = (8.0 - self.sensitivity * 0.12).max(1.0);
        Self::difference(&now, &self.refs[0]) - Self::difference(&now, &self.refs[1]) >= need
    }

    /// How many clicks to send for this frame.
    pub fn update(&mut self, f: &Frame, have: Region) -> usize {
        let need = (10.0 - self.sensitivity * 0.15).max(1.5);
        let mut clicks = 0;
        for (i, area) in self.sections.iter().enumerate() {
            // The pictures may come from a screen with or without a title bar,
            // so try both heights and trust the one that looks more alike.
            let best = [0.0, Self::NO_TITLE_BAR].into_iter()
                .filter_map(|dy| f.crop(have, [area[0], area[1] + dy, area[2], area[3] + dy]))
                .map(|s| {
                    let now = thumb(&s);
                    (Self::difference(&now, &self.refs[2 + i * 2]), Self::difference(&now, &self.refs[3 + i * 2]))
                })
                .min_by(|a, b| a.0.min(a.1).total_cmp(&b.0.min(b.1)));
            let Some((dim, bright)) = best else { continue };
            let lit = dim - bright;
            if lit <= -need {
                self.clicked[i] = false;
            } else if lit >= need && !self.clicked[i] {
                self.clicked[i] = true;
                clicks += 1;
            }
        }
        clicks
    }
}

/// Resizes to 32x32 the way Pillow's bilinear filter does.
fn thumb(f: &Frame) -> Thumb {
    let weights = |n: usize| -> Vec<Vec<(usize, f32)>> {
        let scale = n as f32 / SIDE as f32;
        let reach = scale.max(1.0);
        (0..SIDE).map(|i| {
            let c = (i as f32 + 0.5) * scale;
            let (lo, hi) = ((c - reach + 0.5).max(0.0) as usize, ((c + reach + 0.5) as usize).min(n));
            let w: Vec<_> = (lo..hi).map(|x| (x, (1.0 - ((x as f32 + 0.5 - c) / reach).abs()).max(0.0))).collect();
            let sum: f32 = w.iter().map(|w| w.1).sum();
            w.into_iter().map(|(x, v)| (x, v / sum)).collect()
        }).collect()
    };
    let (wx, wy) = (weights(f.w), weights(f.h));
    let mut out = Vec::with_capacity(SIDE * SIDE * 3);
    for row in &wy {
        for col in &wx {
            let mut c = [0.0; 3];
            for &(y, a) in row {
                for &(x, b) in col {
                    let p = f.rgb(x, y);
                    (0..3).for_each(|i| c[i] += p[i] as f32 * a * b);
                }
            }
            out.extend(c);
        }
    }
    out
}

/// Counts the slashes that lead up to Fabulous's wider bar. The third one pops it.
#[derive(Default)]
pub struct Slashes {
    pub count: u8,
    present: bool,
    settling: bool, // violet is still fading out of the bar after a pop
    popped_at: f32,
}

impl Slashes {
    pub fn update(&mut self, now: f32, f: &Frame, have: Region, track: Region, d: Detection) {
        let (Some(s), Some(_)) = (f.crop(have, track), d.bar) else { return };
        let violet = |p: &[u8]| p[0] > 0xdc && p[1] < 0xce && p[2] > 0xb0;
        let share = s.data.chunks_exact(4).filter(|p| violet(p)).count() as f32 / (s.w * s.h) as f32;
        if share > 0.12 {
            if !self.settling {
                (self.count, self.popped_at) = (3, now);
            }
            self.settling = true;
        } else if share < 0.0022 {
            self.settling = false;
            self.present = false;
        } else if !self.settling && !self.present && share > 0.004 {
            self.present = true;
            self.count = (self.count % 3 + 1).min(2);
        }
        if self.count == 3 && now - self.popped_at > 1.2 {
            self.count = 0;
        }
    }
}

/// Stellarwave's signs. They sit in twelve fixed slots and must be clicked in
/// the order of the counter above the reel, which lights a star for each.
pub struct Zodiac {
    /// Per sign: cells inside its strokes, and cells just around them.
    shapes: Vec<(Vec<(usize, usize)>, Vec<(usize, usize)>)>,
    next_look: f32,
    last: Option<usize>,
    pub lit: u8,
}

impl Zodiac {
    pub const VIEW: Region = [0.222, 0.733, 0.778, 0.913];
    const W: usize = 84;
    const H: usize = 76;
    /// How far a sign may sit from its slot's centre.
    const REACH: (usize, usize) = (5, 3);
    const INK: Rgb = [137, 105, 173];

    pub fn new() -> Self {
        let bits = include_bytes!("../rods-builtin/zodiac.bin");
        let on = |n: usize, x: i32, y: i32| {
            if x < 0 || y < 0 || x >= Self::W as i32 || y >= Self::H as i32 {
                return false;
            }
            let i = (n * Self::H + y as usize) * Self::W + x as usize;
            bits[i / 8] >> (7 - i % 8) & 1 == 1
        };
        let steps = |r: i32| (-r..=r).flat_map(move |dy| (-r..=r).map(move |dx| (dx, dy))).filter(move |d| d.0.abs() + d.1.abs() <= r);
        let shapes = (0..12).map(|n| {
            let cells = (0..Self::H as i32).flat_map(|y| (0..Self::W as i32).map(move |x| (x, y)));
            let pick = |keep: &dyn Fn(i32, i32) -> bool| cells.clone().filter(|c| keep(c.0, c.1)).map(|c| (c.0 as usize, c.1 as usize)).collect();
            (pick(&|x, y| steps(1).all(|d| on(n, x + d.0, y + d.1))),
             pick(&|x, y| !on(n, x, y) && steps(2).any(|d| on(n, x + d.0, y + d.1))))
        }).collect();
        Self { shapes, next_look: 0.0, last: None, lit: 0 }
    }

    /// Where a slot is in the window.
    pub fn slot(k: usize) -> (f32, f32) {
        (0.25 + 0.5 * k as f32 / 11.0, 0.8694)
    }

    /// Stars lit so far, or None while the counter isn't on screen.
    pub fn lit(f: &Frame, have: Region) -> Option<u8> {
        let mut lit = 0;
        for k in 0..12 {
            let (x, y) = ((602.0 + 65.0 * k as f32) / 1920.0, 0.7398);
            let s = f.crop(have, [x - 0.0013, y - 0.0024, x + 0.0013, y + 0.0024])?;
            let dimmest = s.data.chunks_exact(4).map(|p| p[1]).min()?;
            if dimmest > 150 {
                if lit == k as u8 { lit += 1 }
            } else if !s.data.chunks_exact(4).all(|p| p[2].abs_diff(0x3e) < 24 && p[1].abs_diff(0x23) < 24 && p[0].abs_diff(0x63) < 24) {
                return None;
            }
        }
        Some(lit)
    }

    /// For each cell: how close it is to a sign's ink, and how much it stands out from it.
    fn cells(f: &Frame, have: Region, k: usize) -> Vec<[f32; 2]> {
        let ((cx, cy), (rx, ry)) = (Self::slot(k), Self::REACH);
        let (w, h) = (Self::W + 2 * rx, Self::H + 2 * ry);
        let ink = Self::INK.iter().map(|&v| v as f32).sum::<f32>() / 3.0;
        let mut out = Vec::with_capacity(w * h);
        for j in 0..h {
            let y = (cy + (j as f32 - h as f32 / 2.0) / 1057.0 - have[1]) / (have[3] - have[1]) * f.h as f32;
            for i in 0..w {
                let x = (cx + (i as f32 - w as f32 / 2.0) / 1920.0 - have[0]) / (have[2] - have[0]) * f.w as f32;
                let (x, y) = (x.round(), y.round());
                out.push(if x < 0.0 || y < 0.0 || x >= f.w as f32 || y >= f.h as f32 {
                    [0.0; 2]
                } else {
                    let p = f.rgb(x as usize, y as usize);
                    let off = (0..3).map(|c| p[c].abs_diff(Self::INK[c])).max().unwrap() as f32;
                    let like = (1.0 - off / 34.0).max(0.0);
                    let light = p.iter().map(|&v| v as f32).sum::<f32>() / 3.0;
                    [like, ((light - ink).abs() / 25.0).min(1.0) - like]
                });
            }
        }
        out
    }

    /// A sign is purple ink with a contrasting rim, whatever is behind it.
    /// Needing both keeps plain purple or plain bright areas out.
    fn score(&self, cells: &[[f32; 2]], n: usize) -> f32 {
        let (rx, ry) = Self::REACH;
        let w = Self::W + 2 * rx;
        let (ink, rim) = &self.shapes[n];
        let mean = |list: &[(usize, usize)], part: usize, dx: usize, dy: usize| {
            (list.iter().map(|c| cells[(c.1 + dy) * w + c.0 + dx][part]).sum::<f32>() / list.len().max(1) as f32).max(0.0)
        };
        (0..=2 * ry).flat_map(|dy| (0..=2 * rx).map(move |dx| (dx, dy)))
            .map(|(dx, dy)| {
                let a = mean(ink, 0, dx, dy);
                if a < 0.2 { 0.0 } else { a * mean(rim, 1, dx, dy) }
            })
            .fold(0.0, f32::max)
    }

    /// The slot holding the next sign, if there's no doubt about it.
    pub fn find(&self, f: &Frame, have: Region, next: usize) -> Option<usize> {
        let cells: Vec<_> = (0..12).map(|k| Self::cells(f, have, k)).collect();
        let mut ranked: Vec<_> = cells.iter().map(|c| self.score(c, next)).enumerate().collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        let ((k, best), second) = (ranked[0], ranked[1].1);
        if best < 0.24 || best - second < 0.05 {
            return None;
        }
        // Similar signs (Virgo and Scorpio) both score high on a clear one.
        let rival = (next + 1..12).map(|n| self.score(&cells[k], n)).fold(0.0, f32::max);
        (if best >= 0.36 { best > rival - 0.12 } else { best > rival + 0.01 }).then_some(k)
    }

    /// Returns a slot to click once two looks in a row agree on it.
    pub fn update(&mut self, now: f32, f: &Frame, have: Region) -> Option<usize> {
        if now < self.next_look {
            return None;
        }
        self.next_look = now + 0.08;
        self.lit = Self::lit(f, have)?;
        let found = if self.lit < 12 { self.find(f, have, self.lit as usize) } else { None };
        let agreed = found.filter(|_| found == self.last);
        self.last = found;
        if agreed.is_some() {
            self.last = None;
            self.next_look = now + 0.7; // time for the star to light
        }
        agreed
    }
}

impl Default for Zodiac {
    fn default() -> Self {
        Self::new()
    }
}

/// Somewhere the bar should be besides on the fish. Fractions of the track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    pub at: f32,
    /// How far off centre it may be, as a share of half the bar.
    pub slack: f32,
    /// Go there even if the fish slips out for a moment.
    pub firm: bool,
}

/// Seconds the bar needs to bring `at` well inside itself, on the slow side.
fn travel(at: f32, slack: f32, d: Detection) -> f32 {
    let Some((l, r)) = d.bar else { return 0.0 };
    let gap = ((l + r) / 2.0 - at).abs() - (r - l) / 2.0 * slack;
    2.0 * (gap.max(0.0) / 1.2).sqrt()
}

/// Pinion's Aria: music notes fall straight down and must land on the bar.
#[derive(Default)]
pub struct Notes {
    pub caught: u32,
    falling: Option<(f32, f32, f32)>, // x in the track, y in the window, when seen
    going: bool,
}

impl Notes {
    pub const VIEW: Region = [0.29, 0.02, 0.71, 0.91];
    /// Above the fish's own feather, which has the same colors.
    const SKY: Region = [0.29, 0.02, 0.71, 0.77];
    /// Height of a note, and seconds until it lands. Notes speed up as they fall.
    const FALL: [(f32, f32); 8] = [(0.0, 1.5), (0.07, 1.35), (0.143, 1.15), (0.229, 0.95), (0.335, 0.75), (0.451, 0.56), (0.58, 0.36), (0.77, 0.08)];

    fn lands_in(y: f32) -> f32 {
        let i = Self::FALL.iter().rposition(|p| p.0 <= y).unwrap_or(0).min(Self::FALL.len() - 2);
        let (a, b) = (Self::FALL[i], Self::FALL[i + 1]);
        (a.1 + (y - a.0) / (b.0 - a.0) * (b.1 - a.1)).max(0.0)
    }

    /// Centre of the lowest note, as fractions of the window.
    pub fn lowest(f: &Frame, have: Region) -> Option<(f32, f32)> {
        const CELL: usize = 4;
        let s = f.crop(have, Self::SKY)?;
        let (cw, ch) = (s.w / CELL, s.h / CELL);
        let pastel = |p: Rgb| p[2] >= 236 && (150..=230).contains(&p[0]) && (155..=226).contains(&p[1]);
        let on = (0..cw * ch).map(|i| {
            (0..CELL * CELL).filter(|k| pastel(s.rgb(i % cw * CELL + k % CELL, i / cw * CELL + k / CELL))).count() >= 6
        }).collect();
        // Size of one cell in a 1080p window.
        let (ux, uy) = (0.42 * 1920.0 / cw as f32, 0.75 * 1057.0 / ch as f32);
        blobs(on, cw).into_iter()
            .filter(|b| {
                let (w, h) = ((b.x1 - b.x0 + 1) as f32 * ux, (b.y1 - b.y0 + 1) as f32 * uy);
                (30.0..96.0).contains(&w) && (46.0..96.0).contains(&h)
            })
            .max_by_key(|b| b.y1)
            .map(|b| {
                let mid = |a: usize, b: usize, n: usize| (a + b + 1) as f32 / 2.0 / n as f32;
                (Self::SKY[0] + mid(b.x0, b.x1, cw) * 0.42, Self::SKY[1] + mid(b.y0, b.y1, ch) * 0.75)
            })
    }

    pub fn update(&mut self, now: f32, f: &Frame, have: Region, track: Region, d: Detection) -> Option<Goal> {
        let seen = Self::lowest(f, have).map(|(x, y)| ((x - track[0]) / (track[2] - track[0]), y));
        if let Some((x, y)) = seen {
            // Keep a landing note in mind when the next one shows up above it.
            let landing = self.falling.is_some_and(|n| n.1 > 0.68 && y < n.1 - 0.05 && now - n.2 < 0.22);
            if !landing {
                self.falling = Some((x, y, now));
            }
        }
        let (x, y, at) = self.falling?;
        if now - at > 0.22 {
            (self.falling, self.going) = (None, false);
            if y > 0.68 && d.bar.is_some_and(|b| b.0 <= x && x <= b.1) {
                self.caught += 1;
            }
            return None;
        }
        // Leave the fish only when it's time to go.
        self.going = self.going && y > 0.1 || Self::lands_in(y) < travel(x, 0.6, d) + 0.2;
        Some(Goal { at: x, slack: 0.6, firm: self.going })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Symbol {
    Square,
    Triangle,
    Circle,
}

/// Noiseform: one symbol flashes three times mid-screen, then three zones open
/// on the reel. The bar must be on the zone with that symbol when beams strike.
#[derive(Default)]
pub struct Zones {
    pub hits: u32,
    flash: Option<(Symbol, f32)>,
    before: Option<[Rgb; 6]>,
    open: Option<(f32, f32)>, // when the zones opened, and when last seen
    goal: Option<f32>,
    going: bool,
}

impl Zones {
    pub const VIEW: Region = [0.295, 0.40, 0.705, 0.925];
    /// The white symbols sit in this strip, one in the middle of each zone.
    const ICONS: Region = [0.3016, 0.8458, 0.6985, 0.8666];
    /// Seconds from the zones opening to the beams.
    const OPEN: f32 = 2.1;

    /// Spots inside the flashing symbol, clear of its exclamation mark.
    fn probes(f: &Frame, have: Region) -> [Rgb; 6] {
        [(-46., 20.), (46., 20.), (-56., 52.), (56., 52.), (-36., 72.), (36., 72.)].map(|(x, y): (f32, f32)| {
            let at = |v: f32, lo: f32, hi: f32, n: usize| (((v - lo) / (hi - lo) * n as f32) as usize).min(n - 1);
            f.rgb(at(0.5 + x / 1920.0, have[0], have[2], f.w), at(0.527 + y / 1057.0, have[1], have[3], f.h))
        })
    }

    /// The symbol that has just flashed up, told by the color it shares with its zone.
    fn flashed(&mut self, f: &Frame, have: Region) -> Option<Symbol> {
        let now = Self::probes(f, have);
        let before = self.before.replace(now)?;
        let far = |a: Rgb, b: Rgb| (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap();
        let changed = now.iter().zip(before).filter(|(a, b)| far(**a, *b) > 24).count();
        if changed < 4 {
            return None;
        }
        let all = |test: fn(Rgb) -> bool| now.iter().filter(|p| test(**p)).count() >= 5;
        if all(|p| p[1] > 170 && p[1] > p[0].saturating_add(60) && p[1] > p[2].saturating_add(40)) {
            Some(Symbol::Circle)
        } else if all(|p| p.iter().all(|&v| v > 150) && p[0].abs_diff(p[1]) < 30 && p[1].abs_diff(p[2]) < 30) {
            Some(Symbol::Square)
        } else if all(|p| p.iter().all(|&v| v < 46)) {
            Some(Symbol::Triangle)
        } else {
            None
        }
    }

    /// Zone symbols on the reel, by how much of their box they fill.
    pub fn icons(f: &Frame, have: Region) -> Vec<(Symbol, f32)> {
        let Some(s) = f.crop(have, Self::ICONS) else { return vec![] };
        let white = |x: usize, y: usize| s.rgb(x, y).iter().all(|&v| v > 205);
        let on: Vec<bool> = (0..s.w * s.h).map(|i| white(i % s.w, i / s.w)).collect();
        let unit = s.w as f32 / 762.0;
        blobs(on, s.w).into_iter().filter_map(|b| {
            let (w, h) = ((b.x1 - b.x0 + 1) as f32, (b.y1 - b.y0 + 1) as f32);
            if !(13.0..25.0).contains(&(w / unit)) || !(12.0..25.0).contains(&(h / unit)) {
                return None;
            }
            // How wide the symbol is near its top tells the three apart.
            let y = b.y0 + (h * 0.12) as usize;
            let top = (b.x0..=b.x1).filter(|&x| white(x, y)).count() as f32 / w;
            let kind = if top > 0.88 { Symbol::Square } else if top > 0.42 { Symbol::Circle } else { Symbol::Triangle };
            Some((kind, (b.x0 + b.x1 + 1) as f32 / 2.0 / s.w as f32))
        }).collect()
    }

    pub fn update(&mut self, now: f32, f: &Frame, have: Region, d: Detection) -> Option<Goal> {
        let icons = Self::icons(f, have);
        if self.open.is_none() {
            if let Some(s) = self.flashed(f, have) {
                self.flash = Some((s, now));
            }
        }
        // All three at once, so the fish marker can't pass for a zone.
        if icons.len() == 3 && self.open.is_none() {
            // A flash that wasn't recognized was most likely the dark one.
            let want = self.flash.filter(|s| now - s.1 < 2.0).map_or(Symbol::Triangle, |s| s.0);
            self.goal = icons.iter().find(|i| i.0 == want).map(|i| i.1);
            if self.goal.is_some() {
                self.open = Some((now, now));
            }
        }
        let (since, seen) = self.open?;
        if icons.len() >= 2 {
            self.open = Some((since, now));
        } else if now - seen > 0.12 {
            if let (Some(at), Some(b)) = (self.goal, d.bar) {
                self.hits += (b.0 <= at && at <= b.1) as u32;
            }
            *self = Self { hits: self.hits, ..Self::default() };
            return None;
        }
        let at = self.goal?;
        self.going |= Self::OPEN - (now - since) < travel(at, 0.15, d) + 0.4;
        Some(Goal { at, slack: 0.15, firm: self.going })
    }
}
