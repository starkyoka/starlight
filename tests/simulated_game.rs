//! Runs the real engine against a fake reel. The physics are a guess at
//! Fisch's, so this proves the logic works, not the in-game tuning.
use starlight::{engine::*, profile::*, vision::{detect, Frame}};
use std::sync::{atomic::{AtomicBool, Ordering}, Mutex};

const W: usize = 762;
const H: usize = 28;

struct Game<'a> {
    t: f32,
    down: bool,
    held: f32,
    stage: u8, // 0 idle, 1 shaking, 2 reel
    presses: u32,
    bar: f32,
    vel: f32,
    width: f32,
    /// Bar pops 70% wider every 6 s, then shrinks back, like Fabulous.
    pops: Option<f32>,
    accel: f32,
    reel_t: f32,
    inside: u32,
    ticks: u32,
    done: u32,
    goal: u32,
    colors: (Rgb, Rgb),
    unfocus: Option<(f32, f32)>,
    down_unfocused: bool,
    shown: Frame,
    stop: &'a AtomicBool,
}

impl<'a> Game<'a> {
    fn new(stop: &'a AtomicBool, width: f32, accel: f32, colors: (Rgb, Rgb)) -> Self {
        Game { t: 0., down: false, held: 0., stage: 0, presses: 0, bar: 0.5, vel: 0., width, pops: None, accel, reel_t: 0.,
            inside: 0, ticks: 0, done: 0, goal: 3, colors, unfocus: None, down_unfocused: false,
            shown: Frame::default(), stop }
    }
    fn fish(&self) -> f32 {
        let t = self.reel_t;
        (0.5 + 0.3 * (t * 0.9).sin() + 0.17 * (t * 2.1).sin()).clamp(0.02, 0.98)
    }
    fn draw(&self) -> Frame {
        let mut data = Vec::with_capacity(W * H * 4);
        for _ in 0..H {
            for x in 0..W {
                let f = (x as f32 + 0.5) / W as f32;
                let c = if self.stage != 2 { [90, 140, 60] }
                    else if (f - self.fish()).abs() < 0.006 { self.colors.1 }
                    else if (f - self.bar).abs() < self.width / 2. { self.colors.0 }
                    else { [25, 28, 33] };
                data.extend([c[2], c[1], c[0], 255]);
            }
        }
        Frame { w: W, h: H, data }
    }
    fn step(&mut self, dt: f32) {
        self.t += dt;
        if self.t > 400. { self.stop.store(true, Ordering::Relaxed); }
        if self.stage == 0 && self.down { self.held += dt; }
        if self.stage == 2 {
            self.reel_t += dt;
            if let Some(w) = self.pops {
                self.width = w * (1. + 0.7 * (1. - (self.reel_t % 6.) / 2.).max(0.));
            }
            self.vel += if self.down { self.accel } else { -self.accel } * dt;
            self.bar += self.vel * dt;
            let h = self.width / 2.;
            if self.bar < h || self.bar > 1. - h {
                self.bar = self.bar.clamp(h, 1. - h);
                self.vel *= -0.4;
            }
            if self.reel_t > 1.5 {
                self.ticks += 1;
                self.inside += ((self.fish() - self.bar).abs() < h) as u32;
            }
            if self.reel_t > 15. {
                self.stage = 0;
                self.done += 1;
                if self.done >= self.goal { self.stop.store(true, Ordering::Relaxed); }
            }
        }
    }
}

