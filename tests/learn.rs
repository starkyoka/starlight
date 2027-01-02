//! Recordings of made-up reels, played by a clumsy human, turned into rods.
use std::sync::{atomic::{AtomicBool, Ordering}, Mutex};
use starlight::{auto::*, engine::*, hotbar::{self, Word}, learn::*, profile::*, vision::{detect, Detection, Frame}};

#[derive(Clone)]
struct Look {
    bar: Vec<Rgb>,
    /// The bar while the fish isn't in it. Empty: it stays the same.
    out: Vec<Rgb>,
    fish: Rgb,
    width: f32,
    /// How much of the bar is paint. The rest shows what's behind it.
    paint: f32,
    edge: Option<Rgb>,
    /// Color and paint of the track, and the color of the fish above it.
    track: (Rgb, f32),
    icon: Option<Rgb>,
    /// Rows of the bar and of the fish marker.
    rows: (f32, f32),
    fish_rows: (f32, f32),
    /// The bar's width at a time of the reel, as a share of `width`.
    size: fn(f32) -> f32,
    /// Drawings on the track that never move, and their color.
    marks: Option<Rgb>,
    /// What the bar fades to in the first 12 seconds of a reel.
    fade: Option<Rgb>,
}

impl Default for Look {
    fn default() -> Self {
        Look { bar: vec![[255; 3]], out: vec![], fish: FISH, width: 0.3, paint: 1.0, edge: None, track: ([22; 3], 0.8), icon: Some([88, 101, 122]), rows: (0.837, 0.8687), fish_rows: (0.837, 0.8687), size: |_| 1.0, marks: None, fade: None }
    }
}

const FISH: Rgb = [67, 75, 91];
const TRACK: (f32, f32) = (0.3016, 0.699);
const W: usize = 1280;
const H: usize = 708;

fn noise(n: &mut u32) -> i32 {
    *n = n.wrapping_mul(1664525).wrapping_add(1013904223);
    (*n >> 24) as i32 - 128
}

/// Part of the window: a moving world with trees sliding past, behind a see-through track.
/// `reel` is the bar, the fish and how much of its color the bar has.
fn paint(l: &Look, v: Region, k: usize, t: f32, width: f32, reel: Option<(f32, f32, f32)>, flash: bool, seed: &mut u32) -> Frame {
    let (w, h) = (((v[2] - v[0]) * W as f32) as usize / k, ((v[3] - v[1]) * H as f32) as usize / k);
    let mut f = Frame { w, h, data: vec![255; w * h * 4] };
    let over = |c: [i32; 3], q: Rgb, a: f32| -> [i32; 3] { std::array::from_fn(|n| (c[n] as f32 * (1.0 - a) + q[n] as f32 * a) as i32) };
    let of = |v: &[Rgb], at: f32| v[((at * v.len() as f32) as usize).min(v.len() - 1)];
    for y in 0..h {
        let q = v[1] + (y as f32 + 0.5) / h as f32 * (v[3] - v[1]);
        for x in 0..w {
            let u = v[0] + (x as f32 + 0.5) / w as f32 * (v[2] - v[0]);
            let wave = ((u * 23.0 + t * 1.3).sin() * (q * 17.0 - t).cos() * 22.0) as i32 + noise(seed) / 40;
            let mut c = [60 + wave, 110 + wave, 150 + wave];
            // Trunks, as wide apart as a bar could be, swaying with the camera.
            let sway = (u + 0.03 * (t * 0.7).sin() + 0.02 * (t * 1.7).cos()).rem_euclid(0.11);
            if sway < 0.035 { c = [72 + wave / 2, 50 + wave / 2, 36]; }
            if flash && (u - 0.47).abs() < 0.03 && (q - 0.72).abs() < 0.03 { c = [250, 225, 20]; }
            let p = (u - TRACK.0) / (TRACK.1 - TRACK.0);
            if let (Some((bar, fish, lit)), true) = (reel, (0.0..1.0).contains(&p)) {
                if (0.837..0.8687).contains(&q) { c = over(c, l.track.0, l.track.1); }
                if let (Some(m), true) = (l.marks, (0.837..0.8687).contains(&q)) { if !(0.84..0.866).contains(&q) || (p * 21.0).fract() < 0.22 { c = m.map(i32::from); } }
                let at = (p - bar) / width;
                let dim = if l.out.is_empty() { &l.bar } else { &l.out };
                let paint = |at: f32| { let (a, b) = (of(&l.bar, at), of(dim, at)); let c = over(b.map(i32::from), a, lit); l.fade.map_or(c, |f| over(c, f, (SINCE.get() / 12.0).clamp(0.0, 1.0) * lit)).map(|v| v as u8) };
                if (0.0..1.0).contains(&at) && (l.rows.0..l.rows.1).contains(&q) {
                    c = over(c, paint(at), l.paint).map(|v| v + noise(seed) / 64);
                    if let Some(e) = l.edge { if !(0.02..=0.98).contains(&at) { c = e.map(i32::from); } }
                    // The arrows at both ends.
                    let arrow = |x: f32| (at - x).abs() + (q - 0.853).abs() * 6.0 < 0.045;
                    let down = NOW.get().map(|n| n.1);
                    if (down != Some(true) && arrow(0.12)) || (down != Some(false) && arrow(0.88)) { c = c.map(|v| v * 2 / 3); }
                }
                if (p - fish).abs() < 0.006 && (l.fish_rows.0..l.fish_rows.1).contains(&q) { c = l.fish.map(i32::from); }
                if let Some(i) = l.icon {
                    // A fish: an ellipse with a tail.
                    let (dx, dy) = ((p - fish) / 0.029, (q - 0.8045) / 0.0095);
                    if dx * dx + dy * dy < 1.0 || (dx < -0.5 && dx > -1.1 && dy.abs() < (-dx - 0.4) * 0.9) { c = i.map(|v| v as i32 + noise(seed) / 40); }
                }
                // Progress, in the bar's color.
                let done = 0.3 + 0.2 * (t * 0.5).sin();
                if let Some((done, _)) = NOW.get() {
                    // As on the real one: a dark bar that fills from the left.
                    let x = (p - 0.231) / 0.538;
                    if (0.888..0.896).contains(&q) && (0.0..1.0).contains(&x) { c = if x < done { of(&l.bar, x).map(i32::from) } else { [14, 12, 20] }; }
                } else if (0.888..0.896).contains(&q) && (0.2..0.2 + 0.6 * done).contains(&p) { c = of(&l.bar, (p - 0.2) / 0.6).map(i32::from); }
            }
            for i in 0..3 { f.data[(y * w + x) * 4 + 2 - i] = c[i].clamp(0, 255) as u8; }
        }
    }
    f
}

