//! The fonts of a page for an editor on the screen. A page finds its glyphs by the codes of its text, an editor by
//! characters: here every code has a character of its own, and every character the page can be typed in has the glyph
//! the page draws for it. Type 1 and bare CFF programs, which editors can't read, are written anew as OpenType, outline
//! for outline.

use std::collections::{BTreeMap, HashMap};

use pdfcraft_cos::{DecodeBudget, Dict, Document, Object};
use skrifa::outline::OutlinePen;
use skrifa::raw::TableProvider as _;
use skrifa::raw::ps::{cff::CffFontRef, type1::Type1Font};
use skrifa::raw::types::Tag;
use skrifa::{FontRef, GlyphId, MetadataProvider as _};

use super::named::Named;
use super::{MAX_SFNT, Metrics, Reads, append_editor_cmap, descriptor_flags, dict, embedded_sfnt, has_mac_roman, only_char, simple_glyph};
/// The character that stands for the glyph a page draws for `code`, whatever that says: one of those kept for private use.
pub fn coded(code: u32) -> Option<char> {
    char::from_u32(0x10_0000_u32.checked_add(code)?)
}

/// The program of `font` for an editor to draw what the page shows: the glyph of every code of its text is that of the
/// character [`coded`] gives, and a character that is typed has the glyph the page draws for it. `None` when nothing can
/// be drawn. It is only for the screen, never written into a document.
pub fn shown_sfnt(doc: &Document, font: &Dict) -> Option<Vec<u8>> {
    let copy = embedded_sfnt(doc, font);
    shown_instead(doc, font, copy.as_deref(), &mut DecodeBudget::new(usize::MAX, 0)).or(copy)
}

/// [`shown_sfnt`] where that is another program than `copy`, what [`embedded_sfnt`] gives for `font`. It decodes against
/// `budget`.
pub fn shown_instead(doc: &Document, font: &Dict, copy: Option<&[u8]>, budget: &mut DecodeBudget) -> Option<Vec<u8>> {
    match copy {
        Some(copy) => completed(doc, font, copy, budget),
        None => rewritten(doc, font, budget),
    }
}

/// The font a composite one draws with.
fn descendant(doc: &Document, font: &Dict) -> Option<Dict> {
    dict(doc, font.get(b"DescendantFonts").and_then(|o| doc.resolve(o).as_array().and_then(|a| a.first()).cloned()).as_ref())
}

/// The first of the programs `keys` name in the descriptor of `font`.
fn program(doc: &Document, font: &Dict, keys: &[&[u8]], budget: &mut DecodeBudget) -> Option<Vec<u8>> {
    let descriptor = dict(doc, descendant(doc, font).as_ref().unwrap_or(font).get(b"FontDescriptor"))?;
    let mut reads = Reads::new(doc, budget);
    keys.iter().find_map(|key| {
        let object = doc.resolve(descriptor.get(key)?);
        let Object::Stream(stream) = object.as_ref() else { return None };
        reads.decode(stream, MAX_SFNT)
    })
}

/// An editor's table of characters has at most twice this many.
const MOST: usize = 32_000;

/// The glyphs of the codes of a font, by the characters [`coded`] gives them and by the ones they show. A character is
/// typed with the lowest of its codes, so that one counts. The font has `count` glyphs.
fn characters(metrics: &Metrics, count: u32, glyph: impl Fn(u32) -> Option<GlyphId>) -> BTreeMap<u32, GlyphId> {
    let mut found = BTreeMap::new();
    for code in 0..=if metrics.composite { 0xffff } else { 0xff } {
        let Some(glyph) = glyph(code).filter(|glyph| (1..count).contains(&glyph.to_u32()) && found.len() < MOST * 2) else { continue };
        let shown = metrics.text_of(code).and_then(|text| only_char(&text)).filter(|character| !character.is_control());
        for character in [coded(code), shown].into_iter().flatten() {
            found.entry(u32::from(character)).or_insert(glyph);
        }
    }
    found
}

