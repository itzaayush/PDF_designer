//! The fonts installed on this computer, for completing the ones a document names.
//!
//! A PDF usually embeds only the glyphs its text used. When the very font it names is installed
//! here, that font's complete program draws the letters the document lacks, and an edit keeps the
//! document's typeface.
//!
//! Only the same font counts: the PostScript name the PDF gives, or its family and style
//! (`Arial,Bold`, `TimesNewRoman`), with the letter widths the document has ([`same_font`]). Only a
//! face whose own embedding setting (OS/2 `fsType`) allows editable embedding is used, whatever
//! licence it declares: the document gets the glyphs in use, and the setting is the font maker's
//! word on exactly that ([`crate::embedding::validate`]).
//!
//! A process reads the installed fonts only once it has been allowed to ([`allow`]), which the
//! desktop app and the command-line tool do at start. `PDFCRAFT_SYSTEM_FONTS=0` turns them off
//! everywhere, and `1` on. The index reads name tables only, once per process, on a thread of its
//! own; a program is read when it is first needed. The web build has no installed fonts.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::pdf::Metrics;

/// Whether this process may read the installed fonts ([`allow`]).
static ALLOWED: AtomicBool = AtomicBool::new(false);

/// A complete font installed on this computer, kept for the rest of the process.
#[derive(Debug)]
pub struct InstalledFace {
    /// The name people know it by: `Calibri Bold`.
    pub name: String,
    /// One standalone program, also for a face of a collection.
    pub bytes: Vec<u8>,
}

/// Lets this process complete a document's fonts from the ones installed on the computer, and
/// starts reading their names in the background.
pub fn allow() {
    ALLOWED.store(true, Ordering::Relaxed);
    #[cfg(not(target_arch = "wasm32"))]
    if in_use() {
        // Without the thread the index is read when it is first asked for.
        let _ = std::thread::Builder::new().name("installed-fonts".into()).spawn(|| {
            native::index();
        });
    }
}

/// Whether installed fonts are used: `PDFCRAFT_SYSTEM_FONTS` (`0` never, `1` always), else what the
/// process asked for ([`allow`]).
fn allowed(setting: Option<&std::ffi::OsStr>, asked: bool) -> bool {
    match setting.and_then(|v| v.to_str()) {
        Some("0") => false,
        Some("1") => true,
        _ => asked,
    }
}

fn in_use() -> bool {
    !cfg!(target_arch = "wasm32") && allowed(std::env::var_os("PDFCRAFT_SYSTEM_FONTS").as_deref(), ALLOWED.load(Ordering::Relaxed))
}

/// The installed font a PDF names `base_font` (subset tag allowed), or `None` when it isn't
/// installed, may not be embedded or can't be read.
pub fn face(base_font: &str) -> Option<&'static InstalledFace> {
    #[cfg(not(target_arch = "wasm32"))]
    if in_use() {
        return native::named(native::index(), base_font);
    }
    let _ = base_font;
    None
}

/// The characters whose widths show whether an installed font is the document's.
const COMPARED: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,;:!?-()/&%'\"";
/// How far, in thousandths of an em, two widths of one letter may be apart: producers round them.
const WIDTH_TOLERANCE: f64 = 2.0;