// How far the catch is and whether the mouse is down, which is what the arrow in the bar shows, if the game being painted has that.
thread_local! { static SINCE: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) }; }
thread_local! { static NOW: std::cell::Cell<Option<(f32, bool)>> = const { std::cell::Cell::new(None) }; }

const WHOLE: Region = [0.0, 0.0, 1.0, 1.0];

/// `blind` plays without knowing where the fish is, for the first seconds of a new rod.
fn play(l: &Look, flashes: bool, mut seed: u32, blind: bool, seconds: f32) -> (Recording, Vec<(f32, f32, f32, Frame)>) {
    let auto = Auto::new(builtin());
    let (mut r, mut truth) = (Recording::default(), vec![]);
    let (mut bar, mut v, mut t, mut lit) = (0.3f32, 0.0f32, 0.0f32, 1.0f32);
    let (mut was, mut n, mut pulse) = (false, 0, (0.0f32, false));
    let mut wide = l.width;
    while t < 5.0 + seconds {
        // Five seconds of waiting for a bite, then the reel.
        let mut held = 0.0;
        let reel = (t > 5.0).then(|| {
            for s in 0..5 {
                let now = t - 0.05 + s as f32 * 0.01;
                let fish = 0.5 + 0.3 * (now * 0.8).sin() + 0.14 * (now * 1.9).cos();
                if now > pulse.0 { pulse = (now + 0.12 + (noise(&mut seed) + 128) as f32 / 900.0, !pulse.1); }
                let next = l.width * (l.size)(now - 5.0);
                bar += (wide - next) / 2.0; // it changes around its middle
                wide = next;
                let hold = if blind { pulse.1 } else { bar + wide / 2.0 + v * 0.35 < fish + 0.06 * (now * 5.0).sin() };
                held += hold as u8 as f32 / 5.0;
                v += if hold { 1.4 } else { -1.4 } * 0.01;
                bar += v * 0.01;
                if bar < 0.0 || bar > 1.0 - wide { v *= -0.2; bar = bar.clamp(0.0, 1.0 - wide); }
                let inside = fish > bar && fish < bar + wide;
                lit = (lit + if inside { 0.08 } else { -0.08 }).clamp(0.0, 1.0);
            }
            (bar, 0.5 + 0.3 * (t * 0.8).sin() + 0.14 * (t * 1.9).cos(), lit)
        });
        let flash = flashes && t > 7.0 && t % 4.0 < 0.9;
        if flash && !was { r.presses.push(Press { t: t + 0.45, key: "E".into(), at: (0.5, 0.4) }); }
        was = flash;
        SINCE.set(t - 5.0);
        let band = paint(l, BAND, 1, t, wide, reel, flash, &mut seed);
        if let Some((b, x, _)) = reel { truth.push((b, x, wide, band.clone())); }
        let (mut small, mut look) = (None, None);
        if n % 3 == 0 {
            small = Some(paint(l, WHOLE, 5, t, wide, reel, flash, &mut seed));
            look = auto.identify(&band, BAND).filter(|_| reel.is_some());
        }
        r.shots.push(Shot { t, band, checked: small.is_some(), small, look, held, reeling: Some(reel.is_some()) });
        (t, n) = (t + 0.05, n + 1);
    }
    (r, truth)
}

