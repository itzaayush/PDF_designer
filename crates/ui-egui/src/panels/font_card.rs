//! The font card: what the inspector says first about an open paragraph. "Aa" in the paragraph's own font, the font's
//! name, how close the letters typed into it come to the ones that are there, and what would make them exact.

use std::sync::Arc;

use craft::behavior::{Input, Proposal, Sense};
use craft::theme::TypeRole;
use craft::ui::buttons::Link;
use craft::ui::contract::{Access, Common, Component, Cx, DisabledLook, MeasureCx, NoValue, Outcome, PaintUi, Role, Show as _};
use craft::ui::fonts::{FaceBytes, FaceState, FontRef};
use craft::ui::primitives::FacesCx;
use craft::ui::style::{ComponentStyle, Metrics, StyleCx};
use egui::{Color32, FontId, Galley, Rect, Response, Shape, Ui, Vec2, pos2, vec2};
use pdfcraft_engine::{DocId, Document, FontCheck, FontMatch};

use crate::edit_text_ui::LineEditor;
use crate::i18n::fmt;
use crate::kit::{Brush, Weight, ink};

/// The letters the font is shown with.
const SAMPLE: &str = "Aa";
/// How many missing letters a sentence names before it says "and others".
const NAMED: usize = 6;
/// The largest installed font read to draw two letters.
const MAX_FACE: u64 = 64 << 20;

/// What there is to say about the font of an open paragraph.
pub(crate) struct FontCard {
    check: FontCheck,
    /// Whether it is about the letters typed so far, not about typing in general.
    typed: bool,
    page: usize,
    /// The paragraph's font as the document names it, and its text, whose letters show a font that has no "Aa".
    base_font: String,
    text: String,
    /// What the document faces of the sample are kept by.
    key: String,
}

/// What a press on the card asks for.
pub(crate) enum CardAsk {
    /// The font's file, to take the missing letters from.
    FontFile,
}

impl FontCard {
    /// The card of the paragraph `ed` of `doc`, whose font the document names `base_font`.
    pub fn of(doc: &Document, id: DocId, ed: &LineEditor, base_font: &str) -> Option<Self> {
        let typed = ed.has_unsaved_text();
        let check = doc.text_font_check(ed.page, ed.block, typed.then_some(ed.text.as_str())).ok()?;
        let key = format!("font-card-{id:?}-{}-{base_font}", ed.page);
        Some(Self { check, typed, page: ed.page, base_font: base_font.to_owned(), text: ed.text.clone(), key })
    }

