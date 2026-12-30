//! Where the letters of a paragraph's fonts come from: the font in the file, another subset of
//! it, the same font installed here, a bundled one. See [`crate::font_check`] for the order.
//! What is asked before an edit and what the edit draws both come from here, so they agree.

use std::cell::RefCell;
use std::sync::Arc;

use pdfcraft_cos::ObjRef;
use pdfcraft_fonts::embedding::{self, Cut, Program, ProgramInFile};
use pdfcraft_fonts::stand_in::{Wanted, stand_in};

use super::fallback::{encode_typed, source_family, type3_faces};
use super::lines::page_dict;
use super::{Dict, Document, DraftFace, DraftFont, EditError, HashMap, Metrics, Object, TextLine, japanese_glyph_from};
use crate::added::Family;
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

    /// The face of its family in that weight and slant. It is found by its name: no font of a page has its resource.
    pub(crate) fn styled(&self, bold: bool, italic: bool) -> Self {
        let base_font = pdfcraft_fonts::font_name::with_style(&self.base_font, bold, italic);
        Self { resource: format!("{BY_NAME}{base_font}"), base_font, bold, italic }
    }
}

/// Starts the resource of a font that is only known by its name.
const BY_NAME: char = '\0';

/// How a letter typed into text of some font is drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Letter {
    pub(crate) matches: FontMatch,
    /// The font it is drawn in, when that is not the text's own.
    pub(crate) face: Option<String>,
    /// Its advance, in ems.
    pub(crate) advance: f64,
    pub(crate) place: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Place {
    /// In a font of the page: its resource name, and the letter's code there.
    Page(String, Vec<u8>),
    /// In a font of another page.
    Elsewhere(ObjRef, Vec<u8>),
    /// A glyph of a font program, which the document gets with the letters in use
    /// ([`FontLetters::write`]).
    Program(usize, u16),
    /// The outlines of a face that is drawn, not embedded.
    Outlines,
}

/// A font program letters are taken from.
#[derive(Clone)]
struct Used {
    bytes: FaceProgram,
    /// The name it gets in the document.
    name: String,
    stands_in_for: Option<String>,
}

#[derive(Clone)]
pub(crate) enum FaceProgram {
    /// Installed or bundled.
    Outside(&'static [u8]),
    /// The document's own.
    InFile(Arc<ProgramInFile>),
    /// Of a font of another page, made readable for an editor. No letters are written from it.
    Shown(Arc<Vec<u8>>),
}

impl FaceProgram {
    pub(crate) fn get(&self) -> &[u8] {
        match self {
            FaceProgram::Outside(bytes) => bytes,
            FaceProgram::InFile(file) => &file.bytes,
            FaceProgram::Shown(bytes) => bytes,
        }
    }

