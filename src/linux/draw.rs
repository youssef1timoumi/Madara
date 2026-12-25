//! Drawing with Cairo and Pango, on the CPU.

use std::cell::Cell;

use cairo::{Antialias, Context, Extend, Filter, Format, ImageSurface, LineCap, LineJoin, LinearGradient, Matrix, Operator, SurfacePattern};
use pango::{EllipsizeMode, FontDescription, Layout, SCALE as UNITS, Weight};

use super::Rect;
use super::icons::ICONS;
use crate::draw::{Align, BLACK, Color, Face, Ink, R, r, white};
use crate::settings::Edge;

pub type Picture = ImageSurface;

/// Newer Pangos put each letter on a whole pixel unless they're told not to. Older ones,
/// which don't know the word for it, never do.
fn between_pixels(text: &pango::Context) {
    use pango::glib::translate::ToGlibPtr;
    type Set = unsafe extern "C" fn(*mut pango::ffi::PangoContext, pango::glib::ffi::gboolean);
    unsafe {
        let set = libc::dlsym(libc::RTLD_DEFAULT, c"pango_context_set_round_glyph_positions".as_ptr());
        if !set.is_null() {
            std::mem::transmute::<*mut libc::c_void, Set>(set)(text.to_glib_none().0, 0);
        }
    }
}

/// The first of these that's installed.
const FONTS: &str = "Inter, Inter Variable, Adwaita Sans, Noto Sans, Cantarell, Ubuntu, DejaVu Sans, sans-serif";

pub struct Painter {
    cr: Context,
    surface: ImageSurface,
    text: pango::Context,
    /// What `surface` draws into: kept as long, and never moved.
    _pixels: Vec<u32>,
    pub bits: *mut u8,
    /// In pixels.
    pub size: (i32, i32),
    pub scale: f32,
    /// What everything is faded by, for one view crossing into another.
    pub alpha: Cell<f32>,
    pub off: Cell<(f32, f32)>,
}

impl Painter {
    pub fn new(w: f32, h: f32, scale: f32) -> Result<Self, cairo::Error> {
        let size = ((w * scale).ceil() as i32, (h * scale).ceil() as i32);
        let mut pixels = vec![0u32; (size.0 * size.1) as usize];
        let bits: *mut u8 = pixels.as_mut_ptr().cast();
        // The pixels live in the same struct as the surface, and longer.
        let surface = unsafe { ImageSurface::create_for_data_unsafe(bits, Format::ARgb32, size.0, size.1, size.0 * 4) }?;
        let cr = Context::new(&surface)?;
        cr.set_antialias(Antialias::Good);
        let text = pangocairo::functions::create_context(&cr);
        pangocairo::functions::context_set_resolution(&text, 96.0);
        // Placed between pixels: the scale isn't always whole, and lines move.
        let mut options = cairo::FontOptions::new()?;
        options.set_antialias(Antialias::Gray);
        options.set_hint_style(cairo::HintStyle::None);
        options.set_hint_metrics(cairo::HintMetrics::Off);
        pangocairo::functions::context_set_font_options(&text, Some(&options));
        between_pixels(&text);
        let (alpha, off) = (Cell::new(1.0), Cell::new((0.0, 0.0)));
        Ok(Self { cr, surface, text, _pixels: pixels, bits, size, scale, alpha, off })
    }

    /// Starts drawing `area`, emptied. What's around it stays.
    pub fn begin(&self, area: Rect) -> Result<(), cairo::Error> {
        self.surface.mark_dirty();
        let cr = &self.cr;
        cr.status()?;
        cr.identity_matrix();
        cr.reset_clip();
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        cr.rectangle(area.left as f64, area.top as f64, w as f64, h as f64);
        cr.clip();
        cr.set_operator(Operator::Clear);
        cr.paint()?;
        cr.set_operator(Operator::Over);
        cr.scale(self.scale as f64, self.scale as f64);
        self.alpha.set(1.0);
        self.off.set((0.0, 0.0));
        Ok(())
    }

