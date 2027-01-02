//! Auto against real Lullaby screenshots and drawn reels of every rod.
use starlight::{auto::*, engine::*, hotbar::*, ocr::Reader, profile::*, vision::Frame};
use std::sync::{atomic::{AtomicBool, Ordering}, Mutex};

const HAVE: Region = [0.24, 0.66, 0.76, 0.92];
/// How many sections each screenshot's melody has.
const SECTIONS: [usize; 6] = [3, 1, 1, 1, 2, 2];

fn screenshot(i: usize) -> Frame {
    picture(&format!("lullaby-{i}"))
}

fn picture(name: &str) -> Frame {
    let png = std::fs::read(format!("{}/tests/reels/{name}.png", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let im = eframe::icon_data::from_png_bytes(&png).unwrap();
    let data = im.rgba.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]).collect();
    Frame { w: im.width as usize, h: im.height as usize, data }
}

fn shrink(f: &Frame, k: f32) -> Frame {
    let (w, h) = ((f.w as f32 * k) as usize, (f.h as f32 * k) as usize);
    let data = (0..w * h).flat_map(|i| {
        let c = f.rgb(((i % w) as f32 / k) as usize, ((i / w) as f32 / k) as usize);
        [c[2], c[1], c[0], 255]
    }).collect();
    Frame { w, h, data }
}

#[test]
fn real_screenshots_look_like_lullaby() {
    let auto = Auto::new(builtin());
    for i in 0..6 {
        for k in [1.0, 0.75, 0.534] {
            let f = shrink(&screenshot(i), k);
            assert_eq!(auto.identify(&f, HAVE).map(|r| auto.rods[r].name.as_str()), Some("Lullaby"), "screenshot {i} at {k}");
        }
    }
}

/// Distance from the middle of Lullaby's arc, and degrees from its left end.
fn polar(f: &Frame, have: Region, x: usize, y: usize) -> (f32, f32) {
    let (w, h) = (f.w as f32 / (have[2] - have[0]), f.h as f32 / (have[3] - have[1]));
    let dx = (x as f32 + have[0] * w) * 2560.0 / w - 1281.0;
    let dy = 1204.0 - (y as f32 + have[1] * h) * 1417.0 / h;
    (dx.hypot(dy), 180.0 - dy.atan2(dx).to_degrees())
}

/// The screenshot with every section dim or lit, at the brightness measured in the game.
fn lighting(i: usize, lit: bool) -> Frame {
    let mut f = screenshot(i);
    for y in 0..f.h {
        for x in 0..f.w {
            if (168.0..219.0).contains(&polar(&f, HAVE, x, y).0) {
                let p = &mut f.data[(y * f.w + x) * 4..][..3];
                let top = *p.iter().max().unwrap();
                if top > 150 {
                    let k = if lit { 245.0 } else { 192.0 } / top as f32;
                    p.iter_mut().for_each(|v| *v = (*v as f32 * k) as u8);
                }
            }
        }
    }
    f
}

#[test]
fn every_real_pattern_is_clicked_once_per_lighting() {
    for (i, want) in SECTIONS.into_iter().enumerate() {
        let (dim, lit) = (lighting(i, false), lighting(i, true));
        let (mut arc, mut t) = (Arc::default(), 0.0);
        let mut show = |f: &Frame, n: usize| (0..n).map(|_| { t += 0.02; arc.update(t, f, HAVE) }).sum::<usize>();
        let got = [show(&dim, 30), show(&lit, 8), show(&dim, 8), show(&lit, 8), show(&dim, 8)];
        println!("screenshot {i}: {got:?}");
        assert_eq!(got, [0, want, 0, want, 0], "screenshot {i}");
    }
}

