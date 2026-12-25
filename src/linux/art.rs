//! Pictures, decoded.

use std::io::Cursor;

use image::imageops::{FilterType, crop_imm, resize};
use image::{ImageFormat, ImageReader, Limits, RgbaImage};

use crate::art::{Copies, GLOW, SIZES, margin, pixels};

/// Copies of the picture's middle square in the sizes that are drawn, and its glow.
pub fn scaled(bytes: &[u8]) -> Option<(Copies, Vec<u8>)> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    let mut picture = reader.decode().ok()?.into_rgba8();
    // By premultiplied colors, so that what's see-through doesn't show in the edges.
    for p in picture.pixels_mut() {
        let a = p.0[3] as u32;
        (0..3).for_each(|c| p.0[c] = (p.0[c] as u32 * a / 255) as u8);
    }
    let (w, h) = picture.dimensions();
    let side = w.min(h).max(1);
    let (x, y) = ((w - side) / 2, (h - side) / 2);
    let at = |x: u32, y: u32, side: u32, size: u32| {
        let part = crop_imm(&picture, x, y, side, side);
        let filter = if side > size { FilterType::Lanczos3 } else { FilterType::CatmullRom };
        bgra(resize(&*part, size, size, filter))
    };
    let look = at(x, y, side, 128);
    // App icons often come with empty space around them.
    let gap = margin(&look, 128) as u32 * side / 128;
    let gap = if gap > side / 16 { gap } else { 0 };
    let (x, y, side) = (x + gap, y + gap, side - 2 * gap);
    let copies = SIZES.map(pixels).iter().map(|&n| (n, at(x, y, side, n))).collect();
    Some((copies, at(x, y, side, GLOW)))
}

fn bgra(picture: RgbaImage) -> Vec<u8> {
    let mut px = picture.into_raw();
    for p in px.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        // The filters overshoot, but no color can be more than its alpha.
        (0..3).for_each(|c| p[c] = p[c].min(p[3]));
    }
    px
}

/// A file out of plain pixels, as some notifications bring them.
pub fn file(px: Vec<u8>, w: u32, h: u32) -> Option<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    RgbaImage::from_raw(w, h, px)?.write_to(&mut out, ImageFormat::Png).ok()?;
    Some(out.into_inner())
}