fn check(name: &str, l: Look) {
    // First from a few seconds of blind play, as when Starlight meets a new rod, then from a whole reel.
    // Starlight goes on looking while it isn't sure, and doesn't ask before 14 seconds.
    let hard = ["growing", "Halibut", "Wingripper"].contains(&name);
    for (blind, tries) in [(true, if hard { vec![9.0, 12.0, 15.0] } else { vec![4.0] }), (false, vec![17.0])] {
        let mut began = std::time::Instant::now();
        let mut last = Err(String::new());
        for seconds in tries {
            let (r, _) = play(&l, false, 7, blind, seconds);
            began = std::time::Instant::now();
            last = learn_as(&r, &Auto::new(builtin()), "Apollo's Sunshot", (name == "Polaris").then_some(0.7)).map_err(|e| format!("{name} blind {blind} {seconds} s: {e}"));
            if last.is_ok() { break; }
        }
        let made = last.unwrap();
        let (p, took) = (made.rod, began.elapsed());
        // Judged on another reel than the one it learned from.
        let (other, truth) = play(&l, false, 99, false, 12.0);
        let seen: Vec<(bool, bool)> = truth.iter().map(|(b, x, wide, f)| {
            let d = detect(f, BAND, &p);
            let real = |v: f32| (p.track[0] + v * (p.track[2] - p.track[0]) - TRACK.0) / (TRACK.1 - TRACK.0);
            let d = Detection { bar: d.bar.map(|b| (real(b.0), real(b.1))), fish: d.fish.map(real) };
            (d.bar.is_some_and(|q| (q.0 - b).abs() < 0.03 && (q.1 - b - wide).abs() < 0.03), d.fish.is_some_and(|q| (q - x).abs() < 0.02))
        }).collect();
        let of = |f: &dyn Fn(&(bool, bool)) -> bool| seen.iter().filter(|s| f(s)).count() as f32 / seen.len() as f32;
        let (bar, fish, both) = (of(&|s| s.0), of(&|s| s.1), of(&|s| s.0 && s.1));
        let scenery = other.shots.iter().filter(|s| s.reeling == Some(false) && detect(&s.band, BAND, &p).complete()).count();
        println!("{name} {}: bar {:.0}% fish {:.0}% both {:.0}%, {scenery} in scenery, {} looks, fish {:?} ±{} rows {:?}, {took:.1?}, {:?}", if blind { "at first" } else { "whole reel" }, bar * 100.0, fish * 100.0, both * 100.0,
            p.shape.as_ref().map_or(0, |s| s.looks.len()), p.fish_colors, p.fish_tolerance, p.fish_track.map(|r| (r[1], r[3])), made.notes);
        // A few seconds may only have shown one of the bar's two colors.
        let width = p.shape.as_ref().map_or(l.width, |s| s.width * (p.track[2] - p.track[0]) / (TRACK.1 - TRACK.0));
        assert!((l.size)(1.0) != (l.size)(3.0) || (width - l.width).abs() < 0.03, "{name}: {width}");
        let (least, seen) = if blind { (-1.0, fish) } else { (if name == "growing" { 0.78 } else { 0.85 }, both) };
        assert!(both > least && (seen > 0.9 || name == "growing") && scenery < 5, "{name}");
        assert!(p.extras.is_empty() && p.name == "Apollo's Sunshot");
    }
}

