//! Pictures of every screen of the real window, made without a window. The README's pictures come from here, and so do
//! the ones a change of the interface is judged by.
//!
//! ```text
//! cargo run -p pdfcraft-ui-egui --example shots -- <out folder> <folder of sample PDFs> [name…]
//!     [--size 1440x900] [--scale 1] [--theme light|dark|both] [--accent ocean] [--option key=value]
//! ```
//! With no name it makes them all; `--list` prints the names. A sample folder holds any PDFs; each scene names the one it
//! would like and takes the first there is otherwise.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use pdfcraft_ui_egui::PdfCraftApp;

/// A screen: its name, the sample it shows and what brings it up.
struct Scene {
    name: &'static str,
    file: Option<&'static str>,
    steps: fn(&mut Stage),
}

const fn scene(name: &'static str, file: &'static str, steps: fn(&mut Stage)) -> Scene {
    Scene { name, file: Some(file), steps }
}

const SCENES: &[Scene] = &[
    Scene { name: "start-empty", file: None, steps: |_| {} },
    scene("start", "word-calibri.pdf", |s| {
        s.recents();
        s.option("home", "on");
    }),
    scene("start-hover", "word-calibri.pdf", |s| {
        s.recents();
        s.option("home", "on");
        s.point_at("word-calibri.pdf, 3 pages · 244.9 KB");
    }),
    scene("start-pinned", "word-calibri.pdf", |s| {
        s.recents();
        s.pin();
        s.option("home", "on");
    }),
    scene("read", "word-georgia.pdf", |s| s.option("mode", "read")),
    scene("edit", "word-calibri.pdf", |s| s.option("mode", "edit")),
    scene("edit-paragraph", "word-calibri.pdf", |s| {
        s.option("mode", "edit");
        s.click_paragraph(1);
    }),
    scene("edit-georgia", "word-georgia.pdf", |s| {
        s.option("mode", "edit");
        s.click_paragraph(1);
        s.click("Make it exact");
    }),
    scene("edit-hover", "word-calibri.pdf", |s| {
        s.option("mode", "edit");
        s.point_at_paragraph(2);
    }),
    scene("edit-several", "word-calibri.pdf", |s| {
        s.option("mode", "edit");
        (0..3).for_each(|at| s.add_paragraph(at));
    }),
    scene("edit-question", "word-verdana.pdf", |s| {
        s.option("mode", "edit");
        s.click_paragraph(1);
        s.write(" \u{17e}");
        s.click_paragraph(0);
    }),
    scene("edit-added", "word-calibri.pdf", |s| s.command("edit.text")),
    scene("comment", "word-calibri.pdf", |s| {
        s.option("mode", "comment");
        s.option("panel", "comments");
    }),
    scene("comment-some", "word-calibri.pdf", |s| {
        s.option("mode", "comment");
        s.option("panel", "comments");
        s.comment("Can we say \u{201c}the north region\u{201d} here as well?");
        s.comment("Agreed, the numbers are final.");
    }),
    scene("pages", "word-calibri.pdf", |s| {
        s.command("page.duplicate");
        s.option("mode", "pages");
        s.command("page.organize");
    }),
    scene("forms", "word-calibri.pdf", |s| s.option("mode", "forms")),
    scene("protect", "word-calibri.pdf", |s| s.option("mode", "protect")),
    scene("palette", "word-calibri.pdf", |s| s.option("palette", "open")),
    scene("menu", "word-calibri.pdf", |s| {
        s.click("Main menu");
        s.click("File");
        s.click("Export");
    }),
    scene("more", "word-calibri.pdf", |s| {
        s.option("mode", "edit");
        s.click("More");
    }),
    scene("changes", "word-calibri.pdf", |s| {
        s.command("page.rotate");
        s.command("page.duplicate");
        s.click("Changes");
    }),
    scene("panel-pages", "word-calibri.pdf", |s| s.option("panel", "pages")),
    scene("panel-bookmarks", "word-calibri.pdf", |s| s.option("panel", "bookmarks")),
    scene("panel-attachments", "word-calibri.pdf", |s| s.option("panel", "attachments")),
    scene("dialog-print", "word-calibri.pdf", |s| s.command("print.dialog")),
    scene("dialog-protect", "word-calibri.pdf", |s| s.command("protect.password")),
    scene("dialog-watermark", "word-calibri.pdf", |s| s.command("edit.watermark")),
    scene("dialog-properties", "word-calibri.pdf", |s| s.command("file.properties")),
    scene("dialog-preferences", "word-calibri.pdf", |s| s.command("app.preferences")),
    scene("dialog-appearance", "word-calibri.pdf", |s| {
        s.command("app.preferences");
        s.click("Appearance");
    }),
    scene("dialog-documents", "word-calibri.pdf", |s| {
        s.command("app.preferences");
        s.click("Documents and view");
    }),
    scene("dialog-shortcuts", "word-calibri.pdf", |s| s.command("help.shortcuts")),
    scene("dialog-about", "word-calibri.pdf", |s| s.command("help.about")),
    scene("dialog-close", "word-calibri.pdf", |s| {
        s.command("page.rotate");
        s.command("file.close");
    }),
    scene("combine", "word-calibri.pdf", |s| s.command("page.combine")),
    scene("reduce", "word-calibri.pdf", |s| s.command("optimize.reduce")),
    scene("find", "word-calibri.pdf", |s| s.command("edit.find")),
    scene("replace", "word-calibri.pdf", |s| s.command("edit.replace")),
];

