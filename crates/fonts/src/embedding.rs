//! Unicode embedding of an explicitly supplied, embeddable TrueType face. Font files are
//! document inputs or the optional craft-fonts build input, never system-interface fallbacks.

use std::collections::HashMap;

use pdfcraft_cos::{Dict, Document, ObjRef, Object};
use skrifa::{
    FontRef, MetadataProvider,
    instance::{LocationRef, Size},
    raw::TableProvider,
};

use craft_pdf::fonts::wire::{
    CidMapping, FontDescriptorSpec, build_cid_encoding_cmap, build_cid_font_dict, build_font_descriptor, build_to_unicode_cmap,
    build_type0_font_dict, font_program_stream,
};

/// Compare PDF subset/PostScript names with the full face's family name.
pub fn face_key(name: &str) -> String {
    name.rsplit('+').next().unwrap_or(name).chars().filter(char::is_ascii_alphanumeric).flat_map(char::to_lowercase).collect()
}

/// Full, approved faces of the source family. This never silently selects another family.
pub fn matching_faces(name: &str) -> Vec<&'static crate::EmbeddedFace> {
    let key = face_key(name);
    crate::CRAFT_FONTS.iter().filter(|f| face_key(f.family) == key || face_key(&f.name()) == key).collect()
}

/// Whether a complete font program can show every non-newline character.
pub fn covers(bytes: &[u8], text: &str) -> bool {
    FontRef::new(bytes).is_ok_and(|f| text.chars().all(|c| matches!(c, '\n' | '\r') || f.charmap().map(c).is_some_and(|g| g.to_u32() != 0)))
}

/// Names come from the program, never a caller's guessed family.
pub fn names(bytes: &[u8]) -> Result<(String, String), String> {
    use skrifa::string::StringId;
    validate(bytes)?;
    let f = FontRef::new(bytes).map_err(|e| e.to_string())?;
    let name = |id| {
        f.localized_strings(id)
            .find(|s| s.language() == Some("en"))
            .or_else(|| f.localized_strings(id).next())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty() && s.len() <= 128)
    };
    let family = name(StringId::FAMILY_NAME).ok_or("the font has no family name")?;
    let postscript = name(StringId::POSTSCRIPT_NAME).unwrap_or_else(|| family.replace(' ', ""));
    Ok((family, postscript))
}

/// A font chosen as document input (Load font, Installed fonts): its own embedding setting decides
/// whether a document may hold it, whatever licence it declares ([`permits_editable_embedding`]).
pub fn validate_document_input(bytes: &[u8]) -> Result<(), String> {
    names(bytes).map(|_| ())
}

/// Whether OS/2 `fsType` allows embedding the outlines in a document that stays editable.
/// Bits 1 to 3 should be exclusive, but fonts in the wild set several (the TeX Gyre faces carry
/// 0x000C: Preview & Print plus Editable). The OpenType specification resolves that in favour of
/// the least restrictive bit (OS/2 versions 0 to 2) and gives Restricted only to the value 2
/// alone, so an Editable bit wins over Preview & Print or Restricted. Applied whatever the OS/2
/// version, since later versions only forbid setting several bits. Bitmap-only (0x0200) still
/// refuses: there are no outlines to embed.
pub(crate) fn permits_editable_embedding(fs_type: u16) -> bool {
    const RESTRICTED: u16 = 0x0002;
    const PREVIEW_AND_PRINT: u16 = 0x0004;
    const EDITABLE: u16 = 0x0008;
    const BITMAP_ONLY: u16 = 0x0200;
    if fs_type & BITMAP_ONLY != 0 {
        return false;
    }
    fs_type & EDITABLE != 0 || fs_type & (RESTRICTED | PREVIEW_AND_PRINT) == 0
}

/// Validate before allocating any PDF objects, so an invalid font cannot partly mutate a doc.
pub fn validate(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > 16 << 20 {
        return Err("the selected font exceeds 16 MiB".into());
    }
    let font = FontRef::new(bytes).map_err(|_| "select a standalone TrueType/OpenType font (not a font collection)")?;
    if font.fvar().is_ok() {
        return Err("select a static instance of this variable font before embedding".into());
    }
    if (font.glyf().is_err() && font.cff().is_err()) || font.head().is_err() || font.hhea().is_err() || font.hmtx().is_err() {
        return Err("the selected font has no usable TrueType/CFF outlines and metrics".into());
    }
    if font.os2().is_ok_and(|t| !permits_editable_embedding(t.fs_type())) {
        return Err("this font's embedding permissions prohibit editable outline embedding".into());
    }
    let m = font.metrics(Size::unscaled(), LocationRef::default());
    if m.units_per_em == 0 || font.charmap().mappings().next().is_none() {
        return Err("the selected font has no Unicode mapping or valid units per em".into());
    }
    if font.charmap().mappings().take(65_535).count() >= 65_535 {
        return Err("the selected font has too many Unicode mappings for one PDF font".into());
    }
    if font.charmap().mappings().any(|(_, g)| g.to_u32() >= u32::from(m.glyph_count)) {
        return Err("the selected font maps Unicode to a glyph outside its program".into());
    }
    Ok(())
}

/// Embed the complete font once and provide separate CIDs for Unicode aliases. /ToUnicode,
/// /CIDToGIDMap and widths agree, including supplementary characters, so reopening needs no
/// installed font. Keeping the full program also lets subsequent edits add other glyphs.
pub fn embed(doc: &mut Document, fonts: &mut Dict, bytes: &[u8], family: &str) -> Result<String, String> {
    validate(bytes)?;
    let font = FontRef::new(bytes).map_err(|e| e.to_string())?;
    embed_mapping(doc, fonts, bytes, family, &unicode_mappings(&font))
}

/// The characters [`embed`] numbers, in CID order from 1, with their glyphs.
fn unicode_mappings(font: &FontRef) -> Vec<(String, skrifa::GlyphId)> {
    font.charmap().mappings().filter(|(_, gid)| gid.to_u32() > 0).filter_map(|(cp, gid)| char::from_u32(cp).map(|c| (c.to_string(), gid))).collect()
}

/// What the PDF font dictionaries of a complete TrueType face say about its CIDs.
pub struct FaceMaps {
    /// `/CIDToGIDMap`.
    pub glyphs: Vec<u8>,
    /// The widths of the CIDs from 1.
    pub widths: Vec<Object>,
    /// `/ToUnicode`.
    pub unicode: String,
}

