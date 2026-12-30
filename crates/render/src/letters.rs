//! Letters drawn outside a page exactly as a page draws them, for text that is still being typed.

use hayro::vello_cpu::color::{AlphaColor, Srgb};
use hayro::vello_cpu::kurbo::{Affine, BezPath};
use hayro::vello_cpu::{Pixmap, RenderContext, Resources};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};

/// Letters of one font beside each other. Lengths are in pixels, from the picture's top left.
pub struct Letters<'a> {
    /// The font file.
    pub font: &'a [u8],
    pub text: &'a [char],
    pub size: f64,
    /// Where they start, and where their baseline is.
    pub start: [f64; 2],
    /// How far they go.
    pub width: f64,
    /// How wide their shapes are, over what the font says.
    pub stretch: f64,
    pub color: [u8; 3],
}

/// `letters` on a clear picture of `width` by `height` pixels, as premultiplied RGBA. `None` when a font can't be read or
/// lacks a letter.
pub fn draw_letters<'a>(width: u16, height: u16, letters: impl IntoIterator<Item = Letters<'a>>) -> Option<Vec<u8>> {
    let mut scene = RenderContext::new(width, height);
    for Letters { font, text, size, start, width, stretch, color: [r, g, b] } in letters {
        let font = FontRef::from_index(font, 0).ok()?;
        let (outlines, characters) = (font.outline_glyphs(), font.charmap());
        let size = Size::new(size as f32);
        let metrics = font.glyph_metrics(size, LocationRef::default());
        let glyphs = text.iter().map(|c| characters.map(*c)).collect::<Option<Vec<_>>>()?;
        let advance = |glyph| metrics.advance_width(glyph).map_or(0.0, f64::from);
        let natural: f64 = glyphs.iter().map(|glyph| advance(*glyph)).sum();
        let fit = if natural > 0.01 { width / natural } else { 0.0 };
        scene.set_paint(AlphaColor::<Srgb>::from_rgba8(r, g, b, 255));
        let mut x = start[0];
        for glyph in glyphs {
            let mut path = Path::default();
            if let Some(outline) = outlines.get(glyph) {
                outline.draw(DrawSettings::unhinted(size, LocationRef::default()), &mut path).ok()?;
            }
            path.0.apply_affine(Affine::new([stretch, 0.0, 0.0, -1.0, x, start[1]]));
            scene.fill_path(&path.0);
            x += advance(glyph) * fit;
        }
    }
    scene.flush();
    let mut picture = Pixmap::new(width, height);
    scene.render_to_pixmap(&mut Resources::new(), &mut picture);
    Some(picture.data_as_u8_slice().to_vec())
}

#[derive(Default)]
struct Path(BezPath);

impl OutlinePen for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((f64::from(x), f64::from(y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((f64::from(x), f64::from(y)));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.quad_to((f64::from(cx), f64::from(cy)), (f64::from(x), f64::from(y)));
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.0.curve_to((f64::from(ax), f64::from(ay)), (f64::from(bx), f64::from(by)), (f64::from(x), f64::from(y)));
    }

    fn close(&mut self) {
        self.0.close_path();
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn letters(text: &[char], start: [f64; 2]) -> Letters<'_> {
        Letters { font: pdfcraft_fonts::INTER_REGULAR, text, size: 20.0, start, width: 30.0, stretch: 1.0, color: [0, 0, 0] }
    }

    /// Where the middle of the upright stroke in a 60 by 30 picture is, in pixels from the left, and how much ink there
    /// is. How much of a pixel the stroke covers says where in the pixel its side is.
    fn ink(picture: &[u8]) -> (f64, f64) {
        let alpha = |at: usize| f64::from(picture[at * 4 + 3]) / 255.0;
        let covered: Vec<usize> = (0..60).filter(|x| alpha(15 * 60 + x) > 0.0).collect();
        let (first, last) = (covered[0], covered[covered.len() - 1]);
        let left = (first + 1) as f64 - alpha(15 * 60 + first);
        let right = last as f64 + alpha(15 * 60 + last);
        ((left + right) / 2.0, (0..60 * 30).map(alpha).sum())
    }

    /// A letter stands at the place it is given to a fraction of a pixel, which is what keeps typed text evenly spaced.
    #[test]
    fn letters_stand_between_the_pixels() {
        let (at, whole) = ink(&draw_letters(60, 30, [letters(&['l'], [10.0, 22.0])]).unwrap());
        for shift in [0.25, 0.4, 0.75] {
            let (moved, all) = ink(&draw_letters(60, 30, [letters(&['l'], [10.0 + shift, 22.0])]).unwrap());
            assert!((moved - at - shift).abs() < 0.02, "{shift}: moved by {}", moved - at);
            assert!((all - whole).abs() < 0.02 * whole, "{shift}: {all} for {whole}");
        }
    }

    #[test]
    fn a_letter_the_font_lacks_is_not_left_out_silently() {
        assert!(draw_letters(60, 30, [letters(&['\u{0915}'], [10.0, 22.0])]).is_none());
    }
}