impl Io for &mut Game<'_> {
    fn now(&self) -> f32 { self.t }
    fn sleep(&mut self, s: f32) {
        let n = (s / 0.002).ceil().max(1.) as u32;
        for _ in 0..n { self.step(s.max(0.001) / n as f32); }
    }
    fn focused(&self) -> bool { self.unfocus.is_none_or(|(a, b)| self.t < a || self.t > b) }
    fn grab(&mut self, _: Region) -> Option<Frame> {
        // One frame of delay, 60 fps.
        let next = self.draw();
        let seen = std::mem::replace(&mut self.shown, next);
        self.sleep(0.016);
        Some(if seen.w == 0 { self.shown.clone() } else { seen })
    }
    fn mouse(&mut self, down: bool) {
        if down && !self.focused() { self.down_unfocused = true; }
        if self.stage == 0 && self.down && !down && self.held > 0.3 { self.stage = 1; self.presses = 0; }
        if !down { self.held = 0.; }
        self.down = down;
    }
    fn aim(&mut self, _: f32, _: f32) {}
    fn hold(&mut self, _: Key, _: bool) {}
    fn tap(&mut self, k: Key) {
        if self.stage == 1 && k == Key::Enter {
            self.presses += 1;
            if self.presses > 12 { self.stage = 2; self.reel_t = 0.; self.bar = 0.5; self.vel = 0.; }
        }
        self.sleep(0.015);
    }
}

const WHITE: (Rgb, Rgb) = ([255, 255, 255], [67, 75, 91]);

fn play(game: &mut Game, profile: Profile) -> (Status, f32) {
    let (stop, status) = (game.stop, Mutex::new(Status::default()));
    Engine::new(&mut *game, profile, stop, &status).run();
    assert!(!game.down, "mouse left held");
    let s = status.into_inner().unwrap();
    (s, game.inside as f32 / game.ticks.max(1) as f32)
}

#[test]
fn completes_catches_across_control_and_speed() {
    let results = grid(Profile::default().lookahead);
    println!("(accel, bar width, % on fish): {results:?}");
    // At 0.8 the fish out-accelerates the bar (peak about 1.0), so perfect
    // tracking is impossible. That known weak spot gets a lower floor.
    assert!(results.iter().all(|r| r.2 > if r.0 < 1. { 50. } else { 95. }), "{results:?}");
}

#[test]
fn custom_colors_work_and_wrong_colors_do_not() {
    let pink = ([240, 90, 200], [20, 200, 120]);
    let stop = AtomicBool::new(false);
    let mut g = Game::new(&stop, 0.2, 1.5, pink);
    g.stage = 2;
    assert!(!detect(&g.draw(), Profile::default().track, &Profile::default()).complete());
    g.stage = 0;
    let rod = Profile { bar_colors: vec![pink.0], fish_colors: vec![pink.1], ..Default::default() };
    assert!(play(&mut g, rod).1 > 0.85);
}

#[test]
fn losing_focus_mid_reel_releases_and_resumes_without_recasting() {
    let stop = AtomicBool::new(false);
    let mut g = Game::new(&stop, 0.2, 1.5, WHITE);
    g.goal = 1;
    g.unfocus = Some((8., 10.));
    let (s, _) = play(&mut g, Profile::default());
    assert!(!g.down_unfocused);
    assert_eq!((g.done, s.casts), (1, 1));
}

#[test]
fn recasts_when_nothing_bites() {
    let stop = AtomicBool::new(false);
    let mut g = Game::new(&stop, 0.2, 1.5, WHITE);
    let rod = Profile { shake_mode: ShakeMode::Wait, shake_timeout: 5., ..Default::default() };
    let (s, _) = play(&mut g, rod);
    assert!(s.casts > 10 && s.reels == 0);
}

#[test]
fn keeps_hold_of_a_bar_that_pops_wider() {
    let stop = AtomicBool::new(false);
    let mut g = Game::new(&stop, 0.3, 1.5, WHITE);
    g.pops = Some(0.3);
    let on_fish = play(&mut g, Profile::default()).1;
    println!("popping bar: {on_fish}");
    assert!(on_fish > 0.95, "{on_fish}");
}

/// A Stellarwave reel drawn from the real shapes. A press only counts on the
/// sign the counter asks for.
struct Signs<'a> {
    t: f32,
    down: bool,
    cursor: (f32, f32),
    lit: usize,
    wrong: u32,
    /// The window, how big its reel is next to a 1920 wide one, and how much lower it sits.
    size: (f32, f32),
    unit: f32,
    lower: f32,
    stop: &'a AtomicBool,
}

