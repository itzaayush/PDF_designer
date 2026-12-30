//! Bold and italic of existing text: the face of its own family that has it.

use crate::Document;
use crate::added::Family;
use crate::font_check::FontMatch;
use crate::tests::reopen;
use crate::text::test_pages::{INTER, add_page, codes, no_pages, rows, subset_font};
use crate::text::{BlockStyle, RangeStyle, TextLine, group_blocks, rewrite_block, text_lines};

/// Stands for the bold face of Inter: another program, so other letters and widths.
const BOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");
const BODY: &str = "The season was good and the\nreport about it is out now.";

/// A page with a heading in the bold face, over a paragraph in the regular one.
fn page(regular: &str, bold: Option<&str>) -> Document {
    let mut doc = no_pages();
    let body = subset_font(&mut doc, INTER, regular, BODY);
    let mut fonts = vec![("F1", body)];
    let mut content = rows(INTER, "F1", BODY);
    if let Some(bold) = bold {
        fonts.push(("F2", subset_font(&mut doc, BOLD, bold, "Our season")));
        content.push_str(&format!("BT /F2 20 Tf 1 0 0 1 72 760 Tm <{}> Tj ET\n", codes(BOLD, "Our season")));
    }
    add_page(&mut doc, &fonts, &content);
    doc
}

/// `word` of the paragraph set bold or not, italic or not, as the buttons ask for it. Says how close the face is and what
/// stands in for it.
fn restyle(doc: &mut Document, word: &str, bold: Option<bool>, italic: Option<bool>) -> (FontMatch, Option<String>) {
    let lines = text_lines(doc, 0).unwrap();
    let blocks = group_blocks(&lines);
    let block = blocks.iter().position(|b| b.editor_text.starts_with("The ")).unwrap();
    let text = blocks[block].editor_text.clone();
    let start = text.find(word).unwrap();
    let family = Some((Family::Helvetica, bold.unwrap_or(false), italic.unwrap_or(false)));
    let range = RangeStyle {
        range: start..start + word.len(),
        family,
        bold,
        italic,
        resource: None,
        size: None,
        color: None,
        underline: None,
        char_spacing: None,
        scale: None,
        rise: None,
    };
    let edit = rewrite_block(doc, 0, block, Some(&text), &BlockStyle { ranges: vec![range], ..Default::default() }).unwrap();
    *doc = reopen(doc);
    (edit.matches, edit.substituted)
}

/// The runs of the paragraph: text, font without its tag, and where it starts.
fn runs(doc: &Document) -> Vec<(String, String, [f64; 2])> {
    let lines = text_lines(doc, 0).unwrap();
    let blocks = group_blocks(&lines);
    let body = blocks.iter().find(|b| b.editor_text.starts_with("The ")).unwrap();
    assert_eq!(body.editor_text.replace('\n', " "), BODY.replace('\n', " "), "the words stay");
    assert_eq!(body.rows.len(), 2, "and the rows");
    let run =
        |line: &TextLine| (line.text.trim().to_owned(), line.base_font.rsplit('+').next().unwrap().to_owned(), [line.rect[0], line.baseline()[1]]);
    body.lines.iter().map(|i| run(&lines[*i])).filter(|(text, ..)| !text.is_empty()).collect()
}

fn font_of<'a>(runs: &'a [(String, String, [f64; 2])], word: &str) -> &'a str {
    &runs.iter().find(|(text, ..)| text.contains(word)).unwrap_or_else(|| panic!("{word} in {runs:?}")).1
}

#[test]
fn bold_takes_the_bold_face_the_document_has_and_the_rest_stays() {
    let mut doc = page("ABCDEF+Inter", Some("GHIJKL+Inter-Bold"));
    let before = runs(&doc);
    assert_eq!(restyle(&mut doc, "season", Some(true), None), (FontMatch::Exact, None));
    let after = runs(&doc);
    assert_eq!(font_of(&after, "season"), "Inter-Bold");
    assert_eq!((font_of(&after, "The"), font_of(&after, "was"), font_of(&after, "report")), ("Inter", "Inter", "Inter"));
    let start = |runs: &[(String, String, [f64; 2])], word: &str| runs.iter().find(|(text, ..)| text.starts_with(word)).unwrap().2;
    assert_eq!(start(&after, "The"), start(&before, "The"));
    assert_eq!(start(&after, "report"), start(&before, "report"), "the next row stays where it was");
}

#[test]
fn bold_taken_away_again_is_the_text_as_it_was() {
    let mut doc = page("ABCDEF+Inter", Some("GHIJKL+Inter-Bold"));
    let before = runs(&doc);
    restyle(&mut doc, "season", Some(true), None);
    assert_eq!(restyle(&mut doc, "season", Some(false), None), (FontMatch::Exact, None));
    let after = runs(&doc);
    assert!(after.iter().all(|(_, font, _)| font == "Inter"), "{after:?}");
    assert_eq!(after.first().unwrap().2, before.first().unwrap().2);
}

/// A family that is neither in the document nor on the computer: its twin, whose letters are as wide. The file says what
/// it stands for, so a later edit takes the real face once it is there.
#[test]
fn a_family_without_a_bold_here_takes_its_twins() {
    let mut doc = page("ABCDEF+Calibri", None);
    assert_eq!(restyle(&mut doc, "season", Some(true), None), (FontMatch::Close, Some("Carlito Bold".into())));
    assert_eq!(restyle(&mut doc, "report", None, Some(true)), (FontMatch::Close, Some("Carlito Italic".into())));
    let after = runs(&doc);
    assert_eq!((font_of(&after, "season"), font_of(&after, "report"), font_of(&after, "about")), ("Calibri-Bold", "Calibri-Italic", "Calibri"));
}

/// Bold on text that is partly italic keeps the slant of each word.
#[test]
fn bold_and_italic_add_up() {
    let mut doc = page("ABCDEF+Calibri", None);
    restyle(&mut doc, "good", None, Some(true));
    restyle(&mut doc, "was good and", Some(true), None);
    let after = runs(&doc);
    assert_eq!((font_of(&after, "was"), font_of(&after, "good"), font_of(&after, "and")), ("Calibri-Bold", "Calibri-BoldItalic", "Calibri-Bold"));
}

/// The space between two bold words is bold too: a button that shows whether the selection is bold would say no otherwise.
#[test]
fn the_spaces_between_bold_words_are_bold() {
    let mut doc = page("ABCDEF+Calibri", None);
    restyle(&mut doc, "season was", Some(true), None);
    let lines = text_lines(&doc, 0).unwrap();
    let bold: String = lines.iter().filter(|line| line.bold).map(|line| line.text.as_str()).collect();
    assert_eq!(bold, "season was");
}