/// The maps [`embed`] writes for `bytes`, a TrueType face. They depend on the program alone, so a
/// font that was reduced to the characters in use can be completed with the same CIDs.
pub fn unicode_maps(bytes: &[u8]) -> Result<FaceMaps, String> {
    validate(bytes)?;
    let font = FontRef::new(bytes).map_err(|e| e.to_string())?;
    let mappings = unicode_mappings(&font);
    let coded = coded_glyphs(&font, &mappings)?;
    Ok(FaceMaps { unicode: build_to_unicode_cmap(&coded.mappings), glyphs: coded.gids, widths: coded.widths })
}

/// The CIDs of a mapping, numbered from 1.
struct CodedGlyphs<'a> {
    gids: Vec<u8>,
    widths: Vec<Object>,
    cff_widths: std::collections::BTreeMap<u16, f64>,
    mappings: Vec<CidMapping<'a>>,
}

fn coded_glyphs<'a>(font: &FontRef, mappings: &'a [(String, skrifa::GlyphId)]) -> Result<CodedGlyphs<'a>, String> {
    let loc = LocationRef::default();
    let m = font.metrics(Size::unscaled(), loc);
    let scale = 1000.0 / f64::from(m.units_per_em);
    let advances = font.glyph_metrics(Size::unscaled(), loc);
    let mut cff_widths = std::collections::BTreeMap::new();
    let mut gids = vec![0, 0];
    let mut widths = Vec::with_capacity(mappings.len());
    let mut cid_mappings = Vec::with_capacity(mappings.len());
    for (index, (unicode, gid)) in mappings.iter().enumerate() {
        let cid = u16::try_from(index.saturating_add(1)).map_err(|_| "font mapping limit")?;
        let glyph = u16::try_from(gid.to_u32()).map_err(|_| "font glyph limit")?;
        if glyph == 0 || u32::from(glyph) >= u32::from(m.glyph_count) {
            return Err("font contains an unavailable shaped glyph".into());
        }
        let width = advances.advance_width(*gid).unwrap_or(0.0) as f64 * scale;
        if !width.is_finite() || !(0.0..=16_000.0).contains(&width) {
            return Err("font contains an invalid advance".into());
        }
        gids.extend_from_slice(&glyph.to_be_bytes());
        widths.push(Object::Real(width));
        cff_widths.insert(glyph, width);
        cid_mappings.push(CidMapping { cid, glyph, width, unicode });
    }
    Ok(CodedGlyphs { gids, widths, cff_widths, mappings: cid_mappings })
}

/// Explicit glyph mapping for shaped text. A CID can represent a contextual glyph or a
/// ligature, while its ToUnicode retains the logical cluster. The full source program stays exact.
pub fn embed_mapping(
    doc: &mut Document,
    fonts: &mut Dict,
    bytes: &[u8],
    family: &str,
    mappings: &[(String, skrifa::GlyphId)],
) -> Result<String, String> {
    validate(bytes)?;
    if mappings.len() > 65_534 || mappings.iter().any(|(s, _)| s.len() > 4096) {
        return Err("shaped font mapping exceeds its budget".into());
    }
    let font = FontRef::new(bytes).map_err(|e| e.to_string())?;
    let cff = font.glyf().is_err();
    let loc = LocationRef::default();
    let m = font.metrics(Size::unscaled(), loc);
    let scale = 1000.0 / f64::from(m.units_per_em);
    let CodedGlyphs { gids, widths, cff_widths, mappings: cid_mappings } = coded_glyphs(&font, mappings)?;
    let cid_encoding = build_cid_encoding_cmap(&cid_mappings);
    let cmap = build_to_unicode_cmap(&cid_mappings);
    let name = family.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect::<String>();
    if name.is_empty() || name.len() > 128 {
        return Err("the font family name is invalid".into());
    }
    let glyph_map = if cff { cid_encoding.as_bytes() } else { gids.as_slice() };
    let mut programs = ProgramMatch::new(bytes);
    if let Some(resource) = same_resource(doc, fonts, &name, &mut programs, glyph_map, cmap.as_bytes()) {
        return Ok(resource);
    }
    let bounds = m.bounds.ok_or("font has no outline bounds")?;
    // Reuse the program another resource of this page already has, else one registered on another
    // page; source subset programs stay untouched.
    let program = existing_program(doc, fonts, &mut programs).unwrap_or_else(|| font_program_stream(doc, bytes, cff));
    let descriptor = build_font_descriptor(&FontDescriptorSpec {
        font_name: &name,
        family,
        italic_angle: f64::from(m.italic_angle),
        ascent: f64::from(m.ascent) * scale,
        descent: f64::from(m.descent) * scale,
        cap_height: f64::from(m.cap_height.unwrap_or(m.ascent)) * scale,
        bbox: [bounds.x_min, bounds.y_min, bounds.x_max, bounds.y_max].map(|v| f64::from(v) * scale),
        cff,
        program,
    });
    let desc = Object::Ref(doc.add(Object::Dict(descriptor)));
    let cid = build_cid_font_dict(doc, &name, desc, cff, cff_widths, gids, widths);
    let descendant = Object::Ref(doc.add(Object::Dict(cid)));
    let top = build_type0_font_dict(doc, &name, descendant, cff.then(|| cid_encoding.into_bytes()), cmap.into_bytes());
    let mut index = 0usize;
    while fonts.contains(format!("PCFull{index}").as_bytes()) {
        index = index.saturating_add(1);
    }
    let resource = format!("PCFull{index}");
    fonts.set(resource.as_bytes().to_vec(), Object::Ref(doc.add(Object::Dict(top))));
    Ok(resource)
}

/// Where the glyphs of a [`Cut`] come from.
#[derive(Clone, Copy, Debug)]
pub enum Program<'a> {
    /// A complete font from outside the document, installed or bundled: the glyphs in use go in.
    Outside(&'static [u8]),
    /// The program a font of the document already holds, which has more glyphs than that font has
    /// codes for. Nothing of the program is written again.
    InFile(&'a ProgramInFile),
}

/// The TrueType program a font of the document embeds ([`program_in_file`]).
#[derive(Clone, Debug)]
pub struct ProgramInFile {
    /// Its `/FontFile2`.
    pub stream: ObjRef,
    /// The font's `/FontDescriptor`, as the font has it.
    pub descriptor: Object,
    pub bytes: Vec<u8>,
}

impl<'a> Program<'a> {
    fn bytes(self) -> &'a [u8] {
        match self {
            Program::Outside(bytes) => bytes,
            Program::InFile(file) => &file.bytes,
        }
    }
}

