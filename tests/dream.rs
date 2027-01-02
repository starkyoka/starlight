//! Dreambreaker in a made-up reel that looks and pushes as in a real recording of it: hardly at
//! all around 40% of the catch. How the controls turn around there can't be seen in a recording,
//! so each way it could be is played.
use starlight::{engine::*, profile::*, vision::Frame};
use std::sync::{atomic::{AtomicBool, Ordering}, Mutex};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Rule {
    /// Turned around after 40%, and the arrow shows where the bar is pushed.
    Turned,
    /// The same, but the arrow shows the mouse, as in the wiki's older recording.
    Older,
    /// Only weak around 40%, never turned around.
    Weak,
    /// Turned around at half, and back at 40%.
    Half,
}

struct Game<'a> {
    rule: Rule, t: f32, down: bool, late: Vec<(f32, bool)>, held: bool, stage: u8, line: f32, presses: u32,
    bar: f32, v: f32, fish: f32, goal: f32, next: f32, done: f32, turned: bool, opened: f32,
    caught: u32, lost: u32, inside: f32, all: f32, seed: u32, slash: (f32, f32, f32), size: (f32, f32), wide: f32, reels: u32, stop: &'a AtomicBool,
}

impl Game<'_> {
    fn random(&mut self) -> f32 { self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223); (self.seed >> 8) as f32 / 16777216.0 }
    fn step(&mut self, dt: f32) {
        self.t += dt;
        if self.t > 400.0 { self.stop.store(true, Ordering::Relaxed); }
        // The game gets the mouse a little later.
        while self.late.first().is_some_and(|l| self.t - l.0 > 0.03) { self.held = self.late.remove(0).1; }
        if self.stage != 2 || self.t - self.opened < 1.0 { return; }
        self.turned = match self.rule {
            Rule::Weak => false,
            Rule::Half => self.done > if self.turned { 0.4 } else { 0.5 },
            _ => self.done > 0.4,
        };
        let right = self.held ^ self.turned;
        self.v += if right { 1.0 } else { -1.0 } * ((self.done - 0.4).abs() * 4.0).min(0.9) * dt;
        self.bar += self.v * dt;
        let h = self.wide / 2.0;
        if self.bar < h || self.bar > 1.0 - h { self.bar = self.bar.clamp(h, 1.0 - h); self.v *= -0.45; }
        if self.t > self.next {
            self.goal = 0.07 + 0.86 * self.random();
            self.next = self.t + 2.0 + 3.0 * self.random();
        }
        self.fish += ((self.goal - self.fish) * 1.0).clamp(-0.3, 0.3) * dt;
        if self.t > self.slash.0 + 0.5 { self.slash = (self.t + 0.3 * self.random(), self.fish + 0.1 * (self.random() - 0.5), 1.0 - 2.0 * self.random()); }
        let inside = (self.fish - self.bar).abs() < h;
        self.all += dt;
        if inside { self.inside += dt; }
        self.done += if inside { 0.17 } else { -0.08 } * dt;
        if self.done >= 1.0 || self.done <= 0.0 {
            if self.done >= 1.0 { self.caught += 1 } else { self.lost += 1 }
            self.stage = 0;
            if self.caught + self.lost >= self.reels { self.stop.store(true, Ordering::Relaxed); }
        }
    }
}

