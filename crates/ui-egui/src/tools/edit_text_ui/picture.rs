//! What is typed in the open paragraph, drawn by what draws the pages: while it is typed in, a paragraph looks as it did
//! before and as it will once it is saved.

use std::hash::{DefaultHasher, Hash, Hasher};

use egui::{Color32, Pos2, Rect, Shape, TextureHandle, TextureOptions, Vec2, pos2, vec2};
use pdfcraft_engine::{Document, DraftFont};
use pdfcraft_render::{Letters, draw_letters};

use super::LineEditor;
use super::layout::{color32, draft_letters};

/// The most pixels a picture has. Letters of a paragraph larger than this are so large that a pixel doesn't matter.
const MOST_PIXELS: f64 = 12e6;

/// The letters of a draft on a clear ground, in pixels of the screen.
pub(super) struct LetterPixels {
    /// Where the top left is, on a whole pixel.
    pub(super) corner: [f64; 2],
    pub(super) size: [usize; 2],
    /// Premultiplied.
    pub(super) rgba: Vec<u8>,
}

/// The letters of `ed`, whose box has its top left at `origin`, with `scale` pixels to a point. `None` when egui has to
/// draw them: text in another style, letters that join, or a font that can't be read.
pub(super) fn letter_pixels(doc: &Document, ed: &LineEditor, origin: [f64; 2], scale: f64) -> Option<LetterPixels> {
    let letters = draft_letters(doc, ed)?;
    let (block, lines) = ed.source.as_ref()?;
    let typed: Vec<char> = ed.text.chars().collect();
    let fonts = doc.text_editor_fonts(ed.page);
    let mut runs = Vec::new();
    let mut ink = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for row in &letters.rows {
        for piece in letters.pieces.get(row.pieces.clone())?.iter().filter(|piece| !piece.blank) {
            let line = lines.get(piece.line)?;
            let font = match &piece.font {
                DraftFont::Page(resource) => fonts.iter().find(|font| !font.choice_only && font.resource == *resource)?.shown.as_slice(),
                DraftFont::Face(face) => letters.faces.get(*face)?.bytes(),
            };
            let text = typed.get(piece.chars.clone())?;
            let (size, width) = (line.size * scale, piece.width * scale);
            let x = origin[0] + (piece.start - block.rect[0]) * scale;
            let y = origin[1] + (block.rect[3] - row.baseline - piece.raised) * scale;
            ink = [ink[0].min(x - size), ink[1].min(y - 1.5 * size), ink[2].max(x + width + size), ink[3].max(y + 0.8 * size)];
            // As the page shows it: the black of printers is a dark grey there.
            let color = line.inks.and_then(pdfcraft_render::ink_color).unwrap_or_else(|| {
                let [r, g, b, _] = color32(line.color).to_array();
                [r, g, b]
            });
            let glyph = piece.code.and_then(pdfcraft_fonts::pdf::coded);
            runs.push(Letters { font, text, glyph, size, start: [x, y], width, stretch: piece.scale, color });
        }
    }
    let corner = [ink[0].floor(), ink[1].floor()];
    let [width, height] = [(ink[2] - corner[0]).ceil(), (ink[3] - corner[1]).ceil()];
    if !(width >= 1.0 && height >= 1.0 && width * height <= MOST_PIXELS && width.max(height) <= f64::from(u16::MAX)) {
        return None;
    }
    for run in &mut runs {
        run.start = [run.start[0] - corner[0], run.start[1] - corner[1]];
    }
    let rgba = draw_letters(width as u16, height as u16, runs)?;
    Some(LetterPixels { corner, size: [width as usize, height as usize], rgba })
}

/// [`LetterPixels`] on the screen, kept as long as they stay the same.
#[derive(Clone)]
pub(super) struct LetterPicture {
    key: u64,
    texture: TextureHandle,
    /// From the top left of the paragraph's box to that of the picture, in points.
    at: Vec2,
    size: Vec2,
}

impl LetterPicture {
    /// The picture of `ed`, whose box has its top left at `origin`, with `scale` screen points to a point of the page:
    /// `last` when it shows the same.
    pub(super) fn of(ctx: &egui::Context, doc: &Document, ed: &LineEditor, origin: Pos2, scale: f32, last: Option<&Self>) -> Option<Self> {
        let pixels = f64::from(ctx.pixels_per_point());
        let place = [origin.x, origin.y].map(|v| f64::from(v) * pixels);
        // Moved by whole pixels, the letters stay the same.
        let between = place.map(|v| ((v - v.floor()) * 64.0).round() as i64);
        let mut key = DefaultHasher::new();
        (doc.edit_generation(), ed.page, ed.block, &ed.text, format!("{:?}", ed.style())).hash(&mut key);
        (scale.to_bits(), pixels.to_bits(), between).hash(&mut key);
        let key = key.finish();
        if let Some(last) = last.filter(|last| last.key == key) {
            return Some(last.clone());
        }
        let drawn = letter_pixels(doc, ed, place, f64::from(scale) * pixels)?;
        let image = egui::ColorImage::from_rgba_premultiplied(drawn.size, &drawn.rgba);
        let points = |v: f64| (v / pixels) as f32;
        Some(Self {
            key,
            texture: ctx.load_texture("typed-paragraph", image, TextureOptions::NEAREST),
            at: vec2(points(drawn.corner[0] - place[0]), points(drawn.corner[1] - place[1])),
            size: vec2(points(drawn.size[0] as f64), points(drawn.size[1] as f64)),
        })
    }

    /// The picture over a paragraph whose box has its top left at `origin`.
    pub(super) fn shape(&self, origin: Pos2) -> Shape {
        let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        Shape::image(self.texture.id(), Rect::from_min_size(origin + self.at, self.size), whole, Color32::WHITE)
    }
}
