//! How long the window takes to draw a frame, without a window: scrolling, zooming and typing in a long document, and
//! whether a window at rest asks for frames at all.
//!
//! ```text
//! cargo run --profile perf -p pdfcraft-ui-egui --example frames -- [--pages 200]
//! ```
//! Each line gives the middle, the 95th percentile and the longest frame in milliseconds: laying the window out and
//! turning its shapes into triangles, which is all the work the interface thread does before the graphics card.

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use pdfcraft_ui_egui::PdfCraftApp;

const SIZE: egui::Vec2 = egui::vec2(1440.0, 900.0);

/// `n` pages of ordinary text with a heading, two paragraphs of a size to edit, and a comment each.
fn document(n: usize) -> Vec<u8> {
    let mut objs: Vec<String> = vec!["<< /Type /Catalog /Pages 2 0 R >>".into()];
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + 3 * i)).collect();
    objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} /MediaBox [0 0 612 792] >>", kids.join(" ")));
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    for i in 0..n {
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> /Annots [{} 0 R] >>",
            5 + 3 * i,
            6 + 3 * i
        ));
        let mut body = format!("BT /F1 20 Tf 72 700 Td (Chapter {}) Tj ET\n", i + 1);
        for line in 0..34 {
            let gap = if line >= 17 { 24 } else { 0 };
            let y = 660 - line * 15 - gap;
            body.push_str(&format!("BT /F1 11 Tf 72 {y} Td (Line {line} of page {} holds a few plain words to lay out and to read.) Tj ET\n", i + 1));
        }
        objs.push(format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len()));
        objs.push("<< /Type /Annot /Subtype /Square /Rect [480 700 540 730] /C [0 0.5 0.45] /T (Ada) /Contents (Check) >>".into());
    }
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

fn new_app() -> PdfCraftApp {
    use craft::host::{AppInfo, Host, Wake};
    use craft::platform::clipboard::{Clipboard, SystemClipboard};
    use craft::platform::open::FileIntake;
    use craft::platform::watch::FileWatch;
    let host = Host::builder(AppInfo { id: "pdfount", name: "PDFount", version: "0" }).build();
    let services = pdfcraft_ui_egui::AppServices::new(
        Wake::none(),
        Clipboard::new(SystemClipboard::new()),
        None,
        None,
        FileIntake::new(Wake::none()).0,
        FileWatch::new(Wake::none()).inline(),
    );
    PdfCraftApp::with_host(Arc::new(host), services)
}

fn open(bytes: Vec<u8>, options: &[(&str, &str)]) -> Harness<'static, PdfCraftApp> {
    let options: Vec<(String, String)> = options.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect();
    let mut h = Harness::builder().with_size(SIZE).with_step_dt(1.0 / 60.0).build_eframe(move |cc| {
        let spec = craft::ui::InstallSpec::new(craft::host::target::ShellInfo::default(), Arc::new(craft::window::system::NoWindows));
        let fonts = pdfcraft_ui_egui::fonts::ui_fonts(pdfcraft_ui_egui::i18n::Lang::EN);
        craft::ui::shell::embed::install(&cc.egui_ctx, spec, &fonts).expect("the runtime installs on a fresh context");
        let mut app = new_app();
        for (key, value) in [("language", "en"), ("theme", "light"), ("form-reminder", "off")] {
            app.set_option(&cc.egui_ctx, key, value).expect(key);
        }
        app.open_bytes(&cc.egui_ctx, "report.pdf", None, bytes).expect("the document opens");
        for (key, value) in &options {
            app.set_option(&cc.egui_ctx, key, value).expect(key);
        }
        app
    });
    settle(&mut h);
    h
}

