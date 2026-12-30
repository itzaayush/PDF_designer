//! What makes way below a paragraph on a page drawn as browsers and Cairo draw it: each box is a rectangle as large as the
//! page, painted through a clip.

use super::super::scene::{Scene, Shape};
use crate::tests::{reopen, text_page};
use crate::text::{BlockStyle, content_streams, joined, page_dict, rewrite_block, text_blocks, text_lines};
use pdfcraft_cos::Document;

/// A box filled with `gray`, painted through a clip.
fn filled([x, y, w, h]: [f64; 4], gray: f64) -> String {
    format!("q {x} {y} {w} {h} re W n {gray} g 0 0 612 792 re f Q\n")
}

fn row(x: f64, y: f64, text: &str) -> String {
    format!("BT /F1 12 Tf {x} {y} Td ({text}) Tj ET\n")
}

/// A paragraph of two rows, a heading with a row under it, and a foot of three parts below a rule.
fn page(before: &str, between: &str) -> Document {
    let body = [row(72.0, 700.0, "The first row of this paragraph is as wide as its column, and it"), row(72.0, 685.6, "goes on here.")];
    let next = [row(72.0, 640.0, "A heading"), row(72.0, 625.6, "What it says is all in this row.")];
    // The edge of a box, of which the clip shows the bottom.
    let rule =
        "q 50 90 512 0.75 re W n 0.8 g 50 90 m 562 90 l 562 740 l 50 740 l h 50.75 90.75 m 561.25 90.75 l 561.25 739.25 l 50.75 739.25 l h f* Q\n";
    let foot = [row(50.0, 74.0, "Some Author"), row(280.0, 74.0, "A Title"), row(525.0, 74.0, "Page 2")];
    text_page(&[before, rule, &body.concat(), between, &next.concat(), &foot.concat()].concat())
}

/// The page after the paragraph got another row.
fn grown(mut doc: Document) -> Document {
    let draft = text_blocks(&doc, 0).unwrap()[0]
        .editor_text
        .replace("goes on here", "goes on here with so many more words that it takes one more row than it did before");
    rewrite_block(&mut doc, 0, 0, Some(&draft), &BlockStyle::default()).unwrap();
    let after = reopen(&doc);
    assert_eq!(text_blocks(&after, 0).unwrap()[0].rows.len(), 3);
    after
}

/// The baselines of the page's text, by how it starts.
fn baseline(doc: &Document, starts: &str) -> f64 {
    text_lines(doc, 0).unwrap().iter().find(|l| l.text.starts_with(starts)).unwrap_or_else(|| panic!("no {starts}")).origin_baseline()
}

fn shapes(doc: &Document) -> Vec<Shape> {
    let page = page_dict(doc, 0).unwrap();
    let resources = page.dict.get(b"Resources").and_then(|r| doc.dict(r)).unwrap();
    let ops = joined(&content_streams(doc, &page.dict).unwrap()).parse().ops;
    Scene::read(doc, &ops, &resources, (1.0, 0.0)).shapes.into_iter().filter(Shape::painted).collect()
}

/// What each painted shape of the page covers, to a tenth of a point.
fn covered(doc: &Document) -> Vec<[i64; 4]> {
    shapes(doc).iter().map(|s| s.covers().map(|v| (v * 10.0).round() as i64)).collect()
}

#[test]
fn the_foot_of_the_page_and_its_rule_stay() {
    let before = page("", "");
    let after = grown(before.clone());
    assert!((baseline(&after, "A heading") - (640.0 - 14.4)).abs() < 0.01, "{}", baseline(&after, "A heading"));
    for text in ["Some Author", "A Title", "Page 2"] {
        assert_eq!(baseline(&after, text), 74.0, "{text}");
    }
    assert_eq!(covered(&after), covered(&before), "only the bottom of the box shows, before and after");
}

/// White on the white page is not seen: it takes no room and moves nothing, and it does not cover what comes to stand there.
#[test]
fn white_boxes_on_the_page_are_not_in_the_way() {
    let before = page(&filled([50.0, 90.0, 512.0, 650.0], 1.0), &filled([60.0, 100.0, 490.0, 555.0], 1.0));
    let after = grown(before);
    assert!((baseline(&after, "A heading") - (640.0 - 14.4)).abs() < 0.01);
    assert_eq!(baseline(&after, "Page 2"), 74.0);
    let texts = text_lines(&after, 0).unwrap();
    let last = texts.iter().find(|l| l.origin_baseline() < 680.0 && l.origin_baseline() > 660.0).unwrap();
    let hides = |s: &Shape| {
        let b = s.covers();
        s.ops.start > last.first_paint_pos().1 && b[1] < last.rect[3] && b[3] > last.rect[1]
    };
    assert!(!shapes(&after).iter().any(hides), "{:?}: {:?}", last.text, covered(&after));
}

/// White over something is seen, and hides what is under it: it stays white.
#[test]
fn a_white_box_on_a_coloured_one_is_a_box() {
    let before = page("", &(filled([60.0, 600.0, 490.0, 55.0], 0.9) + &filled([64.0, 604.0, 482.0, 47.0], 1.0)));
    let after = grown(before.clone());
    let down = |b: &[i64; 4]| [b[0], b[1] - 144, b[2], b[3] - 144];
    let expected: Vec<_> = covered(&before).iter().enumerate().map(|(i, b)| if i == 0 { *b } else { down(b) }).collect();
    assert_eq!(covered(&after), expected);
}

/// The box a paragraph stands in gets taller for it, though the path that fills it is as large as the page.
#[test]
fn a_box_painted_through_a_clip_grows_with_its_paragraph() {
    let before = page(&filled([64.0, 672.0, 480.0, 44.0], 0.9), "");
    let after = grown(before);
    assert_eq!(covered(&after)[0], [640, 6720 - 144, 5440, 7160]);
}

/// Two columns of running text have rows at the same height now and then. They are no table: only the column that is edited
/// moves.
#[test]
fn a_column_of_text_does_not_move_for_the_one_beside_it() {
    let column = |x: f64| {
        let rows =
            ["A paragraph that takes four rows of", "the column it stands in, so that the", "column is known as one of text, and", "ends here."];
        let body: String = rows.iter().enumerate().map(|(i, text)| row(x, 700.0 - 14.4 * i as f64, text)).collect();
        let items: String = (1..=4).map(|n| row(x, 640.0 - 20.0 * f64::from(n), &format!("{n}. Item number {n} of the list"))).collect();
        body + &items
    };
    let mut doc = text_page(&(column(72.0) + &column(330.0)));
    let blocks = text_blocks(&doc, 0).unwrap();
    let item = blocks.iter().position(|b| b.text.starts_with("2. ")).unwrap();
    let draft = blocks[item].editor_text.replace("of the list", "of the list, which now says so much more that it takes another row");
    let others =
        |doc: &Document| text_lines(doc, 0).unwrap().iter().filter(|l| l.rect[0] > 320.0).map(|l| (l.text.clone(), l.rect)).collect::<Vec<_>>();
    let before = others(&doc);
    rewrite_block(&mut doc, 0, item, Some(&draft), &BlockStyle::default()).unwrap();
    let after = reopen(&doc);
    assert_eq!(others(&after), before);
    let own = text_lines(&after, 0).unwrap();
    let third = own.iter().find(|l| l.text.starts_with("3. ") && l.rect[0] < 100.0).unwrap();
    assert!(third.origin_baseline() < 579.0, "the item below makes way: {}", third.origin_baseline());
}
