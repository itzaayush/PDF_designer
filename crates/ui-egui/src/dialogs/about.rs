//! Help ▸ About: what PDFount is, which version runs, what it is built on and under which licences.

use craft::theme::TypeRole;
use craft::ui::buttons::Link;
use craft::ui::contract::{Bind, Gap, Outcome as _, Show as _, ShowContainer as _, clicked};
use craft::ui::dialog::{DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::display::{PictureSize, Shade, Text};
use craft::ui::list::ThumbSize;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::patterns::form_dialogs::FormDialog;
use craft::ui::sections::{DialogRole, FooterButton};
use egui::Ui;

use crate::PdfCraftApp;
use crate::kit::Brush;

/// What the About window's Copy link is called in [`AboutDialog::asked`]: no web address, so it is never opened.
const COPY: &str = "pdfount:copy-version-info";

/// Where PDFount comes from, in the words its licences ask for.
const ORIGIN: &str = "Based on PdfCraft by the ArtCraft team (MIT OR Apache-2.0). Not affiliated with or endorsed by them.";

/// What else is inside, with its licence.
const PARTS: &str = "Pages are drawn by hayro (Apache-2.0 OR MIT). The interface uses egui (MIT OR Apache-2.0), Lucide icons (ISC) and the typefaces Figtree, Bricolage Grotesque, Inter, JetBrains Mono and Dancing Script (SIL Open Font License). Every file and its licence is listed in ATTRIBUTION.md.";

/// The About window.
pub(crate) struct AboutDialog {
    id: DialogId,
    version: String,
    /// The links activated since the app last looked, by address.
    asked: Vec<&'static str>,
}

impl AboutDialog {
    fn new(version: String) -> Self {
        Self { id: dialog_id("about"), version, asked: Vec::new() }
    }
}

impl StackDialog for AboutDialog {
    type Result = ();

    fn id(&self) -> DialogId {
        self.id
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<()>> {
        let AboutDialog { version, asked, .. } = self;
        let mut nothing = ();
        let close = FooterButton::new(tl!("Close").to_string(), DialogRole::Cancel);
        let form = FormDialog::new(tl!("About PDFount").to_string(), Bind::bound(&mut nothing)).shaped(|d| d.roomy(true).buttons([close]));
        let out = form.show(ui, |ui, _, ()| {
            Row::new().gap(Gap::Section).show(ui, |ui, _| {
                crate::brand::mark(ui, PictureSize::Thumb(ThumbSize::Medium));
                Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
                    let brush = Brush::new(ui);
                    let font = brush.heading(28.0);
                    let ink = crate::look::color(brush.tokens().color.text.normal);
                    ui.add(egui::Label::new(egui::RichText::new("PDFount").font(font).color(ink)).selectable(false));
                    Text::new(crate::i18n::fmt(tl!("Version {version}"), &[("version", version)])).shade(Shade::Muted).show(ui);
                });
            });
            Text::new(tl!("Edit PDFs in their own fonts. Private, and on your computer only.").to_string()).role(TypeRole::BodyStrong).show(ui);
            Text::new(tl!(ORIGIN).to_string()).show(ui);
            Text::new(tl!(PARTS).to_string()).shade(Shade::Muted).show(ui);
            Row::new().gap(Gap::Section).wrap(true).show(ui, |ui, _| {
                for link in pdfcraft_engine::links::LINKS {
                    if clicked(Link::new(tl!(link.label).to_string()).show(ui).response()) {
                        asked.push(link.url);
                    }
                }
                if clicked(Link::new(tl!("Copy version info").to_string()).show(ui).response()) {
                    asked.push(COPY);
                }
            });
            true
        });
        out.closed.map(|_| DialogResult::Cancel)
    }
}

impl PdfCraftApp {
    /// Opens the About window (Help ▸ About, `help.about`).
    pub(crate) fn open_about(&mut self) {
        let version = pdfcraft_engine::build_info::version_reported(self.build_version.as_deref()).to_string();
        crate::dialogs::host::open(self, AboutDialog::new(version));
    }

    /// Opens the links the user activated in the About window, the way the `help.*` link commands do.
    pub(crate) fn about_pass(&mut self, _ctx: &egui::Context) {
        let asked = self.dialogs.get_mut::<AboutDialog>().map(|about| std::mem::take(&mut about.asked)).unwrap_or_default();
        for link in asked {
            if link == COPY { self.copy_about_text() } else { self.open_url(link) }
        }
    }

    /// Puts the version, build, machine and renderer on the clipboard and says so.
    fn copy_about_text(&mut self) {
        let text = pdfcraft_engine::build_info::about_text_here(
            self.build_version.as_deref(),
            self.build_commit.as_deref(),
            self.build_date.as_deref(),
            self.renderer.as_deref(),
        );
        self.cancel_text_copies();
        if self.put_text(&text) {
            self.notify_tr("Copied the version info");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use craft::host::queue::{JobQueue, Priority, QueueOptions};
    use craft::host::{ManualJobs, Wake};
    use craft::platform::clipboard::{Clipboard, EventClipboard};

    use super::PdfCraftApp;

    #[test]
    fn about_copy_keeps_the_report_when_an_older_document_copy_finishes() {
        for finished in [false, true] {
            let recorded = Arc::new(Mutex::new(Vec::new()));
            let writes = recorded.clone();
            let mut app = PdfCraftApp::for_unit_tests();
            app.clipboard = Clipboard::new(EventClipboard::new(
                || 0,
                move |flavors| {
                    writes.lock().unwrap().push(flavors[0].data.clone());
                    Ok(0)
                },
            ));
            app.create_blank();
            app.text_copies = JobQueue::new(Arc::new(ManualJobs::new()), Wake::none(), QueueOptions::default());
            let id = app.views[0].id;
            app.text_copies.submit(id, Priority::BACKGROUND, |_| crate::state::CopyStep::Done("Older document text".into()));
            if finished {
                assert!(app.text_copies.finish(std::time::Duration::from_secs(1)));
            }
            app.copy_about_text();
            assert!(app.text_copies.finish(std::time::Duration::from_secs(1)));
            app.drain_text_copies(&egui::Context::default());
            let writes = recorded.lock().unwrap();
            assert_eq!(writes.len(), 1);
            assert!(std::str::from_utf8(&writes[0]).unwrap().starts_with("PDFount "));
        }
    }
}