    /// The card, as wide as the room.
    pub fn show(&self, ui: &mut Ui, doc: &Document) -> Option<CardAsk> {
        let brush = Brush::new(ui);
        let t = brush.tokens().clone();
        let c = &t.color;
        let look = Look::of(self.check.matches);
        let status = look.status(c);
        let (pad, gap, close) = (t.space.pad.regular, t.space.gap.item, t.space.gap.tight);
        let width = ui.available_width();
        let tile = t.size.control.md * 2.0 + close;

        // Laid out before the room is taken: the name and the sentence may need more than one row.
        let beside = width - pad * 2.0 - tile - gap * 1.5;
        let name = if self.check.font.is_empty() { tl!("Font without a name") } else { &self.check.font };
        let name = brush.lines(name, brush.heading(t.typography.title.size), ink(c.text.normal), beside, 2);
        let chip = brush.chip_size(tl!(look.word), Some(look.icon));
        let words = |text: &str| brush.lines(text, brush.font(TypeRole::Label, Weight::Regular), ink(c.text.muted), width - pad * 2.0, 6);
        let sentence = words(&sentence(&self.check, self.typed));
        let opened = ui.scope_id().with("make-exact");
        let inexact = self.check.matches != FontMatch::Exact;
        let open = inexact && ui.data(|data| data.get_temp(opened)).unwrap_or(false);
        let mut help = Link::new(tl!("Make it exact")).role(TypeRole::Label).expanded(open);
        let mut file = Link::new(tl!("Choose the font’s file…")).role(TypeRole::Label);
        let (help_size, file_size) = (help.measure_in(ui, Proposal::Ideal), file.measure_in(ui, Proposal::Ideal));
        let how = open.then(|| words(&how_exact(&self.check)));

        let head = tile.max(name.size().y + close + chip.y);
        let mut height = pad + head + gap * 1.5 + sentence.size().y + pad;
        if inexact {
            height += gap + help_size.y;
        }
        if let Some(how) = &how {
            height += gap + how.size().y + gap + file_size.y;
        }
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
        brush.fill(rect, t.shape.radius.surface, c.surface.raised);
        brush.edge(rect, t.shape.radius.surface, 1.0, c.line.border);

        let inner = rect.shrink(pad);
        let square = Rect::from_min_size(inner.min, Vec2::splat(tile));
        brush.fill(square, t.shape.radius.button, status.soft);
        let sample = Specimen::new(self, doc, t.typography.display.size, ink(c.text.normal)).show_at(ui, square);
        if sample.unknown {
            let glyph = Rect::from_center_size(square.center(), Vec2::splat(t.size.icon.lg * 1.4));
            brush.icon(glyph, "type", status.text);
        }
        let left = square.right() + gap * 1.5;
        let top = inner.top() + (head - name.size().y - close - chip.y) / 2.0;
        let chip_at = Rect::from_min_size(pos2(left, top + name.size().y + close), chip);
        brush.painter.galley(pos2(left, top), name, Color32::PLACEHOLDER);
        brush.chip(chip_at, tl!(look.word), Some(look.icon), status.soft, status.text);

        let mut y = inner.top() + head + gap * 1.5;
        let mut put = |galley: Arc<Galley>, before: f32| {
            y += before;
            let at = pos2(inner.left(), y);
            y += galley.size().y;
            brush.painter.galley(at, galley, Color32::PLACEHOLDER);
            y
        };
        let below = put(sentence, 0.0);
        if inexact {
            let at = Rect::from_min_size(pos2(inner.left(), below + gap), help_size);
            if help.show_at(ui, at).clicked() {
                ui.data_mut(|data| data.insert_temp(opened, !open));
            }
        }
        let how = how?;
        let below = put(how, gap + help_size.y + gap);
        let at = Rect::from_min_size(pos2(inner.left(), below + gap), file_size);
        file.show_at(ui, at).clicked().then_some(CardAsk::FontFile)
    }
}

/// Reads the names of the installed fonts in the background, so that the first card opened has its letters at once.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn warm_up() {
    if std::env::var_os("PDFCRAFT_SYSTEM_FONTS").is_none_or(|setting| setting != "0") {
        craft::font_catalog::Catalog::global().scan_in_background();
    }
}

/// How a match looks: always an icon and a word, never the colour alone.
struct Look {
    word: &'static str,
    icon: &'static str,
    matches: FontMatch,
}

impl Look {
    fn of(matches: FontMatch) -> Self {
        let (word, icon) = match matches {
            FontMatch::Exact => ("Exact", "circle-check"),
            FontMatch::Close => ("Close match", "equal-approximately"),
            FontMatch::Substitute => ("Substitute", "triangle-alert"),
        };
        Self { word, icon, matches }
    }

    fn status<'a>(&self, color: &'a craft::theme::ColorTokens) -> &'a craft::theme::StatusColors {
        match self.matches {
            FontMatch::Exact => &color.status.good,
            FontMatch::Close => &color.status.warn,
            FontMatch::Substitute => &color.status.bad,
        }
    }
}

/// The letters as a sentence names them: “ž”, “q” and others.
pub(crate) fn letters_said(letters: &[char]) -> String {
    let said: Vec<String> = letters.iter().take(NAMED).map(|letter| format!("“{letter}”")).collect();
    let and = |first: &str, last: &str| fmt(tl!("{first} and {last}"), &[("first", first), ("last", last)]);
    match said.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        _ if letters.len() > NAMED => and(&said.join(", "), tl!("others")),
        [first @ .., last] => and(&first.join(", "), last),
    }
}