/// A font some letters of which a document needs.
#[derive(Clone, Copy, Debug)]
pub struct Cut<'a> {
    pub program: Program<'a>,
    /// The name the font gets in the document: for the document's own font, the `/BaseFont` it
    /// already has there. A new subset tag takes the place of the one it has.
    pub name: &'a str,
    /// The `/BaseFont` of the font these letters stand in for, when they are drawn in another one.
    pub stands_in_for: Option<&'a str>,
}

/// In the CIDFont of a font [`embed_cut`] wrote: the program its glyphs come from.
const CUT: &[u8] = b"PCFontSubset";
/// In the Type 0 dictionary of such a font: see [`Cut::stands_in_for`].
pub const STANDS_IN_FOR: &[u8] = b"PCStandInFor";
/// The glyphs one cut may hold: its codes are two bytes.
const MAX_CUT_GLYPHS: usize = 65_000;

/// Tells programs apart: the length and an FNV-1a hash. It is stored in documents, so it stays.
fn program_id(program: &'static [u8]) -> (i64, Vec<u8>) {
    use std::sync::{Mutex, PoisonError};
    static KNOWN: Mutex<Vec<(usize, usize, u64)>> = Mutex::new(Vec::new());
    let place = (program.as_ptr() as usize, program.len());
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let hash = known.iter().find(|(at, len, _)| (*at, *len) == place).map(|(.., hash)| *hash).unwrap_or_else(|| {
        let hash = program.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3));
        known.push((place.0, place.1, hash));
        hash
    });
    (i64::try_from(program.len()).unwrap_or(i64::MAX), hash.to_be_bytes().to_vec())
}

/// A font of the document that [`embed_cut`] wrote.
struct WrittenCut {
    top: ObjRef,
    cid: ObjRef,
    descriptor: ObjRef,
    /// Its own program; `None` when it draws with another font's.
    program: Option<ObjRef>,
    /// The text and glyph of each code, from 1.
    glyphs: Vec<(String, u16)>,
}

/// The font `object` when [`embed_cut`] wrote it from this program in this role.
fn written_cut(doc: &Document, object: &Object, cut: &Cut) -> Option<WrittenCut> {
    let top = object.as_ref()?;
    let font = doc.dict(object)?;
    if font.name(STANDS_IN_FOR) != cut.stands_in_for.map(|name| crate::font_name::untagged(name).as_bytes()) {
        return None;
    }
    let cid = doc.resolve(font.get(b"DescendantFonts")?).as_array()?.first()?.as_ref()?;
    let descendant = doc.dict(&Object::Ref(cid))?;
    let id = doc.dict(descendant.get(CUT)?)?;
    let descriptor = descendant.reference(b"FontDescriptor")?;
    let program = match cut.program {
        Program::Outside(program) => {
            let (length, hash) = program_id(program);
            let same = id.int(b"Length") == Some(length) && matches!(id.get(b"Hash"), Some(Object::String(s)) if s.bytes == hash);
            let named = |n: &[u8]| n.get(7..) == Some(resource_name(cut.name).as_bytes());
            if !same || !font.name(b"BaseFont").is_some_and(named) {
                return None;
            }
            let described = doc.dict(&Object::Ref(descriptor))?;
            Some(described.reference(b"FontFile2").or_else(|| described.reference(b"FontFile3"))?)
        }
        Program::InFile(file) => {
            if doc.dict(&Object::Ref(descriptor))?.reference(b"FontFile2") != Some(file.stream) {
                return None;
            }
            None
        }
    };
    let stream = |object: Option<&Object>| match doc.resolve(object?).as_ref() {
        Object::Stream(s) => s.decoded_within(8 << 20).ok(),
        _ => None,
    };
    let unicode = String::from_utf8(stream(font.get(b"ToUnicode"))?).ok()?;
    let texts = |line: &str| {
        let (code, text) = line.strip_prefix('<')?.strip_suffix('>')?.split_once("> <")?;
        let units: Option<Vec<u16>> = text.as_bytes().chunks(4).map(|c| u16::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
        Some((usize::from_str_radix(code, 16).ok()?, String::from_utf16(&units?).ok()?))
    };
    let texts: HashMap<usize, String> = unicode.lines().filter_map(texts).collect();
    // TrueType glyphs are numbered by the map; a CFF font's encoding names them.
    let ids: Vec<u16> = match stream(descendant.get(b"CIDToGIDMap")) {
        Some(map) => map.as_chunks::<2>().0.iter().skip(1).map(|g| u16::from_be_bytes(*g)).collect(),
        None => {
            let encoding = String::from_utf8(stream(font.get(b"Encoding"))?).ok()?;
            encoding.lines().filter_map(|line| line.strip_prefix('<')?.split_once("> ")?.1.parse().ok()).collect()
        }
    };
    let glyphs = ids.into_iter().enumerate().map(|(i, id)| (texts.get(&(i + 1)).cloned().unwrap_or_default(), id)).collect();
    Some(WrittenCut { top, cid, descriptor, program, glyphs })
}

/// `name` with the characters a PDF font name takes.
fn resource_name(name: &str) -> String {
    crate::font_name::untagged(name).chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ',')).collect()
}

/// Embeds the glyphs `wanted` (each with the text it reads as) of `cut`, and nothing else of its
/// program, and returns the font's resource name in `fonts` with the two-byte code of each.
///
/// A font already cut from this program, in `fonts` or among `elsewhere` (other font objects of
/// the document), takes the glyphs it lacks: its codes keep their meaning, so text that uses it
/// on any page stays as it is, and editing the same text again adds nothing.
pub fn embed_cut(
    doc: &mut Document,
    fonts: &mut Dict,
    elsewhere: &[ObjRef],
    cut: &Cut,
    wanted: &[(String, skrifa::GlyphId)],
) -> Result<(String, Vec<u16>), String> {
    let name = resource_name(cut.name);
    if name.is_empty() || name.len() > 120 {
        return Err("the font family name is invalid".into());
    }
    if wanted.iter().any(|(text, _)| text.len() > 4096) {
        return Err("shaped font mapping exceeds its budget".into());
    }
    let on_page =
        fonts.iter().filter(|(key, _)| key.starts_with(b"PC")).take(256).find_map(|(key, f)| Some((key.clone(), written_cut(doc, f, cut)?)));
    let known = match on_page {
        Some((key, known)) => Some((Some(key), known)),
        None => elsewhere.iter().find_map(|r| written_cut(doc, &Object::Ref(*r), cut)).map(|known| (None, known)),
    };
    let (key, known) = known.unzip();
    let mut glyphs = known.as_ref().map(|k| k.glyphs.clone()).unwrap_or_default();
    let had = glyphs.len();
    let mut codes = Vec::with_capacity(wanted.len());
    for (text, id) in wanted {
        let id = u16::try_from(id.to_u32()).map_err(|_| "font glyph limit")?;
        let at = glyphs.iter().position(|(t, g)| *g == id && t == text).unwrap_or_else(|| {
            glyphs.push((text.clone(), id));
            glyphs.len() - 1
        });
        codes.push(u16::try_from(at + 1).map_err(|_| "font mapping limit")?);
    }
    if glyphs.len() > MAX_CUT_GLYPHS {
        return Err("font mapping limit".into());
    }
    let top = match known {
        Some(known) if glyphs.len() == had => known.top,
        known => write_cut(doc, cut, &name, &glyphs, known)?,
    };
    let key = key.flatten().unwrap_or_else(|| {
        let numbered = (0usize..).map(|i| format!("PCCut{i}").into_bytes());
        numbered.take_while(|_| true).find(|key| !fonts.contains(key)).unwrap_or_default()
    });
    fonts.set(key.clone(), Object::Ref(top));
    Ok((String::from_utf8_lossy(&key).into_owned(), codes))
}