/// A moving pendulum over sections that could be anywhere, like a melody nobody has measured.
#[test]
fn made_up_patterns_work_with_a_swinging_pendulum() {
    for zones in [vec![(40., 60.)], vec![(20., 32.), (80., 100.), (130., 145.)], vec![(12., 88.)], vec![(60., 74.), (100., 114.)]] {
        for period in [1.6, 3.2] {
            let (mut arc, mut hits, mut wrong, mut passes) = (Arc::default(), 0, 0, 0);
            let mut inside = vec![false; zones.len()];
            for n in 0..(12.0 / 0.02) as usize {
                let t = n as f32 * 0.02;
                let needle = 90.0 + 85.0 * (t * std::f32::consts::TAU / period).sin();
                let (w, h) = (832, 230);
                let mut f = Frame { w, h, data: vec![130; w * h * 4] };
                for y in 0..h {
                    for x in 0..w {
                        let (r, a) = polar(&f, HAVE, x, y);
                        if !(168.0..219.0).contains(&r) { continue }
                        let zone = zones.iter().find(|z| (z.0..z.1).contains(&a));
                        let mut v = zone.map_or(0, |z| if (z.0..z.1).contains(&needle) { 245 } else { 192 });
                        let off = (a - needle).abs();
                        if (4.0..5.5).contains(&off) { v = 0 } else if (5.5..7.0).contains(&off) { v = 255 }
                        f.data[(y * w + x) * 4..][..3].fill(v);
                    }
                }
                let mut due = 0;
                for (z, was) in zones.iter().zip(&mut inside) {
                    let now = (z.0..z.1).contains(&needle);
                    due += (now && !*was && t > 1.0) as usize;
                    *was = now;
                }
                let clicks = arc.update(t, &f, HAVE);
                if t > 1.0 {
                    passes += due;
                    hits += clicks;
                    wrong += (clicks > 0 && !inside.contains(&true)) as usize;
                }
            }
            println!("{zones:?} every {period} s: {hits} clicks for {passes} passes, {wrong} off a section");
            assert!(wrong == 0 && hits.abs_diff(passes) <= 1, "{zones:?} {period}");
        }
    }
}

/// The hotbar picture where it sits in a 2560x1417 window.
fn strip(i: usize) -> Frame {
    let (p, w, h) = (picture(&format!("hotbar-{i}")), 1280, 212);
    let mut f = Frame { w, h, data: vec![70; w * h * 4] };
    for y in 0..p.h {
        f.data[((y + h - p.h - 8) * w + 320) * 4..][..p.w * 4].copy_from_slice(&p.data[y * p.w * 4..][..p.w * 4]);
    }
    f
}

fn names() -> Vec<String> {
    builtin().into_iter().map(|p| p.name).collect()
}

#[test]
fn the_rod_is_read_from_real_hotbars() {
    let (reader, names) = (Reader::new().expect("Windows can read text"), names());
    for i in 0..2 {
        let f = strip(i);
        let start = std::time::Instant::now();
        let words = reader.read(&f, ZOOM).unwrap();
        let took = start.elapsed();
        let (n, x) = find_rod(&words, names.iter().map(String::as_str)).expect("a rod");
        println!("hotbar {i}: {} at {x}, {took:?}", names[n]);
        assert_eq!(names[n], "Noiseform");
        assert!(holding_another(&f, x), "slot 2 is outlined, not the rod");
        assert!(!holding_another(&f, x + 70.0), "slot 2 itself is held");
        assert!(!bag_open(&words));
    }
}

#[test]
fn a_new_rod_is_named_without_its_enchant() {
    let (reader, mut names) = (Reader::new().unwrap(), names());
    names.retain(|n| n != "Noiseform");
    for i in 0..2 {
        let f = strip(i);
        let words = reader.read(&f, ZOOM).unwrap();
        assert_eq!(unknown_rod(&f, &words, names.iter().map(String::as_str)).as_deref(), Some("Noiseform"), "hotbar {i}");
    }
}

#[test]
fn only_the_first_slot_is_the_rod() {
    let (reader, ours) = (Reader::new().unwrap(), names());
    for i in 0..2 {
        let f = strip(i);
        let mut words = reader.read(&f, ZOOM).unwrap();
        let at = |t: &str, x: f32, y: f32| Word { text: t.into(), x0: x - 25.0, y0: y - 6.0, x1: x + 25.0, y1: y + 6.0 };
        // A notice above the hotbar, a chat line beside it, and an item in a later slot.
        for (x, y) in [(640.0, 20.0), (365.0, 60.0), (90.0, 160.0), (790.0, 172.0), (640.0, 130.0)] {
            words.push(at("Luminous", x, y));
        }
        words.push(at("Lullaby", 640.0, 30.0));
        let slot = first_slot(&f, &words);
        println!("{i}: {:?}", slot.iter().map(|w| &w.text).collect::<Vec<_>>());
        assert_eq!(rod_in_hand(&f, &slot).map(|r| r.0), Some("Noiseform"));
        assert_eq!(find_rod(&slot, ours.iter().map(String::as_str)).map(|r| ours[r.0].as_str()), Some("Noiseform"));
    }
    assert!(first_slot(&strip(0), &[Word { text: "Luminous".into(), x0: 300.0, y0: 150.0, x1: 380.0, y1: 165.0 }]).is_empty());
}

