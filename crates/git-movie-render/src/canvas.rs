//! A frame to draw on: shapes through tiny-skia, text through ab_glyph.
//!
//! Everything is laid out in a virtual 1920×1080 space and scaled to the
//! real frame, so a 640×360 preview is the same picture, smaller.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::LazyLock;

use ab_glyph::{Font, FontArc, GlyphId, PxScale, ScaleFont, point};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

pub const VIRTUAL_W: f32 = 1920.0;
pub const VIRTUAL_H: f32 = 1080.0;

/// An sRGB colour with straight alpha, components 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
        Rgba {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: 1.0,
        }
    }

    /// Parse `#rrggbb`; anything else is `fallback`.
    pub fn hex(text: &str, fallback: Rgba) -> Rgba {
        let digits = text.trim_start_matches('#');
        if digits.len() != 6 {
            return fallback;
        }
        match u32::from_str_radix(digits, 16) {
            Ok(value) => Rgba::rgb((value >> 16) as u8, (value >> 8) as u8, value as u8),
            Err(_) => fallback,
        }
    }

    /// The same colour at `alpha` times its opacity.
    pub fn alpha(self, alpha: f32) -> Rgba {
        Rgba {
            a: self.a * alpha.clamp(0.0, 1.0),
            ..self
        }
    }

    /// Linear mix towards `other` by `t`.
    pub fn mix(self, other: Rgba, t: f32) -> Rgba {
        let t = t.clamp(0.0, 1.0);
        Rgba {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }

    fn paint(self) -> Paint<'static> {
        let mut paint = Paint::default();
        paint.set_color(
            tiny_skia::Color::from_rgba(self.r, self.g, self.b, self.a.clamp(0.0, 1.0))
                .unwrap_or(tiny_skia::Color::BLACK),
        );
        paint.anti_alias = true;
        paint
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    Ui,
    UiBold,
    Mono,
    MonoBold,
}

static FONTS: LazyLock<[FontArc; 4]> = LazyLock::new(|| {
    let load =
        |bytes: &'static [u8]| FontArc::try_from_slice(bytes).expect("bundled font is valid");
    [
        load(include_bytes!("../assets/fonts/DejaVuSans.ttf")),
        load(include_bytes!("../assets/fonts/DejaVuSans-Bold.ttf")),
        load(include_bytes!("../assets/fonts/DejaVuSansMono.ttf")),
        load(include_bytes!("../assets/fonts/DejaVuSansMono-Bold.ttf")),
    ]
});

fn font(face: Face) -> &'static FontArc {
    &FONTS[face as usize]
}

/// A rasterized glyph: coverage 0..=255 per pixel, and where it sits
/// relative to the pen position on the baseline.
struct Bitmap {
    width: usize,
    height: usize,
    left: i32,
    top: i32,
    coverage: Vec<u8>,
}

thread_local! {
    /// Frames are drawn on several threads; each keeps its own glyphs.
    static GLYPHS: RefCell<HashMap<(Face, GlyphId, u32), Option<Bitmap>>> = RefCell::new(HashMap::new());
}

fn rasterize(face: Face, id: GlyphId, px: f32) -> Option<Bitmap> {
    let glyph = id.with_scale_and_position(PxScale::from(px), point(0.0, 0.0));
    let outlined = font(face).outline_glyph(glyph)?;
    let bounds = outlined.px_bounds();
    let (width, height) = (
        bounds.width().ceil() as usize,
        bounds.height().ceil() as usize,
    );
    if width == 0 || height == 0 {
        return None;
    }
    let mut coverage = vec![0u8; width * height];
    outlined.draw(|x, y, c| {
        if let Some(cell) = coverage.get_mut(y as usize * width + x as usize) {
            *cell = (c.clamp(0.0, 1.0) * 255.0) as u8;
        }
    });
    Some(Bitmap {
        width,
        height,
        left: bounds.min.x.floor() as i32,
        top: bounds.min.y.floor() as i32,
        coverage,
    })
}

