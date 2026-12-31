use super::*;

fn page(content: &str, second_face: &str) -> Document {
    let mut doc = text_page(content);
    doc.update_dict(pdfcraft_cos::ObjRef::new(6, 0), |font| {
        *font = Dict::new();
        font.set(b"Type".to_vec(), Object::name("Font"));
        font.set(b"Subtype".to_vec(), Object::name("Type1"));
        font.set(b"BaseFont".to_vec(), Object::name(second_face));
        font.set(b"Encoding".to_vec(), Object::name("WinAnsiEncoding"));
    })
    .unwrap();
    doc
}

fn multi_stream_page(contents: &[&str]) -> Document {
    let mut doc = page("", "Helvetica");
    let streams =
        contents.iter().map(|content| Object::Ref(doc.add(Object::Stream(Stream::from_raw(Dict::new(), content.as_bytes().to_vec()))))).collect();
    set_page_contents(&mut doc, Object::Array(streams), None);
    doc
}

fn panel_form(doc: &mut Document, content: &str, matrix: [i64; 6]) {
    let mut dict = Dict::new();
    dict.set(b"Subtype".to_vec(), Object::name("Form"));
    dict.set(b"BBox".to_vec(), Object::Array([0, 0, 600, 800].map(Object::Int).to_vec()));
    dict.set(b"Matrix".to_vec(), Object::Array(matrix.map(Object::Int).to_vec()));
    let form = doc.add(Object::Stream(Stream::from_raw(dict, content.as_bytes().to_vec())));
    let page = pdfcraft_model::pages(doc)[0].obj;
    doc.update_dict(page, |page| {
        let mut resources = page.get(b"Resources").and_then(Object::as_dict).cloned().unwrap();
        let mut xobjects = Dict::new();
        xobjects.set(b"Panel".to_vec(), Object::Ref(form));
        resources.set(b"XObject".to_vec(), Object::Dict(xobjects));
        page.set(b"Resources".to_vec(), Object::Dict(resources));
    })
    .unwrap();
}

#[test]
fn separates_rows_when_background_is_in_a_separate_stream() {
    let doc = multi_stream_page(&["q 60 690 200 25 re f Q", "BT /F1 12 Tf 72 700 Td (Panel) Tj 0 -18 Td (Outside) Tj ET"]);

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(), ["Panel", "Outside"]);
}

#[test]
fn separates_rows_when_distinct_panels_are_in_separate_streams() {
    let doc =
        multi_stream_page(&["60 690 200 25 re f BT /F1 12 Tf 72 700 Td (Upper) Tj ET", "60 670 200 20 re f BT /F1 12 Tf 72 682 Td (Lower) Tj ET"]);

    let blocks = text::reading_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(), ["Upper", "Lower"]);
}

#[test]
fn joins_rows_when_same_panel_spans_separate_streams() {
    let doc = multi_stream_page(&["60 650 200 65 re f BT /F1 12 Tf 72 700 Td (First) Tj ET", "BT /F1 12 Tf 72 682 Td (Second) Tj ET"]);

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), ["First\nSecond"]);
}

#[test]
fn separates_rows_when_rectangle_and_fill_are_in_separate_streams() {
    let doc = multi_stream_page(&["q 2 0 0 2 20 10 cm 120 352.5 -100 -12.5 re", "f Q BT /F1 12 Tf 72 700 Td (Panel) Tj 0 -18 Td (Outside) Tj ET"]);

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(), ["Panel", "Outside"]);
}

#[test]
fn separates_page_rows_when_transformed_background_is_in_a_form_stream() {
    let mut doc = multi_stream_page(&["/Panel Do", "BT /F1 12 Tf 72 700 Td (Panel) Tj 0 -18 Td (Outside) Tj ET"]);
    panel_form(&mut doc, "20 340 100 12.5 re f", [2, 0, 0, 2, 20, 10]);

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(), ["Panel", "Outside"]);
}

#[test]
fn separates_rows_when_distinct_panels_are_in_form_streams() {
    let mut doc = multi_stream_page(&["/Panel Do q 1 0 0 1 0 -18 cm /Panel Do Q"]);
    panel_form(&mut doc, "60 690 200 17 re f BT /F1 12 Tf 72 700 Td (Row) Tj ET", [1, 0, 0, 1, 0, 0]);

    let blocks = text::reading_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(), ["Row", "Row"]);
}

#[test]
fn joins_rows_when_page_panel_contains_form_text() {
    let mut doc = multi_stream_page(&["60 650 200 65 re f BT /F1 12 Tf 72 700 Td (First) Tj ET", "/Panel Do"]);
    panel_form(&mut doc, "BT /F1 12 Tf 72 682 Td (Second) Tj ET", [1, 0, 0, 1, 0, 0]);

    let blocks = text::reading_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), ["First\nSecond"]);
}

#[test]
fn separates_rows_when_size_change_is_large() {
    let doc = page("BT /F1 24 Tf 72 700 Td (Heading) Tj /F1 10 Tf 0 -24 Td (Body) Tj ET", "Helvetica");

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(), ["Heading", "Body"]);
}

#[test]
fn separates_equal_size_rows_when_families_differ() {
    let doc = page("BT /F1 12 Tf 72 700 Td (Heading) Tj /F2 12 Tf 0 -16 Td (Body) Tj ET", "Courier");

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(), ["Heading", "Body"]);
}

#[test]
fn separates_equal_style_rows_when_crossing_a_filled_container() {
    let doc = page("q 0.9 g 60 690 200 25 re f Q BT /F1 12 Tf 72 700 Td (Panel) Tj 0 -18 Td (Outside) Tj ET", "Helvetica");

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(), ["Panel", "Outside"]);
}