/// A hotbar with a rod nobody has made yet.
struct Stranger<'a> { t: f32, sent: Vec<String>, stop: &'a AtomicBool }

impl Io for &mut Stranger<'_> {
    fn real_time(&self) -> bool { false }
    fn now(&self) -> f32 { self.t }
    fn sleep(&mut self, s: f32) {
        self.t += s.max(0.001);
        if self.t > 20.0 { self.stop.store(true, Ordering::Relaxed); }
    }
    fn focused(&self) -> bool { true }
    fn grab(&mut self, _: Region) -> Option<Frame> { self.sleep(0.016); Some(Frame { w: 400, h: 100, data: vec![40; 160000] }) }
    fn mouse(&mut self, d: bool) { if d { self.sent.push("click".into()) } }
    fn aim(&mut self, _: f32, _: f32) {}
    fn hold(&mut self, _: Key, _: bool) {}
    fn tap(&mut self, k: Key) { self.sent.push(format!("{k:?}")); self.sleep(0.015) }
    fn read(&mut self, r: Region, _: usize) -> Option<(Frame, Vec<Word>)> {
        self.sleep(0.1);
        let words = if r == WINDOW { vec![] } else { ["Apollo's", "Sunshot"].map(|t| word(t, 40.0)).into_iter().chain([word("Equipment", 110.0), word("Bag", 110.0)]).collect() };
        Some((Frame { w: 640, h: 80, data: vec![60; 640 * 80 * 4] }, words))
    }
}

#[test]
fn a_new_rod_is_learned_unless_it_is_ignored() {
    for anyway in [false, true] {
        let (stop, status) = (AtomicBool::new(false), Mutex::new(Status::default()));
        let mut g = Stranger { t: 0.0, sent: vec![], stop: &stop };
        let list = if anyway { vec!["Apollo's Sunshot".to_string()] } else { vec![] };
        Engine::new(&mut g, builtin().remove(0), &stop, &status).with_auto(builtin(), vec![]).ignoring(list).run();
        let s = status.into_inner().unwrap();
        assert_eq!(s.unknown.as_deref(), Some("Apollo's Sunshot"));
        assert_eq!(s.learning.as_deref(), (!anyway).then_some("Apollo's Sunshot"));
        // Stopped in the middle of a shake: navigation goes off again.
        assert_eq!(g.sent.iter().filter(|k| *k == "Nav").count(), 2);
    }
}

/// The hotbar shows another rod than the chosen one, whose settings see a bar in the scenery.
struct Haunted<'a> { t: f32, name: &'static str, sent: usize, stop: &'a AtomicBool }

impl Io for &mut Haunted<'_> {
    fn real_time(&self) -> bool { false }
    fn now(&self) -> f32 { self.t }
    fn sleep(&mut self, s: f32) {
        self.t += s.max(0.001);
        if self.t > 12.0 { self.stop.store(true, Ordering::Relaxed); }
    }
    fn focused(&self) -> bool { true }
    fn grab(&mut self, _: Region) -> Option<Frame> {
        self.sleep(0.016);
        let (w, h) = (600, 60);
        let mut f = Frame { w, h, data: vec![48; w * h * 4] };
        for y in 0..h { for x in 250..256 { f.data[(y * w + x) * 4..][..3].copy_from_slice(&[47, 60, 94]); } }
        Some(f)
    }
    fn mouse(&mut self, d: bool) { self.sent += d as usize }
    fn aim(&mut self, _: f32, _: f32) {}
    fn hold(&mut self, _: Key, _: bool) {}
    fn tap(&mut self, _: Key) { self.sent += 1; self.sleep(0.015) }
    fn read(&mut self, r: Region, _: usize) -> Option<(Frame, Vec<Word>)> {
        self.sleep(0.05);
        let words = if r == WINDOW { vec![] } else { self.name.split(' ').map(|t| word(t, 40.0)).chain([word("Equipment", 110.0), word("Bag", 110.0)]).collect() };
        Some((Frame { w: 640, h: 80, data: vec![60; 640 * 80 * 4] }, words))
    }
}

