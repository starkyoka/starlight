//! Rods that do more than follow a fish, in a made-up reel. How the real ones look and move is
//! partly a guess, so this proves the logic works, not the tuning.
use starlight::{engine::*, profile::*, vision::Frame};
use std::sync::{atomic::{AtomicBool, Ordering}, Mutex};

#[derive(Clone, Copy, PartialEq)]
enum Kind { Plain, Flip, Charge, Fall, Slash }

struct Game<'a> {
    kind: Kind,
    t: f32,
    down: bool,
    held: f32,
    stage: u8,
    presses: u32,
    bar: f32,
    vel: f32,
    width: f32,
    accel: f32,
    reel_t: f32,
    inside: u32,
    ticks: u32,
    charge: f32,
    rate: f32,
    shots: u32,
    /// Falling things and slashes: where, and how far along.
    thing: Option<(f32, f32)>,
    made: u32,
    count: u32,
    touched: u32,
    edges: u32,
    shown: Option<Frame>,
    /// How far the catch is when the controls turn around.
    turns: f32,
    stop: &'a AtomicBool,
}

impl Game<'_> {
    fn random(&self) -> f32 { ((self.made + self.shots * 3 + self.edges) as f32 * 0.618).fract() }
    fn fish(&self) -> f32 { Self::fish_at(self.reel_t) }
    fn fish_at(t: f32) -> f32 {
        (0.5 + 0.27 * (t * 0.7).sin() + 0.12 * (t * 1.7).sin()).clamp(0.02, 0.98)
    }
    fn color(&self, x: f32, y: f32, t: Region) -> Rgb {
        if self.stage != 2 { return [90, 140, 60]; }
        let f = (x - t[0]) / (t[2] - t[0]);
        let (l, r) = (self.bar - self.width / 2., self.bar + self.width / 2.);
        if y >= t[1] && y < t[3] && (0. ..1.).contains(&f) {
            if (f - self.fish()).abs() < 0.006 { return [67, 75, 91]; }
            if let (Kind::Slash, Some((at, _))) = (self.kind, self.thing) { if (f - at).abs() < 0.04 { return [230, 40, 60]; } }
            return if f > l && f < r { [255; 3] } else { [25, 28, 33] };
        }
        if self.kind == Kind::Flip && (0.888..0.896).contains(&y) && (0.3935..0.6065).contains(&x) {
            return if (x - 0.3935) / 0.213 < (self.reel_t / 20.).min(1.) { [240; 3] } else { [16, 14, 22] };
        }
        if self.kind == Kind::Charge && (0.819..0.829).contains(&y) {
            let m = (f - l) / (r - l);
            if (0.14..0.86).contains(&m) { return if (m - 0.14) / 0.72 < self.charge { [120, 220, 250] } else { [30, 34, 60] }; }
        }
        if let (Kind::Fall, Some((at, gone))) = (self.kind, self.thing) {
            if (f - at).abs() < 0.02 && (y - 0.6 - gone * 0.24).abs() < 0.014 { return [250, 200, 60]; }
        }
        // Scenery that isn't all one color.
        if ((x * 40.) as i32 + (y * 30.) as i32) % 2 == 0 { [70, 110, 140] } else { [80, 118, 150] }
    }
    fn step(&mut self, dt: f32) {
        self.t += dt;
        if self.t > 120. { self.stop.store(true, Ordering::Relaxed); }
        if self.stage == 0 && self.down { self.held += dt; }
        if self.stage != 2 { return; }
        self.reel_t += dt;
        let right = self.down ^ (self.kind == Kind::Flip && self.reel_t / 20. > self.turns);
        self.vel += if right { self.accel } else { -self.accel } * dt;
        self.bar += self.vel * dt;
        let h = self.width / 2.;
        if self.bar < h || self.bar > 1. - h { self.bar = self.bar.clamp(h, 1. - h); self.vel *= -0.4; }
        let inside = (self.fish() - self.bar).abs() < h;
        if self.reel_t > 1.5 { self.ticks += 1; self.inside += inside as u32; }
        if self.down { self.charge += self.rate * dt; if self.charge > 1. { (self.charge, self.rate) = (1., -self.rate.abs()); } }
        if let Some((at, gone)) = &mut self.thing {
            *gone += dt / if self.kind == Kind::Fall { 1.6 } else { 0.9 };
            if *gone > 1. {
                let reach = if self.kind == Kind::Slash { 0.04 } else { 0. };
                // One right on the fish can't be dodged.
                let fair = self.kind != Kind::Slash || (*at - Self::fish_at(self.reel_t)).abs() > 0.08;
                self.count += fair as u32;
                self.touched += (fair && (*at - self.bar).abs() < h + reach) as u32;
                self.thing = None;
            }
        } else if (self.reel_t * 0.45).fract() < 0.05 && self.reel_t > 2. && matches!(self.kind, Kind::Fall | Kind::Slash) {
            self.made += 1;
            // Near enough to the fish that there's a choice.
            let off = if self.kind == Kind::Slash { (0.65 + 0.35 * self.random()) * h * if self.made % 2 == 0 { 1. } else { -1. } } else { (self.random() - 0.5) * 2. * h };
            self.thing = Some(((self.fish() + off).clamp(0.05, 0.95), 0.));
        }
        if self.reel_t > 30. { self.stop.store(true, Ordering::Relaxed); }
    }
}