/// Whether `program` is the font the document's subset `metrics` was cut from, as far as widths
/// tell: letters of both that differ in width mean another cut of the family under the same name. A
/// subset with none of the compared letters says nothing against it.
pub fn same_font(metrics: &Metrics, program: &[u8]) -> bool {
    use skrifa::MetadataProvider as _;
    let Ok(font) = skrifa::FontRef::new(program) else { return false };
    let (size, at) = (skrifa::instance::Size::unscaled(), skrifa::instance::LocationRef::default());
    let em = f64::from(font.metrics(size, at).units_per_em).max(1.0);
    let (charmap, advances) = (font.charmap(), font.glyph_metrics(size, at));
    let mut known = 0usize;
    let mut same = 0usize;
    for ch in COMPARED.chars() {
        let Some(code) = metrics.encode(ch.encode_utf8(&mut [0; 4])) else { continue };
        let Some(own) = metrics.codes(&code).first().map(|(code, _)| metrics.width(*code) * 1000.0) else { continue };
        let Some(full) = charmap.map(ch).and_then(|glyph| advances.advance_width(glyph)) else { return false };
        known += 1;
        same += usize::from((own - f64::from(full) * 1000.0 / em).abs() <= WIDTH_TOLERANCE);
    }
    // One letter in ten may differ: a producer can state a width its layout used, not the font's.
    same * 10 >= known * 9
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::collections::HashMap;
    use std::fs::File;
    use std::io::{Read, Seek, SeekFrom};
    use std::path::{Path, PathBuf};
    use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

    use super::InstalledFace;
    use crate::embedding::{face_key, permits_editable_embedding};

    /// Font files looked at in all, across every folder.
    const MAX_FILES: usize = 8192;
    /// How deep below a font folder files are looked for.
    const MAX_DEPTH: usize = 4;
    /// Faces read from one collection.
    const MAX_FACES: u32 = 64;
    /// Tables one face may list.
    const MAX_TABLES: u16 = 256;
    /// The most of a `name` table read while indexing.
    const MAX_NAME_TABLE: u32 = 256 << 10;
    /// The largest font file loaded when it matches. One face of it must still fit the 16 MiB
    /// [`crate::embedding::validate`] allows.
    const MAX_FILE: u64 = 64 << 20;

    /// One installed face, by the names it answers to.
    #[derive(Clone, Debug)]
    pub(super) struct Entry {
        path: PathBuf,
        /// Where its table directory starts: 0 for a standalone font, else its offset in the collection.
        offset: u32,
        collection: bool,
        name: String,
        postscript: String,
        /// [`face_key`]s of its PostScript name, full name, family and style, and (for a regular
        /// face) its family alone.
        keys: Vec<String>,
    }

    /// The installed faces, read once per process on first use.
    pub(super) fn index() -> &'static [Entry] {
        static INDEX: OnceLock<Vec<Entry>> = OnceLock::new();
        INDEX.get_or_init(|| index_directories(&font_directories()))
    }

    /// The folders fonts are installed in on this system, for everyone and for this person.
    fn font_directories() -> Vec<PathBuf> {
        let folder = |variable: &str, below: &str| std::env::var_os(variable).map(|root| PathBuf::from(root).join(below));
        if cfg!(target_os = "macos") {
            let shared = ["/System/Library/Fonts", "/Library/Fonts"].map(PathBuf::from);
            shared.into_iter().chain(folder("HOME", "Library/Fonts")).collect()
        } else if cfg!(windows) {
            [folder("WINDIR", "Fonts"), folder("LOCALAPPDATA", "Microsoft/Windows/Fonts")].into_iter().flatten().collect()
        } else {
            let shared = ["/usr/share/fonts", "/usr/local/share/fonts"].map(PathBuf::from);
            shared.into_iter().chain(folder("HOME", ".local/share/fonts")).chain(folder("HOME", ".fonts")).collect()
        }
    }

    /// Every usable face in `roots`. Links below a root are not followed, so a root can't be
    /// left; unreadable files and faces that forbid editable embedding are skipped.
    pub(super) fn index_directories(roots: &[PathBuf]) -> Vec<Entry> {
        let mut pending: Vec<(PathBuf, usize)> = roots.iter().take(16).filter_map(|r| r.canonicalize().ok()).map(|r| (r, 0)).collect();
        let mut seen = std::collections::HashSet::new();
        let mut files = 0usize;
        let mut entries = Vec::new();
        while let Some((path, depth)) = pending.pop() {
            if files >= MAX_FILES {
                break;
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
            if meta.file_type().is_symlink() || !seen.insert(path.clone()) {
                continue;
            }
            if meta.is_dir() {
                if depth < MAX_DEPTH
                    && let Ok(children) = std::fs::read_dir(&path)
                {
                    let mut children: Vec<PathBuf> = children.filter_map(Result::ok).take(MAX_FILES).map(|c| c.path()).collect();
                    children.sort();
                    pending.extend(children.into_iter().rev().map(|c| (c, depth + 1)));
                }
            } else if meta.is_file() && font_extension(&path) {
                files += 1;
                entries.extend(faces_of(&path));
            }
        }
        entries
    }

    fn font_extension(path: &Path) -> bool {
        path.extension().and_then(std::ffi::OsStr::to_str).is_some_and(|e| ["ttf", "otf", "ttc", "otc"].iter().any(|x| e.eq_ignore_ascii_case(x)))
    }

    fn read_at(file: &mut File, offset: u64, len: usize) -> Option<Vec<u8>> {
        file.seek(SeekFrom::Start(offset)).ok()?;
        let mut buf = vec![0; len];
        file.read_exact(&mut buf).ok()?;
        Some(buf)
    }

    fn u16_at(b: &[u8], i: usize) -> Option<u16> {
        b.get(i..i.checked_add(2)?)?.try_into().ok().map(u16::from_be_bytes)
    }

    fn u32_at(b: &[u8], i: usize) -> Option<u32> {
        b.get(i..i.checked_add(4)?)?.try_into().ok().map(u32::from_be_bytes)
    }

    /// The faces of one font file, read from its table directories and `name` tables only.
    fn faces_of(path: &Path) -> Vec<Entry> {
        let Ok(mut file) = File::open(path) else { return Vec::new() };
        let Some(head) = read_at(&mut file, 0, 12) else { return Vec::new() };
        let (offsets, collection) = if head.get(..4) == Some(b"ttcf") {
            let count = u32_at(&head, 8).unwrap_or(0).min(MAX_FACES) as usize;
            let Some(table) = read_at(&mut file, 12, count * 4) else { return Vec::new() };
            ((0..count).filter_map(|i| u32_at(&table, i * 4)).collect(), true)
        } else {
            (vec![0], false)
        };
        offsets.into_iter().filter_map(|offset| face_at(&mut file, path, offset, collection)).collect()
    }

    fn face_at(file: &mut File, path: &Path, offset: u32, collection: bool) -> Option<Entry> {
        let header = read_at(file, u64::from(offset), 12)?;
        let tables = usize::from(u16_at(&header, 4)?.min(MAX_TABLES));
        let records = read_at(file, u64::from(offset) + 12, tables * 16)?;
        let find = |tag: &[u8; 4]| {
            let record = (0..tables).find_map(|i| records.get(i * 16..i * 16 + 16).filter(|r| r.starts_with(tag)))?;
            Some((u32_at(record, 8)?, u32_at(record, 12)?))
        };
        // A variable font can't be embedded as one static face; nor can one without outlines.
        if find(b"fvar").is_some() || (find(b"glyf").is_none() && find(b"CFF ").is_none()) {
            return None;
        }
        if let Some((os2, len)) = find(b"OS/2")
            && len >= 10
            && !permits_editable_embedding(u16_at(&read_at(file, u64::from(os2), 10)?, 8)?)
        {
            return None;
        }
        let (name_at, name_len) = find(b"name")?;
        let names = parse_names(&read_at(file, u64::from(name_at), name_len.min(MAX_NAME_TABLE) as usize)?);
        let get = |id: u16| names.get(&id).cloned().filter(|s| !s.is_empty() && s.len() <= 128);
        let family = get(1)?;
        let style = get(2).unwrap_or_else(|| "Regular".into());
        let postscript = get(6).unwrap_or_else(|| format!("{family}-{style}").replace(' ', ""));
        let name = get(4).unwrap_or_else(|| if is_regular(&style) { family.clone() } else { format!("{family} {style}") });
        let mut keys = vec![face_key(&postscript), face_key(&format!("{family} {style}")), face_key(&name)];
        if let (Some(f), Some(s)) = (get(16), get(17)) {
            keys.push(face_key(&format!("{f} {s}")));
            if is_regular(&s) {
                keys.push(face_key(&f));
            }
        }
        if is_regular(&style) {
            keys.push(face_key(&family));
        }
        keys.retain(|k| !k.is_empty());
        keys.dedup();
        Some(Entry { path: path.to_owned(), offset, collection, name, postscript, keys })
    }

    fn is_regular(style: &str) -> bool {
        ["regular", "normal", "roman", "book", "plain", "standard"].iter().any(|s| style.eq_ignore_ascii_case(s))
    }

    /// Name IDs 1, 2, 4, 6, 16 and 17 of a `name` table, preferring US English Windows strings,
    /// then other Windows and Unicode ones, then Macintosh Roman ones.
    pub(super) fn parse_names(table: &[u8]) -> HashMap<u16, String> {
        let mut best: HashMap<u16, (u8, String)> = HashMap::new();
        let (Some(count), Some(storage)) = (u16_at(table, 2), u16_at(table, 4)) else { return HashMap::new() };
        for i in 0..usize::from(count.min(4096)) {
            let field = |n: usize| u16_at(table, 6 + i * 12 + n * 2);
            let (Some(platform), Some(encoding), Some(language), Some(id), Some(len), Some(off)) =
                (field(0), field(1), field(2), field(3), field(4), field(5))
            else {
                break;
            };
            if ![1, 2, 4, 6, 16, 17].contains(&id) {
                continue;
            }
            let start = usize::from(storage) + usize::from(off);
            let Some(bytes) = table.get(start..start + usize::from(len)) else { continue };
            let rank = match (platform, encoding) {
                (3, 1 | 10) if language == 0x409 => 0,
                (3, 1 | 10) => 1,
                (0, _) => 2,
                (1, 0) if language == 0 => 3,
                _ => continue,
            };
            let text = if platform == 1 {
                bytes.iter().map(|&b| if b.is_ascii() { char::from(b) } else { char::REPLACEMENT_CHARACTER }).collect()
            } else {
                String::from_utf16_lossy(&bytes.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect::<Vec<_>>())
            };
            if best.get(&id).is_none_or(|(r, _)| rank < *r) {
                best.insert(id, (rank, text.trim().to_owned()));
            }
        }
        best.into_iter().map(|(id, (_, s))| (id, s)).collect()
    }

    /// The face of `entries` that `base_font` names, by its PostScript name before any other of its
    /// names. Each face is loaded and checked once per process.
    pub(super) fn named(entries: &[Entry], base_font: &str) -> Option<&'static InstalledFace> {
        let key = face_key(base_font);
        if key.is_empty() {
            return None;
        }
        let mut found: Vec<&Entry> = entries.iter().filter(|e| e.keys.contains(&key)).collect();
        found.sort_by_key(|e| face_key(&e.postscript) != key);
        found.into_iter().take(8).find_map(loaded)
    }

    /// Each face looked up, by file and offset: loaded once, or refused once.
    type Loaded = HashMap<(PathBuf, u32), Option<&'static InstalledFace>>;

    fn loaded(entry: &Entry) -> Option<&'static InstalledFace> {
        static LOADED: LazyLock<Mutex<Loaded>> = LazyLock::new(Mutex::default);
        let mut cache = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
        *cache.entry((entry.path.clone(), entry.offset)).or_insert_with(|| load(entry).map(|face| &*Box::leak(Box::new(face))))
    }

    /// Reads, extracts and checks the face.
    fn load(entry: &Entry) -> Option<InstalledFace> {
        let len = std::fs::metadata(&entry.path).ok()?.len();
        if len > MAX_FILE {
            return None;
        }
        let mut data = Vec::new();
        File::open(&entry.path).ok()?.take(len).read_to_end(&mut data).ok()?;
        let bytes = if entry.collection { extract_face(&data, usize::try_from(entry.offset).ok()?)? } else { data };
        crate::embedding::validate(&bytes).ok()?;
        Some(InstalledFace { name: entry.name.clone(), bytes })
    }

    /// One face of a collection (`ttcf`) as a standalone font: its table directory with each
    /// table it lists copied after it.
    pub(super) fn extract_face(data: &[u8], offset: usize) -> Option<Vec<u8>> {
        let version: [u8; 4] = data.get(offset..offset.checked_add(4)?)?.try_into().ok()?;
        let count = u16_at(data, offset.checked_add(4)?).filter(|n| (1..=MAX_TABLES).contains(n))?;
        let mut tables = Vec::with_capacity(usize::from(count));
        for i in 0..usize::from(count) {
            let at = offset.checked_add(12 + i * 16)?;
            let tag: [u8; 4] = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
            let start = usize::try_from(u32_at(data, at + 8)?).ok()?;
            let len = usize::try_from(u32_at(data, at + 12)?).ok()?;
            tables.push((tag, data.get(start..start.checked_add(len)?)?.to_vec()));
        }
        tables.sort_by_key(|(tag, _)| *tag);
        crate::glyph_trim::assemble(version, &tables).ok()
    }

    #[cfg(test)]
    pub(super) mod tests {
        use super::*;

        const REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
        const SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");

        /// A collection holding `fonts`, each face's tables copied after the directories.
        fn collection(fonts: &[&[u8]]) -> Vec<u8> {
            let dirs: Vec<usize> = fonts.iter().map(|f| 12 + 16 * usize::from(u16_at(f, 4).unwrap())).collect();
            let mut at = 12 + 4 * fonts.len() + dirs.iter().sum::<usize>();
            let mut out = b"ttcf\x00\x01\x00\x00".to_vec();
            out.extend_from_slice(&(fonts.len() as u32).to_be_bytes());
            let mut offset = 12 + 4 * fonts.len();
            for d in &dirs {
                out.extend_from_slice(&(offset as u32).to_be_bytes());
                offset += d;
            }
            let mut body = Vec::new();
            for f in fonts {
                out.extend_from_slice(&f[..12]);
                for i in 0..usize::from(u16_at(f, 4).unwrap()) {
                    let r = 12 + i * 16;
                    let (start, len) = (u32_at(f, r + 8).unwrap() as usize, u32_at(f, r + 12).unwrap() as usize);
                    out.extend_from_slice(&f[r..r + 8]);
                    out.extend_from_slice(&(at as u32).to_be_bytes());
                    out.extend_from_slice(&(len as u32).to_be_bytes());
                    body.extend_from_slice(&f[start..start + len]);
                    body.resize(body.len().next_multiple_of(4), 0);
                    at += len.next_multiple_of(4);
                }
            }
            out.extend_from_slice(&body);
            out
        }

        /// A folder of font files, removed when dropped.
        struct Folder(PathBuf);

        impl Folder {
            fn new(name: &str, files: &[(&str, &[u8])]) -> Self {
                let root = std::env::temp_dir().join(format!("pdfcraft-installed-{name}-{}", std::process::id()));
                let _ = std::fs::remove_dir_all(&root);
                std::fs::create_dir_all(root.join("sub")).unwrap();
                for (file, bytes) in files {
                    std::fs::write(root.join(file), bytes).unwrap();
                }
                Self(root)
            }

            fn index(&self) -> Vec<Entry> {
                index_directories(std::slice::from_ref(&self.0))
            }
        }

        impl Drop for Folder {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        /// `program` with its OS/2 `fsType` replaced.
        fn with_fs_type(program: &[u8], fs_type: u16) -> Vec<u8> {
            let mut out = program.to_vec();
            let record = (0..usize::from(u16_at(&out, 4).unwrap())).map(|i| 12 + i * 16).find(|&r| &out[r..r + 4] == b"OS/2").unwrap();
            let at = u32_at(&out, record + 8).unwrap() as usize;
            out[at + 8..at + 10].copy_from_slice(&fs_type.to_be_bytes());
            out
        }

        #[test]
        fn a_face_is_found_by_its_postscript_name_or_its_family_and_style() {
            let folder = Folder::new("names", &[("sub/Inter-Regular.ttf", REGULAR), ("Inter-SemiBold.TTF", SEMIBOLD), ("notes.txt", b"not a font")]);
            let entries = folder.index();
            assert_eq!(entries.len(), 2, "{entries:?}");
            // The subset tag and punctuation are not part of the name.
            let regular = named(&entries, "ABCDEF+Inter-Regular").unwrap();
            assert!(regular.bytes == REGULAR, "the program is the installed file, unchanged");
            // A regular face also answers to its family alone, as `TimesNewRoman` names one.
            assert!(named(&entries, "Inter").unwrap().bytes == REGULAR);
            // `Family,Style` names, as Word writes them, find the styled face.
            assert!(named(&entries, "Inter,SemiBold").unwrap().bytes == SEMIBOLD);
            assert!(named(&entries, "Inter-Bold").is_none(), "never another weight");
            assert!(named(&entries, "Arial").is_none(), "never another family");
            assert!(named(&entries, "").is_none() && named(&entries, "ABCDEF+").is_none());
            // Each face is loaded once: the same face is returned again.
            assert!(std::ptr::eq(named(&entries, "Inter-Regular").unwrap(), regular));
        }

        #[test]
        fn a_face_of_a_collection_becomes_a_standalone_font() {
            use skrifa::MetadataProvider;
            let folder = Folder::new("collection", &[("Inter.ttc", &collection(&[REGULAR, SEMIBOLD]))]);
            let entries = folder.index();
            assert_eq!(entries.len(), 2);
            let semibold = named(&entries, "Inter-SemiBold").unwrap();
            let face = skrifa::FontRef::new(&semibold.bytes).expect("a standalone font, not a collection");
            assert_eq!(face.charmap().map('A'), skrifa::FontRef::new(SEMIBOLD).unwrap().charmap().map('A'));
            crate::embedding::validate(&semibold.bytes).unwrap();
        }

        /// The least restrictive of several embedding bits decides, as for a loaded font.
        #[test]
        fn only_faces_that_allow_editable_embedding_are_indexed() {
            for (fs_type, usable) in [(0x0002, false), (0x0004, false), (0x0200, false), (0x0208, false), (0, true), (0x0008, true), (0x000C, true)] {
                let folder = Folder::new(&format!("fs-type-{fs_type:x}"), &[("Face.ttf", &with_fs_type(REGULAR, fs_type))]);
                assert_eq!(folder.index().len(), usize::from(usable), "{fs_type:#06x}");
            }
        }

        #[test]
        fn hostile_files_are_skipped_without_panicking() {
            let mut truncated = collection(&[REGULAR]);
            truncated.truncate(400);
            let huge = [b"ttcf".as_slice(), &[0, 1, 0, 0], &u32::MAX.to_be_bytes()].concat();
            let files: [(&str, &[u8]); 5] =
                [("a.ttf", b""), ("b.ttf", &[0; 11]), ("c.ttc", &truncated), ("d.ttc", &huge), ("e.otf", &REGULAR[..300])];
            let folder = Folder::new("hostile", &files);
            let entries = folder.index();
            assert!(["Inter-Regular", "Inter"].iter().all(|name| named(&entries, name).is_none()));
            assert_eq!(extract_face(&truncated, 12 + 4), None);
            assert_eq!(extract_face(b"", 0), None);
            assert_eq!(extract_face(&huge, usize::MAX - 2), None);
            assert!(parse_names(&[0, 0, 0xff, 0xff, 0xff, 0xff]).is_empty());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_overrides_what_the_process_asked_for() {
        use std::ffi::OsStr;
        assert!(!allowed(None, false) && allowed(None, true));
        assert!(allowed(Some(OsStr::new("1")), false));
        assert!(!allowed(Some(OsStr::new("0")), true));
        // Anything else leaves it to the process.
        assert!(!allowed(Some(OsStr::new("yes")), false) && allowed(Some(OsStr::new("")), true));
    }

    /// A font of the same name with other letter widths is another cut, whose letters would not
    /// match the ones on the page.
    #[test]
    fn a_font_of_the_same_name_with_other_widths_is_not_the_same_font() {
        use pdfcraft_cos::{Dict, Document};
        let regular = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
        let semibold = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");
        let mut doc = Document::new_empty();
        let mut fonts = Dict::new();
        let name = crate::embedding::embed(&mut doc, &mut fonts, regular, "Inter").unwrap();
        let metrics = Metrics::from_dict(&doc, &doc.dict(fonts.get(name.as_bytes()).unwrap()).unwrap());
        assert!(same_font(&metrics, regular));
        assert!(!same_font(&metrics, semibold));
        assert!(!same_font(&metrics, b"no font"));
    }
}
