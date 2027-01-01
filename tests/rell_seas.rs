//! Runs the RELL Seas macros against small imitations of its minigames. The
//! rules and colors come from the trailers, since the game isn't out yet.
use starlight::{engine::*, profile::Region, rell::*, vision::Frame};
use std::{path::Path, sync::{atomic::{AtomicBool, Ordering::Relaxed}, Mutex}};

const GREEN: [u8; 3] = [105, 236, 176];
const RED: [u8; 3] = [245, 113, 108];
const PAPER: [u8; 3] = [252, 254, 253];

struct Sim<'a> {
    t: f32, kind: Activity, stop: &'a AtomicBool,
    down: bool, held: Vec<Key>, at: (f32, f32), clicks: u32, z: u32,
    // fishing
    stage: u8, since: f32, power: f32, line: f32, fish: f32, wrong: f32, fight: f32, released: bool, caught: u32,
    // cooking
    heat: f32, picked: Vec<f32>,
    // lock
    order: [usize; 5], set: usize, opened: bool, drops: u32,
    away: Option<(f32, f32)>, sent_away: bool,
    // slicer
    last: f32, crossings: u32,
}

impl<'a> Sim<'a> {
    fn new(kind: Activity, stop: &'a AtomicBool) -> Self {
        Sim { t: 0., kind, stop, down: false, held: vec![], at: (0., 0.), clicks: 0, z: 0, stage: 0, since: 0., power: 0., line: 0., fish: 0.,
            wrong: 0., fight: 0., released: false, caught: 0, heat: 0., picked: vec![], order: [1, 2, 4, 0, 3], set: 0, opened: false, drops: 0, away: None, sent_away: false, last: 0.5, crossings: 0 }
    }
    /// What the game asks for now: A instead of D, and reel.
    fn asks(&self) -> (bool, bool) {
        let t = self.t - self.since;
        ((t / 3.3) as u32 % 2 == 0, t % 9. < 6.)
    }
    fn step(&mut self, dt: f32) {
        self.t += dt;
        if self.t > 400. { self.stop.store(true, Relaxed); }
        match self.stage {
            1 => self.power = (self.power + dt / 1.2).min(1.),
            2 => { self.line += dt * if self.down { 0.1 } else { 0.04 }; if self.line >= 1. { (self.stage, self.since, self.fish) = (3, self.t, 0.02); } }
            3 => {
                let (a, reel) = self.asks();
                let good = self.held.contains(&Key::A) == a && self.held.contains(&Key::D) != a && (reel || !self.down);
                self.fight += dt;
                if good { self.fish += dt / 15. } else { self.wrong += dt; self.fish = (self.fish - dt / 15.).max(0.) }
                if self.fish >= 1. {
                    (self.stage, self.since) = (4, self.t);
                    self.caught += 1;
                    if self.caught == 3 { self.stop.store(true, Relaxed); }
                }
            }
            4 if self.t - self.since > 1. => { self.stage = 0; self.line = 0.; }
            _ => {}
        }
        if self.kind == Activity::Cooking { self.heat += dt / 14.; if self.picked.len() == 3 { self.stop.store(true, Relaxed); } }
    }
    fn pixel(&self, x: f32, y: f32) -> [u8; 3] {
        let boxed = |cx: f32, cy: f32, w: f32, h: f32| (x - cx).abs() < w && (y - cy).abs() < h;
        match self.kind {
            Activity::Fishing if self.stage > 0 => {
                let (a, reel) = self.asks();
                let key = |on: bool| if self.stage != 3 { PAPER } else if on { GREEN } else { RED };
                // The boxes bounce a little in the game.
                let sway = (self.t * 5.).sin() * 0.004;
                if boxed(0.342 + sway, 0.801, 0.008, 0.014) { return key(a) }
                if boxed(0.677 + sway, 0.801, 0.008, 0.014) { return key(!a) }
                if boxed(0.502, 0.775, 0.008, 0.014) && !boxed(0.502, 0.775, 0.004, 0.009) { return if self.stage == 3 && !reel { RED } else { GREEN } }
                if (0.86..0.92).contains(&y) && (0.34..0.66).contains(&x) {
                    let v = (x - 0.34) / 0.32;
                    if self.stage == 3 && (v - self.fish).abs() < 0.02 { return [240, 180, 30] }
                    if self.stage == 1 && v < self.power { return [253, 192, 6] }
                    return if self.stage > 1 && v < self.line { [67, 160, 245] } else { [11, 63, 63] };
                }
                [66, 150, 210]
            }
            Activity::Cooking => {
                if !(0.80..0.85).contains(&y) || !(0.40..0.60).contains(&x) { return [36, 72, 52] }
                // The green end grows from one side as it cooks.
                let g = self.heat - (x - 0.40) / 0.20;
                if g > 0. { [20, 220, 20] } else if g > -0.3 { [225, 130, 20] } else { [235, 30, 10] }
            }
            Activity::Lockpick if (x - self.at.0 - 0.002).abs() < 0.005 && (y - self.at.1 - 0.008).abs() < 0.012 => [255; 3],
            Activity::Lockpick if !self.opened => (0..5).find(|&i| {
                let (cx, cy) = Lock::pin(i);
                boxed(cx, cy, 0.004, 0.011) && !self.order[..self.set].contains(&i)
            }).map_or([20, 15, 12], |_| [255; 3]),
            _ => [66, 150, 210],
        }
    }
}