#[test]
fn separates_rows_when_containers_are_adjacent() {
    let doc = page("q 60 690 200 25 re f 60 670 200 20 re f Q BT /F1 12 Tf 72 700 Td (Upper) Tj 0 -18 Td (Lower) Tj ET", "Helvetica");

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.len(), 2);
}

#[test]
fn joins_multiline_when_inside_the_same_filled_container() {
    let doc = page("q 0.9 g 60 650 200 65 re f Q BT /F1 12 Tf 72 700 Td (First) Tj 0 -18 Td (Second) Tj 0 -18 Td (Third) Tj ET", "Helvetica");

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), ["First\nSecond\nThird"]);
}

#[test]
fn joins_rows_when_a_fill_is_painted_over_one_of_them() {
    // A box painted after the text covers it (a redaction); it is not a panel behind the text.
    let doc = page("BT /F1 12 Tf 72 700 Td (First) Tj 0 -18 Td (Second) Tj ET 0 g 70 696 60 20 re f", "Helvetica");

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), ["First\nSecond"]);
}

#[test]
fn joins_rows_when_their_panel_is_repainted_behind_each_row() {
    let doc = page(
        "0.9 g 60 650 200 65 re f BT /F1 12 Tf 0 g 72 700 Td (First) Tj ET 0.9 g 60 650 200 65 re f BT /F1 12 Tf 0 g 72 682 Td (Second) Tj ET",
        "Helvetica",
    );

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), ["First\nSecond"]);
}

#[test]
fn joins_rows_when_an_edit_wraps_a_fallback_word_onto_its_own_row() {
    // The bundled Inter face draws the Cyrillic Helvetica lacks; wrapped alone onto a row, the
    // word is still part of the paragraph that was edited.
    let mut doc = page(
        "BT /F1 12 Tf 14.4 TL 72 700 Td (The quick brown fox jumps over the lazy dog) Tj T* (and keeps running through the long field.) Tj ET",
        "Helvetica",
    );
    let edited = "The quick brown fox jumps over the lazy dog \u{049b}\u{0438}\u{0437}\u{0438}\u{043b}\nand keeps running through the long field.";
    text::rewrite_block(&mut doc, 0, 0, Some(edited), &text::BlockStyle::default()).unwrap();

    let blocks = text::text_blocks(&reopen(&doc), 0).unwrap();

    assert_eq!(blocks.len(), 1, "{:?}", blocks.iter().map(|b| &b.editor_text).collect::<Vec<_>>());
    assert!(blocks[0].rows.len() > 2, "the word wraps onto a row of its own: {:?}", blocks[0].editor_text);
}

#[test]
fn joins_plain_multiline_when_no_container_exists() {
    let doc = page("BT /F1 12 Tf 72 700 Td (First) Tj 0 -18 Td (Second) Tj ET", "Helvetica");

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), ["First\nSecond"]);
}

#[test]
fn joins_inline_styles_when_family_and_size_change() {
    let doc = page("BT /F1 12 Tf 72 700 Td (Plain ) Tj /F2 20 Tf (mixed) Tj ET", "Courier-Bold");

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), ["Plain mixed"]);
}

#[test]
fn joins_rows_when_subset_and_weight_names_differ() {
    let mut doc = page("BT /F1 12 Tf 72 700 Td (First) Tj /F2 12 Tf 0 -18 Td (Second) Tj ET", "GHIJKL+Helvetica-Bold");
    doc.update_dict(pdfcraft_cos::ObjRef::new(5, 0), |font| font.set(b"BaseFont".to_vec(), Object::name("ABCDEF+Helvetica"))).unwrap();

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), ["First\nSecond"]);
}

#[test]
fn joins_rows_when_stacked_weight_suffixes_differ() {
    for (regular, bold) in [("TimesNewRomanPSMT", "TimesNewRomanPS-BoldMT"), ("MinionPro-Regular", "MinionPro-BoldIt")] {
        let mut doc = page("BT /F1 12 Tf 72 700 Td (First) Tj /F2 12 Tf 0 -18 Td (Second) Tj ET", bold);
        doc.update_dict(pdfcraft_cos::ObjRef::new(5, 0), |font| font.set(b"BaseFont".to_vec(), Object::name(regular))).unwrap();

        let blocks = text::text_blocks(&doc, 0).unwrap();

        assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), ["First\nSecond"], "{regular} / {bold}");
    }
}

#[test]
fn joins_rows_when_a_highlight_hugs_one_word() {
    let doc = page("q 1 1 0 rg 98 697 36 12 re f Q BT /F1 12 Tf 72 700 Td (Plain ) Tj (word) Tj ( rest) Tj 0 -18 Td (Second row) Tj ET", "Helvetica");

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), ["Plain word rest\nSecond row"]);
}

#[test]
fn joins_rows_when_a_padded_highlight_surrounds_one_word() {
    // Highlighters pad the box past the glyphs; it is still a highlight, not a panel.
    for padded in ["98 695 36 16 re", "98 694 36 18 re", "96 693 40 20 re"] {
        let doc = page(
            &format!("q 1 1 0 rg {padded} f Q BT /F1 12 Tf 72 700 Td (Plain ) Tj (word) Tj ( rest) Tj 0 -18 Td (Second row) Tj ET"),
            "Helvetica",
        );

        let blocks = text::text_blocks(&doc, 0).unwrap();

        assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), ["Plain word rest\nSecond row"], "{padded}");
    }
}