/// The glyphs a composite font has for its character numbers: those of `/CIDToGIDMap`, else those `numbered` says.
fn glyphs_of_cids(
    doc: &Document,
    font: &Dict,
    budget: &mut DecodeBudget,
    numbered: Option<HashMap<u32, GlyphId>>,
) -> impl Fn(u32) -> Option<GlyphId> {
    let map = descendant(doc, font).and_then(|inner| inner.get(b"CIDToGIDMap").map(|map| doc.resolve(map)));
    let map = match map.as_deref() {
        Some(Object::Stream(stream)) => Reads::new(doc, budget).cid_map(stream),
        _ => None,
    };
    move |cid| {
        let Some(map) = &map else { return numbered.as_ref().map_or(Some(GlyphId::new(cid)), |known| known.get(&cid).copied()) };
        let at = usize::try_from(cid).ok()?.checked_mul(2)?;
        Some(GlyphId::from(u16::from_be_bytes(map.get(at..at.checked_add(2)?)?.try_into().ok()?)))
    }
}

/// The glyphs of a CFF program by the character numbers of its own, when it has them.
fn numbered(cff: &CffFontRef<'_>) -> Option<HashMap<u32, GlyphId>> {
    let charset = cff.charset().filter(|_| cff.is_cid())?;
    Some(charset.iter().map(|(glyph, number)| (u32::from(number.to_u16()), glyph)).collect())
}

/// `copy`, an editor's copy of the program of `font`, with the glyphs the page draws where it has others or none. `None`
/// when it has them all.
fn completed(doc: &Document, font: &Dict, copy: &[u8], budget: &mut DecodeBudget) -> Option<Vec<u8>> {
    let metrics = Metrics::from_dict_within(doc, font, budget);
    let own = program(doc, font, &[b"FontFile2", b"FontFile3"], budget).filter(|_| !metrics.glyphless && !metrics.past_allowance)?;
    let face = FontRef::from_index(&own, 0).ok()?;
    let count = u32::from(face.maxp().ok()?.num_glyphs());
    let shown = if metrics.composite {
        let cff = face.data_for_tag(Tag::new(b"CFF ")).and_then(|table| CffFontRef::new_cff(table.as_bytes(), 0, None).ok());
        let glyph_of = glyphs_of_cids(doc, font, budget, cff.as_ref().and_then(numbered));
        characters(&metrics, count, |code| glyph_of(metrics.cid(code)))
    } else {
        let (charmap, cmap) = (face.charmap(), face.cmap().ok());
        let plain = dict(doc, font.get(b"FontDescriptor")).is_some_and(|d| descriptor_flags(doc, &d) & 32 != 0);
        let remap = plain && cmap.as_ref().is_some_and(has_mac_roman);
        characters(&metrics, count, |code| simple_glyph(&charmap, cmap.as_ref(), &metrics.unicode, code, remap))
    };
    let known = FontRef::from_index(copy, 0).ok()?.charmap();
    if shown.iter().all(|(character, glyph)| known.map(*character) == Some(*glyph)) {
        return None;
    }
    let mut all: BTreeMap<u32, u32> = shown.iter().map(|(character, glyph)| (*character, glyph.to_u32())).collect();
    for (character, glyph) in known.mappings().take((MOST * 2).saturating_sub(all.len())) {
        all.entry(character).or_insert(glyph.to_u32());
    }
    let mut copy = copy.to_vec();
    append_editor_cmap(&mut copy, &all)?;
    readable(copy)
}

fn readable(font: Vec<u8>) -> Option<Vec<u8>> {
    FontRef::new(&font).is_ok_and(|font| font.charmap().mappings().next().is_some()).then_some(font)
}

/// The Type 1 or CFF program of `font` as an OpenType one of what its codes show.
fn rewritten(doc: &Document, font: &Dict, budget: &mut DecodeBudget) -> Option<Vec<u8>> {
    let metrics = Metrics::from_dict_within(doc, font, budget);
    if metrics.glyphless || metrics.past_allowance {
        return None;
    }
    let type1 = program(doc, font, &[b"FontFile"], budget).filter(|_| !metrics.composite);
    if let Some(program) = type1
        && let (Ok(type1), Some(named)) = (Type1Font::new(&program), Named::type1(&program))
    {
        let glyphs = named.glyphs(doc, font);
        return written(&characters(&metrics, type1.num_glyphs(), |code| glyphs.get(&code).copied()), &metrics, |glyph, pen| {
            type1.draw(glyph, Some(EM), pen).ok()
        });
    }
    let program = program(doc, font, &[b"FontFile3"], budget)?;
    let table = FontRef::from_index(&program, 0).ok().and_then(|face| face.data_for_tag(Tag::new(b"CFF ")));
    let bytes = table.as_ref().map_or(program.as_slice(), |table| table.as_bytes());
    let cff = CffFontRef::new_cff(bytes, 0, None).ok()?;
    let shown = if metrics.composite {
        let glyph_of = glyphs_of_cids(doc, font, budget, numbered(&cff));
        characters(&metrics, cff.num_glyphs(), |code| glyph_of(metrics.cid(code)))
    } else {
        let glyphs = Named::cff(bytes)?.glyphs(doc, font);
        characters(&metrics, cff.num_glyphs(), |code| glyphs.get(&code).copied())
    };
    let draw = |glyph, pen: &mut Outline| cff.draw(&cff.subfont(cff.subfont_index(glyph)?, &[]).ok()?, glyph, &[], Some(EM), pen).ok();
    written(&shown, &metrics, draw)
}