impl Io for &mut Sim<'_> {
    fn now(&self) -> f32 { self.t }
    fn sleep(&mut self, s: f32) {
        let n = (s / 0.005).ceil().max(1.) as u32;
        for _ in 0..n { self.step(s.max(0.001) / n as f32); }
    }
    fn focused(&self) -> bool { self.away.is_none_or(|(a, b)| self.t < a || self.t > b) }
    fn grab(&mut self, r: Region) -> Option<Frame> {
        self.sleep(0.016);
        let (w, h) = (((r[2] - r[0]) * 960.) as usize, ((r[3] - r[1]) * 540.) as usize);
        let mut data = Vec::with_capacity(w * h * 4);
        for y in 0..h { for x in 0..w {
            let c = self.pixel(r[0] + (x as f32 + 0.5) / w as f32 * (r[2] - r[0]), r[1] + (y as f32 + 0.5) / h as f32 * (r[3] - r[1]));
            data.extend([c[2], c[1], c[0], 255]);
        } }
        Some(Frame { w, h, data })
    }
    fn mouse(&mut self, down: bool) {
        if down == self.down { return }
        self.down = down;
        if down && !self.focused() { self.sent_away = true; }
        match (self.kind, down) {
            (Activity::Fishing, true) if self.stage == 0 => { self.stage = 1; self.power = 0.; }
            (Activity::Fishing, false) if self.stage == 1 => { self.stage = 2; self.released = self.power > 0.85; self.line = 0.01; }
            (Activity::Cooking, true) => { self.picked.push(self.heat); self.heat = 0.; }
            (Activity::Lockpick, true) => if let Some(i) = (0..5).find(|&i| (Lock::pin(i).0 - self.at.0).abs() < 0.01) {
                if self.order[self.set] == i { self.set += 1; } else if !self.order[..self.set].contains(&i) { self.set = 0; self.drops += 1; }
                if self.set == 5 { self.opened = true; self.stop.store(true, Relaxed); }
            },
            _ => {}
        }
        self.clicks += down as u32;
        if self.kind == Activity::Gather && self.clicks == 20 { self.stop.store(true, Relaxed); }
    }
    fn aim(&mut self, x: f32, y: f32) { self.crossings += ((x - 0.5) * (self.last - 0.5) < 0.) as u32; self.last = x; self.at = (x, y); }
    fn tap(&mut self, k: Key) { if k == Key::Z { self.z += 1; self.picked.push(self.heat); self.heat = 0.; } }
    fn hold(&mut self, k: Key, down: bool) {
        if down && !self.focused() { self.sent_away = true; }
        self.held.retain(|h| *h != k);
        if down { self.held.push(k); }
    }
}

fn play(sim: &mut Sim, take_out: TakeOut) -> Status {
    let (stop, status, activity) = (sim.stop, Mutex::new(Status::default()), sim.kind);
    Rell { io: &mut *sim, activity, take_out, stop, status: &status }.run();
    assert!(!sim.down && sim.held.is_empty(), "something was left held");
    assert!(!sim.sent_away, "input went to another window");
    status.into_inner().unwrap()
}

#[test]
fn fishing_does_what_the_lamps_ask() {
    let stop = AtomicBool::new(false);
    let mut g = Sim::new(Activity::Fishing, &stop);
    let s = play(&mut g, TakeOut::Click);
    println!("{} caught in {:.0} s, wrong {:.1}% of the fight", g.caught, g.t, g.wrong / g.fight * 100.);
    assert_eq!(g.caught, 3);
    assert!(g.released && g.wrong / g.fight < 0.05 && s.casts == 3);
}

#[test]
fn fishing_lets_go_and_carries_on_after_a_pause() {
    let stop = AtomicBool::new(false);
    let mut g = Sim::new(Activity::Fishing, &stop);
    g.away = Some((15., 18.));
    let s = play(&mut g, TakeOut::Click);
    assert_eq!((g.caught, s.casts), (3, 3), "a pause must not cast again");
}