/// The font a letter is drawn in when its own lacks it, as people know it.
pub(crate) fn stand_in_name(check: &FontCheck) -> Option<String> {
    check.stand_in.as_deref().map(|name| {
        let known = pdfcraft_fonts::font_name::display_name(name);
        if known.is_empty() { name.to_owned() } else { known }
    })
}

/// What the new letters will look like, in one or two plain sentences.
fn sentence(check: &FontCheck, typed: bool) -> String {
    let font = if check.font.is_empty() { tl!("this font") } else { check.font.as_str() };
    let letters = letters_said(&check.missing);
    let stand_in = stand_in_name(check);
    let text = match (check.matches, &stand_in, typed) {
        (FontMatch::Exact, _, false) => tl!("New letters come from {font} itself, so they match the rest."),
        (FontMatch::Exact, _, true) => tl!("What you typed is set in {font} itself."),
        (FontMatch::Close, _, false) => tl!("{font} is not on this computer. New letters use {other}, which has the same widths."),
        (FontMatch::Close, _, true) => tl!("{letters} will be set in {other}, which has the same widths as {font}."),
        (FontMatch::Substitute, Some(_), false) => {
            tl!("This document has only some letters of {font}. The others would be set in {other}, which looks different.")
        }
        (FontMatch::Substitute, Some(_), true) => tl!("{letters} would be set in {other}, which looks different. You are asked before that happens."),
        (FontMatch::Substitute, None, false) => tl!("This document has only some letters of {font}, and no font here can draw the others."),
        (FontMatch::Substitute, None, true) => tl!("No font here can draw {letters}, so it cannot be added yet."),
    };
    fmt(text, &[("font", font), ("letters", &letters), ("other", stand_in.as_deref().unwrap_or_default())])
}

/// What makes the letters exact.
fn how_exact(check: &FontCheck) -> String {
    let font = if check.font.is_empty() { tl!("the font") } else { check.font.as_str() };
    fmt(tl!("Install {font} on this computer and start PDFount again, or choose its file here. New letters then come from it."), &[("font", font)])
}

// ───────────────────────────────────────────────────────────────────────────── the sample

#[derive(Clone, Debug, PartialEq, ComponentStyle)]
pub(crate) struct SpecimenStyle {
    #[style(metrics)]
    metrics: Metrics,
}

/// "Aa" in the paragraph's own font, or the first letters of the paragraph where the document has no more of it.
// `unregistered`: it draws a document's own font, so the suite has no sample of it.
#[derive(craft::ui::contract::Component)]
#[component(canvas_control, content_painter, unregistered)]
struct Specimen<'a> {
    #[common]
    common: Common,
    card: &'a FontCard,
    doc: &'a Document,
    size: f32,
    color: Color32,
    unknown: bool,
}

struct SpecimenOutput {
    response: Response,
    /// Neither the document nor this computer has a face of the font that can be drawn.
    unknown: bool,
}

impl Outcome for SpecimenOutput {
    type Value = NoValue;

    fn response(&self) -> &Response {
        &self.response
    }
}

/// What is known of the sample in this pass.
enum Sample {
    Ready(FontRef, String),
    /// It is on its way.
    Loading,
    Unknown,
}

impl<'a> Specimen<'a> {
    fn new(card: &'a FontCard, doc: &'a Document, size: f32, color: Color32) -> Self {
        Self { common: Common::new(), card, doc, size, color, unknown: false }
    }