/// `object` at `at`, or as a new object.
fn place(doc: &mut Document, at: Option<ObjRef>, object: Object) -> ObjRef {
    match at {
        Some(at) => {
            doc.set(at, object);
            at
        }
        None => doc.add(object),
    }
}

/// Writes the font for `glyphs` of `cut`, over `known` when the document has it already.
fn write_cut(doc: &mut Document, cut: &Cut, name: &str, glyphs: &[(String, u16)], known: Option<WrittenCut>) -> Result<ObjRef, String> {
    let font = FontRef::new(cut.program.bytes()).map_err(|e| e.to_string())?;
    let cff = font.glyf().is_err();
    let mappings: Vec<(String, skrifa::GlyphId)> = glyphs.iter().map(|(text, id)| (text.clone(), skrifa::GlyphId::from(*id))).collect();
    let CodedGlyphs { gids, widths, cff_widths, mappings } = coded_glyphs(&font, &mappings)?;
    let mut id = Dict::new();
    let (tagged, descriptor) = match cut.program {
        // The document's own program, under the name it has there.
        Program::InFile(file) => {
            let written = known.as_ref().map(|k| k.descriptor).or(file.descriptor.as_ref());
            (cut.name.to_owned(), written.unwrap_or_else(|| doc.add(file.descriptor.clone())))
        }
        Program::Outside(program) => {
            let ids: std::collections::BTreeSet<u16> = glyphs.iter().map(|(_, id)| *id).collect();
            let (length, hash) = program_id(program);
            let tagged = format!("{}+{name}", subset_tag(&hash, &ids));
            id.set(b"Length".to_vec(), Object::Int(length));
            id.set(b"Hash".to_vec(), Object::String(pdfcraft_cos::PdfString::literal(hash)));
            (tagged.clone(), write_program(doc, program, &font, &ids, (&tagged, name), known.as_ref())?)
        }
    };
    let encoding = cff.then(|| build_cid_encoding_cmap(&mappings).into_bytes());
    let mut cid = build_cid_font_dict(doc, &tagged, Object::Ref(descriptor), cff, cff_widths, gids, widths);
    cid.set(CUT.to_vec(), Object::Dict(id));
    let cid = place(doc, known.as_ref().map(|k| k.cid), Object::Dict(cid));
    let unicode = build_to_unicode_cmap(&mappings).into_bytes();
    let mut top = build_type0_font_dict(doc, &tagged, Object::Ref(cid), encoding, unicode);
    if let Some(original) = cut.stands_in_for {
        top.set(STANDS_IN_FOR.to_vec(), Object::name(crate::font_name::untagged(original)));
    }
    Ok(place(doc, known.map(|k| k.top), Object::Dict(top)))
}

/// Writes the glyphs `ids` of `program` with their descriptor, and returns the descriptor. `names` are the
/// font's with and without its subset tag.
fn write_program(
    doc: &mut Document,
    program: &[u8],
    font: &FontRef,
    ids: &std::collections::BTreeSet<u16>,
    (tagged, name): (&str, &str),
    known: Option<&WrittenCut>,
) -> Result<ObjRef, String> {
    validate(program)?;
    let cff = font.glyf().is_err();
    // A font that may only be embedded whole, or is numbered in a way only it knows, stays whole.
    let small = crate::glyph_trim::keep_glyphs(program, ids);
    let program = small.as_deref().unwrap_or(program);
    let mut file = Dict::new();
    file.set(b"Length1".to_vec(), Object::Int(i64::try_from(program.len()).unwrap_or(i64::MAX)));
    if cff {
        file.set(b"Subtype".to_vec(), Object::name("OpenType"));
    }
    let file = Object::Stream(pdfcraft_cos::Stream::flate(file, program));
    let metrics = font.metrics(Size::unscaled(), LocationRef::default());
    let scale = 1000.0 / f64::from(metrics.units_per_em);
    let bounds = metrics.bounds.ok_or("font has no outline bounds")?;
    let program = place(doc, known.and_then(|k| k.program), file);
    let mut descriptor = build_font_descriptor(&FontDescriptorSpec {
        font_name: tagged,
        family: &crate::font_name::display_name(name),
        italic_angle: f64::from(metrics.italic_angle),
        ascent: f64::from(metrics.ascent) * scale,
        descent: f64::from(metrics.descent) * scale,
        cap_height: f64::from(metrics.cap_height.unwrap_or(metrics.ascent)) * scale,
        bbox: [bounds.x_min, bounds.y_min, bounds.x_max, bounds.y_max].map(|v| f64::from(v) * scale),
        cff,
        program: Object::Ref(program),
    });
    let slanted = metrics.italic_angle != 0.0 || crate::font_name::named_style(name).1;
    // ISO 32000-2 table 121: fixed pitch is bit 1, symbolic bit 3, italic bit 7.
    descriptor.set(b"Flags".to_vec(), Object::Int(4 | i64::from(metrics.is_monospace) | if slanted { 64 } else { 0 }));
    Ok(place(doc, known.map(|k| k.descriptor), Object::Dict(descriptor)))
}

