//! How close text typed into a paragraph comes to the text already there: known before anything is
//! typed, and for each draft while it is typed.
//!
//! A PDF usually carries only the letters its text used. A letter that is not among them is
//! looked for in this order, and the first source that has it draws it (`text/letters.rs`):
//!
//! 1. the paragraph's own font in the file, then another subset of the same font anywhere in it;
//! 2. the same font installed on this computer, when its embedding setting allows it;
//! 3. a bundled free font with the same letter widths;
//! 4. the nearest bundled font of the same kind, weight and slant.
//!
//! The first two are [`FontMatch::Exact`], the third [`FontMatch::Close`], the last
//! [`FontMatch::Substitute`], which is never applied unless [`crate::BlockStyle::allow_substitute`]
//! says the person agreed.

use std::collections::BTreeMap;

use crate::EditError;
use crate::text::{FontLetters, RunFont, TextBlock, TextSession, group_blocks, text_lines};
use pdfcraft_cos::Document;

/// How close text typed into a paragraph comes to the text already there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum FontMatch {
    #[default]
    Exact,
    Close,
    Substitute,
}

impl FontMatch {
    /// The word tools report: `exact`, `close` or `substitute`.
    pub fn key(self) -> &'static str {
        match self {
            FontMatch::Exact => "exact",
            FontMatch::Close => "close",
            FontMatch::Substitute => "substitute",
        }
    }
}

/// What an edit of a paragraph will look like, known before anything is typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontCheck {
    /// The paragraph's own font as people know it: "Calibri", "Times New Roman Bold".
    pub font: String,
    pub matches: FontMatch,
    /// The font a letter the document lacks is drawn in, when that is not the paragraph's own.
    /// `None` with [`FontMatch::Substitute`] when no font here can draw one of the letters: an edit
    /// that adds it is refused.
    pub stand_in: Option<String>,
    /// The letters of the checked text that the paragraph's own font cannot draw.
    pub missing: Vec<char>,
}

impl FontCheck {
    /// What to tell a person whose text needs another font: the letters, the font that would draw
    /// them and the font to install for an exact result.
    pub fn substitute_message(&self) -> String {
        let letters: Vec<String> = self.missing.iter().take(MAX_NAMED_LETTERS).map(|c| format!("\u{201c}{c}\u{201d}")).collect();
        let more = if self.missing.len() > MAX_NAMED_LETTERS { " and others" } else { "" };
        let letters = format!("{}{more}", letters.join(", "));
        let font = if self.font.is_empty() { "the paragraph's font" } else { &self.font };
        match &self.stand_in {
            Some(stand_in) => format!(
                "this document's {font} has no {letters}, and {font} is not installed on this computer: the text would be drawn in {stand_in}, \
                 which looks different. Install {font} for an exact result, or allow the substitute"
            ),
            None => format!("no font here can draw {letters} in place of {font}: install {font}, or load a font that has them"),
        }
    }
}

/// The letters a message lists before it says "and others".
const MAX_NAMED_LETTERS: usize = 8;

/// One paragraph, ready to be asked about any number of drafts. Opening it reads the page once.
pub struct FontChecker {
    source: TextBlock,
    /// The font of each run of the paragraph ([`TextBlock::spans`]), and how many letters it has.
    runs: BTreeMap<usize, (RunFont, usize)>,
    letters: FontLetters,
    /// Knows which letters of a draft are typed. `None` for a line by itself.
    session: Option<TextSession>,
}