/// The width of `text` at `size` virtual pixels.
pub fn measure(text: &str, size: f32, face: Face) -> f32 {
    let scaled = font(face).as_scaled(PxScale::from(size));
    let mut width = 0.0;
    let mut previous: Option<GlyphId> = None;
    for ch in text.chars() {
        let id = scaled.glyph_id(ch);
        if let Some(prev) = previous {
            width += scaled.kern(prev, id);
        }
        width += scaled.h_advance(id);
        previous = Some(id);
    }
    width
}

/// Break `text` into lines no wider than `max_width` virtual pixels.
pub fn wrap(text: &str, size: f32, face: Face, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && measure(&candidate, size, face) > max_width {
                lines.push(std::mem::take(&mut line));
                line = word.to_string();
            } else {
                line = candidate;
            }
        }
        lines.push(line);
    }
    lines
}

/// `text` cut to fit `max_width`, with an ellipsis when it was cut.
pub fn fit(text: &str, size: f32, face: Face, max_width: f32) -> String {
    if measure(text, size, face) <= max_width {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        out.push(ch);
        if measure(&out, size, face) + measure("…", size, face) > max_width {
            out.pop();
            break;
        }
    }
    out.push('…');
    out
}

/// One frame.
pub struct Canvas {
    pixmap: Pixmap,
    /// Real pixels per virtual pixel.
    scale: f32,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Canvas {
        Canvas {
            pixmap: Pixmap::new(width.max(1), height.max(1)).expect("non-zero frame size"),
            scale: height as f32 / VIRTUAL_H,
        }
    }

    pub fn width(&self) -> u32 {
        self.pixmap.width()
    }

    pub fn height(&self) -> u32 {
        self.pixmap.height()
    }

    /// RGBA bytes, row by row. Frames are opaque, so premultiplied and
    /// straight alpha are the same bytes.
    pub fn data(&self) -> &[u8] {
        self.pixmap.data()
    }

    pub fn save_png(&self, path: &std::path::Path) -> anyhow::Result<()> {
        self.pixmap
            .save_png(path)
            .map_err(|e| anyhow::anyhow!("writing {}: {e}", path.display()))
    }

    fn transform(&self) -> Transform {
        Transform::from_scale(self.scale, self.scale)
    }

    pub fn fill(&mut self, color: Rgba) {
        self.pixmap.fill(
            tiny_skia::Color::from_rgba(color.r, color.g, color.b, 1.0)
                .unwrap_or(tiny_skia::Color::BLACK),
        );
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgba) {
        if w <= 0.0 || h <= 0.0 || color.a <= 0.0 {
            return;
        }
        if let Some(rect) = Rect::from_xywh(x, y, w, h) {
            self.pixmap
                .fill_rect(rect, &color.paint(), self.transform(), None);
        }
    }

