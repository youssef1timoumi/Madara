//! Drawing with Direct2D on the CPU, into the bitmap the layered window shows. No GPU
//! device is made: that alone would take more memory than the rest of the app.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UPDATELAYEREDWINDOWINFO, UpdateLayeredWindowIndirect};
use windows::core::{Interface, PCWSTR, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::draw::{Align, BLACK, Color, Face, Ink, R, r, white};
use crate::settings::Edge;

pub type Picture = ID2D1Bitmap;

pub struct Painter {
    d2d: ID2D1Factory,
    dw: IDWriteFactory,
    rt: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle,
    dc: HDC,
    bitmap: HBITMAP,
    pub bits: *mut u8,
    /// In pixels.
    pub size: (i32, i32),
    pub scale: f32,
    text: PCWSTR,
    icons: PCWSTR,
    formats: RefCell<HashMap<(u32, Face, Align), IDWriteTextFormat>>,
    /// What everything is faded by, for one view crossing into another.
    pub alpha: Cell<f32>,
    pub off: Cell<(f32, f32)>,
    /// From here to the pixels of what's drawn.
    base: Cell<Matrix3x2>,
}

impl Drop for Painter {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

impl Painter {
    pub fn new(w: f32, h: f32, scale: f32) -> Result<Self> {
        let size = ((w * scale).ceil() as i32, (h * scale).ceil() as i32);
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let rt = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: PIXELS,
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            })?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = rt.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            let round = d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 1.0,
                    ..Default::default()
                },
                None,
            )?;

            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size.0,
                    biHeight: -size.1,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            SelectObject(dc, bitmap.into());

            // The newer ones came with Windows 11.
            let mut fonts = None;
            dw.GetSystemFontCollection(&mut fonts, false)?;
            let has = |name: PCWSTR| {
                let (mut i, mut found) = (0, windows::core::BOOL(0));
                fonts.as_ref().is_some_and(|f| f.FindFamilyName(name, &mut i, &mut found).is_ok() && found.as_bool())
            };
            let first = |new: PCWSTR, old: PCWSTR| if has(new) { new } else { old };
            let text = first(w!("Segoe UI Variable Text"), w!("Segoe UI"));
            let icons = first(w!("Segoe Fluent Icons"), w!("Segoe MDL2 Assets"));

            Ok(Self {
                d2d,
                dw,
                rt,
                brush,
                round,
                dc,
                bitmap,
                bits: bits.cast(),
                size,
                scale,
                text,
                icons,
                formats: Default::default(),
                alpha: Cell::new(1.0),
                off: Cell::new((0.0, 0.0)),
                base: Cell::new(Matrix3x2::default()),
            })
        }
    }

    /// Starts drawing `area`, emptied. What's around it stays.
    pub fn begin(&self, area: RECT) -> Result<()> {
        unsafe {
            self.rt.BindDC(self.dc, &area)?;
            self.rt.BeginDraw();
            let s = self.scale;
            self.base.set(Matrix3x2 {
                M11: s,
                M12: 0.0,
                M21: 0.0,
                M22: s,
                M31: -area.left as f32,
                M32: -area.top as f32,
            });
            self.rt.SetTransform(&self.base.get());
            self.rt.Clear(Some(&D2D1_COLOR_F::default()));
        }
        self.alpha.set(1.0);
        self.off.set((0.0, 0.0));
        Ok(())
    }

    pub fn end(&self) -> Result<()> {
        unsafe { self.rt.EndDraw(None, None) }
    }

    /// Puts `area` of the bitmap on the screen.
    pub fn show(&self, hwnd: HWND, at: POINT, area: RECT) {
        let size = SIZE { cx: self.size.0, cy: self.size.1 };
        let from = POINT::default();
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: &at,
            psize: &size,
            hdcSrc: self.dc,
            pptSrc: &from,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: &area,
            ..Default::default()
        };
        unsafe {
            let _ = UpdateLayeredWindowIndirect(hwnd, &info);
        }
    }

    /// Puts the whole bitmap on an ordinary window.
    pub fn blit(&self, to: HDC) {
        unsafe {
            let _ = BitBlt(to, 0, 0, self.size.0, self.size.1, Some(self.dc), 0, 0, SRCCOPY);
        }
    }

    fn rect(&self, a: R) -> D2D_RECT_F {
        let (dx, dy) = self.off.get();
        D2D_RECT_F { left: a.x + dx, top: a.y + dy, right: a.x + a.w + dx, bottom: a.y + a.h + dy }
    }

    fn ink(&self, c: Color) -> &ID2D1SolidColorBrush {
        let c = D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: c.3 * self.alpha.get() };
        unsafe { self.brush.SetColor(&c) };
        &self.brush
    }

    pub fn clip(&self, a: R) {
        unsafe { self.rt.PushAxisAlignedClip(&self.rect(a), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
    }

    pub fn unclip(&self) {
        unsafe { self.rt.PopAxisAlignedClip() }
    }

    pub fn fill(&self, a: R, radius: f32, c: Color) {
        let radius = radius.min(a.w / 2.0).min(a.h / 2.0);
        let rr = D2D1_ROUNDED_RECT { rect: self.rect(a), radiusX: radius, radiusY: radius };
        unsafe { self.rt.FillRoundedRectangle(&rr, self.ink(c)) }
    }

    pub fn outline(&self, a: R, radius: f32, width: f32, c: Color) {
        let rr = D2D1_ROUNDED_RECT { rect: self.rect(a), radiusX: radius, radiusY: radius };
        unsafe { self.rt.DrawRoundedRectangle(&rr, self.ink(c), width, None) }
    }

    pub fn bitmap(&self, px: &[u8], side: u32) -> Option<Picture> {
        let props = D2D1_BITMAP_PROPERTIES { pixelFormat: PIXELS, dpiX: 96.0, dpiY: 96.0 };
        let size = D2D_SIZE_U { width: side, height: side };
        unsafe { self.rt.CreateBitmap(size, Some(px.as_ptr().cast()), side * 4, &props) }.ok()
    }

    fn picture(&self, b: &Picture, a: R, opacity: f32) -> Option<ID2D1BitmapBrush> {
        let to = self.rect(a);
        unsafe {
            let size = b.GetSize();
            let props = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            };
            let brush = self.rt.CreateBitmapBrush(b, Some(&props), None).ok()?;
            brush.SetTransform(&Matrix3x2 {
                M11: a.w / size.width,
                M12: 0.0,
                M21: 0.0,
                M22: a.h / size.height,
                M31: to.left,
                M32: to.top,
            });
            brush.SetOpacity(opacity * self.alpha.get());
            Some(brush)
        }
    }

    pub fn image(&self, b: &Picture, a: R, radius: f32) {
        // Pixel for pixel where it's as large as shown: between two pixels it would blur.
        let side = unsafe { b.GetSize() }.width / self.scale;
        let snap = |v: f32| (v * self.scale).round() / self.scale;
        let (dx, dy) = self.off.get();
        let (x, y) = (snap(a.x + dx) - dx, snap(a.y + dy) - dy);
        let a = if (side - a.w).abs() * self.scale < 1.0 { r(x, y, side, side) } else { a };
        self.pour(b, a, radius, 1.0);
    }

    pub fn flush(&self) {
        unsafe {
            let _ = GdiFlush();
        }
    }

    /// A picture, stretched over a rounded shape.
    pub fn pour(&self, b: &Picture, a: R, radius: f32, opacity: f32) {
        let Some(brush) = self.picture(b, a, opacity) else { return };
        let rr = D2D1_ROUNDED_RECT { rect: self.rect(a), radiusX: radius, radiusY: radius };
        unsafe { self.rt.FillRoundedRectangle(&rr, &brush) }
    }

    /// The notch, hanging from an edge of the screen.
    pub fn hang(&self, a: R, radius: f32, edge: Edge, glow: Option<(&Picture, f32)>) {
        let Ok(shape) = self.notch(a, radius, edge) else { return };
        unsafe {
            self.rt.FillGeometry(&shape, self.ink(BLACK), None);
            if let Some((b, o)) = glow
                && let Some(brush) = self.picture(b, a, o)
            {
                self.rt.FillGeometry(&shape, &brush, None);
            }
        }
    }

    fn notch(&self, a: R, radius: f32, edge: Edge) -> Result<ID2D1PathGeometry> {
        let flare = 9.0;
        // Drawn as if hanging from the top: x goes along the edge and y away from it.
        let (long, deep) = if edge.side() { (a.h, a.w) } else { (a.w, a.h) };
        let rad = radius.min(deep - flare).min(long / 2.0).max(1.0);
        let (left, right, top, low) = (0.0, long, 0.0, deep);
        let at = |x: f32, y: f32| {
            let (x, y) = match edge {
                Edge::Top => (a.x + x, a.y + y),
                Edge::Bottom => (a.x + x, a.y + a.h - y),
                Edge::Left => (a.x + y, a.y + x),
                Edge::Right => (a.x + a.w - y, a.y + x),
            };
            Vector2 { X: x, Y: y }
        };
        unsafe {
            let path = self.d2d.CreatePathGeometry()?;
            let sink = path.Open()?;
            let arc = |x, y, rad: f32, dir| {
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: at(x, y),
                    size: D2D_SIZE_F { width: rad, height: rad },
                    rotationAngle: 0.0,
                    sweepDirection: dir,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
            };
            let (mut cw, mut ccw) = (D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE);
            if matches!(edge, Edge::Bottom | Edge::Left) {
                std::mem::swap(&mut cw, &mut ccw); // Mirrored.
            }
            sink.BeginFigure(at(left - flare, top), D2D1_FIGURE_BEGIN_FILLED);
            arc(left, top + flare, flare, cw);
            sink.AddLine(at(left, low - rad));
            arc(left + rad, low, rad, ccw);
            sink.AddLine(at(right - rad, low));
            arc(right, low - rad, rad, ccw);
            sink.AddLine(at(right, top + flare));
            arc(right + flare, top, flare, cw);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            Ok(path)
        }
    }

    /// A filled shape with its corners rounded by `soft`.
    pub fn shape(&self, points: &[(f32, f32)], soft: f32, c: Color) {
        let (dx, dy) = self.off.get();
        let at = |p: &(f32, f32)| Vector2 { X: p.0 + dx, Y: p.1 + dy };
        let draw = || -> Result<()> {
            unsafe {
                let path = self.d2d.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(at(&points[0]), D2D1_FIGURE_BEGIN_FILLED);
                points[1..].iter().for_each(|p| sink.AddLine(at(p)));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                sink.Close()?;
                let ink = self.ink(c);
                self.rt.FillGeometry(&path, ink, None);
                self.rt.DrawGeometry(&path, ink, soft * 2.0, &self.round);
            }
            Ok(())
        };
        let _ = draw();
    }

    /// One line, centered on `a`'s height and cut with an ellipsis at its width.
    pub fn text(&self, s: &str, a: R, size: f32, face: Face, align: Align, c: Color) {
        if s.is_empty() || self.alpha.get() * c.3 < 0.004 {
            return;
        }
        let Ok(format) = self.format(size, face, align) else { return };
        // Far past what fits, a long line only costs time.
        let s: Vec<u16> = s.chars().take(160).collect::<String>().encode_utf16().collect();
        let options = D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT;
        unsafe {
            self.rt.DrawText(&s, &format, &self.rect(a), self.ink(c), options, DWRITE_MEASURING_MODE_NATURAL);
        }
    }

    /// Draws something larger or smaller and turned, around a point.
    pub fn warped(&self, (cx, cy): (f32, f32), size: f32, degrees: f32, draw: impl FnOnce()) {
        let base = self.base.get();
        let (dx, dy) = self.off.get();
        let (cx, cy) = (cx + dx, cy + dy);
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (a, b) = (size * cos, size * sin);
        let (x, y) = (cx - cx * a + cy * b, cy - cx * b - cy * a);
        let warped = Matrix3x2 {
            M11: a * base.M11,
            M12: b * base.M22,
            M21: -b * base.M11,
            M22: a * base.M22,
            M31: x * base.M11 + base.M31,
            M32: y * base.M22 + base.M32,
        };
        unsafe { self.rt.SetTransform(&warped) };
        draw();
        unsafe { self.rt.SetTransform(&base) };
    }

    /// Where the parts of a line start, and how wide it is.
    pub fn places(&self, parts: &[&str], size: f32, face: Face) -> Option<(Vec<f32>, f32)> {
        let s: Vec<u16> = parts.concat().encode_utf16().collect();
        unsafe {
            let format = self.format(size, face, Align::Left).ok()?;
            let layout = self.dw.CreateTextLayout(&s, &format, 10_000.0, 100.0).ok()?;
            let mut at = 0;
            let place = |part: &&str| {
                let (mut x, mut y, mut hit) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
                layout.HitTestTextPosition(at, false, &mut x, &mut y, &mut hit).ok()?;
                at += part.encode_utf16().count() as u32;
                Some(x)
            };
            let starts = parts.iter().map(place).collect::<Option<Vec<f32>>>()?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics).ok()?;
            Some((starts, metrics.width))
        }
    }

    /// Part of a line of lyrics. Unlike [`Self::text`] it can be between two pixels, so that
    /// it moves smoothly.
    pub fn sung(&self, s: &str, (x, cy): (f32, f32), size: f32, ink: Ink) {
        let Ok(format) = self.format(size, Face::Semibold, Align::Left) else { return };
        let s: Vec<u16> = s.encode_utf16().collect();
        let rect = self.rect(r(x, cy - size, 2000.0, 2.0 * size));
        let options = D2D1_DRAW_TEXT_OPTIONS_NO_SNAP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT;
        let write = |brush: &ID2D1Brush| unsafe {
            self.rt.DrawText(&s, &format, &rect, brush, options, DWRITE_MEASURING_MODE_NATURAL);
        };
        match ink {
            Ink::Flat(shade) => {
                if let Ok(brush) = self.ink(white(shade)).cast() {
                    write(&brush);
                }
            }
            Ink::Sweep { from, to, lit, dim } => {
                let (dx, dy) = self.off.get();
                let stop = |position: f32, shade: f32| D2D1_GRADIENT_STOP {
                    position,
                    color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: shade * self.alpha.get() },
                };
                let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: from + dx, Y: cy + dy },
                    endPoint: Vector2 { X: to + dx, Y: cy + dy },
                };
                let brush = unsafe {
                    self.rt
                        .CreateGradientStopCollection(&[stop(0.0, lit), stop(1.0, dim)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                        .and_then(|stops| self.rt.CreateLinearGradientBrush(&line, None, &stops))
                        .and_then(|b| b.cast())
                };
                if let Ok(brush) = brush {
                    write(&brush);
                }
            }
        }
    }

    /// How wide a line is.
    pub fn measure(&self, s: &str, size: f32, face: Face) -> f32 {
        let s: Vec<u16> = s.encode_utf16().collect();
        let width = || -> Result<f32> {
            unsafe {
                let format = self.format(size, face, Align::Left)?;
                let layout = self.dw.CreateTextLayout(&s, &format, 10_000.0, 100.0)?;
                let mut metrics = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut metrics)?;
                Ok(metrics.widthIncludingTrailingWhitespace)
            }
        };
        width().unwrap_or(0.0)
    }

    fn format(&self, size: f32, face: Face, align: Align) -> Result<IDWriteTextFormat> {
        let key = ((size * 10.0) as u32, face, align);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Ok(f.clone());
        }
        let (family, weight) = match face {
            Face::Regular => (self.text, DWRITE_FONT_WEIGHT_NORMAL),
            Face::Semibold => (self.text, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Face::Icons => (self.icons, DWRITE_FONT_WEIGHT_NORMAL),
        };
        let format = unsafe {
            let (style, stretch) = (DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL);
            let f = self.dw.CreateTextFormat(family, None, weight, style, stretch, size, w!(""))?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            f.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            if face != Face::Icons {
                let dots = self.dw.CreateEllipsisTrimmingSign(&f)?;
                let cut = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                f.SetTrimming(&cut, &dots.cast::<IDWriteInlineObject>()?)?;
            }
            f
        };
        self.formats.borrow_mut().insert(key, format.clone());
        Ok(format)
    }
}

const PIXELS: D2D1_PIXEL_FORMAT =
    D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