    pub fn end(&self) -> Result<(), cairo::Error> {
        self.flush();
        self.cr.status()
    }

    pub fn flush(&self) {
        self.surface.flush();
    }

    fn moved(&self, x: f32, y: f32) -> (f64, f64) {
        let (dx, dy) = self.off.get();
        ((x + dx) as f64, (y + dy) as f64)
    }

    fn ink(&self, c: Color) {
        self.cr.set_source_rgba(c.0 as f64, c.1 as f64, c.2 as f64, (c.3 * self.alpha.get()) as f64);
    }

    pub fn clip(&self, a: R) {
        let (x, y) = self.moved(a.x, a.y);
        let _ = self.cr.save();
        self.cr.rectangle(x, y, a.w as f64, a.h as f64);
        self.cr.clip();
    }

    pub fn unclip(&self) {
        let _ = self.cr.restore();
    }

    fn round(&self, a: R, radius: f32) {
        use std::f64::consts::FRAC_PI_2 as TURN;
        let radius = radius.min(a.w / 2.0).min(a.h / 2.0).max(0.0) as f64;
        let ((x, y), (w, h)) = (self.moved(a.x, a.y), (a.w as f64, a.h as f64));
        let cr = &self.cr;
        cr.new_path();
        if radius < 0.01 {
            cr.rectangle(x, y, w, h);
            return;
        }
        cr.arc(x + w - radius, y + radius, radius, -TURN, 0.0);
        cr.arc(x + w - radius, y + h - radius, radius, 0.0, TURN);
        cr.arc(x + radius, y + h - radius, radius, TURN, 2.0 * TURN);
        cr.arc(x + radius, y + radius, radius, 2.0 * TURN, 3.0 * TURN);
        cr.close_path();
    }

    pub fn fill(&self, a: R, radius: f32, c: Color) {
        self.ink(c);
        self.round(a, radius);
        let _ = self.cr.fill();
    }

    pub fn outline(&self, a: R, radius: f32, width: f32, c: Color) {
        self.ink(c);
        self.round(a, radius);
        self.cr.set_line_width(width as f64);
        let _ = self.cr.stroke();
    }

    pub fn bitmap(&self, px: &[u8], side: u32) -> Option<Picture> {
        ImageSurface::create_for_data(px.to_vec(), Format::ARgb32, side as i32, side as i32, side as i32 * 4).ok()
    }

    /// Fills the path with a picture stretched over `a`.
    fn paint(&self, b: &Picture, a: R, opacity: f32) {
        let pattern = SurfacePattern::create(b);
        let (x, y) = self.moved(a.x, a.y);
        let (sx, sy) = (b.width() as f64 / a.w as f64, b.height() as f64 / a.h as f64);
        pattern.set_matrix(Matrix::new(sx, 0.0, 0.0, sy, -x * sx, -y * sy));
        pattern.set_extend(Extend::Pad);
        pattern.set_filter(Filter::Bilinear);
        let cr = &self.cr;
        if cr.set_source(&pattern).is_err() {
            return;
        }
        let opacity = opacity * self.alpha.get();
        if opacity > 0.999 {
            let _ = cr.fill();
        } else {
            let _ = cr.save();
            cr.clip();
            let _ = cr.paint_with_alpha(opacity as f64);
            let _ = cr.restore();
        }
    }

    /// A picture, stretched over a rounded shape.
    pub fn pour(&self, b: &Picture, a: R, radius: f32, opacity: f32) {
        self.round(a, radius);
        self.paint(b, a, opacity);
    }

    pub fn image(&self, b: &Picture, a: R, radius: f32) {
        // Pixel for pixel where it's as large as shown: between two pixels it would blur.
        let side = b.width() as f32 / self.scale;
        let snap = |v: f32| (v * self.scale).round() / self.scale;
        let (dx, dy) = self.off.get();
        let (x, y) = (snap(a.x + dx) - dx, snap(a.y + dy) - dy);
        let a = if (side - a.w).abs() * self.scale < 1.0 { r(x, y, side, side) } else { a };
        self.pour(b, a, radius, 1.0);
    }