#[test]
fn a_badly_made_rod_never_hides_the_one_in_hand() {
    let bad = Profile { name: "Apollo's Sunshot".into(), bar_colors: vec![[48, 48, 48]], fish_colors: vec![[94, 60, 47]], fish_tolerance: 14, ..Profile::default() };
    for (name, known) in [("Ruinous Oath", true), ("Tryhard", true), ("Kraken Rod", false), ("Rod Of The Depths", false), ("Trident Rod", false), ("Great Dreamer Rod", false), ("Some Newer Thing", false), ("Lucky Kraken Rod", false)] {
        let (stop, status) = (AtomicBool::new(false), Mutex::new(Status::default()));
        let mut g = Haunted { t: 0.0, name, sent: 0, stop: &stop };
        Engine::new(&mut g, bad.clone(), &stop, &status).with_auto(builtin(), vec![bad.clone()]).run();
        let s = status.into_inner().unwrap();
        println!("{name}: {:?} unknown {:?} after {:.1} s", s.rod, s.unknown, g.t);
        if known { assert_eq!(s.rod.as_deref(), Some(name)); } else {
            assert_eq!(s.learning.as_deref(), Some(name.trim_start_matches("Lucky ")));
        }
    }
}

#[test]
fn enchants_are_never_part_of_the_name() {
    use starlight::hotbar::{known_name, same_rod};
    for (text, name) in [("Immortal Blade Of Glorp", "Blade Of Glorp"), ("Blessed Apollo's Sunshot", "Apollo's Sunshot"), ("Long Egg Rod", "Egg Rod"), ("Long Rod", "Long Rod"), ("Lucky Steady Rod", "Steady Rod"),
        ("Tryhard Kraken Rod", "Kraken Rod"), ("Tryhard Rod", "Tryhard Rod"), ("Sea King Luminescent Oath", "Luminescent Oath"), ("lmmortal B1ade Of Glorp", "Blade Of Glorp"), ("Spirit Hades' Soul-Scythe", "Hades' Soul-Scythe"), ("Chaotic Demon Slayer", "Demon-Slayer")] {
        assert_eq!(known_name(text), Some(name), "{text}");
    }
    assert_eq!(known_name("Some Newer Thing"), None);
    let ours: Vec<String> = builtin().into_iter().map(|p| p.name).collect();
    for (game, own) in [("Hades' Soul-Scythe", "Hades' Scythe"), ("Masterline Rod", "Masterline"), ("Olympian Godbreaker", "Godbreaker"), ("Stellarwave Melody", "Stellarwave"), ("Fabulous Rod", "Fabulous"), ("Tryhard Rod", "Tryhard"), ("Lullaby", "Lullaby")] {
        assert_eq!(same_rod(game, ours.iter().map(String::as_str)).map(|i| ours[i].as_str()), Some(own));
    }
    assert_eq!(same_rod("Verdant Shear Rod", ours.iter().map(String::as_str)), None);
    assert_eq!(same_rod("Blade Of Glorp", ["Immortal Blade Of Glorp"].into_iter()), Some(0));
}

#[test]
fn your_own_version_of_a_rod_is_used() {
    let own = Profile { name: "Ruinous Oath".into(), cast_hold: 0.9, ..Profile::default() };
    let names: Vec<String> = [vec![own], builtin()].concat().into_iter().map(|p| p.name).collect();
    assert_eq!(find_rod(&[word("Ruinous", 40.0), word("Oath", 40.0)], names.iter().map(String::as_str)).map(|f| f.0), Some(0));
}

#[test]
fn the_open_bag_is_noticed_and_fishing_is_not() {
    let reader = Reader::new().unwrap();
    let p = picture("bag");
    let (w, h) = (2560, 1417);
    let mut f = Frame { w, h, data: vec![60; w * h * 4] };
    for y in 0..p.h {
        f.data[((y + 300) * w + 500) * 4..][..p.w * 4].copy_from_slice(&p.data[y * p.w * 4..][..p.w * 4]);
    }
    let start = std::time::Instant::now();
    assert!(bag_open(&reader.read(&f, 1).unwrap()));
    println!("whole window read in {:?}", start.elapsed());
    for i in 0..6 {
        assert!(!bag_open(&reader.read(&screenshot(i), 1).unwrap()), "screenshot {i}");
    }
}

fn word(text: &str, x: f32) -> Word {
    Word { text: text.into(), x0: x - 20.0, y0: 0.0, x1: x + 20.0, y1: 10.0 }
}