/// The units a [`written`] font has for the size of its text.
const EM: f32 = 1000.0;

/// An OpenType font in which these characters have the glyphs `draw` draws. It says how far a glyph moves the pen, when its
/// program does, and `None` when it can't draw it.
fn written(shown: &BTreeMap<u32, GlyphId>, metrics: &Metrics, draw: impl Fn(GlyphId, &mut Outline) -> Option<Option<f32>>) -> Option<Vec<u8>> {
    let mut outlines = vec![Outline::default()];
    let mut numbers: HashMap<GlyphId, u32> = HashMap::new();
    let mut cmap = BTreeMap::new();
    for (character, glyph) in shown {
        let number = match numbers.get(glyph) {
            Some(number) => *number,
            None => {
                let mut outline = Outline::default();
                let Some(advance) = draw(*glyph, &mut outline) else { continue };
                outline.advance = advance.unwrap_or(0.0);
                let number = u32::try_from(outlines.len()).ok()?;
                outlines.push(outline);
                numbers.insert(*glyph, number);
                number
            }
        };
        cmap.insert(*character, number);
    }
    let mut font = opentype(&outlines, [metrics.ascent, metrics.descent])?;
    append_editor_cmap(&mut font, &cmap)?;
    readable(font)
}

/// A glyph as the instructions of a CFF table.
#[derive(Default)]
struct Outline {
    code: Vec<u8>,
    /// Where the pen is, in parts of 65 536 of a unit, the finest a CFF table counts.
    at: [i64; 2],
    advance: f32,
}

impl Outline {
    /// Writes how far it is to each of `points` from the one before.
    fn to(&mut self, points: &[[f32; 2]]) {
        for point in points {
            for (at, to) in self.at.iter_mut().zip(point) {
                let by = ((f64::from(*to) * 65_536.0).round() as i64).saturating_sub(*at) as i32;
                *at = at.saturating_add(i64::from(by));
                self.code.push(255);
                self.code.extend(by.to_be_bytes());
            }
        }
    }
}

impl OutlinePen for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.to(&[[x, y]]);
        self.code.push(21);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.to(&[[x, y]]);
        self.code.push(5);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let [x0, y0] = self.at.map(|v| v as f32 / 65_536.0);
        let near = |end: f32, control: f32| end + (control - end) * 2.0 / 3.0;
        self.curve_to(near(x0, cx), near(y0, cy), near(x, cx), near(y, cy), x, y);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.to(&[[ax, ay], [bx, by], [x, y]]);
        self.code.push(8);
    }

    /// The next move, or the end of the glyph, closes the line.
    fn close(&mut self) {}
}

