//! Reads Dreambreaker's reel in frames of a real recording:
//! PICTURES=folder cargo test --release --test real_dream -- --ignored --nocapture
use starlight::{dream::Reader, vision::Frame};

#[test]
#[ignore]
fn a_real_reel_is_read() {
    let dir = std::env::var("PICTURES").unwrap();
    let truth: Vec<Vec<f32>> = std::fs::read_to_string(format!("{dir}/truth.txt")).unwrap().lines().map(|l| l.split(' ').map(|v| v.parse().unwrap()).collect()).collect();
    let have = [0.25, 0.8, 0.75, 0.95];
    let (w, h) = (1280, 216);
    for shrink in [1.0, 0.75, 0.5f32] {
        let (mut live, mut read, mut bad, mut ghost, mut arrows, mut wrong, mut prog, mut off, mut shown) = (0, 0, 0, 0, 0, 0, 0, 0, 0);
        let (mut time, mut none) = (0.0, 0);
        for part in 0..5 {
            let b = std::fs::read(format!("{dir}/d{part}")).unwrap();
            let mut r = Reader::default();
            for c in b.chunks_exact(4 + w * h * 4) {
                let t = f32::from_le_bytes(c[..4].try_into().unwrap());
                let (nw, nh) = ((w as f32 * shrink) as usize, (h as f32 * shrink) as usize);
                let mut data = Vec::with_capacity(nw * nh * 4);
                for y in 0..nh { for x in 0..nw { let i = 4 + ((y as f32 / shrink) as usize * w + (x as f32 / shrink) as usize) * 4; data.extend(&c[i..i + 4]); } }
                let f = Frame { w: nw, h: nh, data };
                let began = std::time::Instant::now();
                let got = r.read(&f, have);
                time += began.elapsed().as_secs_f32();
                let near = truth.iter().min_by(|a, b| (a[0] - t).abs().total_cmp(&(b[0] - t).abs())).unwrap();
                let open = (near[0] - t).abs() < 0.02 && near[6] > 0.0;
                if !open { if let Some(s) = got { ghost += 1; if ghost < 9 && shrink == 1.0 { println!("  at {t:.2} no reel, but {s:?}"); } } continue }
                live += 1;
                let Some(s) = got else { if shown < 12 { shown += 1; println!("  at {t:.2} nothing, truth {near:?}"); } continue };
                read += 1;
                let miss = (s.bar.0 - near[1]).abs() > 0.02 || (s.bar.1 - near[2]).abs() > 0.02 || (s.fish - near[3]).abs() > 0.02;
                bad += miss as u32;
                if miss && shown < 12 { shown += 1; println!("  at {t:.2} {s:?}, truth {near:?}"); }
                if s.arrow.is_none() && near[4] != 0.0 { none += 1; if none % 25 == 1 && shrink == 1.0 { println!("  at {t:.2} no arrow, truth {near:?}"); } }
                if let Some(a) = s.arrow { arrows += 1; wrong += (near[4] != 0.0 && a != (near[4] > 0.0)) as u32; }
                if let Some(p) = s.progress { prog += 1; off += ((p - near[5]).abs() > 0.06) as u32; }
            }
        }
        println!("x{shrink}: {live} frames with a reel, {read} read, {bad} off; {ghost} seen without one; {arrows} arrows, {none} missed, {wrong} wrong; {prog} progress, {off} off; {:.2} ms each", time / 1604.0 * 1000.0);
    }
}
