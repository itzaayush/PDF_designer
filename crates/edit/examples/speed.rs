//! Scratch: how long one key takes to lay out, on real pages.
use pdfcraft_cos::Document;
use std::time::Instant;

fn main() {
    pdfcraft_fonts::installed::allow();
    // The app is open for a while before anyone types.
    std::thread::sleep(std::time::Duration::from_secs(2));
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).unwrap();
        let doc = Document::open(std::sync::Arc::new(bytes)).unwrap();
        for page in 0..pdfcraft_model::pages(&doc).len() {
            let blocks = pdfcraft_edit::text_blocks(&doc, page).unwrap();
            let Some((block, b)) = blocks.iter().enumerate().filter(|(_, b)| b.rows.len() >= 2).max_by_key(|(_, b)| b.rows.len()) else { continue };
            let opened = Instant::now();
            let session = pdfcraft_edit::TextSession::open(&doc, page, block).unwrap();
            let style = pdfcraft_edit::BlockStyle::default();
            session.layout(&b.editor_text, &style).unwrap();
            let first = opened.elapsed();
            // Type a sentence, letter by letter, in the first row.
            let at = b.editor_text.find(' ').unwrap_or(0) + 1;
            let typed = "quickly and without a word to Zoë, Jack fixed 27 boxes ";
            let mut times = Vec::new();
            let mut last = None;
            for n in 1..=typed.chars().count() {
                let part: String = typed.chars().take(n).collect();
                let text = format!("{}{part}{}", &b.editor_text[..at], &b.editor_text[at..]);
                let start = Instant::now();
                let layout = session.layout(&text, &style).unwrap();
                times.push(start.elapsed().as_secs_f64() * 1000.0);
                last = Some(layout);
            }
            times.sort_by(f64::total_cmp);
            let letters = last.and_then(|l| l.letters);
            println!(
                "{} p{}: {} rows, {} letters; open {:.2} ms; a key: middle {:.3} ms, slowest {:.3} ms; then {:?} rows, pushed {:?}",
                std::path::Path::new(&path).file_name().unwrap().to_string_lossy(),
                page + 1,
                b.rows.len(),
                b.editor_text.chars().count(),
                first.as_secs_f64() * 1000.0,
                times[times.len() / 2],
                times[times.len() - 1],
                letters.as_ref().map(|l| l.rows.len()),
                letters.as_ref().map(|l| l.pushed)
            );
            let start = Instant::now();
            let fonts = pdfcraft_edit::text::text_editor_fonts(&doc, page).unwrap();
            println!("   the page's {} editor fonts: {:.2} ms", fonts.len(), start.elapsed().as_secs_f64() * 1000.0);
        }
    }
}