#[test]
fn joins_rows_when_a_padded_highlight_sits_inside_a_one_run_line() {
    // One `Tj` draws the whole line, so the highlight's word is not a run of its own.
    let doc = page("q 1 1 0 rg 98 695 36 16 re f Q BT /F1 12 Tf 72 700 Td (Plain word rest) Tj 0 -18 Td (Second row) Tj ET", "Helvetica");

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), ["Plain word rest\nSecond row"]);
}

#[test]
fn joins_rows_when_only_right_edges_align() {
    let doc = page("BT /F1 12 Tf 72 700 Td (Long first row) Tj ET BT /F1 12 Tf 300 682 Td (Short) Tj ET", "Helvetica");
    let lines = text::text_lines(&doc, 0).unwrap();
    let x = lines[0].rect[2] - (lines[1].rect[2] - lines[1].rect[0]);
    let doc = page(&format!("BT /F1 12 Tf 72 700 Td (Long first row) Tj ET BT /F1 12 Tf {x} 682 Td (Short) Tj ET"), "Helvetica");

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), ["Long first row\nShort"]);
}

#[test]
fn keeps_outside_text_when_editing_a_container_paragraph() {
    let mut doc = page("q 0.9 g 60 690 200 25 re f Q BT /F1 12 Tf 72 700 Td (Panel) Tj 0 -18 Td (Outside) Tj ET", "Helvetica");
    let outside = text::text_lines(&doc, 0).unwrap()[1].clone();

    text::replace_block(&mut doc, 0, 0, "Edited").unwrap();

    let reopened = reopen(&doc);
    let lines = text::text_lines(&reopened, 0).unwrap();
    let kept = lines.iter().find(|line| line.text == "Outside").expect("outside paragraph survives");
    assert_eq!((kept.rect, kept.size, &kept.base_font), (outside.rect, outside.size, &outside.base_font));
}

#[test]
fn keeps_neighboring_panel_when_editing_an_isolated_panel() {
    let mut doc =
        multi_stream_page(&["60 690 200 25 re f BT /F1 12 Tf 72 700 Td (Upper) Tj ET", "60 670 200 20 re f BT /F1 12 Tf 72 682 Td (Lower) Tj ET"]);
    assert_eq!(text::text_blocks(&doc, 0).unwrap().len(), 2);
    let neighbor = text::text_lines(&doc, 0).unwrap()[1].clone();

    text::replace_block(&mut doc, 0, 0, "Edited").unwrap();

    let reopened = reopen(&doc);
    let blocks = text::text_blocks(&reopened, 0).unwrap();
    assert_eq!(blocks.iter().map(|block| block.text.as_str()).collect::<Vec<_>>(), ["Edited", "Lower"]);
    let lines = text::text_lines(&reopened, 0).unwrap();
    let kept = lines.iter().find(|line| line.text == "Lower").expect("neighboring panel survives");
    assert_eq!(
        (kept.rect, kept.baseline(), kept.size, &kept.base_font, kept.color),
        (neighbor.rect, neighbor.baseline(), neighbor.size, &neighbor.base_font, neighbor.color)
    );
}

#[test]
fn separates_rows_when_container_has_a_transformed_negative_rectangle() {
    let doc = page("q 2 0 0 2 20 10 cm 120 352.5 -100 -12.5 re B Q BT /F1 12 Tf 72 700 Td (Panel) Tj 0 -18 Td (Outside) Tj ET", "Helvetica");

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(), ["Panel", "Outside"]);
}

#[test]
fn joins_rows_when_rectangle_is_only_stroked_or_clipped() {
    for paint in ["S", "W n", "W* n"] {
        let doc = page(&format!("q 60 690 200 25 re {paint} Q BT /F1 12 Tf 72 700 Td (First) Tj 0 -18 Td (Second) Tj ET"), "Helvetica");

        let blocks = text::text_blocks(&doc, 0).unwrap();

        assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), ["First\nSecond"], "{paint}");
    }
}

#[test]
fn joins_multiline_with_inline_mixed_families() {
    let doc = page("BT /F1 12 Tf 72 700 Td (Ordinary text ) Tj /F2 12 Tf (code) Tj /F1 12 Tf 0 -18 Td (Following row) Tj ET", "Courier-Bold");

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), ["Ordinary text code\nFollowing row"]);
}

#[test]
fn separates_inline_labels_when_a_container_edge_is_between_them() {
    let doc = page("q 60 690 50 25 re f Q BT /F1 12 Tf 72 700 Td (Panel) Tj 1 0 0 1 112 700 Tm (Outside) Tj ET", "Helvetica");

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(), ["Panel", "Outside"]);
}

/// A heading over its body (#1756): a 16 pt heading, with its space after, over 11 pt rows at their
/// own leading, as a word processor writes them. Grouped into one paragraph, an edit of the heading
/// rewrote every body line under it.
#[test]
fn separates_a_heading_from_the_smaller_body_under_it() {
    let mut doc = text_page(
        "BT /F1 16 Tf 72 700 Td (Public notice) Tj /F1 11 Tf 0 -18 Td (Deadline: 4 March 2026) Tj \
         0 -13.4 Td (Fund A - small productions) Tj 0 -13.4 Td (Fund B - large productions) Tj ET",
    );

    let blocks = text::text_blocks(&doc, 0).unwrap();
    assert_eq!(blocks.first().map(|b| b.text.as_str()), Some("Public notice"));
    text::replace_block(&mut doc, 0, 0, "Public notice (edited)").unwrap();

    let after = text::text_lines(&reopen(&doc), 0).unwrap();
    for body in ["Deadline: 4 March 2026", "Fund A - small productions", "Fund B - large productions"] {
        assert!(after.iter().any(|l| l.text.contains(body)), "{body:?} survives an edit of the heading: {after:?}");
    }
}