/// The window with a scene on it.
struct Stage {
    h: Harness<'static, PdfCraftApp>,
    samples: Vec<PathBuf>,
}

impl Stage {
    fn option(&mut self, key: &str, value: &str) {
        let ctx = self.h.ctx.clone();
        if let Err(e) = self.h.state_mut().set_option(&ctx, key, value) {
            eprintln!("  {key} {value}: {e}");
        }
        self.h.run_steps(4);
    }

    fn command(&mut self, id: &str) {
        let ctx = self.h.ctx.clone();
        self.h.state_mut().execute(&ctx, id);
        self.h.run_steps(4);
    }

    /// Presses the control called `name`, the last one of that name.
    fn click(&mut self, name: &str) {
        let found = self.h.query_all_by_label(name).last().map(|node| node.rect().center());
        match found {
            Some(at) => self.press(at),
            None => eprintln!("  nothing is called {name}"),
        }
    }

    fn press(&mut self, at: egui::Pos2) {
        self.press_with(at, egui::Modifiers::NONE);
    }

    fn press_with(&mut self, at: egui::Pos2, modifiers: egui::Modifiers) {
        self.h.event(egui::Event::ModifiersChanged(modifiers));
        self.h.hover_at(at);
        self.h.run_steps(2);
        for pressed in [true, false] {
            self.h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers });
            self.h.run_steps(1);
        }
        self.h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        self.h.run_steps(4);
    }

    /// Where long paragraph `at` of the page shown stands, in the engine's order.
    fn paragraph(&mut self, at: usize) -> Option<egui::Pos2> {
        settle(&mut self.h);
        let app = self.h.state();
        let (view, doc) = app.views.first().and_then(|view| Some((view, app.session.get(view.id)?)))?;
        let placed = view.session.placed.first()?;
        let page = doc.info.pages.get(placed.page)?;
        let blocks = doc.text_blocks(placed.page);
        let block = blocks.iter().filter(|block| block.text.split_whitespace().count() > 12).nth(at).or_else(|| blocks.first())?;
        let [x0, y0, x1, y1] = block.rect.map(|v| v as f32);
        let (scale, height) = (placed.scale as f32, page.height);
        Some(placed.rect.min + egui::vec2((x0 + (x1 - x0) * 0.4) * scale, (height - (y0 + (y1 - y0) * 0.5)) * scale))
    }

    fn click_paragraph(&mut self, at: usize) {
        if let Some(point) = self.paragraph(at) {
            self.press(point);
        }
    }

    /// Selects a paragraph together with the ones selected before.
    fn add_paragraph(&mut self, at: usize) {
        if let Some(point) = self.paragraph(at) {
            self.press_with(point, egui::Modifiers::SHIFT);
        }
    }

    fn point_at_paragraph(&mut self, at: usize) {
        if let Some(point) = self.paragraph(at) {
            self.h.hover_at(point);
            self.h.run_steps(12);
        }
    }

    /// Writes a comment in the panel's field.
    fn comment(&mut self, text: &str) {
        self.click("Add a comment");
        self.write(text);
        self.h.key_press(egui::Key::Enter);
        self.h.run_steps(6);
    }

    fn write(&mut self, text: &str) {
        self.h.event(egui::Event::Text(text.to_owned()));
        self.h.run_steps(6);
    }

    /// Rests the pointer on what is called `name`.
    fn point_at(&mut self, name: &str) {
        settle(&mut self.h);
        let found = self.h.query_all_by_label(name).last().map(|node| node.rect().center());
        match found {
            Some(at) => {
                self.h.hover_at(at);
                self.h.run_steps(12);
            }
            None => eprintln!("  nothing is called {name}"),
        }
    }

    /// Puts a tool and the folder of the samples on the start page.
    fn pin(&mut self) {
        let folder = self.samples.first().and_then(|path| path.parent()).and_then(|folder| std::fs::canonicalize(folder).ok());
        let app = self.h.state_mut();
        app.pin_tool("redact");
        if let Some(folder) = folder {
            app.pin_folder(&folder.to_string_lossy());
        }
    }

    /// Fills the list of recent files with the samples.
    fn recents(&mut self) {
        let files = self.samples.iter().take(8).filter_map(|path| {
            let bytes = std::fs::read(path).ok()?;
            let name = path.file_name()?.to_string_lossy().into_owned();
            Some(pdfcraft_ui_egui::RecentFile { name, path: path.to_string_lossy().into_owned(), pages: 3, size: bytes.len() })
        });
        self.h.state_mut().recent = files.collect();
    }
}