/// An OpenType font without a table of characters. `heights` say how far up and down it reaches, in sizes.
fn opentype(outlines: &[Outline], heights: [f64; 2]) -> Option<Vec<u8>> {
    let count = u16::try_from(outlines.len()).ok()?;
    let units = |v: f64| (v * f64::from(EM)).round().clamp(-32_768.0, 32_767.0) as i16;
    let advances: Vec<u16> = outlines.iter().map(|outline| outline.advance.round().clamp(0.0, 65_535.0) as u16).collect();
    let words = |words: &[u16]| words.iter().flat_map(|word| word.to_be_bytes()).collect::<Vec<u8>>();
    let [up, down] = heights.map(|height| units(height) as u16);
    // Version, revision, checksum, magic number, flags, units, two dates, the box around all glyphs, style, smallest size,
    // direction, two formats.
    let head = [words(&[1, 0, 0, 0, 0, 0, 0x5f0f, 0x3cf5, 0, EM as u16]), vec![0; 16], words(&[0, down, EM as u16, up, 0, 8, 2, 0, 0])].concat();
    let widest = advances.iter().copied().max().unwrap_or(0);
    let hhea = words(&[1, 0, up, down, 0, widest, 0, 0, widest, 1, 0, 0, 0, 0, 0, 0, 0, count]);
    let hmtx = advances.iter().flat_map(|advance| words(&[*advance, 0])).collect();
    let tables = [(b"CFF ", cff(outlines)?), (b"head", head), (b"hhea", hhea), (b"hmtx", hmtx), (b"maxp", words(&[0, 0x5000, count]))];
    let mut font = b"OTTO".to_vec();
    font.extend(words(&[tables.len() as u16, 64, 2, 16]));
    let mut at = u32::try_from(12 + tables.len() * 16).ok()?;
    for (tag, table) in &tables {
        let length = u32::try_from(table.len()).ok()?;
        font.extend_from_slice(*tag);
        [0, at, length].iter().for_each(|v| font.extend(v.to_be_bytes()));
        at = at.checked_add(length.next_multiple_of(4))?;
    }
    for (_, table) in tables {
        font.extend(table);
        font.resize(font.len().next_multiple_of(4), 0);
    }
    Some(font)
}

/// A CFF table of `outlines`: a header, a name, where the glyphs are, no texts, no shared instructions, the glyphs.
fn cff(outlines: &[Outline]) -> Option<Vec<u8>> {
    let index = |items: &[Vec<u8>]| -> Option<Vec<u8>> {
        let mut out = u16::try_from(items.len()).ok()?.to_be_bytes().to_vec();
        let mut at = 1_u32;
        out.push(4);
        out.extend(at.to_be_bytes());
        for item in items {
            at = at.checked_add(u32::try_from(item.len()).ok()?)?;
            out.extend(at.to_be_bytes());
        }
        items.iter().for_each(|item| out.extend(item));
        Some(out)
    };
    let number = |n: usize| u32::try_from(n).ok().map(|n| [&[29][..], &n.to_be_bytes()].concat());
    // The numbers in it take the same room whatever they are.
    let before = |glyphs: usize| -> Option<Vec<u8>> {
        let top = [number(glyphs)?, vec![17], number(0)?, number(glyphs)?, vec![18]].concat();
        Some([vec![1, 0, 4, 4], index(&[b"Shown".to_vec()])?, index(&[top])?, vec![0; 4]].concat())
    };
    let glyphs: Vec<Vec<u8>> = outlines.iter().map(|outline| [&outline.code[..], &[14]].concat()).collect();
    Some([before(before(0)?.len())?, index(&glyphs)?].concat())
}
#[cfg(test)]
mod tests {
    use pdfcraft_cos::{Dict, Document, Object, Stream};
    use skrifa::instance::{LocationRef, Size};
    use skrifa::{FontRef, MetadataProvider as _};

    use super::super::named::tests::{cff, differing, subset, type1};
    use super::{coded, shown_sfnt};

    /// How wide and how high `c` is drawn, and how far it moves the pen, in thousandths of the size.
    fn drawn(program: &[u8], c: char) -> Option<[f32; 3]> {
        let font = FontRef::new(program).unwrap();
        let glyph = font.charmap().map(c)?;
        let mut pen = Bounds::default();
        let at = skrifa::outline::DrawSettings::unhinted(Size::new(1000.0), LocationRef::default());
        font.outline_glyphs().get(glyph)?.draw(at, &mut pen).unwrap();
        let advance = font.glyph_metrics(Size::new(1000.0), LocationRef::default()).advance_width(glyph)?;
        Some([pen.0[2] - pen.0[0], pen.0[3] - pen.0[1], advance])
    }

    #[derive(Default)]
    struct Bounds([f32; 4]);