/// The same heading over body rows whose first row has a small first-line indent (0.5 cm): the
/// indent is within what aligns the row with the heading, so it must not hide the body's leading.
#[test]
fn separates_a_heading_from_a_body_with_a_first_line_indent() {
    let doc = text_page(
        "BT /F1 16 Tf 72 700 Td (Public notice) Tj /F1 11 Tf 14.17 -18 Td (Deadline: 4 March 2026) Tj \
         -14.17 -13.4 Td (Fund A - small productions) Tj 0 -13.4 Td (Fund B - large productions) Tj ET",
    );

    let blocks = text::text_blocks(&doc, 0).unwrap();

    assert_eq!(blocks.first().map(|b| b.text.as_str()), Some("Public notice"));
}

/// Two paragraphs of two rows as Word writes them: each word a text object of its own, and a comma with the space behind it
/// the next, set a hundredth of a point into the word before. In Courier, whose letters are 7.2 points wide.
fn paragraphs_by_word(tagged: bool) -> String {
    let words = |pieces: &[(f64, f64, &str)]| -> String {
        let spacing = |text: &str| if text.starts_with(',') { 0.036 } else { 0.0 };
        pieces.iter().map(|(x, y, text)| format!("BT /F2 12 Tf {} Tc 1 0 0 1 {x} {y} Tm ({text}) Tj ET ", spacing(text))).collect()
    };
    let first =
        words(&[(72.0, 700.0, "You should read it"), (201.59, 700.0, ", "), (216.07, 700.0, "because it is"), (72.0, 681.5, "written well.")]);
    let second = words(&[(72.0, 655.0, "Your name"), (136.79, 655.0, ", "), (151.27, 655.0, "address and"), (72.0, 636.5, "signature.")]);
    if tagged { format!("/Span <</MCID 0/Lang (en-IN)>> BDC {first}EMC /Span <</MCID 1/Lang (en-IN)>> BDC {second}EMC") } else { first + &second }
}

fn editor_texts(content: &str) -> Vec<String> {
    text::text_blocks(&page(content, "Courier"), 0).unwrap().into_iter().map(|b| b.editor_text).collect()
}

/// A comma that touches the word before it goes on with the sentence, with its row and the rows below. The paragraph after
/// it, little more than a row further down, is another tagged sequence and stays apart.
#[test]
fn joins_a_comma_drawn_as_a_text_object_of_its_own_to_its_sentence() {
    let texts = editor_texts(&paragraphs_by_word(true));
    assert_eq!(texts, ["You should read it, because it is\nwritten well.", "Your name, address and\nsignature."]);
    let untagged = editor_texts(&paragraphs_by_word(false));
    assert!(untagged[0].starts_with("You should read it, because it is\nwritten well."), "{untagged:?}");
}

/// Typing before that comma, behind it, and at the end of the first row goes on with the sentence: it stays one paragraph,
/// and the next one keeps its distance when a row is added.
#[test]
fn typing_beside_a_comma_drawn_by_itself_flows_with_the_sentence() {
    let more = " and then once more with all of its many notes";
    for (old, new) in
        [(",", " now,"), (",", ", perhaps"), ("it is\n", "it is so\n"), (",", &format!("{more},")), ("it is\n", &format!("it is{more}\n"))]
    {
        let mut doc = page(&paragraphs_by_word(true), "Courier");
        let before = text::text_blocks(&doc, 0).unwrap();
        let draft = before[0].editor_text.replacen(old, new, 1);
        text::rewrite_block(&mut doc, 0, 0, Some(&draft), &text::BlockStyle::default()).unwrap();
        let after = text::text_blocks(&reopen(&doc), 0).unwrap();
        let words = |text: &str| text.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(after.iter().map(|b| words(&b.editor_text)).collect::<Vec<_>>(), [words(&draft), words(&before[1].editor_text)]);
        assert_eq!(after[0].rows.len(), if new.contains(more) { 3 } else { 2 }, "{:?}", after[0].editor_text);
        let apart = |blocks: &[text::TextBlock]| blocks[0].rect[1] - blocks[1].rect[3];
        assert!((apart(&after) - apart(&before)).abs() < 0.01, "{} {}", apart(&after), apart(&before));
    }
}

/// A label moved until it touches another is a text of its own (#594), whether or not each has a tag. Two pieces of one
/// tagged sequence are one text, though no mark joins them: Word draws a number and the letters behind it apart when their
/// script differs.
#[test]
fn labels_that_touch_join_only_within_one_tagged_sequence() {
    let label = |x: f64, text: &str| format!("q 1 0 0 1 {x} 0 cm BT /F2 12 Tf 1 0 0 1 0 700 Tm ({text}) Tj ET Q ");
    let (left, right) = (label(72.0, "2024"), label(100.8, "main"));
    assert_eq!(editor_texts(&format!("{left}{right}")), ["2024", "main"]);
    assert_eq!(editor_texts(&format!("/P <</MCID 0>> BDC {left}EMC /P <</MCID 1>> BDC {right}EMC")), ["2024", "main"]);
    assert_eq!(editor_texts(&format!("/Span <</MCID 0>> BDC {left}EMC /Span <</MCID 1>> BDC {right}EMC")), ["2024", "main"]);
    assert_eq!(editor_texts(&format!("/Span <</MCID 0>> BDC {left}{right}EMC")), ["2024main"]);
    // A file extension is no mark that ends a word.
    assert_eq!(editor_texts(&format!("{left}{}", label(100.8, ".pdf"))), ["2024", ".pdf"]);
}