impl Signs<'_> {
    /// Where a slot is, in pixels.
    fn slot(&self, k: usize) -> (f32, f32) {
        (self.size.0 / 2. + (k as f32 - 5.5) * 87.27 * self.unit, self.stars() + 137. * self.unit)
    }
    fn stars(&self) -> f32 { self.size.1 * (0.7398 + self.lower) }
}

const ORDER: [usize; 12] = [7, 4, 11, 2, 10, 1, 5, 9, 0, 3, 8, 6]; // sign in each slot

impl Io for &mut Signs<'_> {
    fn now(&self) -> f32 { self.t }
    fn sleep(&mut self, s: f32) {
        self.t += s.max(0.001);
        if self.t > 60. { self.stop.store(true, Ordering::Relaxed); }
    }
    fn focused(&self) -> bool { true }
    fn grab(&mut self, v: Region) -> Option<Frame> {
        self.sleep(0.016);
        let shapes = include_bytes!("../rods-builtin/zodiac.bin");
        let (w, h) = (((v[2] - v[0]) * self.size.0) as usize, ((v[3] - v[1]) * self.size.1) as usize);
        let mut data = Vec::with_capacity(w * h * 4);
        for j in 0..h {
            for i in 0..w {
                // As in a 1920 by 1057 window.
                let (x, y) = ((v[0] * self.size.0 + i as f32 + 0.5 - self.size.0 / 2.) / self.unit + 960., (v[1] * self.size.1 + j as f32 + 0.5 - self.stars()) / self.unit + 782.);
                let mut c = [12, 0, 16];
                if (888. ..950.).contains(&y) && (520. ..1400.).contains(&x) { c = [208, 160, 202]; }
                if (880. ..950.).contains(&y) && (x - 960.).abs() < 6. { c = [165, 216, 236]; }
                let near = ((x - 960.) / 87.27 + 5.5).round().clamp(0., 11.) as usize;
                for (k, &n) in ORDER.iter().enumerate().filter(|o| o.0.abs_diff(near) < 2) {
                    let (a, b) = (x - 960. - (k as f32 - 5.5) * 87.27 + 42., y - 919. + 38.);
                    if a >= 0. && b >= 0. && a < 84. && b < 76. {
                        let bit = (n * 76 + b as usize) * 84 + a as usize;
                        if shapes[bit / 8] >> (7 - bit % 8) & 1 == 1 { c = if n < self.lit { [250; 3] } else { [135, 99, 171] }; }
                    }
                }
                if (y - 782.).abs() < 30. {
                    for n in 0..12 {
                        if ((x - 960. - 65.35 * (n as f32 - 5.5)).abs() / 30.).sqrt() + ((y - 782.).abs() / 30.).sqrt() < 1. { c = if n < self.lit { [252; 3] } else { [0x3e, 0x23, 0x63] }; }
                    }
                }
                data.extend([c[2], c[1], c[0], 255]);
            }
        }
        Some(Frame { w, h, data })
    }
    fn mouse(&mut self, down: bool) {
        let over = (0..12).find(|&k| { let s = self.slot(k); (s.0 - self.cursor.0 * self.size.0).abs() < 20. * self.unit && (s.1 - self.cursor.1 * self.size.1).abs() < 20. * self.unit });
        if let (true, false, Some(k)) = (down, self.down, over) {
            if ORDER[k] == self.lit {
                self.lit += 1;
                if self.lit == 12 { self.stop.store(true, Ordering::Relaxed); }
            } else if ORDER[k] > self.lit {
                self.wrong += 1;
            }
        }
        self.down = down;
    }
    fn aim(&mut self, x: f32, y: f32) { self.cursor = (x, y); }
    fn hold(&mut self, _: Key, _: bool) {}
    fn tap(&mut self, _: Key) {}
}