    /// Tells it from every other program, for the rest of the process.
    fn key(&self) -> String {
        use std::hash::{DefaultHasher, Hasher};
        match self {
            // Never freed, so its place names it.
            FaceProgram::Outside(bytes) => format!("pdf-face-{:x}-{}", bytes.as_ptr() as usize, bytes.len()),
            FaceProgram::InFile(_) | FaceProgram::Shown(_) => {
                let mut content = DefaultHasher::new();
                content.write(self.get());
                format!("pdf-letters-{:016x}", content.finish())
            }
        }
    }
}

/// A font of the page, read when text in it is first asked about.
struct PageFont {
    name: String,
    /// [`embedding::face_key`] of its `/BaseFont`.
    face: String,
    base_font: String,
    font: Object,
    metrics: std::cell::OnceCell<Option<Metrics>>,
}

/// The document's fonts, asked letter by letter. A question asked again costs nothing.
pub(crate) struct FontLetters {
    doc: Document,
    page: usize,
    /// The page's fonts by resource name.
    fonts: Dict,
    page_fonts: Vec<PageFont>,
    /// What each font does for each letter, by the resource of the text and the letter.
    known: RefCell<HashMap<(String, char), Option<Letter>>>,
    /// The programs letters came from, as [`Place::Program`] numbers them.
    programs: RefCell<Vec<Used>>,
    /// The same for an editor: the first ones of `programs`.
    faces: RefCell<Vec<DraftFace>>,
    /// The font an editor shows the text of each font in, by the font's resource name or object.
    shown: RefCell<HashMap<String, DraftFont>>,
    /// The programs in the file by resource name, when they map letters themselves.
    in_file: RefCell<HashMap<String, Option<FaceProgram>>>,
    /// The complete font of each name, when it is installed, bundled or loaded.
    complete: RefCell<HashMap<String, Option<&'static [u8]>>>,
    /// The fonts of the other pages, read when the page's own lack a letter.
    others: std::cell::OnceCell<Vec<(String, ObjRef, String)>>,
    /// Those of one name.
    subsets: RefCell<HashMap<String, Arc<Vec<(ObjRef, Metrics)>>>>,
}

/// The fonts of a page looked at for other subsets of a paragraph's font, and the pages whose fonts are looked at.
const MAX_PAGE_FONTS: usize = 256;
const MAX_PAGES: usize = 400;
/// Other subsets of one font read at most.
const MAX_SUBSETS: usize = 48;

/// Whether a `/BaseFont` names the face `font` is looked for by. A font of the page is told by [`embedding::face_key`]
/// alone.
fn same_face(font: &RunFont) -> impl Fn(&str) -> bool + use<> {
    let wanted = font.resource.starts_with(BY_NAME).then(|| pdfcraft_fonts::font_name::style_key(&font.base_font));
    move |base_font| wanted.as_ref().is_some_and(|wanted| pdfcraft_fonts::font_name::style_key(base_font) == *wanted)
}

/// The fonts of `page`'s resources.
fn fonts_of(doc: &Document, page: &pdfcraft_model::Page) -> Dict {
    page.dict.get(b"Resources").and_then(|r| doc.dict(r)).and_then(|r| doc.dict(r.get(b"Font")?)).unwrap_or_default()
}

impl FontLetters {
    pub(crate) fn open(doc: &Document, page: usize) -> Result<Self, EditError> {
        let fonts = fonts_of(doc, &page_dict(doc, page)?);
        let page_fonts = fonts
            .iter()
            .filter_map(|(name, font)| {
                let base_font = pdfcraft_fonts::pdf::base_font_name(doc, &doc.dict(font)?);
                let (name, face) = (String::from_utf8_lossy(name).into_owned(), embedding::face_key(&base_font));
                Some(PageFont { name, face, base_font, font: font.clone(), metrics: std::cell::OnceCell::new() })
            })
            .collect();
        Ok(Self {
            doc: doc.clone(),
            page,
            fonts,
            page_fonts,
            known: RefCell::default(),
            programs: RefCell::default(),
            faces: RefCell::default(),
            shown: RefCell::default(),
            in_file: RefCell::default(),
            complete: RefCell::default(),
            others: std::cell::OnceCell::new(),
            subsets: RefCell::default(),
        })
    }

    /// How a letter typed into text in `font` is drawn, and in which font when not its own.
    pub(crate) fn look(&self, font: &RunFont, ch: char) -> (FontMatch, Option<String>) {
        self.letter(font, ch).map_or((FontMatch::Substitute, None), |letter| (letter.matches, letter.face))
    }

    /// How a letter typed into text in `font` is drawn; `None` when no font here has it.
    pub(crate) fn letter(&self, font: &RunFont, ch: char) -> Option<Letter> {
        let key = (font.resource.clone(), ch);
        if let Some(found) = self.known.borrow().get(&key) {
            return found.clone();
        }
        let found = self.find(font, ch);
        self.known.borrow_mut().insert(key, found.clone());
        found
    }

