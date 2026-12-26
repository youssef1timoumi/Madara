//! Pictures (album covers, app icons): decoded straight to the small
//! sizes that are drawn, so the full picture is never kept.

use std::sync::atomic::{AtomicU32, Ordering};

/// The sizes pictures are drawn at, unscaled: the player's cover, the pill's, the song
/// pill's, and an app's icon. Each gets a copy of its own, made from the original at just
/// as many pixels, because stretching one copy to the others would blur it.
pub const SIZES: [f32; 4] = [78.0, 42.0, 38.0, 34.0];
pub const GLOW: u32 = 24;

/// How many thousandths of a pixel an unscaled one is.
pub static SCALE: AtomicU32 = AtomicU32::new(1000);

pub fn pixels(size: f32) -> u32 {
    (size * SCALE.load(Ordering::Relaxed) as f32 / 1000.0).round().max(1.0) as u32
}

/// All premultiplied BGRA.
pub struct Art {
    /// For each of [`SIZES`], its side in pixels and the pixels.
    pub copies: Vec<(u32, Vec<u8>)>,
    /// Blurred until only its colors are left: the player's background.
    pub glow: Vec<u8>,
    pub accent: [f32; 3],
}

pub fn decode(bytes: &[u8]) -> Option<Art> {
    if bytes.is_empty() {
        return None;
    }
    let (copies, glow) = crate::sys::art::scaled(bytes)?;
    Some(finish(copies, glow))
}

pub fn finish(mut copies: Copies, mut glow: Vec<u8>) -> Art {
    let accent = accent(&copies[1].1);
    for (side, px) in &mut copies {
        sharpen(px, *side as usize);
    }
    for _ in 0..3 {
        blur(&mut glow, GLOW as usize, 3);
    }
    Art { copies, glow, accent }
}

pub type Copies = Vec<(u32, Vec<u8>)>;

/// How many pixels are see-through on every side of a square picture.
pub fn margin(px: &[u8], n: usize) -> usize {
    let solid = |x: usize, y: usize| px[(y * n + x) * 4 + 3] > 24;
    (0..n / 2 - 1)
        .find(|&m| (m..n - m).any(|i| solid(i, m) || solid(i, n - 1 - m) || solid(m, i) || solid(n - 1 - m, i)))
        .unwrap_or(0)
}

/// The cover's most colorful color, bright enough to read on black.
fn accent(px: &[u8]) -> [f32; 3] {
    let (mut sum, mut total) = ([0f32; 3], 0f32);
    for p in px.as_chunks::<4>().0 {
        let c = [p[2] as f32 / 255.0, p[1] as f32 / 255.0, p[0] as f32 / 255.0];
        let (max, min) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        let weight = (max - min) * (max - min) * max;
        total += weight;
        (0..3).for_each(|i| sum[i] += c[i] * weight);
    }
    if total < 1.0 {
        return [1.0; 3]; // Black and white covers.
    }
    let c = sum.map(|v| v / total);
    let max = c[0].max(c[1]).max(c[2]).max(0.01);
    c.map(|v| 0.25 + 0.75 * v / max)
}

/// Brings back a little of the crispness that making a picture this small takes away.
fn sharpen(px: &mut [u8], n: usize) {
    let src = px.to_vec();
    for y in 1..n.saturating_sub(1) {
        for x in 1..n - 1 {
            let i = (y * n + x) * 4;
            let alpha = src[i + 3] as f32;
            for c in 0..3 {
                let at = |i: usize| src[i + c] as f32;
                let around = (at(i - 4) + at(i + 4) + at(i - n * 4) + at(i + n * 4)) / 4.0;
                px[i + c] = (at(i) + 0.12 * (at(i) - around)).round().clamp(0.0, alpha) as u8;
            }
        }
    }
}

/// One box blur, across and then down. The edges repeat.
fn blur(px: &mut [u8], n: usize, radius: isize) {
    for stride in [(1, n), (n, 1)] {
        let src = px.to_vec();
        let (step, line) = stride;
        for l in 0..n {
            for i in 0..n {
                for c in 0..4 {
                    let sum: u32 = (-radius..=radius)
                        .map(|d| {
                            let j = (i as isize + d).clamp(0, n as isize - 1) as usize;
                            src[(l * line + j * step) * 4 + c] as u32
                        })
                        .sum();
                    px[(l * line + i * step) * 4 + c] = (sum / (2 * radius as u32 + 1)) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_keeps_a_flat_picture_and_mixes_an_edge() {
        let mut flat = vec![90u8; 8 * 8 * 4];
        blur(&mut flat, 8, 3);
        assert!(flat.iter().all(|&v| v == 90));
        let mut edge: Vec<u8> = (0..64).flat_map(|i| [if i % 8 < 4 { 0 } else { 210 }; 4]).collect();
        blur(&mut edge, 8, 3);
        assert!(edge[3 * 4] > 0 && edge[3 * 4] < 210);
    }

    #[test]
    fn sharpening_keeps_flat_parts_and_widens_an_edge() {
        let mut flat = vec![90u8; 8 * 8 * 4];
        sharpen(&mut flat, 8);
        assert!(flat.iter().all(|&v| v == 90));
        let mut edge: Vec<u8> = (0..64).flat_map(|i| [if i % 8 < 4 { 100 } else { 150 }, 0, 0, 255]).collect();
        sharpen(&mut edge, 8);
        let row = 8 * 4 * 4;
        assert!(edge[row + 3 * 4] < 100 && edge[row + 4 * 4] > 150 && edge[row + 6 * 4] == 150);
    }

    #[test]
    fn margins() {
        let mut px = vec![0u8; 16 * 16 * 4];
        assert_eq!(margin(&px, 16), 0); // Nothing there: nothing to cut to.
        px[(8 * 16 + 5) * 4 + 3] = 255;
        assert_eq!(margin(&px, 16), 5);
        assert_eq!(margin(&[255; 16 * 16 * 4], 16), 0);
    }

    #[test]
    fn accent_follows_the_color_and_grays_are_white() {
        assert_eq!(accent(&[80, 80, 80, 255].repeat(48 * 48)), [1.0; 3]);
        let red = accent(&[20, 20, 200, 255].repeat(48 * 48));
        assert!(red[0] > 0.9 && red[1] < 0.5);
    }
}