#[test]
fn stellarwave_clicks_all_twelve_signs_in_order() {
    let cases = [((1920., 1057.), 1., 0.), ((2560., 1440.), 4. / 3., 0.), ((2560., 1369.), 4. / 3., 0.004), ((2560., 1440.), 1.25, -0.015), ((1920., 1080.), 0.94, 0.02),
        ((1366., 705.), 0.711, 0.), ((1280., 800.), 0.667, 0.01), ((3440., 1400.), 1.5, 0.01)];
    std::thread::scope(|s| for (size, unit, lower) in cases {
        s.spawn(move || {
            let stop = AtomicBool::new(false);
            let mut g = Signs { t: 0., down: false, cursor: (0., 0.), lit: 0, wrong: 0, size, unit, lower, stop: &stop };
            let mut rod = builtin().into_iter().find(|p| p.name == "Stellarwave").unwrap();
            // The bar and the fish are where the signs are.
            let pixel = |y: f32| (g.stars() + (y - 782.) * unit) / size.1;
            (rod.bar_track, rod.fish_track) = (Some([0.246, pixel(902.), 0.754, pixel(937.)]), Some([0.246, pixel(880.), 0.754, pixel(887.)]));
            let status = Mutex::new(Status::default());
            Engine::new(&mut g, rod, &stop, &status).run();
            println!("{size:?} x{unit}: lit {} wrong {} after {:.1} s", g.lit, g.wrong, g.t);
            assert_eq!((g.lit, g.wrong), (12, 0), "{size:?} x{unit}");
        });
    });
}

#[test]
fn builtin_rods_parse() {
    assert!(!builtin().is_empty());
}

/// Tuning aid: cargo test --release -- --ignored --nocapture
#[test]
#[ignore]
fn sweep_braking() {
    for lookahead in [0.03, 0.05, 0.08, 0.12, 0.18] {
        println!("brake {lookahead}: {:?}", grid(lookahead));
    }
}

/// Percent of time on the fish for each accel and bar width, one thread per case.
fn grid(lookahead: f32) -> Vec<(f32, f32, f32)> {
    std::thread::scope(|scope| {
        let mut jobs = vec![];
        for accel in [0.8, 1.5, 3.0] {
            for width in [0.12, 0.2, 0.35] {
                jobs.push(scope.spawn(move || {
                    let stop = AtomicBool::new(false);
                    let mut g = Game::new(&stop, width, accel, WHITE);
                    let (s, inside) = play(&mut g, Profile { lookahead, ..Default::default() });
                    assert_eq!((g.done, s.casts), (3, 3));
                    (accel, width, (inside * 1000.).round() / 10.)
                }));
            }
        }
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    })
}

/// The real reference pictures, put back where the Python macro watched them.
#[test]
fn lullaby_clicks_each_lit_section_once() {
    use starlight::special::Metronome;
    for melody in 0..6 {
        let (dim, lit, off) = (metronome_frame(melody, false, true, 0.0), metronome_frame(melody, true, true, 0.0), metronome_frame(melody, false, false, 0.0));
        let v = Metronome::VIEW;
        let mut m = Metronome::new(melody);
        assert!(m.active(&dim, v) && m.active(&lit, v) && !m.active(&off, v), "melody {melody}");
        let want = [3, 1, 1, 1, 2, 2][melody];
        assert_eq!([m.update(&dim, v), m.update(&lit, v), m.update(&lit, v), m.update(&dim, v), m.update(&lit, v)], [0, want, 0, 0, want], "melody {melody}");
    }
}