#[test]
fn cooking_takes_food_out_when_green_once_per_dish() {
    for take in [TakeOut::Click, TakeOut::Z] {
        let stop = AtomicBool::new(false);
        let mut g = Sim::new(Activity::Cooking, &stop);
        play(&mut g, take);
        assert!(g.picked.len() == 3 && g.picked.iter().all(|h| (0.55..0.75).contains(h)), "{:?}", g.picked);
        assert_eq!(g.z, if take == TakeOut::Z { 3 } else { 0 });
    }
}

#[test]
fn every_lock_order_opens_in_time() {
    let mut worst = 0f32;
    for n in 0..120 {
        // The n-th ordering of the five pins.
        let (mut left, mut k, mut order) = (vec![0, 1, 2, 3, 4], n, [0; 5]);
        for (i, o) in order.iter_mut().enumerate() { let f: usize = (1..5 - i).product(); *o = left.remove(k / f); k %= f; }
        let stop = AtomicBool::new(false);
        let mut g = Sim::new(Activity::Lockpick, &stop);
        g.order = order;
        play(&mut g, TakeOut::Click);
        assert!(g.opened, "{order:?}");
        worst = worst.max(g.t);
    }
    println!("slowest lock: {worst:.1} s");
    // The trailer's timer starts at about 50 seconds.
    assert!(worst < 45., "{worst}");
}

#[test]
fn gathering_swings_at_a_steady_pace() {
    let stop = AtomicBool::new(false);
    let mut g = Sim::new(Activity::Gather, &stop);
    play(&mut g, TakeOut::Click);
    assert!((8.0..11.).contains(&g.t), "{}", g.t);
}

/// Frames saved from the trailers. They stay on my PC, so this only runs there:
/// cargo test --test rell_seas -- --ignored
#[test]
#[ignore]
fn reads_real_footage() {
    let load = |n: &str| {
        let bytes = std::fs::read(Path::new("tests/local").join(n.to_owned() + ".png")).unwrap();
        let i = eframe::icon_data::from_png_bytes(&bytes).unwrap();
        Frame { w: i.width as usize, h: i.height as usize, data: i.rgba.chunks(4).flat_map(|p| [p[2], p[1], p[0], 255]).collect() }
    };
    use Lamp::*;
    let have = [0.28, 0.70, 0.72, 1.0];
    for (n, a, reel, d) in [("cast", Off, Green, Off), ("lure", Off, Green, Off), ("lure_start", Off, Green, Off), ("tilt_a", Green, Green, Red), ("tilt_d_stop", Red, Red, Green), ("tilt_a_stop", Green, Red, Red)] {
        let m = Meter::read(&load(n), have);
        println!("{n}: {m:?}");
        assert!(m.open && (m.a, m.reel, m.d) == (a, reel, d), "{n}");
        assert_eq!(m.fish.is_some(), a != Off, "{n}");
    }
    for (n, lo, hi) in [("oven_done", 0.6, 1.0), ("pan_half", 0.3, 0.59)] {
        let f = load(n).crop([0.34, 0.70, 0.66, 0.9967], GAUGE).unwrap();
        println!("{n}: {:?}", doneness(&f));
        assert!(doneness(&f).is_some_and(|d| (lo..=hi).contains(&d)), "{n}");
    }
    let bits = |b: [bool; 5]| b.map(|b| b as u8);
    let big = Lock::read(&load("lock_2_set"), [0.28, 0.1, 0.72, 0.1 + 0.8 * 531. / 959.]);
    println!("lock_2_set {:?}", bits(big));
    let small: Vec<_> = (0..6).map(|k| bits(Lock::read(&load(&format!("locks_{k}")), [0.40, 0.44, 0.60, 0.56]))).collect();
    println!("{small:?}");
    assert_eq!(bits(big), [1, 0, 1, 1, 1]);
    // In the last one 2, 3 and 1 are set.
    assert_eq!(small, [[1, 0, 1, 1, 1], [1, 0, 0, 1, 1], [1; 5], [1, 0, 0, 1, 1], [1, 0, 0, 1, 1], [0, 0, 0, 1, 1]]);
    // None of these is another minigame.
    assert!(!Meter::read(&load("pan_half"), [0.34, 0.70, 0.66, 1.0]).open);
}

#[test]
fn slicer_keeps_crossing_the_screen_with_the_button_held() {
    let stop = AtomicBool::new(false);
    let mut g = Sim::new(Activity::Slicer, &stop);
    (g.t, g.last) = (390., 0.5);
    play(&mut g, TakeOut::Click);
    assert!((20..40).contains(&g.crossings) && g.clicks == 1, "{} {}", g.crossings, g.clicks);
}
