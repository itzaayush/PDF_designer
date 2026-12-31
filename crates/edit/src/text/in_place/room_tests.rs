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

/// A box drawn as some typesetters do: its sides row by row, and every line through a clip with mitred corners.
fn pieced(tops: &[f64], bottom: f64) -> String {
    let side = |x: f64, top: f64, low: f64| {
        let (a, b) = (x - 1.67, x + 1.67);
        format!(
            "q {x} {top} m {a} {top} l {a} {} l {x} {} l {b} {} l {b} {top} l W* n 0.5 w {x} {top} m {x} {} l S Q\n",
            low - 0.96,
            low - 0.12,
            low + 0.71,
            low - 0.25
        )
    };
    let edge = |y: f64| {
        let (a, b) = (y - 1.67, y + 1.67);
        format!("q 59.88 {y} m 59.04 {a} l 552.96 {a} l 552.12 {y} l 551.29 {b} l 60.71 {b} l W* n 0.5 w 59.75 {y} m 552.25 {y} l S Q\n")
    };
    let lows = tops.iter().skip(1).copied().chain([bottom]);
    let sides = tops.iter().zip(lows).map(|(top, low)| side(60.0, *top, low) + &side(552.0, *top, low));
    edge(tops[0]) + &sides.collect::<String>() + &edge(bottom)
}