/// The pictures may have been saved without a title bar, about 3 px lower.
#[test]
fn lullaby_tolerates_a_missing_title_bar() {
    use starlight::special::Metronome;
    for melody in 0..6 {
        for dy in [0.0016, 0.0032] {
            let (dim, lit, off) = (metronome_frame(melody, false, true, dy), metronome_frame(melody, true, true, dy), metronome_frame(melody, false, false, dy));
            let v = Metronome::VIEW;
            let mut m = Metronome::new(melody);
            let active = [m.active(&dim, v), m.active(&lit, v), !m.active(&off, v)];
            let clicks = [m.update(&dim, v), m.update(&lit, v), m.update(&dim, v), m.update(&lit, v)];
            println!("melody {melody} shift {dy}: active {active:?} clicks {clicks:?}");
            let want = [3, 1, 1, 1, 2, 2][melody];
            assert!(active == [true; 3] && clicks == [0, want, 0, want], "melody {melody} shift {dy}");
        }
    }
}

fn metronome_frame(melody: usize, lit: bool, on: bool, dy: f32) -> Frame {
    use starlight::special::Metronome;
    let v = Metronome::VIEW;
    let (w, h) = (((v[2] - v[0]) * 1920.) as usize, ((v[3] - v[1]) * 1057.) as usize);
    let mut f = Frame { w, h, data: vec![40; w * h * 4] };
    let refs = include_bytes!("../rods-builtin/lullaby.bin");
    let mut paste = |area: Region, picture: usize| {
        let at = (melody * 8 + picture) * 3072;
        for y in 0..h {
            for x in 0..w {
                let (fx, fy) = (v[0] + (x as f32 + 0.5) / w as f32 * (v[2] - v[0]), v[1] + (y as f32 + 0.5) / h as f32 * (v[3] - v[1]) - dy);
                if fx >= area[0] && fx < area[2] && fy >= area[1] && fy < area[3] {
                    let u = (((fx - area[0]) / (area[2] - area[0]) * 32.) as usize).min(31);
                    let t = (((fy - area[1]) / (area[3] - area[1]) * 32.) as usize).min(31);
                    let s = at + (t * 32 + u) * 3;
                    let d = (y * w + x) * 4;
                    (f.data[d], f.data[d + 1], f.data[d + 2]) = (refs[s + 2], refs[s + 1], refs[s]);
                }
            }
        }
    };
    paste(Metronome::REEL, on as usize);
    for (i, a) in Metronome::new(melody).sections().iter().enumerate() {
        paste(*a, 2 + i * 2 + lit as usize);
    }
    f
}

/// A 1920x1057 window with the bar physics of `Game`, painted the way the
/// recordings of these rods look.
struct Stage<'a> {
    kind: &'static str,
    t: f32,
    down: bool,
    bar: f32,
    vel: f32,
    width: f32,
    on_fish: u32,
    ticks: u32,
    /// Notes or zones that came up, and how many the bar got.
    rounds: (u32, u32),
    judged: i32,
    stop: &'a AtomicBool,
}

const SYMBOLS: [usize; 6] = [2, 0, 1, 1, 2, 0]; // 0 square, 1 triangle, 2 circle