    impl skrifa::outline::OutlinePen for Bounds {
        fn move_to(&mut self, x: f32, y: f32) {
            self.0 = [self.0[0].min(x), self.0[1].min(y), self.0[2].max(x), self.0[3].max(y)];
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.move_to(x, y);
        }
        fn quad_to(&mut self, _: f32, _: f32, x: f32, y: f32) {
            self.move_to(x, y);
        }
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, x: f32, y: f32) {
            self.move_to(x, y);
        }
        fn close(&mut self) {}
    }

    /// Gives `font` a `/ToUnicode` with these entries.
    fn meaning(doc: &mut Document, font: &mut Dict, entries: &str) {
        let count = entries.matches('<').count() / 2;
        let cmap = format!("{count} beginbfchar {entries} endbfchar");
        let cmap = doc.add(Object::Stream(Stream::flate(Dict::new(), cmap.as_bytes())));
        font.set(b"ToUnicode".to_vec(), Object::Ref(cmap));
    }

    /// The fonts TeX and Adobe's programs write.
    #[test]
    fn type_1_and_cff_letters_look_on_the_screen_as_on_the_page() {
        for (file, program, third) in [("FontFile", type1(&["a", "b", "f_i"], "/Encoding StandardEncoding def"), "f_i"), ("FontFile3", cff(), "odd")]
        {
            let (mut doc, mut font) = subset(file, &program, Some(differing(97, &["a", "b", third])));
            // The page's text is what its codes mean, whatever the glyphs are called.
            meaning(&mut doc, &mut font, "<61> <0061> <62> <03A9> <63> <00660069>");
            let shown = shown_sfnt(&doc, &font).unwrap_or_else(|| panic!("{file} can be drawn"));
            let width = if file == "FontFile" { 500.0 } else { 0.0 };
            assert_eq!(drawn(&shown, 'a'), Some([400.0, 100.0, width]), "{file}");
            assert_eq!(drawn(&shown, 'Ω'), Some([400.0, 200.0, width]), "{file}");
            assert_eq!(drawn(&shown, coded(99).unwrap()), Some([400.0, 300.0, width]), "{file}: one glyph for two letters");
            assert_eq!(drawn(&shown, 'b'), None, "{file}: no code of the page means b");
        }
    }

    /// A program an editor can read is found by its own table of characters. A page needn't mean the same by its codes.
    #[test]
    fn a_letter_has_the_glyph_of_its_code() {
        let original = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf");
        let own = FontRef::new(original).unwrap().charmap();
        let (mut doc, mut font) = subset("FontFile2", original, Some(Object::name("WinAnsiEncoding")));
        font.set(b"Subtype".to_vec(), Object::name("TrueType"));
        meaning(&mut doc, &mut font, "<41> <03A9> <42> <00660069> <43> <0043>");
        let shown = shown_sfnt(&doc, &font).unwrap();
        let shown = FontRef::new(&shown).unwrap().charmap();
        assert_eq!(shown.map('Ω'), own.map('A'), "the page draws an A and says it is an Omega");
        assert_eq!([0x41, 0x42].map(|code| shown.map(coded(code).unwrap())), [own.map('A'), own.map('B')]);
        assert_eq!((shown.map('C'), shown.map('ж')), (own.map('C'), own.map('ж')), "the rest stays");
    }

    /// Fonts with more letters than a byte counts, as InDesign writes: codes, then numbers, then glyphs.
    #[test]
    fn a_composite_font_draws_its_own_letters() {
        let (mut doc, simple) = subset("FontFile3", &cff(), None);
        let mut inner = Dict::new();
        inner.set(b"Subtype".to_vec(), Object::name("CIDFontType0"));
        inner.set(b"FontDescriptor".to_vec(), simple.get(b"FontDescriptor").unwrap().clone());
        let mut font = Dict::new();
        font.set(b"Subtype".to_vec(), Object::name("Type0"));
        font.set(b"BaseFont".to_vec(), Object::name("ABCDEF+Sample"));
        font.set(b"Encoding".to_vec(), Object::name("Identity-H"));
        font.set(b"DescendantFonts".to_vec(), Object::Array(vec![Object::Dict(inner)]));
        meaning(&mut doc, &mut font, "<0001> <0078> <0003> <0079>");
        let shown = shown_sfnt(&doc, &font).expect("it can be drawn");
        let high = |c: Option<char>| drawn(&shown, c?).map(|size| size[1]);
        assert_eq!([Some('x'), Some('y'), Some('z'), coded(2)].map(high), [Some(100.0), Some(300.0), None, Some(200.0)]);
    }
}