/// Six letters that differ between different subsets of a face (ISO 32000-2 §9.9.2).
fn subset_tag(program: &[u8], glyphs: &std::collections::BTreeSet<u16>) -> String {
    let bytes = program.iter().copied().chain(glyphs.iter().flat_map(|g| g.to_be_bytes()));
    let mut hash = bytes.fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    let mut tag = String::with_capacity(6);
    for _ in 0..6 {
        tag.push(char::from(b'A' + (hash % 26) as u8));
        hash /= 26;
    }
    tag
}

/// The program of a font of the document, when it embeds a TrueType one that maps characters to
/// glyphs itself: it can have glyphs its font has no codes for.
pub fn program_in_file(doc: &Document, font: &Dict) -> Option<ProgramInFile> {
    let descendant = font.get(b"DescendantFonts").and_then(|d| doc.resolve(d).as_array().and_then(|a| a.first().and_then(|f| doc.dict(f))));
    let descriptor = descendant.as_ref().unwrap_or(font).get(b"FontDescriptor")?.clone();
    let stream = doc.dict(&descriptor)?.reference(b"FontFile2")?;
    let bytes = match doc.resolve(&Object::Ref(stream)).as_ref() {
        Object::Stream(s) => s.decoded_within(16 << 20).ok()?,
        _ => return None,
    };
    let usable = FontRef::new(&bytes).is_ok_and(|f| f.glyf().is_ok() && f.hmtx().is_ok() && f.charmap().mappings().next().is_some());
    usable.then_some(ProgramInFile { stream, descriptor, bytes })
}

/// Whether a TrueType `program` maps `ch` to a glyph it has an outline for: a subsetter leaves the
/// glyphs it drops empty, and often their mapping behind.
pub fn draws(program: &[u8], ch: char) -> bool {
    let Ok(font) = FontRef::new(program) else { return false };
    let Some(glyph) = font.charmap().map(ch).map(|g| g.to_u32() as usize).filter(|g| *g != 0) else { return false };
    font.loca(None).is_ok_and(|loca| loca.get_raw(glyph).zip(loca.get_raw(glyph + 1)).is_some_and(|(start, end)| end > start))
}

/// The glyph a font `program` maps `ch` to and its advance in ems, when it has one.
pub fn glyph_of(program: &[u8], ch: char) -> Option<(u16, f64)> {
    let glyph = FontRef::new(program).ok()?.charmap().map(ch).filter(|g| g.to_u32() != 0)?;
    let glyph = u16::try_from(glyph.to_u32()).ok()?;
    Some((glyph, glyph_advance(program, glyph)?))
}

/// The advance of a glyph of a font `program`, in ems.
pub fn glyph_advance(program: &[u8], glyph: u16) -> Option<f64> {
    let font = FontRef::new(program).ok()?;
    let em = f64::from(font.metrics(Size::unscaled(), LocationRef::default()).units_per_em).max(1.0);
    font.glyph_metrics(Size::unscaled(), LocationRef::default()).advance_width(skrifa::GlyphId::from(glyph)).map(|w| f64::from(w) / em)
}

/// How far up and down (negative) a font `program` reaches, in ems, as [`crate::pdf::Metrics`] reads it from the
/// descriptor [`embed_cut`] writes.
pub fn heights(program: &[u8]) -> Option<(f64, f64)> {
    let metrics = FontRef::new(program).ok()?.metrics(Size::unscaled(), LocationRef::default());
    let em = f64::from(metrics.units_per_em).max(1.0);
    Some(crate::pdf::text_heights(f64::from(metrics.ascent) / em, f64::from(metrics.descent) / em))
}

/// The glyphs that show `letters` in `program`, each with its letter; an error names one it lacks.
pub fn letter_glyphs(program: &[u8], letters: impl IntoIterator<Item = char>) -> Result<Vec<(String, skrifa::GlyphId)>, String> {
    let font = FontRef::new(program).map_err(|e| e.to_string())?;
    let charmap = font.charmap();
    letters
        .into_iter()
        .map(|c| {
            let glyph =
                charmap.map(c).filter(|g| g.to_u32() != 0).ok_or_else(|| format!("the font has no glyph for {c} (U+{:04X})", u32::from(c)))?;
            Ok((c.to_string(), glyph))
        })
        .collect()
}

/// Whether the stream `object` refers to decodes to `expected`.
fn stream_is(doc: &Document, object: Option<&Object>, expected: &[u8]) -> bool {
    object.is_some_and(|o| match doc.resolve(o).as_ref() {
        Object::Stream(s) => s.decoded_within(expected.len()).is_ok_and(|d| d == expected),
        _ => false,
    })
}

/// Full programs one embedding decodes at most while looking for its own. A real match passes
/// the cheap checks and decodes once; many candidates that pass them come from a hostile file.
const MAX_PROGRAM_DECODES: usize = 16;

/// Recognises the full program written for `bytes`: each candidate stream decodes at most once
/// and within `bytes.len()`, and at most [`MAX_PROGRAM_DECODES`] decode in all.
struct ProgramMatch<'a> {
    bytes: &'a [u8],
    known: HashMap<ObjRef, bool>,
    decodes: usize,
}

impl<'a> ProgramMatch<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, known: HashMap::new(), decodes: 0 }
    }

    /// Whether `r`, holding `object`, is the program.
    fn is(&mut self, doc: &Document, r: ObjRef, object: &Object) -> bool {
        if let Some(&known) = self.known.get(&r) {
            return known;
        }
        let found = match object {
            Object::Stream(s)
                if s.dict.get(b"PCFullFont").is_some()
                    && s.dict.get(b"Length1").and_then(|l| doc.resolve(l).as_int()) == i64::try_from(self.bytes.len()).ok()
                    && self.decodes < MAX_PROGRAM_DECODES =>
            {
                self.decodes = self.decodes.saturating_add(1);
                s.decoded_within(self.bytes.len()).is_ok_and(|data| data == self.bytes)
            }
            _ => false,
        };
        self.known.insert(r, found);
        found
    }

    /// Whether the resource's program is this one.
    fn written(&mut self, doc: &Document, w: &Written) -> bool {
        w.program.as_ref().is_some_and(|r| self.is(doc, r, &doc.get(r)))
    }
}

/// The program for `programs.bytes` that this page's `PCFull` resources, or else the first
/// objects of the document, already have.
fn existing_program(doc: &Document, fonts: &Dict, programs: &mut ProgramMatch) -> Option<Object> {
    written(doc, fonts)
        .find(|w| programs.written(doc, w))
        .map(|w| w.program)
        .or_else(|| doc.scan_objects().take(8192).find_map(|(r, o)| programs.is(doc, r, &o).then_some(Object::Ref(r))))
}