fn new_app() -> PdfCraftApp {
    use craft::host::{AppInfo, Host, Wake};
    use craft::platform::clipboard::{Clipboard, SystemClipboard};
    use craft::platform::open::FileIntake;
    use craft::platform::watch::FileWatch;
    let host = Host::builder(AppInfo { id: "pdfount", name: "PDFount", version: env!("CARGO_PKG_VERSION") }).build();
    let services = pdfcraft_ui_egui::AppServices::new(
        Wake::none(),
        Clipboard::new(SystemClipboard::new()),
        None,
        FileIntake::new(Wake::none()).0,
        FileWatch::new(Wake::none()).inline(),
    );
    PdfCraftApp::with_host(Arc::new(host), services)
}

/// Runs frames until every page and thumbnail in view is drawn and nothing moves.
fn settle(h: &mut Harness<'static, PdfCraftApp>) {
    let start = Instant::now();
    h.run_steps(8);
    while start.elapsed() < Duration::from_secs(20) {
        h.run_steps(4);
        std::thread::sleep(Duration::from_millis(12));
        if !h.state().render_pending() {
            h.run_steps(24);
            std::thread::sleep(Duration::from_millis(60));
            h.run_steps(24);
            if !h.state().render_pending() {
                return;
            }
        }
    }
    eprintln!("  still drawing after 20 seconds");
}

struct Shot {
    size: egui::Vec2,
    scale: f32,
    theme: &'static str,
    options: Vec<(String, String)>,
}

fn stage(shot: &Shot, file: Option<&Path>, samples: &[PathBuf]) -> Stage {
    use craft::window::policy::{self, Backend, Desktop, Runtime, TitleBarPref, WindowKind};
    let (theme, options) = (shot.theme, shot.options.clone());
    let open = file.and_then(|path| Some((path.file_name()?.to_string_lossy().into_owned(), std::fs::read(path).ok()?)));
    let h = Harness::builder().with_size(shot.size).with_pixels_per_point(shot.scale).with_step_dt(1.0 / 60.0).wgpu().build_eframe(move |cc| {
        // The window as Windows shows it: the app's own title bar with the window's buttons in it.
        let desktop = Desktop { kind: Default::default(), ssd: None, gtk_theme: None, icon_theme: None };
        let frame = policy::decide(policy::Os::Windows, Runtime::Native, Backend::X11, &desktop, WindowKind::Main, TitleBarPref::Integrated, None);
        let spec = craft::ui::InstallSpec::new(craft::host::target::ShellInfo::default(), Arc::new(craft::window::system::NoWindows)).frame(frame);
        let fonts = pdfcraft_ui_egui::fonts::ui_fonts(pdfcraft_ui_egui::i18n::Lang::EN);
        craft::ui::shell::embed::install(&cc.egui_ctx, spec, &fonts).expect("the runtime installs on a fresh context");
        pdfcraft_ui_egui::fonts::even_weight(&cc.egui_ctx);
        craft::ui::testing::windows::set_os(&cc.egui_ctx, craft::host::target::Os::Windows);
        let mut app = new_app();
        for (key, value) in [("language", "en"), ("theme", theme)] {
            app.set_option(&cc.egui_ctx, key, value).expect(key);
        }
        if let Some((name, bytes)) = open {
            // A path of its own, so no folder of this computer shows in a picture.
            app.open_bytes(&cc.egui_ctx, &name, Some(format!("C:\\Documents\\{name}")), bytes).expect("the sample opens");
        }
        for (key, value) in options {
            if let Err(e) = app.set_option(&cc.egui_ctx, &key, &value) {
                eprintln!("  {key} {value}: {e}");
            }
        }
        app
    });
    let mut stage = Stage { h, samples: samples.to_vec() };
    settle(&mut stage.h);
    stage
}

