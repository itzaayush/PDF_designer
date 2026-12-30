//! Pages for tests, written the way word processors and browsers write them: composite fonts
//! that hold only the glyphs their text used, numbered by glyph id.

use std::collections::BTreeMap;

use pdfcraft_cos::{Dict, Document, Object, Stream};
use skrifa::MetadataProvider as _;

/// The bundled face the test subsets are cut from.
pub(crate) const INTER: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf");

/// The glyph id of `ch` in `program`.
fn glyph(program: &[u8], ch: char) -> u16 {
    let face = skrifa::FontRef::new(program).unwrap();
    u16::try_from(face.charmap().map(ch).unwrap_or_else(|| panic!("no glyph for {ch}")).to_u32()).unwrap()
}

/// `text` as the two-byte glyph ids of `program`, in hexadecimal.
pub(crate) fn codes(program: &[u8], text: &str) -> String {
    text.chars().map(|c| format!("{:04X}", glyph(program, c))).collect()
}

/// A Type 0 font named `base_font` that holds only the glyphs of `text`.
pub(crate) fn subset_font(doc: &mut Document, program: &[u8], base_font: &str, text: &str) -> Object {
    let face = skrifa::FontRef::new(program).unwrap();
    let size = skrifa::instance::Size::unscaled();
    let at = skrifa::instance::LocationRef::default();
    let em = f64::from(face.metrics(size, at).units_per_em);
    let glyphs: BTreeMap<u16, char> = text.chars().filter(|c| *c != '\n').map(|c| (glyph(program, c), c)).collect();
    let small = pdfcraft_fonts::glyph_trim::keep_glyphs(program, &glyphs.keys().copied().collect()).unwrap();
    let file = Object::Ref(doc.add(Object::Stream(Stream::flate(Dict::new(), &small))));
    let mut descriptor = Dict::new();
    descriptor.set(b"Type".to_vec(), Object::name("FontDescriptor"));
    descriptor.set(b"FontName".to_vec(), Object::name(base_font));
    descriptor.set(b"Flags".to_vec(), Object::Int(4));
    descriptor.set(b"FontFile2".to_vec(), file);
    let widths = glyphs.keys().flat_map(|g| {
        let width = f64::from(face.glyph_metrics(size, at).advance_width(skrifa::GlyphId::new(u32::from(*g))).unwrap()) * 1000.0 / em;
        [Object::Int(i64::from(*g)), Object::Array(vec![Object::Real(width)])]
    });
    let mut cid = Dict::new();
    cid.set(b"Type".to_vec(), Object::name("Font"));
    cid.set(b"Subtype".to_vec(), Object::name("CIDFontType2"));
    cid.set(b"BaseFont".to_vec(), Object::name(base_font));
    cid.set(b"CIDToGIDMap".to_vec(), Object::name("Identity"));
    cid.set(b"W".to_vec(), Object::Array(widths.collect()));
    cid.set(b"FontDescriptor".to_vec(), Object::Ref(doc.add(Object::Dict(descriptor))));
    let map: String = glyphs.iter().map(|(g, c)| format!("<{g:04X}> <{:04X}>\n", u32::from(*c))).collect();
    let map = format!("1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n{} beginbfchar\n{map}endbfchar\n", glyphs.len());
    let mut font = Dict::new();
    font.set(b"Type".to_vec(), Object::name("Font"));
    font.set(b"Subtype".to_vec(), Object::name("Type0"));
    font.set(b"BaseFont".to_vec(), Object::name(base_font));
    font.set(b"Encoding".to_vec(), Object::name("Identity-H"));
    font.set(b"DescendantFonts".to_vec(), Object::Array(vec![Object::Ref(doc.add(Object::Dict(cid)))]));
    font.set(b"ToUnicode".to_vec(), Object::Ref(doc.add(Object::Stream(Stream::from_raw(Dict::new(), map.into_bytes())))));
    Object::Ref(doc.add(Object::Dict(font)))
}

/// Adds a page to `doc` that shows `content` with `fonts` (resource names and font objects).
pub(crate) fn add_page(doc: &mut Document, fonts: &[(&str, Object)], content: &str) {
    let tree = pdfcraft_cos::ObjRef::new(2, 0);
    let mut page = Dict::new();
    let mut named = Dict::new();
    for (name, font) in fonts {
        named.set(name.as_bytes().to_vec(), font.clone());
    }
    let mut resources = Dict::new();
    resources.set(b"Font".to_vec(), Object::Dict(named));
    page.set(b"Type".to_vec(), Object::name("Page"));
    page.set(b"Parent".to_vec(), Object::Ref(tree));
    page.set(b"MediaBox".to_vec(), Object::Array([0, 0, 612, 792].map(Object::Int).to_vec()));
    page.set(b"Resources".to_vec(), Object::Dict(resources));
    let content = doc.add(Object::Stream(Stream::flate(Dict::new(), content.as_bytes())));
    page.set(b"Contents".to_vec(), Object::Ref(content));
    let page = doc.add(Object::Dict(page));
    let mut pages = doc.get(tree).as_dict().unwrap().clone();
    let mut kids = pages.get(b"Kids").and_then(|k| k.as_array().cloned()).unwrap_or_default();
    kids.push(Object::Ref(page));
    pages.set(b"Count".to_vec(), Object::Int(kids.len() as i64));
    pages.set(b"Kids".to_vec(), Object::Array(kids));
    doc.set(tree, Object::Dict(pages));
}

/// A document without pages, for [`add_page`].
pub(crate) fn no_pages() -> Document {
    crate::tests::build(&["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [] /Count 0 >>"])
}

/// The rows of `text` (one a line), 12 points on 72, 700 and 15 points apart, in `program`'s glyphs
/// shown with the font resource `font`. Each row is its own text object, as word processors write them.
pub(crate) fn rows(program: &[u8], font: &str, text: &str) -> String {
    let row = |(i, row): (usize, &str)| format!("BT /{font} 12 Tf 1 0 0 1 72 {} Tm <{}> Tj ET\n", 700 - 15 * i, codes(program, row));
    text.lines().enumerate().map(row).collect()
}

/// A page whose rows `text` are shown in a subset of Inter that calls itself `base_font`.
pub(crate) fn subset_page(base_font: &str, text: &str) -> Document {
    let mut doc = no_pages();
    let font = subset_font(&mut doc, INTER, base_font, text);
    add_page(&mut doc, &[("F1", font)], &rows(INTER, "F1", text));
    doc
}