/// A sign is put on its letter by a step back, and a step forward again leads to the next letter: no gap, and one word. What
/// opens a gap behind the letter still does, and so does one behind text drawn further back on the line.
#[test]
fn a_sign_put_on_its_letter_leaves_the_word_whole() {
    let read = |array: &str| {
        let line = text::text_lines(&page(&format!("BT /F2 12 Tf 72 700 Td [{array}] TJ ET"), "Courier"), 0).unwrap().remove(0);
        (line.text, line.ink.len())
    };
    // Courier letters are 600 wide: the comma stands on the MK, and the p where the K ends.
    assert_eq!(read("(MK) 900 (,) -300 (pa)"), ("MK,pa".to_owned(), 1));
    assert_eq!(read("(MK) 900 (,) -600 (pa)"), ("MK, pa".to_owned(), 2));
    assert_eq!(read("(right) 9000 (left) -600 (next)"), ("rightleft next".to_owned(), 3));
}

/// A paragraph in Courier (letters 7.2 points wide) whose link is drawn after all of its other text, as Cairo and some
/// browsers draw it.
const LINK_DRAWN_LAST: &str = "BT /F2 12 Tf 72 700 Td (Read the terms \\() Tj 194.4 0 Td (\\) before you sign) Tj -194.4 -14.4 Td \
     (and keep a copy of it in a very safe place, just in case.) Tj ET q 0 0 1 rg BT /F2 12 Tf 187.2 700 Td (example.org) Tj ET Q";

#[test]
fn joins_a_link_drawn_after_its_sentence() {
    assert_eq!(
        editor_texts(LINK_DRAWN_LAST),
        ["Read the terms (example.org) before you sign\nand keep a copy of it in a very safe place, just in case."]
    );
    // At the end and at the start of a row it has text on one side only.
    let ends = "BT /F2 12 Tf 72 700 Td (Read the terms at ) Tj 0 -14.4 Td ( and keep a copy of it.) Tj ET \
                q 0 0 1 rg BT /F2 12 Tf 201.6 700 Td (example.org) Tj ET Q";
    assert_eq!(editor_texts(ends), ["Read the terms at example.org\n and keep a copy of it."]);
}

/// The link moves with the words before it, and a letter more in it does not send it to a row of its own.
#[test]
fn a_link_drawn_after_its_sentence_flows_with_it() {
    for (old, new, at) in [("Read", "Please read", 187.2 + 7.0 * 7.2), ("example.org", "examples.org", 187.2), ("terms ", "", 187.2 - 6.0 * 7.2)] {
        let mut doc = page(LINK_DRAWN_LAST, "Courier");
        let draft = text::text_blocks(&doc, 0).unwrap()[0].editor_text.replacen(old, new, 1);
        text::rewrite_block(&mut doc, 0, 0, Some(&draft), &text::BlockStyle::default()).unwrap();
        let after = reopen(&doc);
        assert_eq!(text::text_blocks(&after, 0).unwrap().iter().map(|b| b.editor_text.clone()).collect::<Vec<_>>(), [draft.clone()]);
        let lines = text::text_lines(&after, 0).unwrap();
        let link = lines.iter().find(|l| l.text.contains(".org")).unwrap();
        assert!((link.rect[0] - at).abs() < 0.01 && link.color == [0.0, 0.0, 1.0], "{draft:?}: {link:?}");
        let next = lines.iter().find(|l| l.text.starts_with(')')).unwrap();
        assert!((next.rect[0] - link.rect[2]).abs() < 0.01, "{draft:?}: {next:?}");
    }
}

/// A link that fills a row of its own belongs between the rows around it.
#[test]
fn joins_a_whole_row_drawn_after_the_rows_around_it() {
    let row = |y: f64, text: &str| format!("BT /F2 12 Tf 72 {y} Td ({text}) Tj ET ");
    let around = [row(714.4, "You can read all of the terms"), row(700.0, "that apply to you at"), row(671.2, "before you sign anything")].concat();
    let link = |y: f64| format!("q 0 0 1 rg {}Q", row(y, "https://example.org/terms"));
    assert_eq!(
        editor_texts(&(around.clone() + &link(685.6))),
        ["You can read all of the terms\nthat apply to you at\nhttps://example.org/terms\nbefore you sign anything"]
    );
    // Text that only stands somewhere in the gap is no row of it.
    assert_eq!(editor_texts(&(around + &link(680.0))).len(), 3);
}

/// Text next to other text is not the other's: columns, and a label typed close to another one.
#[test]
fn text_drawn_later_beside_a_paragraph_stays_apart() {
    let columns = "BT /F2 12 Tf 72 700 Td (Left column) Tj 0 -14.4 Td (goes on here) Tj ET BT /F2 12 Tf 169.2 700 Td (Right column) Tj 0 -14.4 Td (goes on too) Tj ET";
    assert_eq!(editor_texts(columns).len(), 2, "{:?}", editor_texts(columns));
}

/// TeX puts a subscript where the letter before it ends, give or take the rounding of its numbers.
#[test]
fn joins_a_subscript_that_overlaps_by_a_rounding_error() {
    for (x, y) in [(53.998, -1.5), (54.002, -1.5), (53.998, 3.6), (53.8, 3.6)] {
        let content = format!("BT /F2 10 Tf 72 700 Td (a state h) Tj /F2 7 Tf {x} {y} Td (t) Tj /F2 10 Tf 4.199 {} Td ( follows) Tj ET", -y);
        assert_eq!(editor_texts(&content), ["a state ht follows"], "{x} {y}");
    }
}