/// Colors measured on the wiki's pictures of these rods.
fn dull(v: &[Rgb]) -> Vec<Rgb> {
    v.iter().map(|c| { let m = c.iter().map(|&v| v as u32).sum::<u32>() / 3; [(m / 3 + 20) as u8, (m / 4 + 14) as u8, (m / 5 + 12) as u8] }).collect()
}
#[test]
fn blade_of_glorp() {
    let bar: Vec<Rgb> = (0..14).map(|i| [154 + i * 4, 213 + i * 5 / 2, 119 - i / 2]).collect();
    check("Glorp", Look { out: dull(&bar), bar, fish: [83, 105, 60], width: 0.35, track: ([66, 67, 47], 0.45), icon: Some([168, 214, 120]), ..Look::default() });
}
#[test]
fn apollos_sunshot() {
    let bar: Vec<Rgb> = vec![[64, 40, 33], [90, 55, 38], [111, 68, 40], [70, 44, 32], [64, 40, 31], [74, 47, 37], [83, 52, 42], [90, 56, 45], [96, 61, 47], [84, 53, 42], [77, 49, 39], [90, 70, 42], [112, 91, 49], [64, 40, 32]];
    check("Sunshot", Look { out: bar.iter().map(|c| c.map(|v| v * 2 / 3)).collect(), bar, paint: 0.85, edge: Some([240, 180, 80]), fish: [188, 111, 62], width: 0.35, track: ([70, 46, 40], 0.7), icon: Some([201, 150, 120]), ..Look::default() });
}
#[test]
fn a_blue_gradient_with_a_black_line() {
    let bar: Vec<Rgb> = (0..12).map(|i| [187 - i * 7, 231 - i * 8, 255 - i * 6]).collect();
    check("Onirifalx", Look { out: dull(&bar), bar, fish: [0, 0, 0], icon: Some([6, 6, 8]), width: 0.5, ..Look::default() });
}
#[test]
fn a_dark_red_bar() {
    let bar: Vec<Rgb> = (0..10).map(|i| [84 - i * 5, 0, 0]).collect();
    check("Sanguine", Look { out: bar.iter().map(|c| c.map(|v| v / 2 + 8)).collect(), bar, fish: [94, 74, 73], icon: Some([88, 10, 12]), width: 0.38, ..Look::default() });
}
#[test]
fn a_grey_bar() {
    let bar: Vec<Rgb> = (0..11).map(|i: i32| [66 - (i - 5).abs() as u8 * 6; 3]).collect();
    check("Wingripper", Look { out: bar.iter().map(|c| c.map(|v| v / 2 + 6)).collect(), bar, fish: [112, 119, 119], icon: Some([14, 14, 16]), width: 0.45, ..Look::default() });
}
#[test]
fn a_bar_that_turns_grey_from_white() { check("Poseidon", Look { bar: vec![[255; 3], [255; 3], [120, 200, 255], [255; 3], [255; 3]], out: vec![[95, 92, 92]], ..Look::default() }); }
#[test]
fn an_orange_gradient_bar() { check("sun", Look { bar: (0..14).map(|i| [255, 120 + i * 9, 20 + i * 14]).collect(), ..Look::default() }); }
#[test]
fn one_solid_color_with_a_red_fish() { check("solid", Look { bar: vec![[40, 90, 220]], fish: [220, 30, 40], width: 0.22, ..Look::default() }); }
#[test]
fn a_gradient_that_ends_in_white() { check("to white", Look { bar: (0..12).map(|i| [255, 90 + i * 15, 90 + i * 15]).collect(), width: 0.35, ..Look::default() }); }
#[test]
fn hard_stripes_are_one_bar() { check("stripes", Look { bar: vec![[240, 60, 60], [250, 210, 70], [70, 200, 90]], ..Look::default() }); }
#[test]
fn a_see_through_bar_with_an_outline() { check("outline", Look { paint: 0.0, edge: Some([255, 190, 60]), fish: [230, 60, 200], ..Look::default() }); }
#[test]
fn a_plain_white_bar() { check("white", Look::default()); }
#[test]
fn a_bar_hardly_lighter_than_its_track() { check("same color", Look { bar: vec![[58, 66, 74]], fish: [200, 205, 215], ..Look::default() }); }
#[test]
fn a_bar_and_fish_of_the_same_color() { check("all orange", Look { bar: vec![[240, 150, 50]], fish: [205, 120, 30], ..Look::default() }); }
#[test]
fn a_tinted_see_through_bar() { check("glass", Look { bar: vec![[120, 220, 255]], paint: 0.3, fish: [250, 250, 250], width: 0.4, ..Look::default() }); }
#[test]
fn a_fish_marker_above_the_bar() { check("fish above", Look { bar: vec![[90, 20, 20]], fish: [250, 80, 60], rows: (0.845, 0.8687), fish_rows: (0.826, 0.8365), ..Look::default() }); }