    /// The notch, hanging from an edge of the screen.
    pub fn hang(&self, a: R, radius: f32, edge: Edge, glow: Option<(&Picture, f32)>) {
        self.notch(a, radius, edge);
        self.ink(BLACK);
        let _ = self.cr.fill();
        if let Some((b, o)) = glow {
            self.notch(a, radius, edge);
            self.paint(b, a, o);
        }
    }

    fn notch(&self, a: R, radius: f32, edge: Edge) {
        let flare = 9.0;
        // Drawn as if hanging from the top: x goes along the edge and y away from it.
        let (long, deep) = if edge.side() { (a.h, a.w) } else { (a.w, a.h) };
        let rad = radius.min(deep - flare).min(long / 2.0).max(1.0);
        let at = |(x, y): (f32, f32)| match edge {
            Edge::Top => self.moved(a.x + x, a.y + y),
            Edge::Bottom => self.moved(a.x + x, a.y + a.h - y),
            Edge::Left => self.moved(a.x + y, a.y + x),
            Edge::Right => self.moved(a.x + a.w - y, a.y + x),
        };
        let cr = &self.cr;
        // A quarter of a circle around a corner.
        let bend = |from: (f32, f32), corner: (f32, f32), to: (f32, f32)| {
            let near = |p: (f32, f32)| at((p.0 + (corner.0 - p.0) * 0.5523, p.1 + (corner.1 - p.1) * 0.5523));
            let (p, q, end) = (near(from), near(to), at(to));
            cr.curve_to(p.0, p.1, q.0, q.1, end.0, end.1);
        };
        let line = |p| {
            let (x, y) = at(p);
            cr.line_to(x, y);
        };
        cr.new_path();
        let (x, y) = at((-flare, 0.0));
        cr.move_to(x, y);
        bend((-flare, 0.0), (0.0, 0.0), (0.0, flare));
        line((0.0, deep - rad));
        bend((0.0, deep - rad), (0.0, deep), (rad, deep));
        line((long - rad, deep));
        bend((long - rad, deep), (long, deep), (long, deep - rad));
        line((long, flare));
        bend((long, flare), (long, 0.0), (long + flare, 0.0));
        cr.close_path();
    }

    /// A filled shape with its corners rounded by `soft`.
    pub fn shape(&self, points: &[(f32, f32)], soft: f32, c: Color) {
        let cr = &self.cr;
        cr.new_path();
        for p in points {
            let (x, y) = self.moved(p.0, p.1);
            cr.line_to(x, y);
        }
        cr.close_path();
        cr.set_line_width(soft as f64 * 2.0);
        cr.set_line_join(LineJoin::Round);
        cr.set_line_cap(LineCap::Round);
        self.ink(c);
        let _ = cr.fill_preserve();
        let _ = cr.stroke();
    }

    fn layout(&self, s: &str, size: f32, face: Face) -> Layout {
        let layout = Layout::new(&self.text);
        let mut font = FontDescription::from_string(FONTS);
        font.set_weight(if face == Face::Semibold { Weight::Semibold } else { Weight::Normal });
        // Other fonts are a little larger at the same size than Windows'.
        font.set_absolute_size(size as f64 * 0.95 * UNITS as f64);
        layout.set_font_description(Some(&font));
        layout.set_single_paragraph_mode(true);
        layout.set_text(s);
        layout
    }

    /// Writes with what's set as the source.
    fn write(&self, layout: &Layout, x: f32, cy: f32) {
        let high = layout.size().1 as f32 / UNITS as f32;
        let (x, y) = self.moved(x, cy - high / 2.0);
        self.cr.move_to(x, y);
        pangocairo::functions::show_layout(&self.cr, layout);
        self.cr.new_path();
    }

