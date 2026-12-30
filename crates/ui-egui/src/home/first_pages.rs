//! The pictures on the cards of recent files: the top of each file's first page, read and drawn in the background.

use std::collections::HashMap;
use std::path::PathBuf;

use craft::ui::primitives::textures::{Revision, ThumbRender, ThumbRequest, ThumbSource, ThumbnailOptions, Thumbnails};
use craft::ui::shell::ThumbKey;

/// The shape of a picture, wide to high: as wide as the page, and only its top, where a page says what it is.
pub(super) const SHAPE: (u16, u16) = (4, 3);

/// The pictures drawn so far.
pub(super) fn store(ctx: &egui::Context) -> Thumbnails<ThumbKey> {
    Thumbnails::in_context(ctx, "start-first-pages", ThumbnailOptions::new())
}

/// Where the pictures come from: each file by its size and pages, so that a file that changed gets a new one.
pub(super) struct FirstPages(HashMap<PathBuf, (usize, usize)>);

impl FirstPages {
    pub(super) fn of(recent: &[crate::RecentFile]) -> Self {
        Self(recent.iter().map(|file| (PathBuf::from(&file.path), (file.size, file.pages))).collect())
    }
}

impl ThumbSource<ThumbKey> for FirstPages {
    fn revision(&self, key: &ThumbKey, _: &ThumbRequest) -> Revision {
        let known = match key {
            ThumbKey::Recent(path) => self.0.get(path),
            _ => None,
        };
        Revision::of(&known)
    }

    fn render(&self, key: &ThumbKey, request: &ThumbRequest) -> ThumbRender {
        match key {
            #[cfg(not(target_arch = "wasm32"))]
            ThumbKey::Recent(path) => {
                let (path, side) = (path.clone(), request.side);
                ThumbRender::Later(Box::new(move |cancel| Ok(file::top_of_first_page(&path, side, cancel))))
            }
            _ => {
                let _ = request;
                ThumbRender::Blank
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod file {
    use std::fs::Metadata;
    use std::path::Path;
    use std::sync::Arc;

    use craft::host::queue::Cancel;
    use craft::ui::primitives::textures::LoadedPicture;
    use egui::ColorImage;

    use super::SHAPE;

    /// A larger file is not read for a small picture.
    const LARGEST: u64 = 64 << 20;

    /// The top of the first page of `path`, `side` pixels wide. A file that is gone, locked or damaged has none: its
    /// card shows the sign of a file, and opening it says what is wrong.
    pub(super) fn top_of_first_page(path: &Path, side: u32, cancel: &Cancel) -> LoadedPicture {
        draw(path, side, cancel).map_or(LoadedPicture::Blank, LoadedPicture::Image)
    }

    fn draw(path: &Path, side: u32, cancel: &Cancel) -> Option<ColorImage> {
        let about = std::fs::metadata(path).ok()?;
        if !about.is_file() || about.len() > LARGEST || only_online(&about) {
            return None;
        }
        let bytes = Arc::new(std::fs::read(path).ok()?);
        let info = pdfcraft_render::inspect(bytes.clone(), None).ok()?;
        let page = info.pages.first()?;
        let scale = side as f32 / page.width;
        if cancel.is_cancelled() || !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        match crate::workflows::combine_grid::first_page(bytes, scale, cancel).ok()? {
            LoadedPicture::Image(image) => Some(top(image)),
            _ => None,
        }
    }

    /// The top of `image` in the shape of a picture; all of one that is wider than that.
    fn top(mut image: ColorImage) -> ColorImage {
        let [width, height] = image.size;
        let rows = (width * usize::from(SHAPE.1) / usize::from(SHAPE.0)).clamp(1, height.max(1));
        image.pixels.truncate(width * rows);
        image.size = [width, rows.min(height)];
        image
    }

    /// Whether only the name of the file is on this computer: reading it would fetch it from the network.
    #[cfg(windows)]
    fn only_online(about: &Metadata) -> bool {
        use std::os::windows::fs::MetadataExt as _;
        const OFFLINE: u32 = 0x1000;
        const RECALL_ON_OPEN: u32 = 0x0004_0000;
        const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
        about.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
    }

    #[cfg(target_os = "macos")]
    fn only_online(about: &Metadata) -> bool {
        use std::os::macos::fs::MetadataExt as _;
        const DATALESS: u32 = 0x4000_0000;
        about.st_flags() & DATALESS != 0
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    fn only_online(_: &Metadata) -> bool {
        false
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_picture_is_the_top_of_the_page() {
            let mut page = ColorImage::filled([8, 12], egui::Color32::WHITE);
            page.pixels[0] = egui::Color32::BLACK;
            let cut = top(page);
            assert_eq!((cut.size, cut.pixels.len(), cut.pixels[0]), ([8, 6], 48, egui::Color32::BLACK));
            let slide = top(ColorImage::filled([16, 9], egui::Color32::WHITE));
            assert_eq!((slide.size, slide.pixels.len()), ([16, 9], 144));
        }
    }
}
