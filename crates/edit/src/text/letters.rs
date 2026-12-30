//! Where the letters of a paragraph's fonts come from: the font in the file, another subset of
//! it, or another font. See [`crate::font_check`] for the order.

use std::cell::RefCell;

use super::fallback::{needs_type3, source_encodes, source_family, type3_faces};
use super::lines::page_dict;
use super::{Dict, Document, EditError, HashMap, Metrics, TextLine, japanese_glyph_from};
use crate::font_check::FontMatch;

/// The font a run of text is in, as far as finding letters for it goes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RunFont {
    /// Its resource name on the page.
    pub(crate) resource: String,
    pub(crate) base_font: String,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
}

impl RunFont {
    pub(crate) fn of(line: &TextLine) -> Self {
        Self { resource: line.font.clone(), base_font: line.base_font.clone(), bold: line.bold, italic: line.italic }
    }
}

/// The fonts of one page, asked letter by letter. A question asked again costs nothing.
pub(crate) struct FontLetters {
    /// The page's fonts by resource name.
    metrics: Vec<(String, Metrics)>,
    /// What each font does for each letter, by the resource of the text and the letter.
    known: RefCell<HashMap<(String, char), (FontMatch, Option<String>)>>,
}

/// The fonts of a page read for one paragraph at most.
const MAX_PAGE_FONTS: usize = 256;

impl FontLetters {
    pub(crate) fn open(doc: &Document, page: usize) -> Result<Self, EditError> {
        let p = page_dict(doc, page)?;
        let fonts: Dict = p.dict.get(b"Resources").and_then(|r| doc.dict(r)).and_then(|r| doc.dict(r.get(b"Font")?)).unwrap_or_default();
        let metrics = fonts
            .iter()
            .take(MAX_PAGE_FONTS)
            .filter_map(|(name, font)| Some((String::from_utf8_lossy(name).into_owned(), Metrics::from_dict(doc, &doc.dict(font)?))))
            .collect();
        Ok(Self { metrics, known: RefCell::default() })
    }

    /// How a letter typed into text in `font` is drawn, and in which font when not its own.
    pub(crate) fn look(&self, font: &RunFont, ch: char) -> (FontMatch, Option<String>) {
        let key = (font.resource.clone(), ch);
        if let Some(found) = self.known.borrow().get(&key) {
            return found.clone();
        }
        let found = self.find(font, ch);
        self.known.borrow_mut().insert(key, found.clone());
        found
    }

    fn find(&self, font: &RunFont, ch: char) -> (FontMatch, Option<String>) {
        let mut utf8 = [0; 4];
        let text: &str = ch.encode_utf8(&mut utf8);
        let face = pdfcraft_fonts::embedding::face_key(&font.base_font);
        let in_file = self
            .metrics
            .iter()
            .filter(|(name, m)| *name == font.resource || pdfcraft_fonts::embedding::face_key(&m.base_font) == face)
            .any(|(_, m)| source_encodes(m, text));
        if in_file || pdfcraft_fonts::embedding::matching_faces(&font.base_font).iter().any(|f| pdfcraft_fonts::embedding::covers(f.bytes, text)) {
            return (FontMatch::Exact, None);
        }
        let family = source_family(&font.base_font);
        if !needs_type3(text) {
            return (FontMatch::Substitute, Some(family.base_font(font.bold, font.italic).to_owned()));
        }
        let faces = type3_faces(text, family, font.bold).map(|(faces, _)| faces).unwrap_or_default();
        let drawn = faces.into_iter().find(|face| japanese_glyph_from(face, ch).is_ok());
        (FontMatch::Substitute, drawn.map(|face| face.family.to_owned()))
    }
}