/// The entries of a table of contents are texts of their own, however their numbers are written and drawn.
#[test]
fn separates_numbered_entries() {
    let rows = |entries: &[&str]| {
        let rows = entries.iter().map(|entry| format!("({entry}) Tj 0 -14.4 Td "));
        editor_texts(&format!("BT /F2 12 Tf 72 700 Td {}ET", rows.collect::<String>()))
    };
    for entries in [
        ["2.1. Syntax Notation", "2.2. Requirements Notation", "2.3. Length Requirements"],
        ["2.1 Syntax Notation", "2.2 Requirements Notation", "2.2.1 Length Requirements"],
        ["1 Syntax Notation", "2 Requirements Notation", "3 Length Requirements"],
        ["2.9 Syntax Notation", "3 Requirements Notation", "3.1 Length Requirements"],
    ] {
        assert_eq!(rows(&entries), entries);
    }
    // The number in the colour of a link, the dot in black.
    let split = "BT /F2 12 Tf 72 700 Td (Contents) Tj 0 -14.4 Td 0 0 1 rg (1) Tj 0 g (. ) Tj 0 0 1 rg (Purpose) Tj 0 -14.4 Td (2) Tj 0 g (. ) Tj 0 0 1 rg (Scope) Tj ET";
    assert_eq!(editor_texts(split), ["Contents", "1. Purpose", "2. Scope"]);
    // Numbers in a sentence are no numbering.
    let prose = ["It took place in version", "3.2 of the text, and in", "3.5 of the other one too"];
    assert_eq!(rows(&prose), [prose.join("\n")]);
    // Nor is a year that ends one.
    let prose = ["The number went up to 330 in May", "2023. It was at 12 in the year", "2016. It will go on from here."];
    assert_eq!(rows(&prose), [prose.join("\n")]);
}

/// Rows in Courier, letters 7.2 points wide, 14.4 points apart from `y` down.
fn typed_rows(font: &str, y: f64, rows: &[(f64, &str)]) -> String {
    let row = |(i, (x, text)): (usize, &(f64, &str))| {
        let text = text.replace('(', "\\(").replace(')', "\\)");
        format!("BT /{font} 12 Tf {x} {:.1} Td ({text}) Tj ET ", y - 14.4 * i as f64)
    };
    rows.iter().enumerate().map(row).collect()
}

/// Paragraphs told apart by the indent of their first row, as in books and forms.
#[test]
fn an_indented_first_row_belongs_to_the_rows_below_it() {
    let rows = [
        (72.0, "This paragraph fills three of the rows"),
        (72.0, "that this column has, and the last one"),
        (72.0, "is as full as those above it have been"),
        (96.0, "This one starts further in. It is so"),
        (72.0, "short."),
        (96.0, "Here is one more, with two full rows"),
        (72.0, "and then a last row that ends early, as"),
        (72.0, "most do."),
        (96.0, "One row."),
        (96.0, "Another."),
    ];
    let joined = |range: std::ops::Range<usize>| rows[range].iter().map(|(_, text)| *text).collect::<Vec<_>>().join("\n");
    assert_eq!(editor_texts(&typed_rows("F2", 700.0, &rows)), [joined(0..3), joined(3..5), joined(5..8), joined(8..10)]);
    // A numbered one too, though its text goes on at the margin.
    let rows = [
        (72.0, "By signing the form you do all of this"),
        (90.0, "1. Certify that the number is right (or"),
        (72.0, "that you wait for one);"),
        (90.0, "2. Certify that you are not subject to"),
        (72.0, "it; and"),
    ];
    let texts = editor_texts(&typed_rows("F2", 700.0, &rows));
    assert_eq!(texts[1..], ["1. Certify that the number is right (or\nthat you wait for one);", "2. Certify that you are not subject to\nit; and"]);
}

/// What stands further in than the row below it, but had room for its first word, is a text of its own.
#[test]
fn a_short_row_further_in_stays_apart_from_the_text_below_it() {
    let rows = [(120.0, "A short title"), (72.0, "The text below it goes over the width of"), (72.0, "the column.")];
    assert_eq!(editor_texts(&typed_rows("F2", 700.0, &rows)), ["A short title", "The text below it goes over the width of\nthe column."]);
    // A word is no full row, though the next one has no room beside it.
    assert_eq!(editor_texts(&typed_rows("F2", 700.0, &[(72.0, "Head"), (100.0, "Jane")])), ["Head", "Jane"]);
}

/// A heading that runs into its text, in another cut of the font: whether it is the longer part of the row or not.
#[test]
fn joins_a_run_in_heading_to_its_text() {
    let content = "BT /F1 12 Tf 72 700 Td (Residents who become something else entirely. ) Tj /F2 12 Tf (Only a) Tj ET \
                   BT /F2 12 Tf 72 685.6 Td (resident may use the terms of this text) Tj ET";
    assert_eq!(editor_texts(content), ["Residents who become something else entirely. Only a\nresident may use the terms of this text"]);
}

/// A row that an edit wrapped goes on with the one above it, also when it starts in a font of another name, as TeX's bold has.
#[test]
fn a_row_that_an_edit_wrapped_before_a_bold_word_stays_in_its_paragraph() {
    let content = "BT /F1 12 Tf 72 700 Td (What is said of it here goes for all that is near to it, and it is ) Tj /F2 12 Tf (called local) Tj ET \
                   BT /F1 12 Tf 72 660 Td (Another text) Tj ET";
    let mut doc = page(content, "SFBX1095");
    let draft = text::text_blocks(&doc, 0).unwrap()[0].editor_text.replace("goes for", "really goes for each one too and");
    text::rewrite_block(&mut doc, 0, 0, Some(&draft), &text::BlockStyle::default()).unwrap();
    let after = text::text_blocks(&reopen(&doc), 0).unwrap();
    assert_eq!(after.len(), 2, "{:?}", after.iter().map(|b| &b.editor_text).collect::<Vec<_>>());
    assert!(after[0].editor_text.ends_with("it is \ncalled local"), "{}", after[0].editor_text);
}