    fn find(&self, font: &RunFont, ch: char) -> Option<Letter> {
        let mut utf8 = [0; 4];
        let text: &str = ch.encode_utf8(&mut utf8);
        let exact = |advance: f64, place: Place| Letter { matches: FontMatch::Exact, face: None, advance, place };
        if let Some((name, m, code)) = self.own(font).find_map(|(name, m)| Some((name, m, encode_typed(m, text)?))) {
            return Some(exact(width(m, &code), Place::Page(name.to_owned(), code)));
        }
        // A space is a gap where the font has none.
        if ch.is_whitespace() {
            return None;
        }
        if let Some((font, m, code)) = self.subsets(font).iter().find_map(|(font, m)| Some((*font, m, encode_typed(m, text)?))) {
            return Some(exact(width(m, &code), Place::Elsewhere(font, code)));
        }
        let named = |used: Used, matches: FontMatch, face: Option<String>| {
            let (glyph, advance) = embedding::glyph_of(used.bytes.get(), ch)?;
            Some(Letter { matches, face, advance, place: Place::Program(self.program(used), glyph) })
        };
        if let Some(program) = self.own(font).find_map(|(name, _)| self.program_in_file(name).filter(|p| embedding::draws(p.get(), ch))) {
            return named(Used { bytes: program, name: font.base_font.clone(), stands_in_for: None }, FontMatch::Exact, None);
        }
        if let Some(bytes) = self.complete(font)
            && let Some(letter) =
                named(Used { bytes: FaceProgram::Outside(bytes), name: font.base_font.clone(), stands_in_for: None }, FontMatch::Exact, None)
        {
            return Some(letter);
        }
        let widths = |c: char| self.own(font).find_map(|(_, m)| encode_typed(m, c.encode_utf8(&mut [0; 4])).map(|code| width(m, &code)));
        if let Some((used, matches, face)) = self.stand_in(font, ch, &widths) {
            return named(used, matches, Some(display(face)));
        }
        let faces = type3_faces(text, source_family(&font.base_font), font.bold).map(|(faces, _)| faces).unwrap_or_default();
        let (face, outline) = faces.into_iter().find_map(|face| Some((face, japanese_glyph_from(face, ch).ok()?)))?;
        Some(Letter { matches: FontMatch::Substitute, face: Some(face.family.to_owned()), advance: outline.width, place: Place::Outlines })
    }

    /// Refuses a letter that saving left out of a font the person loaded: that font has to be there again, no other
    /// takes its place unasked.
    pub(crate) fn check_reduced(&self, font: &RunFont, ch: char) -> Result<(), EditError> {
        let dict = self.fonts.get(font.resource.as_bytes()).and_then(|f| self.doc.dict(f));
        dict.map_or(Ok(()), |dict| crate::loaded_fonts::check_shown(&self.doc, &dict, ch.encode_utf8(&mut [0; 4])))
    }

    /// The bundled font that draws `ch` in place of `font`, how close it is, and its name for people.
    fn stand_in(
        &self,
        font: &RunFont,
        ch: char,
        advance: &dyn Fn(char) -> Option<f64>,
    ) -> Option<(Used, FontMatch, &'static pdfcraft_fonts::EmbeddedFace)> {
        let family = source_family(&font.base_font);
        let wanted = Wanted {
            base_font: &font.base_font,
            serif: family == Family::Times,
            mono: family == Family::Courier,
            bold: font.bold,
            italic: font.italic,
            advance,
        };
        let found = stand_in(&wanted, ch)?;
        let used = Used {
            bytes: FaceProgram::Outside(found.face.bytes),
            name: found.face.name().replace(' ', "-").replacen("-Regular", "", 1),
            stands_in_for: Some(font.base_font.clone()),
        };
        Some((used, if found.same_widths { FontMatch::Close } else { FontMatch::Substitute }, found.face))
    }

