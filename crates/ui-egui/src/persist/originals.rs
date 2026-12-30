//! The first version of every file the app saves over, for File ▸ Restore original.
//!
//! Before a save replaces a PDF, the file on the disk is kept in the app's data folder, once: later saves leave that
//! first version as it is. A file another program has written since starts over. Nothing is kept of a document whose
//! content was taken out (redaction, sanitizing) or whose password changed, and what was kept of it is deleted, so
//! the app never holds what the user meant to be gone.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use pdfcraft_engine::DocId;
use serde::{Deserialize, Serialize};

use crate::PdfCraftApp;

/// A larger file is not kept.
const LARGEST: usize = 512 << 20;

/// What the app knows of a file it keeps the first version of.
#[derive(Clone, Serialize, Deserialize)]
struct Note {
    path: PathBuf,
    /// The digests of the kept version, of the file the last save replaced and of what it wrote. The file on the disk
    /// is one of them, unless another program wrote it.
    first: String,
    before: String,
    last: String,
}

/// The folder of kept files: for each a copy and its [`Note`].
#[derive(Clone, Debug)]
pub(crate) struct Originals {
    dir: PathBuf,
    /// What all copies may take together; those saved over longest ago go first.
    most: u64,
    /// How long a copy is kept after the file was last saved.
    kept_for: Duration,
}

impl Originals {
    pub(crate) fn in_folder(dir: PathBuf) -> Self {
        Self { dir, most: 2 << 30, kept_for: Duration::from_secs(90 * 24 * 60 * 60) }
    }

    /// `path`, now `old`, is about to become `new`: keeps `old`, unless an earlier version of the same file is kept.
    pub(crate) fn keep(&self, path: &Path, old: &[u8], new: &[u8]) -> io::Result<()> {
        let (before, last) = (digest(old), digest(new));
        let first = match self.note(path) {
            Some(note) if note.knows(&before) => note.first,
            _ if old.len() > LARGEST => return self.forget(path),
            _ => {
                create_private(&self.dir)?;
                write(&self.copy_of(path), old)?;
                before.clone()
            }
        };
        let note = Note { path: path.to_path_buf(), first, before, last };
        write(&self.note_of(path), &serde_json::to_vec(&note)?)?;
        self.make_room(path)
    }

    /// The first version of `path`, now `now`; `None` when that is the file itself, or none is kept of it.
    pub(crate) fn find(&self, path: &Path, now: &[u8]) -> Option<Vec<u8>> {
        let note = self.note(path)?;
        let now = digest(now);
        if now == note.first || !note.knows(&now) {
            return None;
        }
        std::fs::read(self.copy_of(path)).ok().filter(|copy| digest(copy) == note.first)
    }

    /// Deletes what is kept of `path`.
    pub(crate) fn forget(&self, path: &Path) -> io::Result<()> {
        // The copy first: a copy without its note would never be found again.
        remove(&self.copy_of(path))?;
        remove(&self.note_of(path))
    }

    fn note(&self, path: &Path) -> Option<Note> {
        serde_json::from_slice(&std::fs::read(self.note_of(path)).ok()?).ok()
    }

    fn note_of(&self, path: &Path) -> PathBuf {
        self.named(path, "json")
    }

    fn copy_of(&self, path: &Path) -> PathBuf {
        self.named(path, "pdf")
    }

    fn named(&self, path: &Path, extension: &str) -> PathBuf {
        let whole = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        self.dir.join(digest(whole.to_string_lossy().as_bytes())).with_extension(extension)
    }

    /// Deletes the copies kept too long, and those saved over longest ago while all of them take too much. The one of
    /// `path`, just saved, stays.
    fn make_room(&self, path: &Path) -> io::Result<()> {
        let mut notes: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(&self.dir)?
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
            .collect();
        notes.sort_by(|a, b| b.cmp(a));
        let (saved, mut taken) = (self.note_of(path), 0);
        for (when, note) in notes {
            let copy = note.with_extension("pdf");
            taken += std::fs::metadata(&copy).map_or(0, |m| m.len());
            let old = when.elapsed().is_ok_and(|age| age > self.kept_for);
            if note != saved && (old || taken > self.most) {
                remove(&copy)?;
                remove(&note)?;
            }
        }
        Ok(())
    }
}

impl Note {
    /// Whether the file with this digest is one the app kept or wrote.
    fn knows(&self, digest: &str) -> bool {
        [&self.first, &self.before, &self.last].iter().any(|known| *known == digest)
    }
}

fn digest(bytes: &[u8]) -> String {
    pdfcraft_engine::sign::keys::DigestAlg::Sha256.digest(&[bytes]).iter().map(|b| format!("{b:02x}")).collect()
}

fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    craft::atomic::atomic_write(path, bytes)
}

fn remove(path: &Path) -> io::Result<()> {
    std::fs::remove_file(path).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
}

/// Creates a folder only this user can read.
fn create_private(dir: &Path) -> io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}

impl PdfCraftApp {
    /// A save of document `id` is about to write `new` to `dest`: when that is the document's own file, its first
    /// version is kept.
    pub(crate) fn keep_original(&self, id: DocId, dest: &Path, new: &[u8]) {
        let (Some(originals), Some(doc)) = (&self.originals, self.session.get(id)) else { return };
        if !doc.path.as_deref().is_some_and(|own| Path::new(own) == dest) {
            return;
        }
        let kept = if self.takes_out(id) { originals.forget(dest) } else { originals.keep(dest, &doc.file_bytes(), new) };
        if let Err(e) = kept {
            log::warn!("couldn't keep the first version of {}: {e}", dest.display());
        }
    }

    /// Whether saving document `id` takes something out of its file for good, or changes who can open it.
    fn takes_out(&self, id: DocId) -> bool {
        self.taken_out.contains(&id) || self.session.get(id).is_some_and(|d| d.protection_changed() || !d.redaction_lineage().is_empty())
    }

    /// Whether the active document has an earlier version to go back to. Menus ask every frame, so the answer is kept
    /// until the document's file is another one.
    pub(crate) fn can_restore_original(&self) -> bool {
        let Some(doc) = self.active_ids().and_then(|(_, id)| self.session.get(id)) else { return false };
        if self.takes_out(doc.id) {
            return false;
        }
        let file = (doc.id, Arc::as_ptr(&doc.file_bytes()) as usize);
        match self.original_known.get() {
            Some((known, found)) if known == file => found,
            _ => {
                let found = self.original_of(doc.id).is_some();
                self.original_known.set(Some((file, found)));
                found
            }
        }
    }

    fn original_of(&self, id: DocId) -> Option<Vec<u8>> {
        let doc = self.session.get(id)?;
        self.originals.as_ref()?.find(Path::new(doc.path.as_deref()?), &doc.file_bytes())
    }