/// The track is nearly as purple as the bar and full of drawings.
#[test]
fn a_bar_as_purple_as_its_track() {
    check("Halibut", Look { bar: vec![[92, 74, 170], [84, 70, 158], [92, 74, 170]], out: vec![[70, 56, 130]], fish: [12, 12, 14], width: 0.4, track: ([44, 38, 150], 1.0), marks: Some([92, 96, 220]), icon: Some([220, 220, 215]), ..Look::default() });
}
#[test]
fn an_orange_bar_on_an_orange_track() {
    check("Cheeto", Look { bar: vec![[255, 168, 10], [240, 130, 0], [255, 180, 30], [235, 120, 0], [255, 168, 10]], fish: [74, 82, 100], width: 0.2, track: ([176, 88, 10], 1.0), ..Look::default() });
}
#[test]
fn a_patterned_bar_on_a_bright_red_track() {
    check("MiguRod", Look { bar: (0..24).map(|i| if i % 3 == 1 { [250, 226, 180] } else { [226, 146, 66] }).collect(), fish: [255, 222, 214], width: 0.4, track: ([214, 52, 74], 1.0), icon: Some([250, 196, 190]), ..Look::default() });
}
#[test]
fn a_bar_over_most_of_the_track() {
    let bar: Vec<Rgb> = vec![[40, 170, 215], [90, 215, 225], [127, 236, 236], [127, 236, 236], [90, 215, 225], [40, 170, 215]];
    check("Polaris", Look { out: bar.iter().map(|c| c.map(|v| v / 3 + 10)).collect(), bar, fish: [8, 20, 36], width: 0.7, track: ([4, 8, 16], 0.9), icon: Some([40, 150, 200]), ..Look::default() });
}
#[test]
fn a_bar_that_keeps_growing() { check("growing", Look { bar: vec![[40, 90, 220], [70, 130, 240]], out: vec![[36, 44, 66]], width: 0.25, size: |t| 1.0 + t.max(0.0) * 0.13, ..Look::default() }); }
#[test]
fn a_bar_that_shrinks_and_comes_back() { check("shrinking", Look { bar: (0..12).map(|i| [90 + i * 10, 220, 120]).collect(), out: vec![[40, 62, 44]], width: 0.42, size: |t| 1.0 - t.max(0.0) % 8.0 * 0.08, ..Look::default() }); }

#[test]
fn a_key_is_tied_to_what_appeared() {
    let l = Look { bar: vec![[255, 170, 40]], ..Look::default() };
    let made = learn(&play(&l, true, 7, false, 17.0).0, &Auto::new(builtin()), "Sun").map_err(|e| e.to_string()).unwrap();
    println!("{:?} {:?}", made.rod.extras, made.notes);
    assert_eq!(made.rod.extras.len(), 1);
    let e = &made.rod.extras[0];
    assert!(e.act == Act::Press("E".into()) && e.colors[0][0] > 230 && e.colors[0][2] < 60);
}

#[test]
fn scenery_is_never_taken_for_a_bar() {
    for known in [true, false] {
        let mut r = play(&Look::default(), false, 3, false, 1.0).0;
        r.shots.retain(|s| s.t < 4.9);
        for (i, s) in r.shots.iter_mut().enumerate() {
            s.reeling = known.then_some(i > 20);
            s.held = (i / 7 % 2) as f32;
        }
        match learn(&r, &Auto::new(builtin()), "x") {
            Ok(m) => panic!("made {:?}", m.rod),
            Err(e) => println!("{e}"),
        }
    }
}

#[test]
fn a_recording_survives_being_saved() {
    let mut r = play(&Look::default(), true, 3, false, 3.0).0;
    r.shots.truncate(30);
    let to = std::env::temp_dir().join(format!("starlight-test-{}.bin", std::process::id()));
    r.save(&to).unwrap();
    let q = Recording::load(&to).unwrap();
    std::fs::remove_file(&to).unwrap();
    assert!(q.shots.len() == 30 && q.presses.len() == r.presses.len() && q.shots[29].band.data == r.shots[29].band.data && q.shots[29].reeling == r.shots[29].reeling);
}

/// A game where a rod nobody knows has to be cast, shaken and reeled in.
struct Game<'a> {
    look: &'a Look,
    name: &'static str,
    t: f32,
    down: bool,
    /// Since when the line is out, and how many shakes it had.
    line: Option<(f32, u32)>,
    /// When the reel opened, the bar, its speed, its light, and the progress.
    reel: Option<(f32, f32, f32, f32, f32)>,
    caught: u32,
    lost: u32,
    /// From this much progress on, the controls are turned around. 2 is never.
    turns: f32,
    turned: bool,
    /// Casting or shaking while a reel is open would be a mistake.
    seed: u32,
    stop: &'a AtomicBool,
}