    /// The page's fonts that are the text's own: the one it is in, then other subsets of it.
    fn own<'a>(&'a self, font: &'a RunFont) -> impl Iterator<Item = (&'a str, &'a Metrics)> {
        let face = embedding::face_key(&font.base_font);
        let named = same_face(font);
        let first = self.page_fonts.iter().filter(|f| f.name == font.resource);
        let same = move |f: &&PageFont| f.name != font.resource && !face.is_empty() && (f.face == face || named(&f.base_font));
        let rest = self.page_fonts.iter().take(MAX_PAGE_FONTS).filter(same);
        let read = |f: &'a PageFont| {
            f.metrics.get_or_init(|| Some(Metrics::from_dict(&self.doc, &self.doc.dict(&f.font)?))).as_ref().map(|m| (f.name.as_str(), m))
        };
        // What only stands in for the font is never taken for it.
        first.chain(rest).filter_map(read).filter(|(_, m)| m.stands_in_for.is_none())
    }

    /// The fonts of the other pages, nearest page first: resource name, object and `/BaseFont`.
    fn others(&self) -> &[(String, ObjRef, String)] {
        self.others.get_or_init(|| {
            let mut pages: Vec<_> = pdfcraft_model::pages(&self.doc).into_iter().enumerate().filter(|(i, _)| *i != self.page).collect();
            pages.sort_by_key(|(i, _)| i.abs_diff(self.page));
            let mut seen: std::collections::HashSet<ObjRef> = self.fonts.iter().filter_map(|(_, f)| f.as_ref()).collect();
            let mut found = Vec::new();
            for (_, page) in pages.into_iter().take(MAX_PAGES) {
                for (name, font) in fonts_of(&self.doc, &page).iter().take(MAX_PAGE_FONTS) {
                    if let Some(object) = font.as_ref()
                        && seen.insert(object)
                        && let Some(dict) = self.doc.dict(font)
                    {
                        let base = pdfcraft_fonts::pdf::base_font_name(&self.doc, &dict);
                        found.push((String::from_utf8_lossy(name).into_owned(), object, base));
                    }
                }
            }
            found
        })
    }

    /// The subsets of `font` that only other pages use.
    fn subsets(&self, font: &RunFont) -> Arc<Vec<(ObjRef, Metrics)>> {
        let face = embedding::face_key(&font.base_font);
        if face.is_empty() {
            return Arc::default();
        }
        if let Some(found) = self.subsets.borrow().get(&face) {
            return found.clone();
        }
        let named = same_face(font);
        let same = self.others().iter().filter(|(_, _, base)| embedding::face_key(base) == face || named(base)).take(MAX_SUBSETS);
        let found = same.filter_map(|(_, object, _)| Some((*object, Metrics::from_dict(&self.doc, &self.doc.dict(&Object::Ref(*object))?))));
        let found: Arc<Vec<_>> = Arc::new(found.filter(|(_, m)| m.stands_in_for.is_none()).collect());
        self.subsets.borrow_mut().insert(face, found.clone());
        found
    }

    /// Whether text in `font` is in one of the fonts every PDF program has, which the file only names.
    pub(crate) fn is_standard(&self, font: &RunFont) -> bool {
        let dict = self.fonts.get(font.resource.as_bytes()).and_then(|f| self.doc.dict(f));
        dict.is_some_and(|dict| dict.name(b"Subtype") == Some(b"Type1") && !dict.contains(b"FontDescriptor"))
    }

    fn program_in_file(&self, resource: &str) -> Option<FaceProgram> {
        let read = || {
            let font = self.doc.dict(self.fonts.get(resource.as_bytes())?)?;
            embedding::program_in_file(&self.doc, &font).map(|file| FaceProgram::InFile(Arc::new(file)))
        };
        self.in_file.borrow_mut().entry(resource.to_owned()).or_insert_with(read).clone()
    }

    /// The complete program of the very font `font` names.
    fn complete(&self, font: &RunFont) -> Option<&'static [u8]> {
        let find = || {
            let same = |bytes: &'static [u8]| self.own(font).all(|(_, m)| pdfcraft_fonts::installed::same_font(m, bytes)).then_some(bytes);
            let installed = pdfcraft_fonts::installed::face(&font.base_font).and_then(|face| same(&face.bytes));
            let bundled = || pdfcraft_fonts::stand_in::bundled(&font.base_font).map(|face| face.bytes);
            let craft = || embedding::matching_faces(&font.base_font).into_iter().find(|f| f.index == 0 && embedding::validate(f.bytes).is_ok());
            installed.or_else(bundled).or_else(|| craft().map(|face| face.bytes))
        };
        *self.complete.borrow_mut().entry(font.base_font.clone()).or_insert_with(find)
    }

    fn program(&self, used: Used) -> usize {
        let mut programs = self.programs.borrow_mut();
        let same = |known: &Used| {
            let place = |b: &FaceProgram| (b.get().as_ptr(), b.get().len());
            place(&known.bytes) == place(&used.bytes) && known.stands_in_for == used.stands_in_for
        };
        programs.iter().position(same).unwrap_or_else(|| {
            programs.push(used);
            programs.len() - 1
        })
    }

    /// The font to shape `text` with, for scripts whose letters join or change: the document's
    /// own font when it is complete here, else the bundled one that has all the letters.
    pub(crate) fn shaper(&self, font: &RunFont, text: &str) -> Option<Shaper> {
        let covers = |bytes: &&'static [u8]| embedding::covers(bytes, text);
        if let Some(bytes) = self.complete(font).filter(covers) {
            let used = Used { bytes: FaceProgram::Outside(bytes), name: font.base_font.clone(), stands_in_for: None };
            return Some(Shaper { matches: FontMatch::Exact, face: None, program: self.program(used), bytes });
        }
        let first = text.chars().find(|c| !c.is_whitespace() && !c.is_ascii())?;
        let (used, matches, face) = self.stand_in(font, first, &|_| None).filter(|(.., face)| covers(&face.bytes))?;
        Some(Shaper { matches, face: Some(display(face)), program: self.program(used), bytes: face.bytes })
    }

    /// The font an editor shows text of `font` in, which the page draws in its font `resource`: that one when an editor
    /// can read its program, else the same font or the nearest from outside the file.
    pub(crate) fn shown_in(&self, resource: &str, font: &RunFont) -> DraftFont {
        if let Some(known) = self.shown.borrow().get(resource) {
            return known.clone();
        }
        let dict = self.fonts.get(resource.as_bytes()).and_then(|f| self.doc.dict(f));
        let readable = dict.is_some_and(|f| pdfcraft_fonts::pdf::embedded_sfnt(&self.doc, &f).is_some());
        let complete =
            || self.complete(font).map(|bytes| Used { bytes: FaceProgram::Outside(bytes), name: font.base_font.clone(), stands_in_for: None });
        let widths = |c: char| self.own(font).find_map(|(_, m)| encode_typed(m, c.encode_utf8(&mut [0; 4])).map(|code| width(m, &code)));
        let outside = || complete().or_else(|| self.stand_in(font, 'a', &widths).map(|(used, ..)| used));
        let shown =
            if readable { None } else { outside() }.map_or_else(|| DraftFont::Page(resource.to_owned()), |used| DraftFont::Face(self.program(used)));
        self.shown.borrow_mut().insert(resource.to_owned(), shown.clone());
        shown
    }

    /// The font an editor shows a letter at `place` in, for text of `font`.
    pub(crate) fn shown_at(&self, place: &Place, font: &RunFont) -> DraftFont {
        match place {
            Place::Program(program, _) => DraftFont::Face(*program),
            Place::Page(name, _) => self.shown_in(name, font),
            Place::Outlines => self.shown_in(&font.resource, font),
            Place::Elsewhere(object, _) => {
                let key = format!("{object:?}");
                if let Some(known) = self.shown.borrow().get(&key) {
                    return known.clone();
                }
                let readable = self.doc.dict(&Object::Ref(*object)).and_then(|f| pdfcraft_fonts::pdf::embedded_sfnt(&self.doc, &f));
                let program =
                    readable.map(|bytes| Used { bytes: FaceProgram::Shown(Arc::new(bytes)), name: font.base_font.clone(), stands_in_for: None });
                let shown = program.map_or_else(|| self.shown_in(&font.resource, font), |used| DraftFont::Face(self.program(used)));
                self.shown.borrow_mut().insert(key, shown.clone());
                shown
            }
        }
    }

    /// How far up and down the font of a letter at `place` reaches, in ems, as reading the page finds it.
    pub(crate) fn heights(&self, place: &Place) -> Option<(f64, f64)> {
        match place {
            Place::Page(name, _) => {
                let font = self.page_fonts.iter().find(|f| f.name == *name)?;
                font.metrics.get().and_then(Option::as_ref).map(|m| (m.ascent, m.descent))
            }
            Place::Elsewhere(object, _) => {
                let subsets = self.subsets.borrow();
                subsets.values().flat_map(|found| found.iter()).find(|(known, _)| known == object).map(|(_, m)| (m.ascent, m.descent))
            }
            Place::Program(program, _) => self.programs.borrow().get(*program).and_then(|used| embedding::heights(used.bytes.get())),
            Place::Outlines => None,
        }
    }

    /// The fonts from outside the page that letters asked for so far are drawn in, as [`Place::Program`] numbers them.
    pub(crate) fn faces(&self) -> Vec<DraftFace> {
        let mut faces = self.faces.borrow_mut();
        for used in self.programs.borrow().iter().skip(faces.len()).collect::<Vec<_>>() {
            faces.push(DraftFace { key: used.bytes.key(), program: used.bytes.clone() });
        }
        faces.clone()
    }

    /// Puts what the `glyphs` need (each with the text it reads as) into `fonts`, the page's
    /// fonts, and says where each is then: the font's resource name and its code.
    pub(crate) fn write(&self, doc: &mut Document, fonts: &mut Dict, glyphs: &[(String, Place)]) -> Result<Vec<(String, Vec<u8>)>, EditError> {
        let mut written = vec![(String::new(), Vec::new()); glyphs.len()];
        let mut wanted: std::collections::BTreeMap<usize, Vec<usize>> = std::collections::BTreeMap::new();
        for (i, ((_, place), slot)) in glyphs.iter().zip(&mut written).enumerate() {
            match place {
                Place::Page(name, code) => *slot = (name.clone(), code.clone()),
                Place::Elsewhere(object, code) => *slot = (shared(fonts, *object), code.clone()),
                Place::Program(program, _) => wanted.entry(*program).or_default().push(i),
                Place::Outlines => return Err(EditError::Invalid("the letter is drawn, not written in a font".into())),
            }
        }
        for (program, at) in wanted {
            let used = self.programs.borrow().get(program).cloned().ok_or_else(|| EditError::Invalid("the font of a letter is missing".into()))?;
            let mut asked: Vec<(String, pdfcraft_fonts::GlyphId)> = Vec::new();
            let mut index = Vec::with_capacity(at.len());
            for (text, place) in at.iter().filter_map(|i| glyphs.get(*i)) {
                let Place::Program(_, glyph) = place else { continue };
                let glyph = pdfcraft_fonts::GlyphId::from(*glyph);
                index.push(asked.iter().position(|(t, g)| *g == glyph && t == text).unwrap_or_else(|| {
                    asked.push((text.clone(), glyph));
                    asked.len() - 1
                }));
            }
            let cuts: Vec<ObjRef> = self.others().iter().filter(|(name, ..)| name.starts_with("PC")).map(|(_, object, _)| *object).collect();
            let program = match &used.bytes {
                FaceProgram::Outside(bytes) => Program::Outside(bytes),
                FaceProgram::InFile(file) => Program::InFile(file),
                FaceProgram::Shown(_) => return Err(EditError::Invalid("the font of a letter is on another page".into())),
            };
            let cut = Cut { program, name: &used.name, stands_in_for: used.stands_in_for.as_deref() };
            let (resource, codes) = embedding::embed_cut(doc, fonts, &cuts, &cut, &asked).map_err(EditError::Invalid)?;
            for (i, k) in at.iter().zip(index) {
                let code = codes.get(k).ok_or_else(|| EditError::Invalid("the font of a letter is missing".into()))?;
                if let Some(slot) = written.get_mut(*i) {
                    *slot = (resource.clone(), code.to_be_bytes().to_vec());
                }
            }
        }
        Ok(written)
    }
}