    pub fn round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Rgba) {
        if w <= 0.0 || h <= 0.0 || color.a <= 0.0 {
            return;
        }
        let r = radius.min(w / 2.0).min(h / 2.0);
        let mut path = PathBuilder::new();
        path.move_to(x + r, y);
        path.line_to(x + w - r, y);
        path.quad_to(x + w, y, x + w, y + r);
        path.line_to(x + w, y + h - r);
        path.quad_to(x + w, y + h, x + w - r, y + h);
        path.line_to(x + r, y + h);
        path.quad_to(x, y + h, x, y + h - r);
        path.line_to(x, y + r);
        path.quad_to(x, y, x + r, y);
        path.close();
        if let Some(path) = path.finish() {
            self.pixmap.fill_path(
                &path,
                &color.paint(),
                FillRule::Winding,
                self.transform(),
                None,
            );
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, color: Rgba) {
        if radius <= 0.0 || color.a <= 0.0 {
            return;
        }
        if let Some(path) = PathBuilder::from_circle(cx, cy, radius) {
            self.pixmap.fill_path(
                &path,
                &color.paint(),
                FillRule::Winding,
                self.transform(),
                None,
            );
        }
    }

    /// Draw `text` with its baseline at `y`, starting at `x`. Returns the
    /// advance width in virtual pixels.
    pub fn text(&mut self, x: f32, y: f32, text: &str, size: f32, face: Face, color: Rgba) -> f32 {
        let advance = measure(text, size, face);
        if color.a <= 0.0 || text.is_empty() {
            return advance;
        }
        let px = size * self.scale;
        // Cache by tenths of a pixel: animated sizes are rare, repeats are not.
        let key_px = (px * 10.0).round() as u32;
        let scaled = font(face).as_scaled(PxScale::from(px));
        let (mut pen, base) = (x * self.scale, (y * self.scale).round() as i32);
        let mut previous: Option<GlyphId> = None;
        let (width, height) = (self.pixmap.width() as i32, self.pixmap.height() as i32);
        let (r, g, b) = (
            (color.r * 255.0) as u32,
            (color.g * 255.0) as u32,
            (color.b * 255.0) as u32,
        );
        let opacity = (color.a.clamp(0.0, 1.0) * 256.0) as u32;
        let pixels = self.pixmap.data_mut();
        GLYPHS.with_borrow_mut(|cache| {
            for ch in text.chars() {
                let id = scaled.glyph_id(ch);
                if let Some(prev) = previous {
                    pen += scaled.kern(prev, id);
                }
                let bitmap = cache
                    .entry((face, id, key_px))
                    .or_insert_with(|| rasterize(face, id, key_px as f32 / 10.0));
                if let Some(bitmap) = bitmap {
                    let (left, top) = (pen.round() as i32 + bitmap.left, base + bitmap.top);
                    for row in 0..bitmap.height as i32 {
                        let py = top + row;
                        if py < 0 || py >= height {
                            continue;
                        }
                        for col in 0..bitmap.width as i32 {
                            let px_x = left + col;
                            if px_x < 0 || px_x >= width {
                                continue;
                            }
                            let cover = u32::from(
                                bitmap.coverage[row as usize * bitmap.width + col as usize],
                            );
                            if cover == 0 {
                                continue;
                            }
                            // 0..=65280: coverage times opacity.
                            let a = cover * opacity;
                            let at = (py * width + px_x) as usize * 4;
                            for (channel, source) in [r, g, b].into_iter().enumerate() {
                                let dest = u32::from(pixels[at + channel]);
                                pixels[at + channel] =
                                    ((source * a + dest * (65_280 - a)) / 65_280) as u8;
                            }
                            pixels[at + 3] = 255;
                        }
                    }
                }
                pen += scaled.h_advance(id);
                previous = Some(id);
            }
        });
        advance
    }

    /// Draw `text` centred on `cx`.
    pub fn text_centered(
        &mut self,
        cx: f32,
        y: f32,
        text: &str,
        size: f32,
        face: Face,
        color: Rgba,
    ) {
        let width = measure(text, size, face);
        self.text(cx - width / 2.0, y, text, size, face, color);
    }

    /// Draw `text` ending at `right`.
    pub fn text_right(
        &mut self,
        right: f32,
        y: f32,
        text: &str,
        size: f32,
        face: Face,
        color: Rgba,
    ) {
        let width = measure(text, size, face);
        self.text(right - width, y, text, size, face, color);
    }

    /// Blend the whole frame towards `color` by `amount` (0 = unchanged).
    pub fn wash(&mut self, color: Rgba, amount: f32) {
        self.rect(0.0, 0.0, VIRTUAL_W, VIRTUAL_H, color.alpha(amount));
    }

    /// Copy the columns left of virtual `x` from `other` (a wipe).
    pub fn copy_left_of(&mut self, other: &Canvas, x: f32) {
        let width = self.pixmap.width() as usize;
        let columns = ((x * self.scale).round().max(0.0) as usize).min(width);
        let (dest, source) = (self.pixmap.data_mut(), other.pixmap.data());
        if dest.len() != source.len() {
            return;
        }
        for row in 0..dest.len() / (width * 4) {
            let start = row * width * 4;
            dest[start..start + columns * 4].copy_from_slice(&source[start..start + columns * 4]);
        }
    }
}