#[test]
fn every_rod_name_is_found_even_misread_or_wrapped() {
    let names = names();
    for (i, n) in names.iter().enumerate() {
        let mut words = vec![word("Menacing", 40.0), word("Spirit", 40.0), word("Equipment", 110.0), word("Bag", 110.0), word("Velocity", 250.0)];
        words.extend(n.split(' ').map(|w| word(w, 40.0)));
        assert_eq!(find_rod(&words, names.iter().map(String::as_str)).map(|f| f.0), Some(i), "{n}");
    }
    let find = |w: &[Word]| find_rod(w, names.iter().map(String::as_str)).map(|f| names[f.0].clone());
    assert_eq!(find(&[word("Ma'terline", 40.0), word("Rod", 40.0)]).as_deref(), Some("Masterline"));
    assert_eq!(find(&[word("Verdant", 40.0), word("Oath", 300.0)]), None, "words from two slots");
    assert_eq!(find(&[word("Equipment", 40.0), word("Bag", 40.0), word("Boats", 110.0)]), None);
}

fn draw(rod: &Profile, v: Region, size: (f32, f32), pos: f32, width: f32, fish: f32) -> Frame {
    let (w, h) = (((v[2] - v[0]) * size.0) as usize, ((v[3] - v[1]) * size.1) as usize);
    // Lullaby's empty track, as measured in the screenshots, is lighter than its fish marker.
    let empty = if is_lullaby(rod) { [82, 65, 70, 255] } else { [45, 38, 40, 255] };
    let mut f = Frame { w, h, data: empty.repeat(w * h) };
    let mut rect = |r: Region, a: f32, b: f32, c: Rgb| {
        let x = |t: f32| ((r[0] + (r[2] - r[0]) * t - v[0]) * size.0).max(0.0) as usize;
        let y = |t: f32| ((t - v[1]) * size.1).max(0.0) as usize;
        for j in y(r[1])..(y(r[3]) + 2).min(h) {
            for i in x(a)..x(b).max(x(a) + 2).min(w) {
                f.data[(j * w + i) * 4..][..3].copy_from_slice(&[c[2], c[1], c[0]]);
            }
        }
    };
    let track = rod.bar_track.unwrap_or(rod.track);
    let n = rod.bar_colors.len();
    match rod.bar_mode {
        BarMode::Fill => for (i, &c) in rod.bar_colors.iter().enumerate() {
            rect(track, pos + width * i as f32 / n as f32, pos + width * (i + 1) as f32 / n as f32, c);
        },
        _ => {
            rect(track, pos, pos + 0.005, rod.bar_colors[0]);
            rect(track, pos + width - 0.005, pos + width, rod.bar_colors[n - 1]);
        }
    }
    if let Some((r, c)) = &rod.bar_also {
        if rod.bar_mode == BarMode::Fill {
            rect(*r, pos, pos + width, c[0]);
        }
    }
    rect(rod.fish_track.unwrap_or(rod.track), fish - 0.005, fish + 0.005, rod.fish_colors[0]);
    f
}

#[test]
fn every_rod_is_told_apart() {
    let auto = Auto::new(builtin());
    let v = auto.view();
    let mut missed = vec![];
    for rod in builtin() {
        // Its real bar is a full box; one color of edge is all this drawing has.
        if rod.bar_mode == BarMode::Box { continue }
        // These go by their names alone.
        if rod.reel_style == ReelStyle::Dreambreaker || rod.block.is_some() { continue }
        for size in [(1920.0, 1009.0), (2560.0, 1417.0), (1366.0, 705.0)] {
            for (pos, width, fish) in [(0.1, 0.3, 0.2), (0.5, 0.3, 0.9), (0.3, 0.45, 0.5), (0.6, 0.3, 0.1)] {
                let got = auto.identify(&draw(&rod, v, size, pos, width, fish), v);
                if !got.is_some_and(|i| same_look(&auto.rods[i], &rod)) {
                    missed.push((rod.name.clone(), size, pos, got.map(|i| auto.rods[i].name.clone())));
                }
            }
        }
    }
    assert!(missed.is_empty(), "{missed:?}");
}

/// A game where the bag is open for a while and a different rod comes out of it.
struct Swap<'a> { t: f32, log: Vec<(f32, String)>, held: bool, full: Frame, enters: u32, stop: &'a AtomicBool }

const BAG: std::ops::Range<f32> = 6.0..10.0;

