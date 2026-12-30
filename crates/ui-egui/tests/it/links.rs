//! The app's web links, and what About says.

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use pdfcraft_ui_egui::PdfCraftApp;

use crate::support::AppHarness as _;

fn harness(setup: impl FnOnce(&mut PdfCraftApp) + 'static) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            setup(&mut app);
            app
        }
    });
    h.run_steps(4);
    h
}

/// The app never looks for a newer version itself: the command hands the download page to the browser.
#[test]
fn check_for_updates_opens_the_download_page() {
    let mut h = harness(|_| {});
    assert!(h.execute("help.check_updates"));
    h.step();
    let opened: Vec<_> = h.output().platform_output.commands.iter().map(|command| format!("{command:?}")).collect();
    assert!(matches!(&opened[..], [only] if only.contains("https://github.com/itzaayush/PDF_designer/releases")), "{opened:?}");
}

/// Runs frames until the node labelled `label` exists and has stopped moving, then returns it. A modal is centred on
/// its own size, so for a few frames after it opens everything in it moves, and a fixed number of frames is a guess at
/// how long that takes.
fn settled<'a>(h: &'a mut Harness<'static, PdfCraftApp>, label: &'a str) -> egui_kittest::Node<'a> {
    let mut last = None;
    for _ in 0..60 {
        h.run_steps(1);
        let now = h.query_all_by_label(label).next().map(|n| n.rect());
        if now.is_some() && now == last {
            return h.query_all_by_label(label).next().expect("the node was just found");
        }
        last = now;
    }
    panic!("{label:?} never appeared or never stopped moving");
}

/// About names the app, its version and the project it is based on, which that project's licences ask for.
#[test]
fn about_names_the_version_and_the_project_the_app_is_based_on() {
    let mut h = harness(|app| {
        app.build_version = Some(NIGHTLY.to_owned());
        app.set_option(&egui::Context::default(), "dialog", "about").unwrap();
    });
    settled(&mut h, "Copy version info");
    assert!(h.query_by_label_contains(NIGHTLY).is_some());
    let origin = h.get_by_label_contains("Based on PdfCraft by the ArtCraft team");
    let said = origin.accesskit_node().label().or_else(|| origin.accesskit_node().value()).unwrap_or_default();
    assert!(said.contains("MIT OR Apache-2.0") && said.contains("Not affiliated with or endorsed by them"), "{said}");
}

#[test]
fn embedded_mode_hides_the_web_links() {
    let h = harness(|app| {
        app.embedded = true;
    });
    assert!(h.query_by_label("PDFount on GitHub").is_none());
}

#[test]
fn set_option_embedded_configures_flag() {
    let mut app = crate::control::new_app();
    let ctx = egui::Context::default();
    assert!(!app.embedded);
    app.set_option(&ctx, "embedded", "true").unwrap();
    assert!(app.embedded);
    app.set_option(&ctx, "embedded", "off").unwrap();
    assert!(!app.embedded);
    app.set_option(&ctx, "embedded", "1").unwrap();
    assert!(app.embedded);
    app.set_option(&ctx, "embedded", "0").unwrap();
    assert!(!app.embedded);
    app.set_option(&ctx, "embedded", "on").unwrap();
    assert!(app.embedded);
    app.set_option(&ctx, "embedded", "false").unwrap();
    assert!(!app.embedded);
    for value in ["yes", ""] {
        assert!(app.set_option(&ctx, "embedded", value).is_err());
        assert!(!app.embedded, "a refused value leaves the flag unchanged");
    }
}

/// The About window's Copy button puts the version, machine and renderer on the clipboard.
#[test]
fn about_copy_button_puts_the_version_info_on_the_clipboard() {
    let clipboard = crate::support::RecordingClipboard::default();
    let keep = clipboard.clone();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::app_with_clipboard(clipboard);
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.set_option(&egui::Context::default(), "dialog", "about").unwrap();
        app.build_commit = Some("c8cf30aa1b2c3d4e5f60".to_owned());
        app.build_date = Some("2026-12-02".to_owned());
        app.build_version = Some(NIGHTLY.to_owned());
        app.renderer = Some("GPU, Test Adapter (Metal, IntegratedGpu)".to_owned());
        app
    });
    assert_eq!(keep.copied(), None);
    settled(&mut h, "Copy version info").click();
    h.run_steps(4);
    let text = keep.copied().expect("Copy wrote to the clipboard");
    let machine = format!("OS: {} {}", std::env::consts::OS, std::env::consts::ARCH);
    let mut from = 0;
    for part in ["PDFount ", NIGHTLY, "c8cf30aa", "built 2026-12-02", machine.as_str(), "GPU, Test Adapter (Metal, IntegratedGpu)"] {
        let at = text[from..].find(part).unwrap_or_else(|| panic!("{part:?} missing or out of order in {text}"));
        from += at + part.len();
    }
    assert!(text.contains(&format!("\n{machine}\n")), "{text}");
    assert!(text.ends_with("Renderer: GPU, Test Adapter (Metal, IntegratedGpu)"), "{text}");
    assert!(!text.contains("c8cf30aa1"), "only 8 characters of the commit: {text}");
    assert!(text.starts_with(&format!("PDFount {NIGHTLY} ")), "the app's own version, not the release's: {text}");
}

/// A nightly's version string, which differs from the release version in `Cargo.toml`.
const NIGHTLY: &str = "0.22.0-nightly.20261129.17.1.gabcdef012345";
