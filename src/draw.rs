//! What drawing is made of, and the parts of it that go by pixels: the systems draw the
//! rest, each its own way, into the same kind of bitmap.

use crate::settings::Edge;
pub use crate::sys::draw::{Painter, Picture};
use crate::sys::Rect;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}

impl R {
    pub fn has(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn grow(&self, d: f32) -> R {
        r(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
    pub fn mid(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

#[derive(Clone, Copy)]
pub struct Color(pub f32, pub f32, pub f32, pub f32);

pub const fn white(a: f32) -> Color {
    Color(1.0, 1.0, 1.0, a)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Regular,
    Semibold,
    Icons,
}

/// A line of the lyrics as pixels, and what's behind it.
pub struct Strip {
    pub area: Rect,
    pub ink: Vec<[u8; 4]>,
    pub under: Vec<[u8; 4]>,
}

/// What a word is written with: how white, or lit up to a point and dim from another.
pub enum Ink {
    Flat(f32),
    Sweep { from: f32, to: f32, lit: f32, dim: f32 },
}

impl Painter {
    /// The pixels `area` touches.
    pub fn pixels(&self, area: R) -> Rect {
        let s = self.scale;
        Rect {
            left: ((area.x * s).floor() as i32).clamp(0, self.size.0),
            top: ((area.y * s).floor() as i32).clamp(0, self.size.1),
            right: (((area.x + area.w) * s).ceil() as i32).clamp(0, self.size.0),
            bottom: (((area.y + area.h) * s).ceil() as i32).clamp(0, self.size.1),
        }
    }

    /// The pixels of `area`, row by row.
    pub fn copy(&self, area: Rect) -> Vec<[u8; 4]> {
        self.flush();
        let rows = area.top.max(0)..area.bottom.min(self.size.1);
        let at = |y: i32, x: i32| unsafe { self.bits.add(((y * self.size.0 + x) * 4) as usize).cast::<[u8; 4]>().read() };
        rows.flat_map(|y| (area.left.max(0)..area.right.min(self.size.0)).map(move |x| at(y, x))).collect()
    }

    /// Upright bars with round ends, painted without Direct2D: for
    /// a few pixels many times a second, its setup alone would cost a hundred times this.
    /// `under` is what [`Self::copy`] took of the area without the bars.
    pub fn capsules(&self, area: Rect, bars: &[R], c: Color, under: &[[u8; 4]]) {
        let mix = |back: u8, ink: f32, on: f32| (back as f32 + (ink * 255.0 - back as f32) * on + 0.5) as u8;
        let s = self.scale;
        self.flush();
        let mut under = under.iter();
        for y in area.top.max(0)..area.bottom.min(self.size.1) {
            for x in area.left.max(0)..area.right.min(self.size.0) {
                let Some(back) = under.next() else { return };
                let (px, py) = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
                let on = bars.iter().map(|b| capsule(b, px, py) * s + 0.5).fold(0.0, f32::max).min(1.0);
                let color = [mix(back[0], c.2, on), mix(back[1], c.1, on), mix(back[2], c.0, on), 255];
                // In bounds: `x` and `y` are within the bitmap.
                unsafe {
                    self.bits.add(((y * self.size.0 + x) * 4) as usize).cast::<[u8; 4]>().write(color);
                }
            }
        }
    }

    /// Lights up a line that's kept as pixels, without Direct2D for the same reason. For each
    /// column from `from` to `to`, `look` says how far down it is and how white, both in pixels.
    pub fn light(&self, s: &Strip, (from, to): (i32, i32), look: impl Fn(f32) -> (f32, f32)) {
        let a = s.area;
        let (wide, high) = (a.right - a.left, a.bottom - a.top);
        self.flush();
        for x in from.max(a.left)..to.min(a.right) {
            let (down, shade) = look(x as f32 + 0.5);
            let (whole, rest) = (down.floor(), down - down.floor());
            let ink = |y: i32| match (0..high).contains(&y) {
                true => s.ink[(y * wide + x - a.left) as usize],
                false => [0; 4],
            };
            for y in 0..high {
                let (one, two) = (ink(y - whole as i32), ink(y - whole as i32 - 1));
                let at = |c: usize| (one[c] as f32 * (1.0 - rest) + two[c] as f32 * rest) * shade;
                let back = s.under[(y * wide + x - a.left) as usize];
                let clear = 1.0 - at(3) / 255.0;
                let mix = |c: usize| (at(c) + back[c] as f32 * clear + 0.5) as u8;
                // In bounds: the area was cut to the bitmap when it was copied.
                unsafe {
                    let to = self.bits.add((((a.top + y) * self.size.0 + x) * 4) as usize);
                    to.cast::<[u8; 4]>().write([mix(0), mix(1), mix(2), mix(3)]);
                }
            }
        }
    }

    /// The island itself, over its shadow: a rounded pill, or a notch hanging from the
    /// screen's edge it `hangs` from. `glow` is a picture spread behind the content.
    pub fn body(&self, a: R, radius: f32, hangs: Option<Edge>, shadow: f32, glow: Option<(&Picture, f32)>) {
        // From under the body, which sits a little higher.
        for i in if shadow > 0.0 { -4..SHADOW } else { 0..0 } {
            let far = i.max(0) as f32 / SHADOW as f32;
            let c = Color(0.0, 0.0, 0.0, 0.17 * shadow * (1.0 - far) * (1.0 - far));
            let ring = r(a.x, a.y + 3.0, a.w, a.h).grow(i as f32);
            let far = radius * 2.0;
            let ring = match hangs {
                None => ring,
                Some(Edge::Top) => r(ring.x, ring.y - far, ring.w, ring.h + far),
                Some(Edge::Bottom) => r(ring.x, ring.y - 3.0, ring.w, ring.h + far),
                Some(Edge::Left) => r(ring.x - far, ring.y, ring.w + far, ring.h),
                Some(Edge::Right) => r(ring.x, ring.y, ring.w + far, ring.h),
            };
            self.outline(ring, (radius + i as f32).max(0.0), 1.4, c);
        }
        let Some(edge) = hangs else {
            self.fill(a, radius, BLACK);
            if let Some((b, o)) = glow {
                self.pour(b, a, radius, o);
            }
            // A hairline, so the pill has an edge over dark windows too.
            self.outline(a.grow(-0.5), radius - 0.5, 1.0, white(0.09));
            return;
        };
        self.hang(a, radius, edge, glow);
    }

    pub fn icon(&self, glyph: char, a: R, size: f32, c: Color) {
        self.text(glyph.encode_utf8(&mut [0; 4]), a, size, Face::Icons, Align::Center, c);
    }
}

/// How far inside the bar the point is; below zero outside.
fn capsule(b: &R, x: f32, y: f32) -> f32 {
    let rad = b.w / 2.0;
    let cy = y.clamp(b.y + rad, (b.y + b.h - rad).max(b.y + rad));
    rad - (x - b.x - rad).hypot(y - cy)
}

/// The island's own.
pub const BLACK: Color = Color(0.024, 0.024, 0.03, 1.0);

/// How far the shadow reaches.
pub const SHADOW: i32 = 14;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capsules_are_full_inside_and_empty_outside() {
        let b = r(10.0, 10.0, 4.0, 12.0);
        assert_eq!(capsule(&b, 12.0, 16.0), 2.0);
        assert_eq!(capsule(&b, 16.0, 16.0), -2.0);
        assert!(capsule(&b, 10.0, 10.0) < -0.5); // The corner is round.
        assert_eq!(capsule(&b, 12.0, 24.0), -2.0);
    }
}