impl Game<'_> {
    fn wide(&self) -> f32 { self.look.width * (self.look.size)(self.reel.map_or(0.0, |r| self.t - r.0)) }
    fn fish(&self, t: f32) -> f32 { 0.5 + 0.28 * (t * 0.8).sin() + 0.12 * (t * 1.9).cos() }
}

impl Io for &mut Game<'_> {
    fn now(&self) -> f32 { self.t }
    fn real_time(&self) -> bool { false }
    fn sleep(&mut self, s: f32) {
        let end = self.t + s.max(0.001);
        while self.t < end {
            let dt = (end - self.t).min(0.005);
            self.t += dt;
            let (fish, wide) = (self.fish(self.t), self.wide());
            if let Some((_, bar, v, lit, done)) = &mut self.reel {
                self.turned |= *done >= self.turns;
                *v += if self.down ^ self.turned { 1.4 } else { -1.4 } * dt;
                *bar += *v * dt;
                if *bar < 0.0 || *bar > 1.0 - wide { *v *= -0.2; *bar = bar.clamp(0.0, 1.0 - wide); }
                let inside = fish > *bar && fish < *bar + wide;
                *lit = (*lit + if inside { dt * 8.0 } else { -dt * 8.0 }).clamp(0.0, 1.0);
                *done += if inside { 0.1 } else { -0.05 } * dt;
                if *done <= 0.0 || *done >= 1.0 {
                    if *done >= 1.0 { self.caught += 1 } else { self.lost += 1 }
                    (self.reel, self.line, self.turned) = (None, None, false);
                }
            }
        }
        if self.t > 400.0 { self.stop.store(true, Ordering::Relaxed); }
    }
    fn focused(&self) -> bool { true }
    fn grab(&mut self, r: Region) -> Option<Frame> {
        self.sleep(0.012);
        NOW.set(self.reel.filter(|_| self.turns < 2.0).map(|r| (r.4, self.down)));
        let reel = self.reel.map(|(_, bar, _, lit, _)| (bar, self.fish(self.t), lit));
        SINCE.set(self.reel.map_or(0.0, |r| self.t - r.0));
        Some(paint(self.look, r, 1, self.t, self.wide(), reel, false, &mut self.seed))
    }
    fn mouse(&mut self, down: bool) {
        if self.down && !down && self.line.is_none() && self.reel.is_none() { self.line = Some((self.t, 0)); }
        self.down = down;
    }
    fn aim(&mut self, _: f32, _: f32) {}
    fn hold(&mut self, _: Key, _: bool) {}
    fn tap(&mut self, k: Key) {
        self.sleep(0.015);
        if let (Key::Enter, Some((at, n)), None) = (k, &mut self.line, self.reel) {
            if self.t > *at + 2.5 { *n += 1; }
            if *n > 15 { self.reel = Some((self.t, 0.35, 0.0, 1.0, 0.35)); }
        }
    }
    fn read(&mut self, r: Region, _: usize) -> Option<(Frame, Vec<Word>)> {
        self.sleep(0.08);
        let word = |t: &str, x: f32, y: f32| Word { text: t.into(), x0: x - 20.0, y0: y, x1: x + 20.0, y1: y + 10.0 };
        let words = if r == hotbar::WINDOW || self.reel.is_some() { vec![] } else {
            self.name.split(' ').enumerate().map(|(i, t)| word(t, 40.0, 10.0 + 12.0 * i as f32)).chain([word("Equipment", 110.0, 20.0), word("Bag", 110.0, 32.0)]).collect()
        };
        Some((Frame { w: 640, h: 80, data: vec![255; 640 * 80 * 4] }, words))
    }
}