impl Stage<'_> {
    fn fish(&self) -> f32 { 0.5 + 0.22 * (self.t * 0.8).sin() + 0.1 * (self.t * 1.9).sin() }
    /// Round number and seconds into it.
    fn round(&self) -> (usize, f32) { ((self.t / 5.) as usize, self.t % 5.) }
    fn note_x(&self) -> f32 { [0.3, 0.72, 0.2, 0.55, 0.85, 0.4][self.round().0 % 6] }
    /// Which symbol each of the three zones has this round.
    fn zones(&self) -> [(f32, usize); 3] {
        let r = self.round().0;
        [0.2, 0.44, 0.75].map(|x| x).iter().enumerate().map(|(i, &x)| (x, (i + r) % 3)).collect::<Vec<_>>().try_into().unwrap()
    }
    fn step(&mut self, dt: f32) {
        self.t += dt;
        if self.t > 30. { self.stop.store(true, Ordering::Relaxed); return; }
        self.vel += if self.down { 1.5 } else { -1.5 } * dt;
        self.bar += self.vel * dt;
        if self.kind == "Ruinous Oath" { self.width = (0.38 - 0.1 * (self.t % 6.)).max(0.15); }
        let h = self.width / 2.;
        if self.bar < h || self.bar > 1. - h { self.bar = self.bar.clamp(h, 1. - h); self.vel *= -0.4; }
        // The engine casts first, which takes about 2 s.
        if self.t > 3. { self.ticks += 1; self.on_fish += ((self.fish() - self.bar).abs() < h) as u32; }
        let (r, s) = self.round();
        let (due, at) = match self.kind {
            "Pinion's Aria" => (3.4, self.note_x()),
            "Noiseform" => (4.5, self.zones().iter().find(|z| z.1 == SYMBOLS[r % 6]).unwrap().0),
            _ => return,
        };
        if s >= due && self.judged < r as i32 {
            self.judged = r as i32;
            self.rounds.0 += 1;
            self.rounds.1 += ((at - self.bar).abs() < h - 0.02) as u32;
        }
    }
    fn paint(&self, v: Region) -> Frame {
        let (w, h) = (((v[2] - v[0]) * 1920.).round() as usize, ((v[3] - v[1]) * 1057.).round() as usize);
        let mut f = Frame { w, h, data: [96u8, 80, 66, 255].repeat(w * h) };
        let (ox, oy) = (v[0] * 1920., v[1] * 1057. + 23.); // recordings have a 23 px title bar
        let mut area = |x0: f32, y0: f32, x1: f32, y1: f32, c: Rgb, keep: &dyn Fn(f32, f32) -> bool| {
            for y in (y0 - oy).max(0.) as usize..((y1 - oy).max(0.) as usize).min(h) {
                for x in (x0 - ox).max(0.) as usize..((x1 - ox).max(0.) as usize).min(w) {
                    if keep(x as f32 + ox, y as f32 + oy) { f.data[(y * w + x) * 4..][..3].copy_from_slice(&[c[2], c[1], c[0]]); }
                }
            }
        };
        let all = |_: f32, _: f32| true;
        let track = builtin().into_iter().find(|p| p.name == self.kind).unwrap().track;
        let x = |v: f32| (track[0] + v * (track[2] - track[0])) * 1920.;
        let (l, r, fish) = (x(self.bar - self.width / 2.), x(self.bar + self.width / 2.), x(self.fish()));
        let (n, s) = self.round();
        match self.kind {
            "Ruinous Oath" => {
                let white = (255. * (1. - (self.t % 6.) / 2.3)).max(0.) as u8;
                area(x(0.), 908., x(1.), 942., [2, 3, 4], &all);
                area(l, 906., r, 943., if (fish - (l + r) / 2.).abs() < (r - l) / 2. { [252, white, white] } else { [72, 56, 44] }, &all);
                area(fish - 5., 895., fish + 5., 955., [66, 74, 91], &all);
                // Slashes cut across the fish half of the time.
                if self.t % 0.6 < 0.3 { area(fish - 20., 912., fish + 20., 930., [6, 0, 0], &all); }
            }
            "Pinion's Aria" => {
                area(x(0.), 916., x(1.), 948., [172, 176, 208], &all);
                area(l, 910., r, 950., [190, 190, 253], &all);
                area(fish - 4., 895., fish + 4., 956., [202, 139, 250], &all);
                if s > 2. && s < 3.4 {
                    let (cx, y) = (x(self.note_x()), 30. + 870. * ((s - 2.) / 1.4).powf(1.15));
                    area(cx - 21., y + 45., cx + 4., y + 68., [184, 206, 255], &all);
                    area(cx - 2., y, cx + 5., y + 60., [200, 195, 255], &all);
                    area(cx - 2., y, cx + 21., y + 14., [214, 186, 250], &all);
                }
            }
            _ => {
                area(x(0.) - 20., 900., x(1.) + 20., 960., [2, 6, 4], &all);
                area(l, 915., r, 946., [112, 252, 143], &all);
                area(l, 943., r, 946., [82, 172, 108], &all);
                area(l + 2.5, 917., r - 2.5, 946., [8, 6, 8], &all);
                area(fish - 11., 961., fish + 11., 967., [130, 244, 182], &all);
                let mut symbol = |k: usize, cx: f32, cy: f32, half: f32, c: Rgb| {
                    area(cx - half, cy - half, cx + half, cy + half, c, &|x, y| match k {
                        0 => true,
                        1 => (x - cx).abs() < (y - cy + half) / 2.,
                        _ => (x - cx).hypot(y - cy) < half,
                    });
                };
                for i in 0..3 {
                    let on = s - 1.2 - 0.3 * i as f32;
                    if (0. ..0.05).contains(&on) {
                        let k = SYMBOLS[n % 6];
                        symbol(k, 960., 580., 144., [[210, 210, 210], [12, 12, 12], [40, 250, 120]][k]);
                    }
                }
                if (2.3..4.5).contains(&s) {
                    for (at, k) in self.zones() {
                        let c = x(at);
                        area(c - 46., 912., c + 46., 943., [[90, 90, 90], [8, 8, 8], [24, 128, 68]][k], &all);
                    }
                    for (at, k) in self.zones() { let c = x(at); Self::icon(&mut area, k, c); }
                }
            }
        }
        f
    }
    fn icon(area: &mut dyn FnMut(f32, f32, f32, f32, Rgb, &dyn Fn(f32, f32) -> bool), k: usize, cx: f32) {
        area(cx - 9., 919., cx + 9., 937., [250; 3], &|x, y| match k {
            0 => true,
            1 => (x - cx).abs() < (y - 919.) / 2. + 1.5,
            _ => (x - cx).hypot(y - 928.) < 9.,
        });
    }
}