/// A row that wraps before a number is no list item: the edit says that it only wrapped.
#[test]
fn a_row_that_wraps_before_a_number_stays_in_its_paragraph() {
    let rows = [(72.0, "Check the box of the person whose name is"), (72.0, "on line 1. Check only one box on line 3a.")];
    let mut doc = page(&typed_rows("F2", 700.0, &rows), "Courier");
    let draft = text::text_blocks(&doc, 0).unwrap()[0].editor_text.replace("on line 1.", "entered here by the person on a new line 1.");
    text::rewrite_block(&mut doc, 0, 0, Some(&draft), &text::BlockStyle::default()).unwrap();
    let after = text::text_blocks(&reopen(&doc), 0).unwrap();
    assert!(after[0].editor_text.contains("\n1. Check"), "the number starts a row: {:?}", after[0].editor_text);
    assert_eq!(after.len(), 1, "{after:?}");
}

/// An edit marks the paragraph it changes. What stands above it is grouped as before.
#[test]
fn an_edited_paragraph_leaves_the_headings_above_it_apart() {
    let content = "BT /F1 12 Tf 72 700 Td (Specific Instructions) Tj /F1 9 Tf 0 -17.5 Td (Line 1) Tj /F1 8 Tf 0 -12.5 Td \
                   (You must enter one of the following on this line; do not leave) Tj 0 -9 Td (it blank.) Tj 0 -9 Td (Another.) Tj ET";
    let mut doc = page(content, "Helvetica");
    let texts = |doc: &Document| text::text_blocks(doc, 0).unwrap().into_iter().map(|b| b.editor_text).collect::<Vec<_>>();
    let before = texts(&doc);
    assert_eq!(before.len(), 3, "{before:?}");
    let draft = before[2].replace("line;", "lane;");
    text::rewrite_block(&mut doc, 0, 2, Some(&draft), &text::BlockStyle::default()).unwrap();
    assert_eq!(texts(&reopen(&doc)), [before[0].clone(), before[1].clone(), draft]);
}

/// The rows of a list of names, each going on further in when it wraps.
#[test]
fn a_first_row_further_out_belongs_to_the_rows_below_it() {
    let rows = [
        (72.0, "Carlos Garriga, Vice President, Federal"),
        (96.0, "Reserve Bank of a city"),
        (72.0, "Michael S. Gibson, Director, Division of"),
        (96.0, "Supervision and of many more things"),
        (96.0, "of that kind, Board"),
        (72.0, "Ann E. Misback"),
        (72.0, "Jane E. Ihrig, Special Adviser to all of"),
        (96.0, "the Board"),
    ];
    let content: String =
        [(700.0, 0..2), (664.0, 2..5), (613.6, 5..6), (592.0, 6..8)].into_iter().map(|(y, range)| typed_rows("F2", y, &rows[range])).collect();
    let joined = |range: std::ops::Range<usize>| rows[range].iter().map(|(_, text)| *text).collect::<Vec<_>>().join("\n");
    assert_eq!(editor_texts(&content), [joined(0..2), joined(2..5), joined(5..6), joined(6..8)]);
    // A heading that had room for the next word is no such row.
    let rows = [(72.0, "Definition 3"), (96.0, "Let this be a text that fills the row"), (96.0, "it stands in.")];
    assert_eq!(editor_texts(&typed_rows("F2", 700.0, &rows)), ["Definition 3", "Let this be a text that fills the row\nit stands in."]);
}

/// `content` on a page of a tagged document. `elements` are its structure elements, each a role and the number of the one
/// around it; `owners` says which one each `/MCID` belongs to.
fn tagged_page(content: &str, elements: &[(&str, Option<usize>)], owners: &[usize]) -> Document {
    let mut doc = page(content, "Courier");
    let root = doc.add(Object::Dict(Dict::new()));
    let refs: Vec<_> = elements.iter().map(|_| doc.add(Object::Dict(Dict::new()))).collect();
    for ((role, parent), element) in elements.iter().zip(&refs) {
        doc.update_dict(*element, |d| {
            d.set(b"S".to_vec(), Object::name(role));
            d.set(b"P".to_vec(), Object::Ref(parent.map_or(root, |parent| refs[parent])));
        })
        .unwrap();
    }
    let owners = doc.add(Object::Array(owners.iter().map(|owner| Object::Ref(refs[*owner])).collect()));
    let mut tree = Dict::new();
    tree.set(b"Nums".to_vec(), Object::Array(vec![Object::Int(7), Object::Ref(owners)]));
    let mut roles = Dict::new();
    roles.set(b"Normal".to_vec(), Object::name("P"));
    doc.update_dict(root, |d| {
        d.set(b"Type".to_vec(), Object::name("StructTreeRoot"));
        d.set(b"ParentTree".to_vec(), Object::Dict(tree));
        d.set(b"RoleMap".to_vec(), Object::Dict(roles));
    })
    .unwrap();
    doc.update_dict(pdfcraft_cos::ObjRef::new(1, 0), |d| d.set(b"StructTreeRoot".to_vec(), Object::Ref(root))).unwrap();
    let page = pdfcraft_model::pages(&doc)[0].obj;
    doc.update_dict(page, |d| d.set(b"StructParents".to_vec(), Object::Int(7))).unwrap();
    reopen(&doc)
}