#[test]
fn a_box_drawn_piece_by_piece_stays_closed() {
    // The paragraph in the first of its rows, and in the only one.
    for (tops, bottom) in [(&[715.0, 660.0][..], 615.0), (&[715.0][..], 670.0)] {
        let after = grown(page(&pieced(tops, bottom), ""));
        let edge = bottom - 14.4;
        let drawn: Vec<_> = shapes(&after).iter().map(|s| s.covers()).collect();
        assert!(drawn.iter().any(|b| b[2] - b[0] > 400.0 && (b[1] - edge).abs() < 0.5), "its bottom is at {edge}: {drawn:?}");
        for x in [60.0, 552.0] {
            let mut pieces: Vec<_> = drawn.iter().filter(|b| b[2] - b[0] < 2.0 && (b[0] - x).abs() < 1.0).map(|b| (b[3], b[1])).collect();
            pieces.sort_by(|a, b| b.0.total_cmp(&a.0));
            let reached = pieces.iter().fold(715.0, |low: f64, (top, bottom)| if *top > low - 0.1 { low.min(*bottom) } else { low });
            assert!((reached - edge).abs() < 1.0, "the side at {x} goes down to {reached}, not to {edge}: {pieces:?}");
        }
    }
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

/// The number of a list item is a text of its own, well apart from what it numbers. It goes where that goes, however much
/// room there is above it.
#[test]
fn the_number_of_an_item_goes_with_its_text() {
    let item = |n: usize, y: f64, rows: &[&str]| {
        let text: String = rows.iter().enumerate().map(|(i, text)| row(110.0, y - 14.4 * i as f64, text)).collect();
        row(72.0, y, &format!("{n}.")) + &text
    };
    let first = [
        "The first of these items is as wide as the list, so that",
        "it has four rows, which leaves much room below its",
        "number, and the next number has room to stay where",
        "it is when the text goes.",
    ];
    let mut doc = text_page(&[item(1, 700.0, &first), item(2, 630.0, &["The second item."]), item(3, 608.0, &["The third item."])].concat());
    let blocks = text_blocks(&doc, 0).unwrap();
    let text = blocks.iter().position(|b| b.text.starts_with("The first")).unwrap();
    let draft =
        blocks[text].editor_text.replace("when the text goes.", "when the text goes, and now it says so much more that it needs another row.");
    rewrite_block(&mut doc, 0, text, Some(&draft), &BlockStyle::default()).unwrap();
    let after = reopen(&doc);
    for (number, text, at) in [("1.", "The first", 700.0), ("2.", "The second", 615.6), ("3.", "The third", 593.6)] {
        assert!((baseline(&after, number) - at).abs() < 0.01, "{number} {}", baseline(&after, number));
        assert!((baseline(&after, text) - at).abs() < 0.01, "{text} {}", baseline(&after, text));
    }
}

/// Columns of short paragraphs are columns of text all the same: it is their rows that say so.
#[test]
fn columns_of_short_paragraphs_do_not_move_for_each_other() {
    let column = |x: f64| {
        let pair = |n: usize| {
            let y = 700.0 - 36.0 * n as f64;
            row(x, y, &format!("Person number {n}, who has a long title"))
                + &if n == 3 { String::new() } else { row(x + 24.0, y - 14.4, "and a bank") }
        };
        (0..7).map(pair).collect::<String>()
    };
    let mut doc = text_page(&(column(72.0) + &column(330.0)));
    let blocks = text_blocks(&doc, 0).unwrap();
    let edited = blocks.iter().position(|b| b.text.starts_with("Person number 2")).unwrap();
    let draft = blocks[edited].editor_text.replace("a long title", "a long title that takes more room than there is");
    let others =
        |doc: &Document| text_lines(doc, 0).unwrap().iter().filter(|l| l.rect[0] > 320.0).map(|l| (l.text.clone(), l.rect)).collect::<Vec<_>>();
    let before = others(&doc);
    rewrite_block(&mut doc, 0, edited, Some(&draft), &BlockStyle::default()).unwrap();
    assert_eq!(others(&reopen(&doc)), before);
}

/// Lists in columns beside each other have bullets and numbers in line now and then. Those are no cells.
#[test]
fn lists_in_columns_beside_each_other_do_not_move_for_each_other() {
    let list = |x: f64, label: &str| {
        let item = |n: usize| {
            let y = 700.0 - 28.8 * n as f64;
            [row(x, y, label), row(x + 26.0, y, &format!("The item {n} of a list,")), row(x + 26.0, y - 14.4, "goes on here.")].concat()
        };
        (0..6).map(item).collect::<String>()
    };
    let mut doc = text_page(&(list(50.0, "-") + &list(240.0, "1.") + &list(430.0, "-")));
    let blocks = text_blocks(&doc, 0).unwrap();
    let edited = blocks.iter().position(|b| b.text.contains("item 2")).unwrap();
    let draft = blocks[edited].editor_text.replace("goes on here", "goes on here for as long as it takes");
    let others =
        |doc: &Document| text_lines(doc, 0).unwrap().iter().filter(|l| l.rect[0] > 230.0).map(|l| (l.text.clone(), l.rect)).collect::<Vec<_>>();
    let before = others(&doc);
    rewrite_block(&mut doc, 0, edited, Some(&draft), &BlockStyle::default()).unwrap();
    let after = reopen(&doc);
    assert_eq!(others(&after), before);
    assert!(baseline(&after, "The item 3") < 612.0, "the items below make way: {}", baseline(&after, "The item 3"));
}

/// A page with a font, `/F9`, whose one glyph nobody can read: it has a name no list knows.
fn with_unread_glyph(content: &str) -> Document {
    let mut doc = text_page(content);
    let page = pdfcraft_model::pages(&doc)[0].obj;
    let mut encoding = pdfcraft_cos::Dict::new();
    encoding.set(b"Differences".to_vec(), pdfcraft_cos::Object::Array(vec![pdfcraft_cos::Object::Int(2), pdfcraft_cos::Object::name("oddname")]));
    let mut font = pdfcraft_cos::Dict::new();
    font.set(b"Type".to_vec(), pdfcraft_cos::Object::name("Font"));
    font.set(b"Subtype".to_vec(), pdfcraft_cos::Object::name("Type1"));
    font.set(b"BaseFont".to_vec(), pdfcraft_cos::Object::name("Symbols"));
    font.set(b"FirstChar".to_vec(), pdfcraft_cos::Object::Int(2));
    font.set(b"Widths".to_vec(), pdfcraft_cos::Object::Array(vec![pdfcraft_cos::Object::Int(600)]));
    font.set(b"Encoding".to_vec(), pdfcraft_cos::Object::Dict(encoding));
    doc.update_dict(page, |page| {
        let mut resources = page.get(b"Resources").and_then(pdfcraft_cos::Object::as_dict).cloned().unwrap();
        let mut fonts = resources.get(b"Font").and_then(pdfcraft_cos::Object::as_dict).cloned().unwrap();
        fonts.set(b"F9".to_vec(), pdfcraft_cos::Object::Dict(font));
        resources.set(b"Font".to_vec(), pdfcraft_cos::Object::Dict(fonts));
        page.set(b"Resources".to_vec(), pdfcraft_cos::Object::Dict(resources));
    })
    .unwrap();
    doc
}

/// Where the glyphs of `/F9` stand on the page.
fn unread(doc: &Document) -> Vec<(f64, f64)> {
    let page = page_dict(doc, 0).unwrap();
    let resources = page.dict.get(b"Resources").and_then(|r| doc.dict(r)).unwrap();
    let ops = joined(&content_streams(doc, &page.dict).unwrap()).parse().ops;
    let shown =
        crate::text::interp::interpret(doc, &ops, &resources, &mut Default::default(), &mut crate::text::interp::Carry::new(), None, None).unwrap();
    shown.iter().filter(|s| s.font == b"F9" && s.glyph_count > 0).map(|s| (s.start_x, s.baseline)).collect()
}

/// A symbol nobody can read is part of its row: it moves with the letters around it, and no edit takes it away.
#[test]
fn a_glyph_nobody_can_read_stays_in_its_row() {
    let content = "BT /F1 12 Tf 72 700 Td (Every part U) Tj /F9 12 Tf 70 0 Td (\\002) Tj /F1 12 Tf 12 0 Td (X of it) Tj ET";
    let mut doc = with_unread_glyph(content);
    assert_eq!(unread(&doc), [(142.0, 700.0)]);
    // The X is the third word from the end.
    let at = |doc: &Document| text_lines(doc, 0).unwrap().iter().flat_map(|l| l.ink.clone()).rev().nth(2).unwrap()[0];
    let before = at(&doc);
    let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.replace("part", "small part");
    rewrite_block(&mut doc, 0, 0, Some(&draft), &BlockStyle::default()).unwrap();
    let after = reopen(&doc);
    let step = at(&after) - before;
    assert!(step > 20.0, "{step}");
    let glyphs = unread(&after);
    assert!(glyphs.len() == 1 && (glyphs[0].0 - 142.0 - step).abs() < 0.01 && glyphs[0].1 == 700.0, "{glyphs:?} {step}");
}

/// An icon in front of a text goes down with it, though it reads as nothing.
#[test]
fn a_glyph_nobody_can_read_goes_where_the_text_beside_it_goes() {
    let icon = |y: f64| format!("BT /F9 12 Tf 60 {y} Td (\\002) Tj ET\n");
    let contents = [
        row(80.0, 700.0, "The first row of this paragraph is as wide as its column, and it"),
        row(80.0, 685.6, "goes on here."),
        icon(660.0),
        row(80.0, 660.0, "Somewhere 12, a city"),
        icon(640.0),
        row(80.0, 640.0, "A telephone number"),
        icon(300.0),
        row(80.0, 300.0, "Far away"),
    ];
    let after = grown(with_unread_glyph(&contents.concat()));
    assert_eq!(baseline(&after, "Somewhere"), 660.0 - 14.4);
    let heights: Vec<i64> = unread(&after).iter().map(|(_, y)| (y * 10.0).round() as i64).collect();
    assert_eq!(heights, [6456, 6256, 3000]);
}
