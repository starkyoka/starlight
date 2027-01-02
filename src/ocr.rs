//! Windows' own text reader. It works offline and nothing leaves the PC.
use crate::{hotbar::Word, vision::Frame};
use windows::{
    core::Result,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Security::Cryptography::CryptographicBuffer,
};

pub struct Reader(OcrEngine);

impl Reader {
    /// None if Windows has no language installed that it can read.
    pub fn new() -> Option<Self> {
        // Fisch's rod names are English whatever language Windows is in.
        let english = windows::Globalization::Language::CreateLanguage(&"en-US".into());
        english.and_then(|l| OcrEngine::TryCreateFromLanguage(&l)).or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages()).ok().map(Self)
    }

    pub fn read(&self, f: &Frame, zoom: usize) -> Result<Vec<Word>> {
        let big = enlarge(f, zoom.max(1));
        let buffer = CryptographicBuffer::CreateFromByteArray(&big.data)?;
        let image = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, big.w as i32, big.h as i32)?;
        let mut words = vec![];
        for line in self.0.RecognizeAsync(&image)?.get()?.Lines()? {
            for w in line.Words()? {
                let (r, z) = (w.BoundingRect()?, zoom.max(1) as f32);
                words.push(Word { text: w.Text()?.to_string(), x0: r.X / z, y0: r.Y / z, x1: (r.X + r.Width) / z, y1: (r.Y + r.Height) / z });
            }
        }
        Ok(words)
    }
}

/// Smoothly enlarges, because small outlined text is hard to read.
fn enlarge(f: &Frame, z: usize) -> Frame {
    let (w, h) = (f.w * z, f.h * z);
    let mut data = Vec::with_capacity(w * h * 4);
    let at = |i: usize, n: usize| {
        let v = ((i as f32 + 0.5) / z as f32 - 0.5).clamp(0.0, (n - 1) as f32);
        (v as usize, (v as usize + 1).min(n - 1), v.fract())
    };
    let columns: Vec<_> = (0..w).map(|x| at(x, f.w)).collect();
    for y in 0..h {
        let (y0, y1, b) = at(y, f.h);
        for &(x0, x1, a) in &columns {
            for c in 0..3 {
                let p = |x: usize, y: usize| f.data[(y * f.w + x) * 4 + c] as f32;
                let (top, low) = (p(x0, y0) * (1.0 - a) + p(x1, y0) * a, p(x0, y1) * (1.0 - a) + p(x1, y1) * a);
                data.push((top * (1.0 - b) + low * b) as u8);
            }
            data.push(255);
        }
    }
    Frame { w, h, data }
}