impl FontChecker {
    /// Paragraph `block` on `page` (both 0-based) of `doc`.
    pub fn open(doc: &Document, page: usize, block: usize) -> Result<Self, EditError> {
        let session = TextSession::open(doc, page, block)?;
        let (source, lines) = (session.source().clone(), session.lines());
        let letters = FontLetters::open(doc, page)?;
        let count = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).count();
        let runs = source.lines.iter().filter_map(|i| lines.get(*i).map(|line| (*i, (RunFont::of(line), count(&line.text))))).collect();
        Ok(Self { source, runs, letters, session: Some(session) })
    }

    /// What `text` would look like as the paragraph's text; `None` asks about ordinary typing.
    pub fn check(&self, text: Option<&str>) -> FontCheck {
        let font = self.main_font();
        let name = font.map(|font| pdfcraft_fonts::font_name::display_name(&font.base_font)).unwrap_or_default();
        let mut check = FontCheck { font: name, matches: FontMatch::Exact, stand_in: None, missing: Vec::new() };
        match text {
            None => {
                let Some(font) = font else { return check };
                ordinary_letters(&self.source.text).chars().for_each(|ch| self.look(&mut check, font, ch));
            }
            Some(draft) => {
                if let Some(typed) = self.session.as_ref().and_then(|session| session.typed(draft)) {
                    typed.iter().for_each(|(font, ch)| self.look(&mut check, font, *ch));
                    return check;
                }
                let mut seen = std::collections::HashSet::new();
                for (range, index) in self.source.edited_spans(draft) {
                    let Some((font, _)) = self.runs.get(&index) else { continue };
                    for ch in draft.get(range).unwrap_or_default().chars() {
                        if seen.insert((index, ch)) {
                            self.look(&mut check, font, ch);
                        }
                    }
                }
            }
        }
        check
    }

    /// Adds what drawing `ch` in the style of `font` does to `check`.
    fn look(&self, check: &mut FontCheck, font: &RunFont, ch: char) {
        if ch.is_whitespace() || ch.is_control() {
            return;
        }
        let (matches, face) = self.letters.look(font, ch);
        if matches == FontMatch::Exact {
            return;
        }
        if !check.missing.contains(&ch) {
            check.missing.push(ch);
        }
        // The worst letter decides, and names its font; one no font has names none.
        if matches > check.matches || (matches == check.matches && face.is_none()) {
            check.stand_in = face;
            check.font = pdfcraft_fonts::font_name::display_name(&font.base_font);
        }
        check.matches = check.matches.max(matches);
    }

    /// The font most of the paragraph's letters are in.
    fn main_font(&self) -> Option<&RunFont> {
        let mut counts: Vec<(String, &RunFont, usize)> = Vec::new();
        for (font, letters) in self.source.lines.iter().filter_map(|i| self.runs.get(i)) {
            let key = pdfcraft_fonts::embedding::face_key(&font.base_font);
            match counts.iter_mut().find(|(known, ..)| *known == key) {
                Some((.., count)) => *count = count.saturating_add(*letters),
                None => counts.push((key, font, *letters)),
            }
        }
        // The first of equals: a paragraph of one symbol still has a font.
        counts.into_iter().rev().max_by_key(|(.., count)| *count).map(|(_, font, _)| font)
    }
}

/// What `text` in place of line `line` (an index into [`crate::text_lines`]) would look like.
pub fn line_font_check(doc: &Document, page: usize, line: usize, text: &str) -> Result<FontCheck, EditError> {
    let lines = text_lines(doc, page)?;
    let line =
        lines.get(line).ok_or_else(|| EditError::Invalid(format!("page {} has no line {}", page.saturating_add(1), line.saturating_add(1))))?;
    let font = RunFont::of(line);
    let source = group_blocks(std::slice::from_ref(line)).into_iter().next().ok_or_else(|| EditError::Invalid("the line has no text".into()))?;
    let runs = BTreeMap::from([(0, (font, line.text.chars().count()))]);
    Ok(FontChecker { source, runs, letters: FontLetters::open(doc, page)?, session: None }.check(Some(text)))
}

/// [`FontChecker::check`] for one question.
pub fn font_check(doc: &Document, page: usize, block: usize, text: Option<&str>) -> Result<FontCheck, EditError> {
    Ok(FontChecker::open(doc, page, block)?.check(text))
}

const PUNCTUATION: &str = ".,;:!?'\"()-/&%\u{2013}\u{2018}\u{2019}\u{201c}\u{201d}";