/// Runs frames until every page and thumbnail in view is drawn.
fn settle(h: &mut Harness<'static, PdfCraftApp>) {
    let start = Instant::now();
    h.run_steps(6);
    while start.elapsed() < Duration::from_secs(30) {
        h.run_steps(3);
        if !h.state().render_pending() {
            h.run_steps(6);
            if !h.state().render_pending() {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The times of `count` frames, `each` run before every one.
fn frames(h: &mut Harness<'static, PdfCraftApp>, count: usize, mut each: impl FnMut(&mut Harness<'static, PdfCraftApp>, usize)) -> Vec<f64> {
    let mut times = Vec::with_capacity(count);
    for frame in 0..count {
        each(h, frame);
        let start = Instant::now();
        h.step();
        let output = h.output();
        let triangles = h.ctx.tessellate(output.shapes.clone(), output.pixels_per_point);
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        drop(triangles);
        // The display's own pace, so page pictures arrive between frames as they do in a real window.
        if let Some(rest) = Duration::from_micros(16_600).checked_sub(start.elapsed()) {
            std::thread::sleep(rest);
        }
    }
    times
}

fn report(what: &str, mut times: Vec<f64>) {
    times.sort_by(f64::total_cmp);
    let at = |share: f64| times[((times.len() - 1) as f64 * share).round() as usize];
    let slow = times.iter().filter(|time| **time > 16.6).count();
    println!("{what:<34} middle {:>6.2}  95% {:>6.2}  longest {:>7.2}  over 16.6 ms: {slow}/{}", at(0.5), at(0.95), at(1.0), times.len());
}

fn wheel(h: &mut Harness<'static, PdfCraftApp>, lines: f32) {
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, lines),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Unknown,
    });
}

/// A point on the first page shown, in PDF points from its top left corner.
fn on_page(h: &Harness<'static, PdfCraftApp>, x: f32, y: f32) -> egui::Pos2 {
    let placed = &h.state().views[0].session.placed[0];
    placed.rect.min + egui::vec2(x, y) * placed.scale as f32
}

fn click(h: &mut Harness<'static, PdfCraftApp>, at: egui::Pos2) {
    h.hover_at(at);
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        h.run_steps(1);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pages = args.iter().position(|a| a == "--pages").and_then(|at| args.get(at + 1)).and_then(|v| v.parse().ok()).unwrap_or(200);
    let bytes = document(pages);
    println!("{pages} pages, {} x {}", SIZE.x, SIZE.y);

    let mut h = open(bytes.clone(), &[]);
    let middle = h.state().views[0].viewport_rect().center();
    h.hover_at(middle);
    h.run_steps(30);

    // At rest: how many of the frames of two seconds asked for another one at once.
    let mut asked = 0;
    for _ in 0..120 {
        h.step();
        let delay = h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        asked += usize::from(delay < Duration::from_millis(500));
    }
    println!("{:<34} {asked} of 120 frames asked for another", "at rest");
    report("at rest, drawn anyway", frames(&mut h, 120, |_, _| {}));

    report(
        "scrolling",
        frames(&mut h, 300, |h, frame| {
            if frame % 3 == 0 {
                wheel(h, -2.0);
            }
        }),
    );
    settle(&mut h);
    report("moving the pointer over the window", {
        let area = egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE).shrink(8.0);
        frames(&mut h, 240, |h, frame| {
            let t = frame as f32 / 240.0;
            let at = area.min + egui::vec2(area.width() * t, area.height() * (0.5 - 0.5 * (t * 25.0).cos()));
            h.hover_at(at);
        })
    });
    h.hover_at(middle);
    h.run_steps(20);
    report(
        "zooming",
        frames(&mut h, 160, |h, frame| {
            let factor = if (frame / 40) % 2 == 0 { 1.02 } else { 1.0 / 1.02 };
            h.event(egui::Event::Zoom(factor));
        }),
    );
    drop(h);

    let mut h = open(bytes, &[("mode", "edit")]);
    h.run_steps(20);
    let line = on_page(&h, 160.0, 792.0 - 660.0 + 15.0);
    click(&mut h, line);
    settle(&mut h);
    if h.state().views[0].session.line_editor.is_none() {
        println!("typing: no paragraph opened");
        return;
    }
    report(
        "typing in a paragraph",
        frames(&mut h, 240, |h, frame| {
            if frame % 4 == 0 {
                let letter = char::from(b'a' + (frame / 4 % 26) as u8);
                h.event(egui::Event::Text(if frame % 24 == 0 { " ".into() } else { letter.to_string() }));
            }
        }),
    );
}
