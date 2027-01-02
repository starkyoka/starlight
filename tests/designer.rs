//! Designed rods: the form, the fixed questions, and the rules running in a reel.
use starlight::{designer::*, engine::*, hotbar::*, profile::*, talk::Talk, vision::Frame};
use std::{sync::{atomic::{AtomicBool, Ordering}, Mutex}};

#[test]
fn nonsense_from_the_chatbot_is_left_out() {
    let f = |act: &str, place: &str, key: &str, color: Vec<i64>| Feature { what: act.into(), place: place.into(), color, act: act.into(), key: key.into() };
    let d = Draft { name: "Noiseform\u{7}".into(), like: "nothing real".into(), bar_colors: vec![vec![300, -5, 9], vec![1]], fish_color: vec![],
        features: vec![f("press_key", "on_bar", "Alt+F4", vec![1, 2, 3]), f("run_program", "on_bar", "", vec![1, 2, 3]), f("click_it", "moon", "", vec![1, 2, 3]), f("click_it", "on_bar", "", vec![1]), f("press_key", "on_bar", "shift", vec![1, 2, 3])] };
    let (p, left) = d.build(&builtin(), None);
    assert_eq!((p.name.as_str(), left.len(), p.extras.len()), ("My Noiseform", 4, 1));
    assert_eq!(p.bar_colors, [[255, 0, 9]]);
}

/// A reel with a still bar and fish, and a yellow flash above them every two seconds.
struct Flash<'a> { t: f32, keys: Vec<f32>, held: bool, stop: &'a AtomicBool }

impl Io for &mut Flash<'_> {
    fn now(&self) -> f32 { self.t }
    fn sleep(&mut self, s: f32) {
        self.t += s.max(0.001);
        if self.t > 11.0 { self.stop.store(true, Ordering::Relaxed); }
    }
    fn focused(&self) -> bool { true }
    fn grab(&mut self, v: Region) -> Option<Frame> {
        self.sleep(0.016);
        let (w, h) = (((v[2] - v[0]) * 1920.0) as usize, ((v[3] - v[1]) * 1017.0) as usize);
        let mut f = Frame { w, h, data: vec![30; w * h * 4] };
        for j in 0..h {
            for i in 0..w {
                let (x, y) = (v[0] + i as f32 / 1920.0, v[1] + j as f32 / 1017.0);
                let c = if (0.837..0.8687).contains(&y) && (x - 0.5).abs() < 0.004 { [67, 75, 91] }
                    else if (0.837..0.8687).contains(&y) && (x - 0.5).abs() < 0.07 { [255; 3] }
                    else if self.t % 2.0 > 1.5 && (x - 0.45).abs() < 0.02 && (y - 0.7).abs() < 0.02 { [250, 225, 10] }
                    else { continue };
                f.data[(j * w + i) * 4..][..3].copy_from_slice(&[c[2], c[1], c[0]]);
            }
        }
        Some(f)
    }
    fn mouse(&mut self, d: bool) { self.held = d; }
    fn aim(&mut self, _: f32, _: f32) {}
    fn hold(&mut self, _: Key, _: bool) {}
    fn tap(&mut self, k: Key) { if k == Key::Char('E') { self.keys.push(self.t); } self.sleep(0.015); }
}

#[test]
fn a_rule_presses_its_key_once_per_flash() {
    let mut talk = Talk::new(false, "Kraken Rod");
    for s in ["a yellow eye shows above the bar and i press E", "white", "no"] {
        assert!(talk.hear(s, None), "{s}");
    }
    let rod = talk.draft().unwrap().build(&builtin(), None).0;
    let back: Profile = serde_json::from_str(&serde_json::to_string(&rod).unwrap()).unwrap();
    assert_eq!(back, rod, "it survives being saved");
    let (stop, status) = (AtomicBool::new(false), Mutex::new(Status::default()));
    let mut game = Flash { t: 0.0, keys: vec![], held: false, stop: &stop };
    Engine::new(&mut game, rod, &stop, &status).run();
    println!("{:?}", game.keys);
    assert_eq!(game.keys.len(), 5);
    assert!(game.keys.iter().all(|t| (1.5..1.65).contains(&(t % 2.0))) && !game.held);
}

fn word(text: &str, x: f32, y: f32) -> Word {
    Word { text: text.into(), x0: x - 20.0, y0: y, x1: x + 20.0, y1: y + 10.0 }
}

#[test]
fn only_a_readable_new_name_counts_as_unknown() {
    let names: Vec<String> = builtin().into_iter().map(|p| p.name).collect();
    let ask = |slot: &[&str], bag: bool| {
        let mut w: Vec<Word> = slot.iter().enumerate().map(|(i, t)| word(t, 38.0, 20.0 + 15.0 * i as f32)).collect();
        if bag { w.extend([word("Equipment", 108.0, 20.0), word("Bag", 108.0, 35.0)]); }
        unknown_rod(&Frame { w: 200, h: 80, data: vec![60; 200 * 80 * 4] }, &w, names.iter().map(String::as_str))
    };
    assert_eq!(ask(&["1", "Kraken", "Rod"], true).as_deref(), Some("Kraken Rod"));
    assert_eq!(ask(&["Kraken", "Rod"], false), None, "no hotbar in sight");
    assert_eq!(ask(&["Spirit", "iseform"], true), None, "a badly read Noiseform");
    assert_eq!(ask(&[], true), None, "an empty or unreadable slot");
}

#[test]
fn packed_files_come_out_whole() {
    let dir = std::env::temp_dir().join(format!("starlight-pack-test-{}", std::process::id()));
    let (from, to, exe, out) = (dir.join("from"), dir.join("to"), dir.join("a.exe"), dir.join("b.exe"));
    std::fs::create_dir_all(&from).unwrap();
    std::fs::write(&exe, b"MZ program").unwrap();
    let big: Vec<u8> = (0..20_000_000u32).map(|i| (i * 7 >> 3) as u8).collect();
    std::fs::write(from.join("model.gguf"), &big).unwrap();
    std::fs::write(from.join("run.exe"), b"hello").unwrap();
    starlight::pack::pack(&exe, &from, &out).unwrap();
    assert!(starlight::pack::Pack::of(&exe).is_none());
    let p = starlight::pack::Pack::of(&out).unwrap();
    std::fs::create_dir_all(&to).unwrap();
    std::fs::write(to.join("run.exe"), b"old and wrong").unwrap();
    let mut last = 0.0;
    p.unpack(&to, |v| last = v).unwrap();
    assert!(std::fs::read(to.join("model.gguf")).unwrap() == big && std::fs::read(to.join("run.exe")).unwrap() == b"hello");
    assert!(last == 1.0 && std::fs::read_dir(&to).unwrap().count() == 2);
    // A download that stopped early carries nothing.
    let cut = std::fs::read(&out).unwrap();
    std::fs::write(&out, &cut[..cut.len() - 100]).unwrap();
    assert!(starlight::pack::Pack::of(&out).is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}