/// A `PCFull` resource that [`embed_mapping`] wrote.
struct Written {
    resource: String,
    top: Dict,
    cid: Dict,
    /// The reference to its full program.
    program: Object,
}

/// The `PCFull` resources in `fonts`, in order.
fn written<'a>(doc: &'a Document, fonts: &'a Dict) -> impl Iterator<Item = Written> + 'a {
    fonts.iter().filter(|(key, _)| key.starts_with(b"PCFull")).take(256).filter_map(move |(key, value)| {
        let top = doc.dict(value)?;
        let cid = doc.dict(doc.resolve(top.get(b"DescendantFonts")?).as_array()?.first()?)?;
        let descriptor = doc.dict(cid.get(b"FontDescriptor")?)?;
        let program = descriptor.get(b"FontFile2").or_else(|| descriptor.get(b"FontFile3")).filter(|p| matches!(p, Object::Ref(_)))?.clone();
        Some(Written { resource: String::from_utf8_lossy(key).into_owned(), top, cid, program })
    })
}

/// A resource in `fonts` that already is this embedding: the same font name, program, glyph map
/// and Unicode map. Editing the same text again reuses it instead of adding another copy.
fn same_resource(doc: &Document, fonts: &Dict, name: &str, programs: &mut ProgramMatch, glyph_map: &[u8], unicode: &[u8]) -> Option<String> {
    written(doc, fonts)
        .find(|w| {
            let glyphs = w.cid.get(b"CIDToGIDMap").or_else(|| w.top.get(b"Encoding"));
            w.top.name(b"BaseFont") == Some(name.as_bytes())
                && stream_is(doc, w.top.get(b"ToUnicode"), unicode)
                && stream_is(doc, glyphs, glyph_map)
                && programs.written(doc, w)
        })
        .map(|w| w.resource)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::Metrics;
    use pdfcraft_cos::Stream;

    /// Offset of a table in an sfnt, from its table directory.
    fn table(bytes: &[u8], tag: &[u8; 4]) -> usize {
        let count = usize::from(u16::from_be_bytes([bytes[4], bytes[5]]));
        (0..count)
            .map(|i| 12 + 16 * i)
            .find(|&r| &bytes[r..r + 4] == tag)
            .map(|r| u32::from_be_bytes(bytes[r + 8..r + 12].try_into().unwrap()) as usize)
            .unwrap()
    }

    /// The bundled Inter with its OS/2 `fsType` replaced.
    fn inter_with_fs_type(fs_type: u16) -> Vec<u8> {
        let mut bytes = include_bytes!("../../../assets/fonts/Inter-Regular.ttf").to_vec();
        let os2 = table(&bytes, b"OS/2");
        bytes[os2 + 8..os2 + 10].copy_from_slice(&fs_type.to_be_bytes());
        bytes
    }

    #[test]
    fn several_embedding_bits_resolve_to_the_least_restrictive() {
        // The TeX Gyre faces: Preview & Print and Editable.
        assert!(validate(&inter_with_fs_type(0x000C)).is_ok());
        assert!(validate(&inter_with_fs_type(0x000A)).is_ok(), "Editable over Restricted");
        assert!(validate(&inter_with_fs_type(0x0000)).is_ok(), "Installable");
        assert!(validate(&inter_with_fs_type(0x0008)).is_ok());
        assert!(validate(&inter_with_fs_type(0x0108)).is_ok(), "no subsetting: the full program is embedded anyway");
        for refused in [0x0002, 0x0004, 0x0006, 0x0208, 0x0200] {
            assert!(validate(&inter_with_fs_type(refused)).is_err(), "{refused:#06x}");
        }
    }

    #[test]
    fn full_unicode_embedding_keeps_outlines_advances_and_roundtrip_codes() {
        let bytes = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
        let mut doc = Document::new_empty();
        let mut fonts = Dict::new();
        let name = embed(&mut doc, &mut fonts, bytes, "Inter").unwrap();
        let font = doc.dict(fonts.get(name.as_bytes()).unwrap()).unwrap();
        let m = Metrics::from_dict(&doc, &font);
        let text = "Aé ΩЖ €";
        let codes = m.encode(text).unwrap();
        assert_eq!(m.decode(&codes), text);
        assert_eq!(crate::pdf::embedded_sfnt(&doc, &font).unwrap(), bytes);
        let sfnt = FontRef::new(bytes).unwrap();
        for (ch, (code, _)) in text.chars().zip(m.codes(&codes)) {
            let gid = sfnt.charmap().map(ch).unwrap();
            let w = sfnt.glyph_metrics(Size::unscaled(), LocationRef::default()).advance_width(gid).unwrap() as f64
                / f64::from(sfnt.metrics(Size::unscaled(), LocationRef::default()).units_per_em);
            assert!((m.width(code) - w).abs() < 1e-8);
        }
        let before = doc.object_numbers().len();
        assert!(embed(&mut doc, &mut fonts, b"broken font", "Broken").is_err());
        assert!(embed_mapping(&mut doc, &mut fonts, bytes, "Inter", &[("X".into(), skrifa::GlyphId::new(65_535))]).is_err());
        assert_eq!(doc.object_numbers().len(), before);
        let programs = || doc.scan_objects().filter(|(_, o)| matches!(o.as_ref(), Object::Stream(s) if s.dict.get(b"PCFullFont").is_some())).count();
        assert_eq!(programs(), 1);
        let mut second = Dict::new();
        embed(&mut doc, &mut second, bytes, "Inter").unwrap();
        assert_eq!(doc.scan_objects().filter(|(_, o)| matches!(o.as_ref(), Object::Stream(s) if s.dict.get(b"PCFullFont").is_some())).count(), 1);
        assert_eq!(face_key("ABCDEF+Droid-Sans-Fallback"), face_key("Droid Sans Fallback"));
    }

    /// A loaded font needs no open licence: the embedding setting its maker gave it decides.
    #[test]
    fn the_embedding_setting_alone_decides_about_a_loaded_font() {
        let without_licence = |fs_type| {
            let mut bytes = inter_with_fs_type(fs_type);
            // Every licence description (name ID 13) becomes another record.
            let at = table(&bytes, b"name");
            for i in 0..usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]])) {
                let id = at + 6 + i * 12 + 6;
                if bytes[id..id + 2] == [0, 13] {
                    bytes[id..id + 2].copy_from_slice(&[0, 200]);
                }
            }
            bytes
        };
        assert!(validate_document_input(&without_licence(0x0008)).is_ok());
        for refused in [0x0002, 0x0004, 0x0200] {
            assert!(validate_document_input(&without_licence(refused)).is_err(), "{refused:#06x}");
        }
    }
    #[test]
    fn embedding_the_same_text_again_reuses_its_resource_and_program() {
        let bytes = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
        let face = FontRef::new(bytes).unwrap();
        let glyph = |c| face.charmap().map(c).unwrap();
        let programs = |doc: &Document| {
            doc.scan_objects().filter(|(_, o)| matches!(o.as_ref(), Object::Stream(s) if s.dict.get(b"PCFullFont").is_some())).count()
        };
        // Objects before the program push it past the first 8192 that the document-wide search reads.
        let mut doc = Document::new_empty();
        for _ in 0..9000 {
            doc.add(Object::Null);
        }
        let mut fonts = Dict::new();
        let full = embed(&mut doc, &mut fonts, bytes, "Inter").unwrap();
        let objects = doc.scan_objects().count();
        assert_eq!(embed(&mut doc, &mut fonts, bytes, "Inter").unwrap(), full, "the same embedding is the same resource");
        let shaped = [("fi".to_string(), glyph('f')), ("é".to_string(), glyph('é'))];
        let first = embed_mapping(&mut doc, &mut fonts, bytes, "Inter", &shaped).unwrap();
        assert_ne!(first, full, "another mapping is another resource");
        assert_eq!(embed_mapping(&mut doc, &mut fonts, bytes, "Inter", &shaped).unwrap(), first);
        assert_eq!(embed_mapping(&mut doc, &mut fonts, bytes, "Inter", &shaped[..1]).map(|r| r != first), Ok(true), "a different mapping");
        assert_eq!(programs(&doc), 1, "one program for every mapping");
        assert_eq!(fonts.iter().count(), 3);
        assert!(doc.scan_objects().count() > objects);
        // Another writer may have compressed the streams since; the page still recognises them.
        for (r, o) in doc.scan_objects().collect::<Vec<_>>() {
            if let Object::Stream(st) = o.as_ref()
                && st.dict.get(b"Filter").is_none()
            {
                let data = st.decoded().unwrap();
                doc.set(r, Object::Stream(Stream::flate(st.dict.clone(), &data)));
            }
        }
        let objects = doc.scan_objects().count();
        assert_eq!(embed(&mut doc, &mut fonts, bytes, "Inter").unwrap(), full);
        assert_eq!(embed_mapping(&mut doc, &mut fonts, bytes, "Inter", &shaped).unwrap(), first);
        assert_eq!(doc.scan_objects().count(), objects, "nothing new is written");
        // A different program under the same name is not taken for this one.
        let other = include_bytes!("../../../assets/fonts/Inter-Medium.ttf");
        let mut more = fonts.clone();
        let medium = embed(&mut doc, &mut more, other, "Inter").unwrap();
        assert!(!fonts.contains(medium.as_bytes()), "{medium} is new");
        assert_eq!(programs(&doc), 2);
    }

    /// The letters of `text` cut from Liberation Serif for a page that names `name`.
    fn cut(doc: &mut Document, fonts: &mut Dict, elsewhere: &[ObjRef], stands_in_for: Option<&str>, text: &str) -> (String, Vec<u16>) {
        let face = crate::stand_in::bundled("LiberationSerif").unwrap();
        let cut = Cut { program: Program::Outside(face.bytes), name: "LiberationSerif", stands_in_for };
        embed_cut(doc, fonts, elsewhere, &cut, &letter_glyphs(face.bytes, text.chars()).unwrap()).unwrap()
    }

    fn font_objects(doc: &Document) -> usize {
        doc.scan_objects().filter(|(_, o)| o.as_dict().is_some_and(|d| d.name(b"Subtype") == Some(b"Type0"))).count()
    }

    #[test]
    fn a_cut_holds_the_letters_in_use_and_takes_more_without_renumbering_them() {
        let mut doc = Document::new_empty();
        let mut fonts = Dict::new();
        let (name, codes) = cut(&mut doc, &mut fonts, &[], None, "Zoë");
        assert_eq!(codes, [1, 2, 3]);
        let metrics = |doc: &Document, fonts: &Dict| Metrics::from_dict(doc, &doc.dict(fonts.get(name.as_bytes()).unwrap()).unwrap());
        let m = metrics(&doc, &fonts);
        assert_eq!((m.decode(&[0, 1, 0, 2, 0, 3]), m.encode("Q")), ("Zoë".into(), None));
        assert!(m.subset && m.base_font.ends_with("+LiberationSerif"), "{}", m.base_font);
        // A word costs a few kilobytes, not the 390 KB of the face.
        let size = |doc: &Document| {
            doc.scan_objects().filter_map(|(_, o)| if let Object::Stream(s) = o.as_ref() { Some(s.raw.len()) } else { None }).sum::<usize>()
        };
        assert!(size(&doc) < 40_000, "{} bytes", size(&doc));
        // The same letters again are the same font, and new ones join it.
        let objects = doc.scan_objects().count();
        assert_eq!(cut(&mut doc, &mut fonts, &[], None, "eZ").1, [4, 1]);
        assert_eq!((fonts.iter().count(), font_objects(&doc)), (1, 1), "still one font");
        let m = metrics(&doc, &fonts);
        assert_eq!((m.decode(&[0, 1, 0, 2, 0, 3]), m.encode("Ze")), ("Zoë".into(), Some(vec![0, 1, 0, 4])));
        let after = doc.scan_objects().count();
        assert_eq!(cut(&mut doc, &mut fonts, &[], None, "Ze").1, [1, 4]);
        assert_eq!(doc.scan_objects().count(), after, "nothing new for letters it has");
        assert!(after - objects <= 4, "extending rewrites the font in place");
    }

    #[test]
    fn a_cut_of_another_page_is_shared_and_a_stand_in_says_what_for() {
        let mut doc = Document::new_empty();
        let mut first = Dict::new();
        let (name, _) = cut(&mut doc, &mut first, &[], None, "ab");
        let known = first.get(name.as_bytes()).and_then(Object::as_ref).unwrap();
        let mut second = Dict::new();
        let (shared, codes) = cut(&mut doc, &mut second, &[known], None, "bc");
        assert_eq!((second.get(shared.as_bytes()).and_then(Object::as_ref), codes), (Some(known), vec![2, 3]));
        // The same program in another role is another font: its text belongs to the font it stands in for.
        let (stand_in, codes) = cut(&mut doc, &mut second, &[known], Some("ABCDEF+TimesNewRomanPSMT"), "b");
        assert_eq!(codes, [1]);
        let font = doc.dict(second.get(stand_in.as_bytes()).unwrap()).unwrap();
        assert_eq!(font.name(STANDS_IN_FOR), Some(b"TimesNewRomanPSMT".as_slice()));
        assert_eq!(font_objects(&doc), 2);
    }

    #[test]
    fn the_program_search_decodes_each_candidate_once_and_few_in_all() {
        let bytes = b"the program".as_slice();
        let decoy = |doc: &mut Document| {
            let mut d = Dict::new();
            d.set(b"PCFullFont".to_vec(), Object::Bool(true));
            d.set(b"Length1".to_vec(), Object::Int(bytes.len() as i64));
            doc.add(Object::Stream(Stream::flate(d, &[0; 4096])))
        };
        let resource = |doc: &mut Document, program: ObjRef| {
            let mut descriptor = Dict::new();
            descriptor.set(b"FontFile2".to_vec(), Object::Ref(program));
            let mut cid = Dict::new();
            cid.set(b"FontDescriptor".to_vec(), Object::Dict(descriptor));
            let mut top = Dict::new();
            top.set(b"DescendantFonts".to_vec(), Object::Array(vec![Object::Dict(cid)]));
            doc.add(Object::Dict(top))
        };
        // 200 resources sharing one decoy program decode it once.
        let mut doc = Document::new_empty();
        let shared = decoy(&mut doc);
        let mut fonts = Dict::new();
        for i in 0..200 {
            let r = resource(&mut doc, shared);
            fonts.set(format!("PCFull{i}").into_bytes(), Object::Ref(r));
        }
        let mut programs = ProgramMatch::new(bytes);
        assert_eq!(existing_program(&doc, &fonts, &mut programs), None);
        assert_eq!(programs.decodes, 1);
        // 100 distinct decoys decode a bounded number of times.
        let mut doc = Document::new_empty();
        let mut fonts = Dict::new();
        for i in 0..100 {
            let program = decoy(&mut doc);
            let r = resource(&mut doc, program);
            fonts.set(format!("PCFull{i}").into_bytes(), Object::Ref(r));
        }
        let mut programs = ProgramMatch::new(bytes);
        assert_eq!(existing_program(&doc, &fonts, &mut programs), None);
        assert_eq!(programs.decodes, MAX_PROGRAM_DECODES);
    }

    #[test]
    fn the_full_program_is_written_compressed_and_another_page_reuses_it() {
        let bytes = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
        let mut doc = Document::new_empty();
        let mut first = Dict::new();
        embed(&mut doc, &mut first, bytes, "Inter").unwrap();
        let program = || {
            doc.scan_objects()
                .find_map(|(_, o)| match o.as_ref() {
                    Object::Stream(s) if s.dict.get(b"PCFullFont").is_some() => Some(s.clone()),
                    _ => None,
                })
                .unwrap()
        };
        let stream = program();
        assert_eq!(stream.dict.name(b"Filter"), Some(b"FlateDecode".as_slice()));
        assert!(stream.raw.len() < bytes.len(), "{} of {} bytes", stream.raw.len(), bytes.len());
        assert_eq!(stream.decoded().unwrap(), bytes);
        // Another page's resources don't have it, so it is found among the document's objects.
        let objects = doc.scan_objects().count();
        let mut second = Dict::new();
        embed(&mut doc, &mut second, bytes, "Inter").unwrap();
        let programs = doc.scan_objects().filter(|(_, o)| matches!(o.as_ref(), Object::Stream(s) if s.dict.get(b"PCFullFont").is_some())).count();
        assert_eq!(programs, 1, "one program for both pages");
        assert!(doc.scan_objects().count() > objects, "the second page gets its own resource");
    }

    #[test]
    fn custom_cmap_wire_builders_round_trip_through_metrics_across_chunks_and_surrogates() {
        let mut doc = Document::new_empty();
        let mut cff_widths = std::collections::BTreeMap::new();
        let mut entries: Vec<(u16, u16, f64, String)> =
            vec![(1, 301, 512.0, "A".into()), (2, 302, 625.0, "é".into()), (3, 303, 750.0, "fi".into()), (4, 304, 880.0, "𠀋".into())];
        // Exceed the 100-entry CMap chunk size so multi-block begincidchar/beginbfchar output is exercised.
        for i in 5..=125u16 {
            let ch = char::from_u32(0x4E00 + u32::from(i)).unwrap();
            entries.push((i, 300 + i, 500.0 + f64::from(i), ch.to_string()));
        }
        for &(_, glyph, width, _) in &entries {
            cff_widths.insert(glyph, width);
        }
        let cid_mappings: Vec<_> = entries
            .iter()
            .map(|(cid, glyph, width, unicode)| CidMapping { cid: *cid, glyph: *glyph, width: *width, unicode: unicode.as_str() })
            .collect();
        let cid_encoding = build_cid_encoding_cmap(&cid_mappings);
        let to_unicode = build_to_unicode_cmap(&cid_mappings);
        let program = font_program_stream(&mut doc, b"OTTO", true);
        let descriptor = build_font_descriptor(&FontDescriptorSpec {
            font_name: "CustomCffTest",
            family: "CustomCffTest",
            italic_angle: 0.0,
            ascent: 800.0,
            descent: -200.0,
            cap_height: 700.0,
            bbox: [0.0, -200.0, 1000.0, 800.0],
            cff: true,
            program,
        });
        let desc = Object::Ref(doc.add(Object::Dict(descriptor)));
        let cid = build_cid_font_dict(&mut doc, "CustomCffTest", desc, true, cff_widths, Vec::new(), Vec::new());
        let descendant = Object::Ref(doc.add(Object::Dict(cid)));
        let top = build_type0_font_dict(&mut doc, "CustomCffTest", descendant, Some(cid_encoding.into_bytes()), to_unicode.into_bytes());

        let m = Metrics::from_dict(&doc, &top);
        for &(cid_code, glyph, width, ref expected) in &entries {
            let code = u32::from(cid_code);
            let bytes = cid_code.to_be_bytes();
            assert_eq!(m.decode(&bytes), *expected, "cid {cid_code} ToUnicode");
            assert_eq!(m.cid(code), u32::from(glyph), "cid {cid_code} PCGlyphs mapping");
            assert!((m.width(code) - width / 1000.0).abs() < 1e-8, "cid {cid_code} width");
        }
    }
}
