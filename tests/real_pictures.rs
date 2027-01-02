//! Reads Dreambreaker in the pictures the program saved: PICTURES=folder, --ignored --nocapture
use starlight::{album::PART, dream::Reader, vision::Frame};

#[test]
#[ignore]
fn saved_pictures_are_read() {
    let mut all: Vec<_> = std::fs::read_dir(std::env::var("PICTURES").unwrap()).unwrap().map(|e| e.unwrap().path()).collect();
    all.sort();
    for path in all {
        let i = image::open(&path).unwrap().to_rgb8();
        // What was drawn on them is taken off again.
        let data = i.pixels().flat_map(|p| {
            let [r, g, b] = p.0;
            let [r, g, b] = if r > 180 && g < 90 && b > 150 { [67, 75, 91] } else if g > 200 && r < 90 && b < 140 { [241; 3] } else { [r, g, b] };
            [b, g, r, 255]
        }).collect();
        let f = Frame { w: i.width() as usize, h: i.height() as usize, data };
        println!("{:?}: {:?}", path.file_name().unwrap(), Reader::default().read(&f, PART));
    }
}
