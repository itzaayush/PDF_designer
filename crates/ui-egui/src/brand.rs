//! PDFount's own mark: a page with a folded corner, a letter and the caret that edits it.

use craft::ui::contract::Show as _;
use craft::ui::display::{Picture, PictureSize};

pub(crate) const MARK: &[u8] = include_bytes!("../../../assets/app-icon/pdfount.svg");

/// The app's mark at `size`.
pub(crate) fn mark(ui: &mut egui::Ui, size: PictureSize) {
    let _ = Picture::svg("PDFount".to_string(), MARK).extent(size).show(ui);
}