    /// The whole font first, from the file, this app or this computer; then the letters of it the document has.
    fn sample(&self, cx: &impl FacesCx) -> Sample {
        let card = self.card;
        let whole = cx.document_face(&card.key, || {
            let (embedded, base_font) = (self.embedded(), card.base_font.clone());
            move || whole_face(embedded, &base_font)
        });
        // While the whole font is looked for, the letters the document has stand in.
        let looking = match whole {
            FaceState::Ready(face) => return Sample::Ready(face, SAMPLE.to_owned()),
            state => state == FaceState::Loading,
        };
        let nothing = || if looking { Sample::Loading } else { Sample::Unknown };
        let key = format!("{}-letters", card.key);
        let part = cx.document_face(&key, || {
            let embedded = self.embedded().into_iter().next();
            move || embedded.map(|bytes| FaceBytes::new(bytes, 0))
        });
        match part {
            FaceState::Ready(face) => {
                let letters = cx.document_face_bytes(&key).map(|face| own_letters(&card.text, &face.bytes)).unwrap_or_default();
                if letters.is_empty() { nothing() } else { Sample::Ready(face, letters) }
            }
            FaceState::Loading => Sample::Loading,
            _ => nothing(),
        }
    }

    /// The programs of the paragraph's font on its page; Word splits one font over several.
    fn embedded(&self) -> Vec<Arc<[u8]>> {
        let face = pdfcraft_fonts::embedding::face_key(&self.card.base_font);
        let fonts = self.doc.text_editor_fonts(self.card.page).into_iter();
        let own = fonts.filter(|font| !font.choice_only && pdfcraft_fonts::embedding::face_key(&font.face) == face);
        own.map(|font| Arc::from(font.shown.as_slice())).collect()
    }
}

/// A face of `base_font` that has the sample's letters.
fn whole_face(embedded: Vec<Arc<[u8]>>, base_font: &str) -> Option<FaceBytes> {
    let covers = |bytes: &[u8]| pdfcraft_fonts::embedding::covers(bytes, SAMPLE);
    if let Some(bytes) = embedded.into_iter().find(|bytes| covers(bytes)) {
        return Some(FaceBytes::new(bytes, 0));
    }
    let bundled = pdfcraft_fonts::embedding::matching_faces(base_font).into_iter().find(|face| covers(face.bytes));
    bundled.map(|face| FaceBytes::new(Arc::from(face.bytes), 0)).or_else(|| installed_face(base_font).filter(|face| covers(&face.bytes)))
}

/// The font installed on this computer under the name a document gives it (`Calibri-Bold`, `TimesNewRoman,Bold`). Only
/// drawn on the screen: what an edit may take from it is the engine's to say.
#[cfg(not(target_arch = "wasm32"))]
fn installed_face(base_font: &str) -> Option<FaceBytes> {
    if std::env::var_os("PDFCRAFT_SYSTEM_FONTS").is_some_and(|setting| setting == "0") {
        return None;
    }
    let catalog = craft::font_catalog::Catalog::global();
    let name = pdfcraft_engine::strip_subset_tag(base_font);
    let styled = || name.split_once(',').and_then(|(family, style)| catalog.resolve(family, style).map(|(face, _)| face));
    let face = catalog.by_postscript_name(name).or_else(styled)?;
    if face.file_bytes.is_some_and(|size| size > MAX_FACE) {
        return None;
    }
    let data = catalog.load_single(&face).ok()?;
    Some(FaceBytes::new(data.bytes, data.index).coords(face.variations.iter().copied()))
}

#[cfg(target_arch = "wasm32")]
fn installed_face(_: &str) -> Option<FaceBytes> {
    None
}

/// The first capital and the first small letter of `text` that `bytes` can draw, or its first two letters.
fn own_letters(text: &str, bytes: &[u8]) -> String {
    let mut seen = std::collections::HashSet::new();
    let has = |c: &char| pdfcraft_fonts::embedding::covers(bytes, c.encode_utf8(&mut [0; 4]));
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic() && seen.insert(*c)).filter(has).collect();
    let (capital, small) = (letters.iter().find(|c| c.is_uppercase()), letters.iter().find(|c| c.is_lowercase()));
    match (capital, small) {
        (Some(capital), Some(small)) => [*capital, *small].iter().collect(),
        _ => letters.iter().take(2).collect(),
    }
}