fn save(h: &mut Harness<'static, PdfCraftApp>, out: &Path) -> Result<(), String> {
    let image = h.render()?;
    let (w, height) = (image.width(), image.height());
    let picture =
        craft_image_codecs::Image::from_u8(w, height, craft_image_codecs::ChannelLayout::Rgba, image.into_raw()).map_err(|e| e.to_string())?;
    let png = craft_image_codecs::encode(&picture, craft_image_codecs::Format::Png, &craft_image_codecs::EncodeOptions::default())
        .map_err(|e| e.to_string())?;
    std::fs::write(out, png).map_err(|e| e.to_string())
}

fn main() -> Result<(), String> {
    let mut words = Vec::new();
    let mut shot = Shot { size: egui::vec2(1440.0, 900.0), scale: 1.0, theme: "light", options: Vec::new() };
    let mut themes: Vec<&'static str> = vec!["light"];
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--list" => {
                SCENES.iter().for_each(|scene| println!("{}", scene.name));
                return Ok(());
            }
            "--size" => {
                let size = value()?;
                let (w, h) = size.split_once('x').ok_or("--size takes 1440x900")?;
                shot.size = egui::vec2(w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?);
            }
            "--scale" => shot.scale = value()?.parse().map_err(|_| "bad scale")?,
            "--theme" => {
                themes = match value()?.as_str() {
                    "both" => vec!["light", "dark"],
                    "dark" => vec!["dark"],
                    _ => vec!["light"],
                }
            }
            "--accent" => shot.options.push(("accent".into(), value()?)),
            "--option" => {
                let pair = value()?;
                let (key, value) = pair.split_once('=').ok_or("--option takes key=value")?;
                shot.options.push((key.into(), value.into()));
            }
            _ => words.push(arg),
        }
    }
    let mut words = words.into_iter();
    let out = PathBuf::from(words.next().ok_or("say where the pictures go")?);
    let folder = PathBuf::from(words.next().ok_or("say where the sample PDFs are")?);
    let names: Vec<String> = words.collect();
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut samples: Vec<PathBuf> = std::fs::read_dir(&folder)
        .map_err(|e| format!("{}: {e}", folder.display()))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("pdf")))
        .collect();
    samples.sort();
    let narrow = if shot.size == egui::vec2(1440.0, 900.0) { String::new() } else { format!("-{}", shot.size.x) };
    for scene in SCENES.iter().filter(|scene| names.is_empty() || names.iter().any(|name| name == scene.name)) {
        let wanted = scene.file.and_then(|file| samples.iter().find(|path| path.ends_with(file)).or(samples.first())).cloned();
        for theme in &themes {
            let start = Instant::now();
            shot.theme = theme;
            let mut stage = stage(&shot, wanted.as_deref(), &samples);
            (scene.steps)(&mut stage);
            settle(&mut stage.h);
            let file = out.join(format!("{}{narrow}-{theme}.png", scene.name));
            save(&mut stage.h, &file)?;
            println!("{} ({:.1} s)", file.display(), start.elapsed().as_secs_f32());
        }
    }
    Ok(())
}