/// A complete font for text whose letters join or change with their neighbours.
pub(crate) struct Shaper {
    pub(crate) matches: FontMatch,
    /// The font, when it is not the text's own.
    pub(crate) face: Option<String>,
    /// Its number for [`Place::Program`].
    pub(crate) program: usize,
    pub(crate) bytes: &'static [u8],
}

/// The advance of `code` in ems.
fn width(m: &Metrics, code: &[u8]) -> f64 {
    m.codes(code).iter().map(|(c, _)| m.width(*c)).sum()
}

/// `Carlito`, `Liberation Sans Bold`: a bundled font as people know it.
fn display(face: &pdfcraft_fonts::EmbeddedFace) -> String {
    if face.style == "Regular" { face.family.to_owned() } else { format!("{} {}", face.family, face.style) }
}

/// The name of font object `font` in `fonts`, given to it when it has none.
fn shared(fonts: &mut Dict, font: ObjRef) -> String {
    if let Some((name, _)) = fonts.iter().find(|(_, f)| f.as_ref() == Some(font)) {
        return String::from_utf8_lossy(name).into_owned();
    }
    let name = (0usize..=fonts.iter().count()).map(|i| format!("PCShared{i}")).find(|name| !fonts.contains(name.as_bytes())).unwrap_or_default();
    fonts.set(name.clone().into_bytes(), Object::Ref(font));
    name
}
