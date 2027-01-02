//! Looks for the zodiac signs in real pictures: PICTURES=folder cargo test --release --test real_signs -- --ignored --nocapture
use starlight::{special::Zodiac, vision::Frame};

#[test]
#[ignore]
fn signs_in_real_pictures() {
    let dir = std::env::var("PICTURES").unwrap();
    for name in ["ui-a", "ui-b", "gif-a", "gif-b"] {
        let b = std::fs::read(format!("{dir}/{name}.raw")).unwrap();
        let n = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
        let whole = Frame { w: n(0), h: n(4), data: b[8..].to_vec() };
        let f = whole.crop([0.0, 0.0, 1.0, 1.0], Zodiac::VIEW).unwrap();
        let mut z = Zodiac::new();
        let lit = z.lit(&f, Zodiac::VIEW);
        println!("{name} {}x{}: lit {lit:?}", whole.w, whole.h);
        let t = std::time::Instant::now();
        for _ in 0..20 { z.find(&f, Zodiac::VIEW, 0, false); }
        println!("{name}: {:.1} ms a look", t.elapsed().as_secs_f32() * 50.0);
        let mut z = Zodiac::new();
        z.lit(&f, Zodiac::VIEW);
        for next in lit.unwrap_or(0) as usize..12 {
            println!("  sign {next}: slot {:?}, guess {:?}", z.find(&f, Zodiac::VIEW, next, false), z.find(&f, Zodiac::VIEW, next, true));
        }
    }
}
