//! Letters drawn outside a page exactly as a page draws them, for text that is still being typed.

use hayro::vello_cpu::color::{AlphaColor, Srgb};
use hayro::vello_cpu::kurbo::{Affine, BezPath};
use hayro::vello_cpu::{Pixmap, RenderContext, Resources};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};

/// The colour a page shows for the four inks of a printer, each from 0 to 1.
pub fn ink_color(inks: [f64; 4]) -> Option<[u8; 3]> {
    let mut rgb = [0; 3];
    hayro::hayro_interpret::color::cmyk_to_srgb8(&inks.map(|ink| (ink.clamp(0.0, 1.0) * 255.0).round() as u8), &mut rgb)?;
    Some(rgb)
}

/// Letters of one font beside each other. Lengths are in pixels, from the picture's top left.
pub struct Letters<'a> {
    /// The font file.
    pub font: &'a [u8],
    pub text: &'a [char],
    /// The character that has the one glyph all of `text` is drawn as, for a font that has it.
    pub glyph: Option<char>,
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
/// lacks a letter, or when letters would have to join.
pub fn draw_letters<'a>(width: u16, height: u16, letters: impl IntoIterator<Item = Letters<'a>>) -> Option<Vec<u8>> {
    let mut scene = RenderContext::new(width, height);
    for Letters { font, text, glyph, size, start, width, stretch, color: [r, g, b] } in letters {
        let font = FontRef::from_index(font, 0).ok()?;
        let (outlines, characters) = (font.outline_glyphs(), font.charmap());
        // A page draws its letters in this size and then makes them smaller. Drawn in the size they have, their points are
        // rounded to parts of a pixel.
        let units = Size::new(1000.0);
        let scale = size / 1000.0;
        let metrics = font.glyph_metrics(units, LocationRef::default());
        let glyphs = match glyph.and_then(|c| characters.map(c)) {
            Some(glyph) => vec![glyph],
            // Several characters are a ligature, or a word of a script whose letters join.
            None if text.len() > 1 && !text.iter().all(char::is_ascii_alphabetic) => return None,
            None => text.iter().map(|c| characters.map(*c)).collect::<Option<Vec<_>>>()?,
        };
        let advance = |glyph| metrics.advance_width(glyph).map_or(0.0, f64::from);
        let natural: f64 = glyphs.iter().map(|glyph| advance(*glyph)).sum();
        let fit = if natural * scale > 0.01 { width / natural } else { 0.0 };
        scene.set_paint(AlphaColor::<Srgb>::from_rgba8(r, g, b, 255));
        let mut x = start[0];
        for glyph in glyphs {
            let mut path = Path::default();
            if let Some(outline) = outlines.get(glyph) {
                outline.draw(DrawSettings::unhinted(units, LocationRef::default()), &mut path).ok()?;
            }
            path.0.apply_affine(Affine::new([stretch * scale, 0.0, 0.0, -scale, x, start[1]]));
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
        Letters { font: pdfcraft_fonts::INTER_REGULAR, text, glyph: None, size: 20.0, start, width: 30.0, stretch: 1.0, color: [0, 0, 0] }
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

    /// Two letters that one glyph shows are drawn as that glyph, where the font has it.
    #[test]
    fn a_glyph_of_its_own_is_drawn_for_its_text() {
        let draw = |text: &[char], glyph| draw_letters(60, 30, [Letters { glyph, ..letters(text, [10.0, 22.0]) }]);
        assert_eq!(draw(&['f', 'i'], Some('l')), draw(&['l'], None));
        assert_eq!(draw(&['f', 'i'], Some('\u{10_0002}')), draw(&['f', 'i'], None), "a font without it draws the letters");
        assert_ne!(draw(&['f', 'i'], None), draw(&['l'], None));
        assert!(draw(&['f', 'ï'], None).is_none(), "letters that may join are not for this");
    }
}