impl Io for &mut Stage<'_> {
    fn now(&self) -> f32 { self.t }
    fn sleep(&mut self, s: f32) {
        let n = (s / 0.002).ceil().max(1.) as u32;
        for _ in 0..n { self.step(s.max(0.001) / n as f32); }
    }
    fn focused(&self) -> bool { true }
    fn grab(&mut self, v: Region) -> Option<Frame> {
        let f = self.paint(v);
        self.sleep(0.02);
        Some(f)
    }
    fn mouse(&mut self, down: bool) { self.down = down; }
    fn aim(&mut self, _: f32, _: f32) {}
    fn hold(&mut self, _: Key, _: bool) {}
    fn tap(&mut self, _: Key) {}
}

/// Percent of time on the fish, rounds met out of rounds, and the engine's own count.
fn stage(kind: &'static str) -> (f32, (u32, u32), u32) {
    let stop = AtomicBool::new(false);
    let mut g = Stage { kind, t: 0., down: false, bar: 0.5, vel: 0., width: 0.31, on_fish: 0, ticks: 0, rounds: (0, 0), judged: -1, stop: &stop };
    let rod = builtin().into_iter().find(|p| p.name == kind).unwrap();
    let status = Mutex::new(Status::default());
    Engine::new(&mut g, rod, &stop, &status).run();
    let r = (100. * g.on_fish as f32 / g.ticks as f32, g.rounds, status.into_inner().unwrap().clicks);
    println!("{kind}: {r:?}");
    r
}

#[test]
fn ruinous_keeps_the_fish_while_the_bar_reddens_and_shrinks() {
    assert!(stage("Ruinous Oath").0 > 90.);
}

#[test]
fn pinion_catches_every_note() {
    let (on_fish, (came, got), counted) = stage("Pinion's Aria");
    assert!(got == came && came == 6 && counted == got && on_fish > 75., "{on_fish} {got}/{came} {counted}");
}

#[test]
fn noiseform_goes_to_the_announced_zone() {
    let (on_fish, (came, got), _) = stage("Noiseform");
    assert!(got == came && came >= 5 && on_fish > 70., "{on_fish} {got}/{came}");
}
