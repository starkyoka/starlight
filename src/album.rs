//! Pictures of what the macro saw, with the bar and the fish it found drawn in. They show at a
//! glance whether it tracks the right thing. They stay in a folder beside the program.
use crate::{profile::Region, vision::{Detection, Frame}};

/// The reel with everything around it that a rod can have.
pub const PART: Region = [0.2, 0.66, 0.8, 0.935];

/// Draws a box around the bar and a line through the fish.
pub fn mark(f: &mut Frame, have: Region, track: Region, d: Detection) {
    let (w, h) = (f.w as i32, f.h as i32);
    let x = |v: f32| (((track[0] + v * (track[2] - track[0])) - have[0]) / (have[2] - have[0]) * w as f32) as i32;
    let y = |v: f32| ((v - have[1]) / (have[3] - have[1]) * h as f32) as i32;
    let thick = (h / 90).max(1);
    let mut fill = |x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 3]| {
        for yy in y0.max(0)..y1.min(h) {
            for xx in x0.max(0)..x1.min(w) {
                let i = ((yy * w + xx) * 4) as usize;
                f.data[i..i + 3].copy_from_slice(&[c[2], c[1], c[0]]);
            }
        }
    };
    let (top, bottom) = (y(0.834), y(0.872));
    if let Some((l, r)) = d.bar {
        let (l, r, green) = (x(l), x(r), [40, 255, 90]);
        fill(l, top - thick, r, top, green);
        fill(l, bottom, r, bottom + thick, green);
        fill(l - thick, top - thick, l, bottom + thick, green);
        fill(r, top - thick, r + thick, bottom + thick, green);
    }
    if let Some(q) = d.fish {
        fill(x(q) - thick / 2 - 1, y(0.825), x(q) + thick / 2 + 1, y(0.88), [255, 40, 220]);
    }
}

/// Saves a picture as `pictures/<rod>/<name>.png`, in the background.
pub fn save(rod: &str, name: String, f: Frame) {
    let Some(dir) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("pictures").join(crate::profile::slug(rod)))) else { return };
    std::thread::spawn(move || {
        let data: Vec<u8> = f.data.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
        if std::fs::create_dir_all(&dir).is_ok() {
            let _ = image::save_buffer(dir.join(format!("{name}.png")), &data, f.w as u32, f.h as u32, image::ColorType::Rgb8);
        }
    });
}