/// What people ordinarily type into text like `text`: the letters and digits of its script and
/// the punctuation used with them.
fn ordinary_letters(text: &str) -> String {
    let count = |range: std::ops::RangeInclusive<char>| text.chars().filter(|c| range.contains(c)).count();
    let latin: String = ('A'..='Z').chain('a'..='z').collect();
    let scripts = [
        (count('\u{0370}'..='\u{03ff}'), ('\u{0391}'..='\u{03a9}').chain('\u{03b1}'..='\u{03c9}').filter(|c| *c != '\u{03a2}').collect::<String>()),
        (count('\u{0400}'..='\u{04ff}'), ('\u{0410}'..='\u{044f}').chain(['\u{0401}', '\u{0451}']).collect()),
        // Independent vowels, consonants, vowel signs, virama, nukta, the nasal signs and the danda.
        (count('\u{0900}'..='\u{097f}'), "अआइईउऊऋएऐओऔकखगघङचछजझञटठडढणतथदधनपफबभमयरलवशषसहािीुूृेैोौ्ंँः़।".to_owned()),
    ];
    let latin_count = text.chars().filter(char::is_ascii_alphabetic).count();
    let own = scripts.into_iter().filter(|(n, _)| *n > latin_count).max_by_key(|(n, _)| *n).map_or(latin, |(_, letters)| letters);
    format!("{own}0123456789{PUNCTUATION}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::subset_page;
    use crate::text::test_pages::{INTER, add_page, codes, no_pages, subset_font};

    #[test]
    fn letters_the_file_has_are_exact_and_others_are_named() {
        // A subset of Inter, named as a font that is neither installed nor has a twin.
        let doc = subset_page("AAAAAA+HouseGrotesk", "Total 12 sold");
        let check = font_check(&doc, 0, 0, Some("Total 21 told")).unwrap();
        assert_eq!(check, FontCheck { font: "House Grotesk".into(), matches: FontMatch::Exact, stand_in: None, missing: vec![] });
        let check = font_check(&doc, 0, 0, Some("Total 12 sold by Zoe")).unwrap();
        assert_eq!(check.matches, FontMatch::Substitute);
        assert_eq!(check.missing, ['b', 'y', 'Z', 'e'], "each missing letter once, in order");
        assert!(check.stand_in.is_some());
        assert!(check.substitute_message().contains("Install House Grotesk"), "{}", check.substitute_message());
        // Ordinary typing needs letters this subset lacks.
        let typing = font_check(&doc, 0, 0, None).unwrap();
        assert_eq!(typing.matches, FontMatch::Substitute);
        assert!(typing.missing.contains(&'Q') && !typing.missing.contains(&'T'));
        assert!(font_check(&doc, 0, 7, None).is_err(), "no such paragraph");
    }

    /// A ligature is one glyph, and its font may have no other: only letters that are typed are asked for.
    #[test]
    fn letters_that_stay_are_not_asked_for() {
        let mut doc = no_pages();
        let own = subset_font(&mut doc, INTER, "AAAAAA+HouseGrotesk", "in ect today");
        let joined = subset_font(&mut doc, INTER, "AAAAAB+HouseGrotesk2", "X");
        let shown = |text: &str| codes(INTER, text);
        let content = format!(
            "BT /F1 12 Tf 1 0 0 1 72 700 Tm <{}> Tj /Span <</ActualText <FEFF00660066>>> BDC /F2 12 Tf <{}> Tj EMC /F1 12 Tf <{}> Tj ET",
            shown("in e"),
            shown("X"),
            shown("ect today")
        );
        add_page(&mut doc, &[("F1", own), ("F2", joined)], &content);
        let check = |text: &str| font_check(&doc, 0, 0, Some(text)).unwrap();
        assert_eq!(check("in effect today").missing, [] as [char; 0]);
        assert_eq!(check("in effect on day today").missing, [] as [char; 0], "the letters of the ligature stay in it");
        assert_eq!(check("not effect today").missing, [] as [char; 0]);
        let missing = check("in effect of today");
        assert_eq!((missing.missing.as_slice(), missing.font.as_str()), (&['f'][..], "House Grotesk"));
        let missing = check("in efffect today");
        assert_eq!(missing.missing, ['f'], "one f more than the ligature has");
        // The edit agrees.
        let edit = crate::rewrite_block(&mut doc, 0, 0, Some("in effect on day today"), &crate::BlockStyle::default()).unwrap();
        assert_eq!(edit.matches, FontMatch::Exact);
    }

    /// The font that lacks the letter is named, not the one most of the paragraph is in.
    #[test]
    fn the_font_without_the_letter_is_named() {
        let mut doc = no_pages();
        let (own, small) =
            (subset_font(&mut doc, INTER, "AAAAAA+HouseGrotesk", "The state x1 24"), subset_font(&mut doc, INTER, "AAAAAB+SmallGrotesk", "1"));
        let content = format!(
            "BT /F1 12 Tf 1 0 0 1 72 700 Tm <{}> Tj /F2 8 Tf <{}> Tj /F1 12 Tf <{}> Tj ET",
            codes(INTER, "The state x"),
            codes(INTER, "1"),
            codes(INTER, " state")
        );
        add_page(&mut doc, &[("F1", own), ("F2", small)], &content);
        let check = font_check(&doc, 0, 0, Some("The state x4 state")).unwrap();
        assert_eq!((check.font.as_str(), check.missing.as_slice()), ("Small Grotesk", &['4'][..]));
    }

    #[test]
    fn ordinary_typing_is_in_the_paragraphs_script() {
        assert!(ordinary_letters("Revenue in the north").contains("xyz0123"));
        assert!(ordinary_letters("Выручка на севере").contains('щ'));
        assert!(!ordinary_letters("Выручка на севере").contains('q'));
        assert!(ordinary_letters("उत्तर क्षेत्र में PDF").contains('ञ'));
    }
}