impl Io for &mut Game<'_> {
    fn now(&self) -> f32 { self.t }
    fn sleep(&mut self, s: f32) {
        let n = (s / 0.002).ceil().max(1.) as u32;
        for _ in 0..n { self.step(s.max(0.001) / n as f32); }
    }
    fn focused(&self) -> bool { true }
    fn real_time(&self) -> bool { false }
    fn grab(&mut self, v: Region) -> Option<Frame> {
        let t = Profile::default().track;
        let (w, h) = (((v[2] - v[0]) * 1920.) as usize, ((v[3] - v[1]) * 1057.) as usize);
        let mut data = Vec::with_capacity(w * h * 4);
        for j in 0..h {
            for i in 0..w {
                let c = self.color(v[0] + (i as f32 + 0.5) / 1920., v[1] + (j as f32 + 0.5) / 1057., t);
                data.extend([c[2], c[1], c[0], 255]);
            }
        }
        let next = Frame { w, h, data };
        let seen = self.shown.replace(next.clone()).filter(|s| (s.w, s.h) == (w, h));
        self.sleep(0.016);
        Some(seen.unwrap_or(next))
    }
    fn mouse(&mut self, down: bool) {
        if self.stage == 0 && self.down && !down && self.held > 0.3 { (self.stage, self.presses) = (1, 0); }
        if !down { self.held = 0.; }
        if self.stage == 2 && down != self.down {
            let h = self.width / 2.;
            if (self.fish() - self.bar).abs() < h {
                self.edges += 1;
                if !down && self.charge >= 0.8 { self.shots += 1; }
            }
            if !down { (self.charge, self.rate) = (0., 0.8 + 0.5 * self.random()); }
        }
        self.down = down;
    }
    fn aim(&mut self, _: f32, _: f32) {}
    fn hold(&mut self, _: Key, _: bool) {}
    fn tap(&mut self, k: Key) {
        if self.stage == 1 && k == Key::Enter {
            self.presses += 1;
            if self.presses > 12 { self.stage = 2; self.reel_t = 0.; }
        }
        self.sleep(0.015);
    }
}

struct Played { on_fish: f32, shots: u32, count: u32, touched: u32, edges: u32 }

fn play(rod: &str, kind: Kind, width: f32, accel: f32) -> Played { play_turning(rod, kind, width, accel, 0.4) }

fn play_turning(rod: &str, kind: Kind, width: f32, accel: f32, turns: f32) -> Played {
    let stop = AtomicBool::new(false);
    let mut g = Game { kind, t: 0., down: false, held: 0., stage: 0, presses: 0, bar: 0.5, vel: 0., width, accel, reel_t: 0., inside: 0, ticks: 0,
        charge: 0., rate: 1., shots: 0, thing: None, made: 0, count: 0, touched: 0, edges: 0, shown: None, turns, stop: &stop };
    let status = Mutex::new(Status::default());
    Engine::new(&mut g, Profile { name: rod.into(), ..Default::default() }, &stop, &status).run();
    let p = Played { on_fish: g.inside as f32 / g.ticks.max(1) as f32, shots: g.shots, count: g.count, touched: g.touched, edges: g.edges };
    println!("{rod} width {width} accel {accel}: on fish {:.3}, {} shots, {} of {} touched, {} presses", p.on_fish, p.shots, p.touched, p.count, p.edges);
    p
}

#[test]
fn controls_that_turn_around_are_noticed() {
    for accel in [1.2, 1.8, 3.0] {
        // Known from the wiki, and found out without it.
        for (rod, least) in [("Another New Rod", 0.9), ("Some New Rod", 0.88)] {
            assert!(play(rod, Kind::Flip, 0.4, accel).on_fish > least, "{rod} {accel}");
            assert!(play(rod, Kind::Plain, 0.4, accel).on_fish > 0.97, "{rod} {accel} without");
        }
    }
}

/// Any other rod that does this is noticed from the bar alone.
#[test]
fn turning_around_at_any_time_is_noticed() {
    for turns in [0.4, 0.45, 0.5, 0.6] {
        // The wiki's recording of it has 0.4.
        for accel in [0.4, 1.2, 2.4] {
            assert!(play_turning("Some New Rod", Kind::Flip, 0.53, accel, turns).on_fish > 0.8, "{turns} {accel}");
        }
    }
}

#[test]
fn a_meter_is_charged_and_let_go_in_time() {
    for accel in [1.2, 1.8] {
        let (with, without) = (play("Maelstrom", Kind::Charge, 0.45, accel), play("Some New Rod", Kind::Charge, 0.45, accel));
        // The faster the bar, the sooner it has to turn around, whether the meter is full or not.
        assert!(with.shots >= if accel < 1.5 { 8 } else { 5 } && without.shots < 2, "{accel}");
        assert!(with.on_fish > 0.93, "{accel}");
    }
}

#[test]
fn falling_things_are_caught() {
    let (with, without) = (play("Santa's Miracle Rod", Kind::Fall, 0.35, 1.8), play("Some New Rod", Kind::Fall, 0.35, 1.8));
    assert!(with.touched * 10 >= with.count * 8 && with.touched * without.count > without.touched * with.count);
    assert!(with.on_fish > 0.95);
}

#[test]
fn slashes_are_dodged() {
    let (mut with, mut without) = (0, 0);
    for (width, accel) in [(0.3, 1.8), (0.4, 1.8), (0.4, 1.3), (0.3, 2.6)] {
        let p = play("MiguRod", Kind::Slash, width, accel);
        assert!(p.on_fish > 0.93, "{width} {accel}");
        with += p.touched;
        without += play("Some New Rod", Kind::Slash, width, accel).touched;
    }
    println!("{with} against {without}");
    assert!(with * 3 < without * 2, "{with} {without}");
}

/// For rods like Requiem, where every press and release is worth progress.
#[test]
fn steering_presses_often() {
    let p = play("Requiem", Kind::Plain, 0.4, 1.8);
    assert!(p.edges >= 200 && p.on_fish > 0.95);
}