fn meet(hotbar: &'static str, name: &str, look: &Look, custom: Vec<Profile>) { meet_turning(hotbar, name, look, custom, 2.0) }

fn meet_turning(hotbar: &'static str, name: &str, look: &Look, custom: Vec<Profile>, turns: f32) {
    let (stop, status) = (AtomicBool::new(false), Mutex::new(Status::default()));
    let mut g = Game { look, name: hotbar, t: 0.0, down: false, line: None, reel: None, caught: 0, lost: 0, turns, turned: false, seed: 5, stop: &stop };
    Engine::new(&mut g, builtin()[0].clone(), &stop, &status).with_auto(builtin(), custom).run();
    let s = status.into_inner().unwrap();
    let (caught, lost, t) = (g.caught, g.lost, g.t);
    let made = s.made.expect("it asks at the end");
    let l = made.result.as_ref().map_err(|e| format!("{name}: {e} after {t:.0} s, {caught} caught, {lost} lost")).unwrap();
    println!("{name}: asked after {t:.0} s and {} casts, {caught} caught, {lost} lost, sure {:.0}%, {} looks", s.casts, l.sure * 100.0, l.rod.shape.as_ref().map_or(0, |s| s.looks.len()));
    assert!(l.rod.name == name && made.name == name && !g.down);
    assert!(caught >= 1 && s.casts <= 4, "{name}");
    // Then the finished macro has to catch fish with it.
    let (stop, status) = (AtomicBool::new(false), Mutex::new(Status::default()));
    let mut g = Game { look, name: hotbar, t: 250.0, down: false, line: None, reel: None, caught: 0, lost: 0, turns, turned: false, seed: 9, stop: &stop };
    Engine::new(&mut g, builtin()[0].clone(), &stop, &status).with_auto(builtin(), vec![l.rod.clone()]).run();
    let s = status.into_inner().unwrap();
    if let Some(shape) = &l.rod.shape {
        let calm = (0..200).filter(|i| { let d = detect(&paint(look, BAND, 1, 7.0 + *i as f32 * 0.37, look.width, None, false, &mut 3), BAND, &l.rod); d.bar.is_some() }).count();
        println!("{name}: bar seen in {calm} of 200 empty pictures, width {}, left {:?} right {:?}", shape.width, shape.looks[0].left, shape.looks[0].right);
    }
    println!("{name}: {} casts, {} reels, {} timeouts, fish {:?} ±{} {:?}", s.casts, s.reels, s.timeouts, l.rod.fish_colors, l.rod.fish_tolerance, l.rod.fish_track);
    println!("{name}: then {} caught, {} lost in 150 s as {:?}", g.caught, g.lost, s.rod);
    assert!(g.caught >= 7 && g.lost == 0 && s.rod.as_deref() == Some(name), "{name}");
}

fn glorp() -> Look {
    let bar: Vec<Rgb> = (0..14).map(|i| [154 + i * 4, 213 + i * 5 / 2, 119 - i / 2]).collect();
    Look { out: dull(&bar), bar, fish: [83, 105, 60], width: 0.35, track: ([66, 67, 47], 0.45), icon: Some([168, 214, 120]), ..Look::default() }
}

#[test]
fn it_learns_glorp_alone_and_replaces_the_old_one() {
    // What the first recorder made of it.
    let old = Profile { name: "Immortal Blade Of Glorp".into(), track: [0.3016, 0.861, 0.699, 0.87], bar_track: Some([0.3016, 0.861, 0.699, 0.87]), fish_track: Some([0.3016, 0.871, 0.699, 0.882]), ..Profile::default() };
    assert!(old.outdated() && !builtin().iter().any(Profile::outdated));
    meet("Immortal Blade Of Glorp", "Blade Of Glorp", &glorp(), vec![old]);
}
#[test]
fn it_learns_a_brown_see_through_bar_alone() {
    let bar: Vec<Rgb> = vec![[64, 40, 33], [90, 55, 38], [111, 68, 40], [70, 44, 32], [64, 40, 31], [74, 47, 37], [83, 52, 42], [90, 56, 45], [96, 61, 47], [84, 53, 42], [77, 49, 39], [90, 70, 42], [112, 91, 49], [64, 40, 32]];
    meet("Blessed Apollo's Sunshot", "Apollo's Sunshot", &Look { out: bar.iter().map(|c| c.map(|v| v * 2 / 3)).collect(), bar, paint: 0.85, edge: Some([240, 180, 80]), fish: [188, 111, 62], width: 0.35, track: ([70, 46, 40], 0.7), icon: Some([201, 150, 120]), ..Look::default() }, vec![]);
}
#[test]
fn it_learns_a_bar_that_turns_grey_alone() {
    meet("Poseidon's Lance", "Poseidon's Lance", &Look { bar: vec![[255; 3], [255; 3], [120, 200, 255], [255; 3], [255; 3]], out: vec![[95, 92, 92]], ..Look::default() }, vec![]);
}
#[test]
fn it_learns_a_dark_red_bar_alone() {
    let bar: Vec<Rgb> = (0..10).map(|i| [84 - i * 5, 0, 0]).collect();
    meet("Tryhard Sanguine Spire", "Sanguine Spire", &Look { out: bar.iter().map(|c| c.map(|v| v / 2 + 8)).collect(), bar, fish: [94, 74, 73], icon: Some([88, 10, 12]), width: 0.38, ..Look::default() }, vec![]);
}
#[test]
fn it_learns_a_plain_white_bar_alone() {
    meet("Kraken Rod", "Kraken Rod", &Look::default(), vec![]);
}

/// As the Luminescent Oath: white, then smaller and smaller and a dark blue, and brown without the fish.
fn luminescent() -> Look {
    Look { bar: vec![[241; 3]], out: vec![[77, 62, 48]], fade: Some([18, 28, 66]), width: 0.4, size: |t| 1.0 - (t.max(0.0) / 15.0).min(1.0) * 0.6, track: ([12, 10, 9], 0.93), ..Look::default() }
}
#[test]
fn a_bar_that_shrinks_and_fades_to_dark_blue() { check("fading", luminescent()); }
#[test]
fn it_learns_a_bar_that_shrinks_and_fades_alone() { meet("Kraken Rod", "Kraken Rod", &luminescent(), vec![]); }
#[test]
fn it_learns_bars_that_fade_to_other_colors_alone() {
    for to in [[120, 20, 24], [24, 70, 30], [255, 150, 80], [60, 20, 80]] {
        meet("Kraken Rod", "Kraken Rod", &Look { fade: Some(to), width: 0.35, size: |_| 1.0, ..luminescent() }, vec![]);
    }
}
/// It's built in now, and what the first recorder made of it is left aside.
#[test]
fn luminescent_oath_is_played_without_learning() {
    let t = [0.246, 0.861, 0.754, 0.87];
    let old = Profile { name: "Luminescent Oath".into(), track: t, bar_track: Some(t), fish_track: Some([0.246, 0.829, 0.754, 0.837]), ..Profile::default() };
    for custom in [vec![], vec![old]] {
        let (stop, status, look) = (AtomicBool::new(false), Mutex::new(Status::default()), luminescent());
        let mut g = Game { look: &look, name: "Luminescent Oath", t: 250.0, down: false, line: None, reel: None, caught: 0, lost: 0, turns: 2.0, turned: false, seed: 5, stop: &stop };
        Engine::new(&mut g, builtin()[0].clone(), &stop, &status).with_auto(builtin(), custom).run();
        println!("Luminescent Oath: {} caught, {} lost", g.caught, g.lost);
        let s = status.lock().unwrap();
        assert!(g.caught >= 7 && g.lost == 0 && s.made.is_none() && s.rod.as_deref() == Some("Luminescent Oath"));
    }
}

/// Nobody else turns the controls around, and it has a player of its own. One that was learned
/// before that was built in must not get in its way.
#[test]
fn dreambreaker_is_not_learned() {
    let saved = |made| vec![Profile { name: "Dreambreaker".into(), made, ..Profile::default() }];
    for (custom, learn) in [(vec![], false), (saved(3), false), (saved(0), false), (vec![], true), (saved(0), true)] {
        let (stop, status) = (AtomicBool::new(false), Mutex::new(Status::default()));
        let look = Look::default();
        let mut g = Game { look: &look, name: "Dreambreaker", t: 385.0, down: false, line: None, reel: None, caught: 0, lost: 0, turns: 2.0, turned: false, seed: 5, stop: &stop };
        let mut e = Engine::new(&mut g, builtin()[0].clone(), &stop, &status).with_auto(builtin(), custom);
        if learn { e = e.learning("My rod 3".into()); }
        e.run();
        assert_eq!(e.profile.reel_style, ReelStyle::Dreambreaker);
        let s = status.lock().unwrap();
        assert!(s.made.is_none() && s.learning.is_none() && s.rod.as_deref() == Some("Dreambreaker"));
    }
}
/// A skin in other colors, which the built-in macro for the rod can't see.
#[test]
fn a_built_in_rod_that_looks_different_is_learned_again() {
    let bar: Vec<Rgb> = (0..8).map(|i| [225, 170 + i * 6, 40 + i * 4]).collect();
    meet("Tryhard Rod", "Tryhard Rod", &Look { out: dull(&bar), bar, fish: [90, 60, 20], width: 0.17, ..Look::default() }, vec![]);
}

/// Looks into a real recording: RECORDING=file cargo test --release --test learn a_real -- --ignored --nocapture
#[test]
#[ignore]
fn a_real_recording() {
    let r = Recording::load(std::path::Path::new(&std::env::var("RECORDING").unwrap())).unwrap();
    println!("{} shots, {} reeling, {} presses, {:?}", r.shots.len(), r.shots.iter().filter(|s| s.reeling == Some(true)).count(), r.presses.len(), r.name);
    match learn(&r, &Auto::new(builtin()), "test") {
        Ok(m) => println!("{:?} {:?} {}", m.rod, m.notes, m.sure),
        Err(e) => println!("{e}"),
    }
}