    /// File ▸ Restore original: the file as it was before the app first saved over it comes back, as a step that can
    /// be undone. The disk keeps the saved version until the next save.
    pub(crate) fn restore_original(&mut self, ctx: &egui::Context) {
        let Some((_, id)) = self.active_ids() else { return };
        let Some(original) = self.original_of(id) else {
            self.notify_tr("There is no earlier version of this document to go back to");
            return;
        };
        match self.session.restore(id, Arc::new(original)) {
            Ok(()) => {
                self.drop_typing(id);
                self.placed_signatures.remove(&id);
                if let Some(doc) = self.session.get(id) {
                    for view in self.views.iter_mut().filter(|v| v.id == id) {
                        view.document_replaced(ctx, &doc.info);
                    }
                }
                self.notify_tr("The original is back. Save to keep it, or undo to return to your version.");
            }
            Err(e) => self.notify_fmt("Couldn't bring the original back: {e}", &[("e", &e.to_string())]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SaveTarget;
    use crate::persist::recovery::idle_tests::{TestDir, app_in};
    use pdfcraft_engine::Edit;

    const FILE: &str = "C:/papers/report.pdf";

    fn originals(dir: &TestDir) -> Originals {
        Originals::in_folder(dir.path().join("Originals"))
    }

    fn files_in(originals: &Originals) -> usize {
        std::fs::read_dir(&originals.dir).map_or(0, |files| files.count())
    }

    #[test]
    fn the_first_version_stays_through_later_saves() {
        let dir = TestDir::new();
        let (kept, file) = (originals(&dir), Path::new(FILE));
        assert_eq!(kept.find(file, b"one"), None);
        kept.keep(file, b"one", b"two").unwrap();
        kept.keep(file, b"two", b"three").unwrap();
        assert_eq!(kept.find(file, b"three").as_deref(), Some(b"one".as_slice()));
        // A save that did not get as far as the disk leaves the file before it.
        assert_eq!(kept.find(file, b"two").as_deref(), Some(b"one".as_slice()));
        kept.keep(file, b"three", b"one").unwrap();
        assert_eq!(kept.find(file, b"one"), None, "it is the first version already");
        kept.forget(file).unwrap();
        assert_eq!((kept.find(file, b"three"), files_in(&kept)), (None, 0));
    }

    #[test]
    fn a_file_another_program_wrote_starts_over() {
        let dir = TestDir::new();
        let (kept, file) = (originals(&dir), Path::new(FILE));
        kept.keep(file, b"one", b"two").unwrap();
        assert_eq!(kept.find(file, b"new export"), None);
        kept.keep(file, b"new export", b"edited").unwrap();
        assert_eq!(kept.find(file, b"edited").as_deref(), Some(b"new export".as_slice()));
    }

    #[test]
    fn a_damaged_copy_is_not_offered() {
        let dir = TestDir::new();
        let (kept, file) = (originals(&dir), Path::new(FILE));
        kept.keep(file, b"one", b"two").unwrap();
        let copy = std::fs::read_dir(&kept.dir).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "pdf"));
        std::fs::write(copy.expect("a copy is kept"), b"half of i").unwrap();
        assert_eq!(kept.find(file, b"two"), None);
    }

    #[test]
    fn what_was_saved_longest_ago_makes_room() {
        let dir = TestDir::new();
        let mut kept = originals(&dir);
        kept.most = 10;
        let [first, second] = ["a.pdf", "b.pdf"].map(Path::new);
        kept.keep(first, b"123456", b"x").unwrap();
        std::thread::sleep(Duration::from_millis(30));
        kept.keep(second, b"789012", b"y").unwrap();
        assert_eq!(kept.find(first, b"x"), None);
        assert_eq!(kept.find(second, b"y").as_deref(), Some(b"789012".as_slice()));
        std::thread::sleep(Duration::from_millis(30));
        kept.kept_for = Duration::from_millis(10);
        kept.keep(first, b"123", b"z").unwrap();
        assert_eq!(kept.find(second, b"y"), None, "kept too long");
        assert!(kept.find(first, b"z").is_some(), "the file just saved stays");
    }

    /// An app that keeps originals, with one two-page document open as `report.pdf`.
    fn app_with_report(dir: &TestDir) -> (PdfCraftApp, std::sync::Arc<craft::host::ScriptedFiles>, PathBuf, Vec<u8>) {
        let (mut app, files, _) = app_in(Some(&dir.path().join("recovery")));
        let bytes = app.session.create_blank(200.0, 300.0, 2).unwrap().to_vec();
        let path = dir.path().join("report.pdf");
        std::fs::write(&path, &bytes).unwrap();
        app.open_bytes(&egui::Context::default(), "report.pdf", Some(path.to_string_lossy().into_owned()), bytes.clone()).unwrap();
        (app, files, path, bytes)
    }

    fn delete_a_page(app: &mut PdfCraftApp) {
        assert!(app.apply_edit(&egui::Context::default(), Edit::DeletePages { pages: vec![0] }));
    }

    #[test]
    fn a_saved_document_goes_back_to_its_first_version() {
        let dir = TestDir::new();
        let ctx = egui::Context::default();
        let (mut app, files, path, first) = app_with_report(&dir);
        assert!(!app.can_restore_original(), "nothing was saved over yet");
        delete_a_page(&mut app);
        assert!(app.save_active(&ctx, SaveTarget::InPlace));
        assert!(app.can_restore_original());

        assert!(app.execute(&ctx, "file.restore_original"));
        let doc = app.session.get(app.views[0].id).unwrap();
        assert_eq!((doc.info.pages.len(), doc.dirty), (2, true));
        assert_ne!(files.file(&path).unwrap(), first, "the disk keeps the saved version until the next save");
        assert!(app.save_active(&ctx, SaveTarget::InPlace));
        assert_eq!(files.file(&path).unwrap(), first, "byte for byte");
        assert!(!app.can_restore_original(), "this is the first version");
    }

    #[test]
    fn nothing_is_kept_of_what_was_taken_out() {
        let ctx = egui::Context::default();
        let edits: [fn() -> Edit; 2] = [
            || Edit::RemoveHidden { which: vec![pdfcraft_engine::Hidden::Metadata] },
            || Edit::Protect(pdfcraft_engine::Protection { open_password: Some("secret".into()), ..Default::default() }),
        ];
        for edit in edits {
            let dir = TestDir::new();
            let (mut app, ..) = app_with_report(&dir);
            delete_a_page(&mut app);
            assert!(app.save_active(&ctx, SaveTarget::InPlace));
            assert!(app.can_restore_original());
            assert!(app.apply_edit(&ctx, edit()));
            if matches!(edit(), Edit::RemoveHidden { .. }) {
                app.renew_recovery(app.views[0].id);
            }
            assert!(app.save_active(&ctx, SaveTarget::InPlace));
            assert!(!app.can_restore_original());
            assert_eq!(files_in(&originals(&dir)), 0);
        }
    }
}