/// Ease in and out: slow, fast, slow. `t` is clamped to 0..=1.
pub fn ease(t: f64) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let eased = if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    };
    eased as f32
}

/// Progress of an animation that runs from `start` for `length` seconds.
pub fn progress(t: f64, start: f64, length: f64) -> f32 {
    if length <= 0.0 {
        return if t >= start { 1.0 } else { 0.0 };
    }
    ease((t - start) / length)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_is_smooth_and_bounded() {
        assert_eq!(ease(-1.0), 0.0);
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert_eq!(ease(2.0), 1.0);
        assert!((ease(0.5) - 0.5).abs() < 1e-6);
        // Monotonic, and slow at both ends.
        let samples: Vec<f32> = (0..=100).map(|i| ease(f64::from(i) / 100.0)).collect();
        assert!(samples.windows(2).all(|w| w[1] >= w[0]));
        assert!(samples[5] < 0.01 && samples[95] > 0.99);
    }

    #[test]
    fn colours() {
        assert_eq!(
            Rgba::hex("#ff0080", Rgba::rgb(0, 0, 0)),
            Rgba::rgb(255, 0, 128)
        );
        assert_eq!(Rgba::hex("nope", Rgba::rgb(1, 2, 3)), Rgba::rgb(1, 2, 3));
        let half = Rgba::rgb(0, 0, 0).mix(Rgba::rgb(255, 255, 255), 0.5);
        assert!((half.r - 0.5).abs() < 0.01);
    }

    #[test]
    fn measuring_and_wrapping() {
        // Monospace: every character advances the same.
        let one = measure("m", 30.0, Face::Mono);
        assert!((measure("mmmm", 30.0, Face::Mono) - 4.0 * one).abs() < 0.01);
        let lines = wrap("alpha beta gamma delta", 30.0, Face::Mono, one * 11.5);
        assert_eq!(lines, vec!["alpha beta", "gamma delta"]);
        let cut = fit("abcdefghij", 30.0, Face::Mono, one * 5.5);
        assert_eq!(cut, "abcd…");
        assert_eq!(fit("abc", 30.0, Face::Mono, one * 5.0), "abc");
    }

    #[test]
    fn text_marks_pixels_and_scales_with_the_frame() {
        let ink = |width: u32, height: u32| -> usize {
            let mut canvas = Canvas::new(width, height);
            canvas.fill(Rgba::rgb(0, 0, 0));
            canvas.text(
                100.0,
                540.0,
                "Hello",
                120.0,
                Face::UiBold,
                Rgba::rgb(255, 255, 255),
            );
            canvas.data().chunks(4).filter(|p| p[0] > 128).count()
        };
        let (full, preview) = (ink(1920, 1080), ink(640, 360));
        assert!(full > 5000, "text was drawn: {full}");
        // A third of the size in each direction is about a ninth of the ink.
        let ratio = full as f64 / preview as f64;
        assert!((7.0..11.0).contains(&ratio), "{ratio}");
    }

    #[test]
    fn wipe_copies_only_the_left_columns() {
        let mut a = Canvas::new(192, 108);
        a.fill(Rgba::rgb(0, 0, 0));
        let mut b = Canvas::new(192, 108);
        b.fill(Rgba::rgb(255, 255, 255));
        a.copy_left_of(&b, 960.0);
        assert_eq!(a.data()[0], 255, "left half is from b");
        assert_eq!(a.data()[(191) * 4], 0, "right half is still a");
    }
}
