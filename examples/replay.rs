//! Checks a rod against frames taken from a recording:
//! cargo run --release --example replay -- "Tryhard" tryhard.bin
//! Prints seconds, bar left, bar right and fish for each frame, then anything special.
use starlight::{profile::builtin, special::{Notes, Slashes, Strike, Zodiac, Zones}, vision::{detect, Frame}};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = builtin().into_iter().find(|p| p.name == a[1]).expect("a built-in rod");
    // Header: width, height, left, top. Then per frame: seconds, BGRA pixels.
    let b = std::fs::read(&a[2]).unwrap();
    let n = |i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap()) as usize;
    let (w, h, x, y) = (n(0), n(1), n(2), n(3));
    // 1920x1080 recording with a 23 px title bar.
    let have = [x as f32 / 1920., (y as f32 - 23.) / 1057., (x + w) as f32 / 1920., ((y + h) as f32 - 23.) / 1057.];
    let (mut strike, mut slashes, mut zodiac) = (Strike::new(p.strike_key), Slashes::default(), Zodiac::new());
    let (mut notes, mut zones, mut goal) = (Notes::default(), Zones::default(), None);
    let (mut count, mut lit, mut spent, mut frames) = (0, 0, 0, 0);
    for c in b[16..].chunks_exact(4 + w * h * 4) {
        let t = f32::from_le_bytes(c[..4].try_into().unwrap());
        let f = Frame { w, h, data: c[4..].to_vec() };
        let clock = std::time::Instant::now();
        let d = detect(&f, have, &p);
        spent += clock.elapsed().as_micros();
        frames += 1;
        let (l, r) = d.bar.unwrap_or((-1., -1.));
        println!("{t:.3} {l:.4} {r:.4} {:.4}", d.fish.unwrap_or(-1.));
        match p.name.as_str() {
            "Black Fairy" if strike.update(t, &f, have) => println!("# strike {t:.3}"),
            "Fabulous" => {
                slashes.update(t, &f, have, p.track, d);
                if slashes.count != count { println!("# {t:.2} slashes {}", slashes.count) }
                count = slashes.count;
            }
            "Stellarwave" => {
                let clock = std::time::Instant::now();
                if let Some(k) = zodiac.update(t, &f, have) { println!("# {t:.2} sign {} in slot {k}, {:.1} ms", zodiac.lit, clock.elapsed().as_secs_f32() * 1000.) }
                if zodiac.lit != lit { println!("# {t:.2} stars {}", zodiac.lit) }
                lit = zodiac.lit;
            }
            "Pinion's Aria" | "Noiseform" => {
                let clock = std::time::Instant::now();
                let g = if p.name == "Noiseform" { zones.update(t, &f, have, d) } else { notes.update(t, &f, have, p.track, d) };
                if g.map(|g| ((g.at * 100.) as i32, g.firm)) != goal { println!("# {t:.2} goal {g:?} count {} in {:.1} ms", zones.hits + notes.caught, clock.elapsed().as_secs_f32() * 1000.) }
                goal = g.map(|g| ((g.at * 100.) as i32, g.firm));
            }
            _ => {}
        }
    }
    println!("# detect {} us per frame", spent / frames.max(1));
}