impl Io for &mut Swap<'_> {
    fn real_time(&self) -> bool { false }
    fn now(&self) -> f32 { self.t }
    fn sleep(&mut self, s: f32) {
        self.t += s.max(0.001);
        if self.t > 25.0 { self.stop.store(true, Ordering::Relaxed); }
    }
    fn focused(&self) -> bool { true }
    fn grab(&mut self, r: Region) -> Option<Frame> {
        self.sleep(0.016);
        // The Lullaby reel opens once its line has been shaken.
        if self.t > BAG.end && self.enters > 5 { return self.full.crop(HAVE, r); }
        Some(Frame { w: 400, h: 100, data: vec![40; 160000] })
    }
    fn mouse(&mut self, down: bool) { if down { self.log.push((self.t, "click".into())) } }
    fn aim(&mut self, _: f32, _: f32) {}
    fn hold(&mut self, _: Key, _: bool) {}
    fn tap(&mut self, k: Key) {
        self.log.push((self.t, format!("{k:?}")));
        self.held |= k == Key::One;
        self.enters += (self.t > BAG.end && k == Key::Enter) as u32;
        self.sleep(0.015);
    }
    fn read(&mut self, r: Region, _: usize) -> Option<(Frame, Vec<Word>)> {
        self.sleep(0.1);
        let open = BAG.contains(&self.t);
        if open { self.held = false; }
        if r == WINDOW {
            let words = if open { ["Search", "Rods..", "Baits", "[Equip]", "[Equipped]"].map(|t| word(t, 9.0)).to_vec() } else { vec![] };
            return Some((Frame::default(), words));
        }
        // Until the rod is back in hand, the bag's own slot has the outline.
        let f = if self.held { Frame { w: 637, h: 77, data: vec![70; 637 * 77 * 4] } } else { picture("hotbar-0") };
        // No hotbar while the reel is open.
        if self.t > BAG.end && self.enters > 5 { return Some((f, vec![])); }
        Some((f, vec![word(if self.t < BAG.start { "Tryhard" } else { "Lullaby" }, 38.0), word("Equipment", 109.0)]))
    }
}

#[test]
fn opening_the_bag_pauses_and_the_new_rod_is_used() {
    let (stop, status) = (AtomicBool::new(false), Mutex::new(Status::default()));
    let mut g = Swap { t: 0.0, log: vec![], held: true, full: lighting(0, false), enters: 0, stop: &stop };
    let wrong = builtin().into_iter().find(|p| p.name == "Ruinous Oath").unwrap();
    Engine::new(&mut g, wrong, &stop, &status).with_auto(builtin(), vec![]).run();
    let s = status.into_inner().unwrap();
    assert_eq!(s.rod.as_deref(), Some("Lullaby"));
    // It looks for the bag once a second, so input stops within about that long.
    let late: Vec<_> = g.log.iter().filter(|(t, k)| (BAG.start + 1.4..BAG.end).contains(t) && k != "Nav").collect();
    assert!(late.is_empty(), "input while the bag was open: {late:?}");
    let after: Vec<&str> = g.log.iter().filter(|(t, _)| *t > BAG.end).map(|(_, k)| k.as_str()).take(2).collect();
    assert_eq!(after, ["One", "click"], "takes the rod in hand, then casts");
}

/// Shows one picture forever once Enter has been pressed a few times.
struct Still<'a> { t: f32, enters: u32, full: Frame, have: Region, stop: &'a AtomicBool }

impl Io for &mut Still<'_> {
    fn real_time(&self) -> bool { false }
    fn now(&self) -> f32 { self.t }
    fn sleep(&mut self, s: f32) {
        self.t += s.max(0.001);
        if self.t > 12.0 { self.stop.store(true, Ordering::Relaxed); }
    }
    fn focused(&self) -> bool { true }
    fn grab(&mut self, r: Region) -> Option<Frame> {
        self.sleep(0.016);
        if self.enters < 5 { return Some(Frame { w: 400, h: 100, data: vec![40; 160000] }); }
        self.full.crop(self.have, r)
    }
    fn mouse(&mut self, _: bool) {}
    fn aim(&mut self, _: f32, _: f32) {}
    fn hold(&mut self, _: Key, _: bool) {}
    fn tap(&mut self, k: Key) { self.enters += (k == Key::Enter) as u32; self.sleep(0.015); }
}

#[test]
fn without_a_readable_name_the_reel_itself_decides() {
    for i in 0..6 {
        let (stop, status) = (AtomicBool::new(false), Mutex::new(Status::default()));
        let mut g = Still { t: 0.0, enters: 0, full: screenshot(i), have: HAVE, stop: &stop };
        let wrong = builtin().into_iter().find(|p| p.name == "Ruinous Oath").unwrap();
        Engine::new(&mut g, wrong, &stop, &status).with_auto(builtin(), vec![]).run();
        let s = status.into_inner().unwrap();
        assert_eq!((s.rod.as_deref(), s.casts), (Some("Lullaby"), 1), "screenshot {i}");
    }
}