impl Component for Specimen<'_> {
    const ROLE: Role = Role::GROUP;
    const DISABLED: DisabledLook = DisabledLook::Faded;
    const ALT_ROLES: &'static [Role] = &[Role::None];
    const INPUT: Input = Input::Display;
    const PARTS: bool = false;
    const STOPS: bool = false;
    const OVERLAYS: bool = false;
    const SHOWS_LABEL: bool = false;
    type Style = SpecimenStyle;
    type Output = SpecimenOutput;

    fn style(_: &StyleCx<'_>, _: SpecimenStyleKey) -> SpecimenStyle {
        SpecimenStyle { metrics: Metrics::new() }
    }

    fn measure(&mut self, _: &MeasureCx<'_, Self>) -> Vec2 {
        Vec2::ZERO
    }

    fn sense(&self) -> Sense {
        Sense::empty()
    }

    fn paint(&mut self, ui: &mut PaintUi<'_>, cx: &Cx<'_, Self>) {
        let (face, letters) = match self.sample(cx) {
            Sample::Ready(face, letters) => (face, letters),
            Sample::Loading => return,
            Sample::Unknown => {
                self.unknown = true;
                return;
            }
        };
        let font = FontId::new(self.size, face.family());
        let galley = cx.response.ctx.fonts_mut(|fonts| fonts.layout_no_wrap(letters, font, self.color));
        // Fonts sit differently in their line: the ink goes to the middle, not the line.
        let at = cx.response.rect.center() - galley.mesh_bounds.center().to_vec2();
        ui.content_painter(cx).data_shapes([Shape::galley(at, galley, self.color)]);
    }

    fn access(&self, access: &mut Access, _: &Cx<'_, Self>) {
        access.role(Role::None);
    }

    fn finish(self, cx: Cx<'_, Self>) -> SpecimenOutput {
        SpecimenOutput { response: cx.response.clone(), unknown: self.unknown }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(matches: FontMatch, stand_in: Option<&str>, missing: &str) -> FontCheck {
        FontCheck { font: "Georgia".into(), matches, stand_in: stand_in.map(str::to_owned), missing: missing.chars().collect() }
    }

    #[test]
    fn letters_are_named_until_there_are_many() {
        assert_eq!(letters_said(&['ž']), "“ž”");
        assert_eq!(letters_said(&['a', 'b', 'c']), "“a”, “b” and “c”");
        assert_eq!(letters_said(&"abcdefgh".chars().collect::<Vec<_>>()), "“a”, “b”, “c”, “d”, “e”, “f” and others");
    }

    /// The sentence says where new letters come from, names the font that stands in, and never leaves a hole in braces.
    #[test]
    fn every_match_has_a_plain_sentence() {
        for typed in [false, true] {
            let exact = sentence(&check(FontMatch::Exact, None, ""), typed);
            assert!(exact.contains("Georgia itself"), "{exact}");
            for matches in [FontMatch::Close, FontMatch::Substitute] {
                let said = sentence(&check(matches, Some("Times-Roman"), "žq"), typed);
                assert!(said.contains("Georgia") || said.contains("“ž” and “q”"), "{said}");
                assert!(said.contains("Times"), "{said}");
            }
            for (matches, stand_in) in [(FontMatch::Exact, None), (FontMatch::Close, Some("Gelasio")), (FontMatch::Substitute, None)] {
                let said = sentence(&check(matches, stand_in, "ž"), typed);
                assert!(!said.contains('{') && said.ends_with('.'), "{said}");
            }
        }
        assert!(how_exact(&check(FontMatch::Close, None, "")).starts_with("Install Georgia"));
    }

    #[test]
    fn a_font_without_the_sample_shows_letters_it_has() {
        let inter = pdfcraft_fonts::INTER_REGULAR;
        assert_eq!(own_letters("the Quarterly report", inter), "Qt");
        assert_eq!(own_letters("12 % lower", inter), "lo");
        assert_eq!(own_letters("12 %", inter), "");
    }
}
