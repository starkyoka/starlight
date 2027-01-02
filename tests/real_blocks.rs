//! Finds the bar in saved pictures: PICTURES=folder cargo test --release --test real_blocks -- --ignored --nocapture
use starlight::{album::PART, profile::builtin, vision::{detect, Frame}};

#[test]
#[ignore]
fn bars_of_any_color_are_found() {
    let rod = builtin().into_iter().find(|p| p.name == "Luminescent Oath").unwrap();
    let mut all: Vec<_> = std::fs::read_dir(std::env::var("PICTURES").unwrap()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "png")).collect();
    all.sort();
    for path in all {
        let i = image::open(&path).unwrap().to_rgb8();
        let data = i.pixels().flat_map(|p| [p.0[2], p.0[1], p.0[0], 255]).collect();
        let f = Frame { w: i.width() as usize, h: i.height() as usize, data };
        let began = std::time::Instant::now();
        let d = detect(&f, PART, &rod);
        let x = |v: f32| (rod.track[0] + v * (rod.track[2] - rod.track[0]) - PART[0]) / (PART[2] - PART[0]);
        println!("{:?}: bar {:.3?} fish {:.3?} {:.1?}", path.file_stem().unwrap(), d.bar.map(|b| (x(b.0), x(b.1))), d.fish.map(x), began.elapsed());
    }
}