    /// One line, centered on `a`'s height and cut with an ellipsis at its width.
    pub fn text(&self, s: &str, a: R, size: f32, face: Face, align: Align, c: Color) {
        if s.is_empty() || self.alpha.get() * c.3 < 0.004 {
            return;
        }
        if face == Face::Icons {
            return self.glyph(s, a, size, c);
        }
        // Far past what fits, a long line only costs time.
        let s: String = s.chars().take(160).collect();
        let layout = self.layout(&s, size, face);
        let mut w = layout.size().0 as f32 / UNITS as f32;
        if w > a.w + 0.5 {
            layout.set_ellipsize(EllipsizeMode::End);
            layout.set_width((a.w * UNITS as f32) as i32);
            w = a.w;
        }
        let x = match align {
            Align::Left => a.x,
            Align::Center => a.x + (a.w - w) / 2.0,
            Align::Right => a.x + a.w - w,
        };
        self.ink(c);
        self.write(&layout, x, a.mid().1);
    }

    fn glyph(&self, s: &str, a: R, size: f32, c: Color) {
        let Some((_, path)) = ICONS.iter().find(|i| s.starts_with(i.0)) else { return };
        let cr = &self.cr;
        let k = size * 1.2 / 20.0;
        let (cx, cy) = a.mid();
        let mut parts = path.split(' ');
        let mut step = |n: usize| {
            let mut p = [(0.0, 0.0); 3];
            for p in &mut p[..n] {
                let mut next = || parts.next().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
                let (x, y) = (next(), next());
                *p = self.moved(cx + (x - 10.0) * k, cy + (y - 10.0) * k);
            }
            (p, parts.next())
        };
        cr.new_path();
        let mut op = Some("");
        while let Some(now) = op {
            let n = match now {
                "M" | "L" => 1,
                "C" => 3,
                _ => 0,
            };
            let (p, next) = step(n);
            match now {
                "M" => cr.move_to(p[0].0, p[0].1),
                "L" => cr.line_to(p[0].0, p[0].1),
                "C" => cr.curve_to(p[0].0, p[0].1, p[1].0, p[1].1, p[2].0, p[2].1),
                "Z" => cr.close_path(),
                _ => {}
            }
            op = next;
        }
        self.ink(c);
        let _ = cr.fill();
    }

    /// Draws something larger or smaller and turned, around a point.
    pub fn warped(&self, (cx, cy): (f32, f32), size: f32, degrees: f32, draw: impl FnOnce()) {
        let (x, y) = self.moved(cx, cy);
        let cr = &self.cr;
        let _ = cr.save();
        cr.translate(x, y);
        cr.rotate(degrees.to_radians() as f64);
        cr.scale(size.max(0.001) as f64, size.max(0.001) as f64);
        cr.translate(-x, -y);
        draw();
        let _ = cr.restore();
    }

    /// Where the parts of a line start, and how wide it is.
    pub fn places(&self, parts: &[&str], size: f32, face: Face) -> Option<(Vec<f32>, f32)> {
        let layout = self.layout(&parts.concat(), size, face);
        let mut at = 0;
        let place = |part: &&str| {
            let x = layout.index_to_pos(at).x() as f32 / UNITS as f32;
            at += part.len() as i32;
            x
        };
        let starts = parts.iter().map(place).collect();
        Some((starts, layout.size().0 as f32 / UNITS as f32))
    }

    /// Part of a line of lyrics.
    pub fn sung(&self, s: &str, (x, cy): (f32, f32), size: f32, ink: Ink) {
        match ink {
            Ink::Flat(shade) => self.ink(white(shade)),
            Ink::Sweep { from, to, lit, dim } => {
                let ((a, y), (b, _)) = (self.moved(from, cy), self.moved(to, cy));
                let line = LinearGradient::new(a, y, b, y);
                let alpha = self.alpha.get();
                line.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, (lit * alpha) as f64);
                line.add_color_stop_rgba(1.0, 1.0, 1.0, 1.0, (dim * alpha) as f64);
                if self.cr.set_source(&line).is_err() {
                    return;
                }
            }
        }
        self.write(&self.layout(s, size, Face::Semibold), x, cy);
    }

    /// How wide a line is.
    pub fn measure(&self, s: &str, size: f32, face: Face) -> f32 {
        self.layout(s, size, face).size().0 as f32 / UNITS as f32
    }
}