impl Io for &mut Game<'_> {
    fn now(&self) -> f32 { self.t }
    fn real_time(&self) -> bool { false }
    fn sleep(&mut self, s: f32) { let n = (s / 0.004).ceil().max(1.0) as u32; for _ in 0..n { self.step(s.max(0.001) / n as f32); } }
    fn focused(&self) -> bool { true }
    fn grab(&mut self, v: Region) -> Option<Frame> {
        let (w, h) = (((v[2] - v[0]) * self.size.0) as usize, ((v[3] - v[1]) * self.size.1) as usize);
        let u = self.size.1 / 1440.0;
        let mut data = Vec::with_capacity(w * h * 4);
        let inside = (self.fish - self.bar).abs() < self.wide / 2.0;
        let right = if self.rule == Rule::Older { self.held } else { self.held ^ self.turned };
        for j in 0..h {
            let y = (v[1] * self.size.1 + j as f32 + 0.5 - 0.861 * self.size.1) / u;
            for i in 0..w {
                let x = (v[0] * self.size.0 + i as f32 + 0.5 - self.size.0 / 2.0) / u;
                let k = ((i * 7919 + j * 104729) % 17) as i32 - 8;
                let mut c = [45 + k, 75 + k, 118 + k];
                if self.stage == 2 {
                    let p = x / 1035.0 + 0.5;
                    if y.abs() < 21.0 && (0.0..1.0).contains(&p) { c = [11, 19, 29]; }
                    let (l, r) = ((self.bar - self.wide / 2.0 - 0.5) * 1035.0, (self.bar + self.wide / 2.0 - 0.5) * 1035.0);
                    if y.abs() < 26.0 && x >= l && x < r {
                        c = if inside { [241; 3] } else if self.done > 0.3 { [77, 71, 58] } else { [82, 57, 47] };
                        let arrow = |a: f32| (x - a).abs() < 19.0 && (y.abs() < 3.5 || ((x - a).abs() > 8.0 && y.abs() < 12.0 && (x - a).abs() < 14.0));
                        if (!right && arrow(l + 55.0)) || (right && arrow(r - 55.0)) { c = [131; 3]; }
                    }
                    if (x - (self.fish - 0.5) * 1035.0).abs() < 5.0 && y.abs() < 41.0 { c = [66, 74, 90]; }
                    if self.t > self.slash.0 {
                        let (a, b) = ((x - (self.slash.1 - 0.5) * 1035.0), y);
                        if (b - a * self.slash.2).abs() < 9.0 * (1.0 + self.slash.2.abs()) && a.abs() < 110.0 { c = [0; 3]; }
                    }
                    if (74.0..80.0).contains(&y) && x.abs() < 276.0 { c = if (x + 276.0) / 550.0 < self.done { [255; 3] } else { [10, 17, 27] }; }
                }
                data.extend([c[2].clamp(0, 255) as u8, c[1].clamp(0, 255) as u8, c[0].clamp(0, 255) as u8, 255]);
            }
        }
        self.sleep(0.014);
        Some(Frame { w, h, data })
    }
    fn mouse(&mut self, down: bool) {
        if down != self.down {
            if self.stage == 0 { if down { self.line = self.t } else if self.t - self.line > 0.3 { (self.stage, self.presses) = (1, 0) } }
            let t = self.t;
            self.late.push((t, down));
        }
        self.down = down;
    }
    fn aim(&mut self, _: f32, _: f32) {}
    fn hold(&mut self, _: Key, _: bool) {}
    fn tap(&mut self, k: Key) {
        self.sleep(0.01);
        if self.stage == 1 && k == Key::Enter {
            self.presses += 1;
            if self.presses > 6 { (self.stage, self.opened, self.bar, self.v, self.fish, self.goal, self.done, self.turned, self.next) = (2, self.t, 0.5, 0.0, 0.5, 0.5, 0.2, false, self.t + 1.5); }
        }
    }
}

#[test]
fn it_is_caught_however_the_controls_turn() {
    std::thread::scope(|s| for rule in [Rule::Turned, Rule::Older, Rule::Weak, Rule::Half] {
        for (seed, size, wide) in [(5, (2560.0, 1440.0), 0.53), (77, (1920.0, 1057.0), 0.53), (901, (1920.0, 1080.0), 0.45)] {
            s.spawn(move || {
                let stop = AtomicBool::new(false);
                let mut g = Game { rule, t: 0.0, down: false, late: vec![], held: false, stage: 0, line: 0.0, presses: 0, bar: 0.5, v: 0.0, fish: 0.5, goal: 0.5, next: 0.0, done: 0.0, turned: false,
                    opened: 0.0, caught: 0, lost: 0, inside: 0.0, all: 0.0, seed, slash: (0.0, 0.5, 0.3), size, wide, reels: 12, stop: &stop };
                let rod = starlight::profile::builtin().into_iter().find(|p| p.name == "Dreambreaker").unwrap();
                let status = Mutex::new(Status::default());
                Engine::new(&mut g, rod, &stop, &status).run();
                println!("{rule:?} {size:?} bar {wide}: {} caught, {} lost, fish in the bar {:.0}%", g.caught, g.lost, g.inside / g.all * 100.0);
                assert!(g.caught >= 11, "{rule:?} {size:?}");
            });
        }
    });
}

/// Picked by hand with Auto off, a plain one that was saved earlier is played the right way too.
#[test]
fn a_saved_plain_one_is_not_used() {
    let (stop, status) = (AtomicBool::new(false), Mutex::new(Status::default()));
    let mut g = Game { rule: Rule::Turned, t: 0.0, down: false, late: vec![], held: false, stage: 0, line: 0.0, presses: 0, bar: 0.5, v: 0.0, fish: 0.5, goal: 0.5, next: 0.0, done: 0.0, turned: false,
        opened: 0.0, caught: 0, lost: 0, inside: 0.0, all: 0.0, seed: 9, slash: (0.0, 0.5, 0.3), size: (2560.0, 1440.0), wide: 0.53, reels: 3, stop: &stop };
    let saved = Profile { name: "Dreambreaker".into(), ..Profile::default() };
    Engine::new(&mut g, saved, &stop, &status).run();
    assert_eq!((g.caught, g.lost), (3, 0));
}