/// Word and form designers tag a link, and what stands before and after it, as pieces of their own. The structure tree says
/// that they are one paragraph, and that the next row is another.
#[test]
fn the_structure_tree_says_which_pieces_are_one_paragraph() {
    let piece = |id: usize, tag: &str, x: f64, y: f64, text: &str| format!("/{tag} <</MCID {id}>> BDC BT /F2 12 Tf {x} {y} Td ({text}) Tj ET EMC ");
    let content = [
        piece(0, "Normal", 72.0, 700.0, "See "),
        piece(1, "Link", 100.8, 700.0, "Table 1"),
        piece(2, "P", 151.2, 700.0, " and the rows"),
        piece(3, "Link", 72.0, 685.6, "below it"),
        piece(4, "P", 129.6, 685.6, " for more."),
        piece(5, "P", 72.0, 671.2, "This is another."),
    ]
    .concat();
    let elements = [("Document", None), ("Normal", Some(0)), ("Link", Some(1)), ("Link", Some(1)), ("P", Some(0))];
    let texts = |doc: &Document| text::text_blocks(doc, 0).unwrap().into_iter().map(|b| b.editor_text).collect::<Vec<_>>();
    let mut doc = tagged_page(&content, &elements, &[1, 2, 1, 3, 1, 4]);
    let both = ["See Table 1 and the rows\nbelow it for more.", "This is another."];
    assert_eq!(texts(&doc), both);
    // An edit leaves it so.
    let draft = both[0].replace("rows", "many rows");
    text::rewrite_block(&mut doc, 0, 0, Some(&draft), &text::BlockStyle::default()).unwrap();
    let after = texts(&reopen(&doc));
    assert_eq!((after.len(), after[1].as_str()), (2, both[1]), "{after:?}");
    // Without a tree the tags of the pieces are all there is.
    let plain = page(&content, "Courier");
    assert!(texts(&plain).len() > 2, "{:?}", texts(&plain));
}

/// Browsers wrap every piece in an element that means nothing, and word processors tag a bullet and the text of its item apart.
#[test]
fn elements_that_only_wrap_or_label_text_do_not_divide_it() {
    let piece = |id: usize, tag: &str, x: f64, y: f64, text: &str| format!("/{tag} <</MCID {id}>> BDC BT /F2 12 Tf {x} {y} Td ({text}) Tj ET EMC ");
    let content = [
        piece(0, "NonStruct", 72.0, 700.0, "Contact "),
        piece(1, "NonStruct", 129.6, 700.0, "our office"),
        piece(2, "NonStruct", 201.6, 700.0, " for more."),
        piece(3, "Lbl", 72.0, 660.0, "-"),
        piece(4, "LBody", 86.4, 660.0, "Send the contract"),
        piece(5, "NonStruct", 72.0, 620.0, "Loose text"),
        piece(6, "NonStruct", 72.0, 580.0, "and more."),
    ]
    .concat();
    let elements = [
        ("Document", None),
        ("P", Some(0)),
        ("NonStruct", Some(1)),
        ("Link", Some(1)),
        ("NonStruct", Some(3)),
        ("LI", Some(0)),
        ("Lbl", Some(5)),
        ("LBody", Some(5)),
        ("NonStruct", Some(0)),
    ];
    let doc = tagged_page(&content, &elements, &[2, 4, 2, 6, 7, 8, 8]);
    let texts: Vec<_> = text::text_blocks(&doc, 0).unwrap().into_iter().map(|b| b.editor_text).collect();
    assert_eq!(texts, ["Contact our office for more.", "- Send the contract", "Loose text", "and more."]);
}

/// One row that reaches further than the column does, as an edited one can, says nothing about the others.
#[test]
fn a_single_longer_row_does_not_part_the_other_paragraphs() {
    let rows = |last: &str| {
        let names =
            ["Luca Guerrieri, Associate Director, Div.", "Jane E. Ihrig, Special Adviser of all of", "Kyungmin Kim, Principal Economist, Div.", last];
        names.iter().enumerate().map(|(i, name)| typed_rows("F2", 700.0 - 38.0 * i as f64, &[(72.0, name), (96.0, "Board, too")])).collect::<String>()
    };
    let count = |last: &str| editor_texts(&rows(last)).len();
    assert_eq!(count("Kurt F. Lewis, Special Adviser to Chair"), 4);
    assert_eq!(count("Kurt F. Lewis, Special Adviser to the Chairman"), 4);
}

/// The structure tree also says so where no row looks full, and where the rows start at different places.
#[test]
fn rows_of_one_element_are_one_paragraph_wherever_they_start() {
    let piece = |id: usize, x: f64, y: f64, text: &str| format!("/P <</MCID {id}>> BDC BT /F2 12 Tf {x} {y} Td ({text}) Tj ET EMC ");
    let content = [
        piece(0, 72.0, 700.0, "Short,"),
        piece(1, 110.0, 685.6, "further in"),
        piece(2, 72.0, 671.2, "1. of three."),
        piece(3, 72.0, 656.8, "Another."),
    ]
    .concat();
    let doc = tagged_page(&content, &[("Document", None), ("P", Some(0)), ("P", Some(0))], &[1, 1, 1, 2]);
    let texts: Vec<_> = text::text_blocks(&doc, 0).unwrap().into_iter().map(|b| b.editor_text).collect();
    assert_eq!(texts, ["Short,\nfurther in\n1. of three.", "Another."]);
}
