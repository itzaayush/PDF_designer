//! The glyphs of font programs that name them: Type 1 (`/FontFile`, as TeX writes) and bare CFF
//! (`/FontFile3`, as Adobe's programs write).

use std::collections::HashMap;

use pdfcraft_cos::{Dict, Document, Object};
use skrifa::GlyphId;
use skrifa::raw::ps::{cff::CffFontRef, type1::Type1Font};

use super::{MAX_SFNT, Reads, glyph_unicode, named_base_table};

/// What a program can draw: its glyphs by name, and the codes its own encoding gives them.
pub(super) struct Named {
    names: HashMap<String, GlyphId>,
    /// The name its own encoding gives each code it has a glyph for. `None` when the program has no encoding.
    own: Option<HashMap<u32, String>>,
}

impl Named {
    pub(super) fn type1(program: &[u8]) -> Option<Self> {
        let font = Type1Font::new(program).ok()?;
        let names = font.glyph_names().map(|(glyph, name)| (name.to_owned(), glyph)).collect();
        let own = font.encoding().map(|own| encoded(|code| Some((own.map(code)?, own.glyph_name(code)?.to_owned()))));
        Some(Self { names, own })
    }

    pub(super) fn cff(program: &[u8]) -> Option<Self> {
        let font = CffFontRef::new_cff(program, 0, None).ok().filter(|font| !font.is_cid())?;
        let name = |sid| font.string(sid).map(|name| String::from_utf8_lossy(name).into_owned());
        let charset = font.charset()?;
        let names = charset.iter().filter_map(|(glyph, sid)| Some((name(sid)?, glyph))).collect();
        let named = |glyph: GlyphId| Some((glyph, charset.string_id(glyph).ok().and_then(name)?));
        let own = font.encoding().map(|own| encoded(|code| named(own.map(code)?)));
        Some(Self { names, own })
    }

    /// The program of simple font `font`, when it is one that names its glyphs.
    pub(super) fn of(doc: &Document, font: &Dict, reads: &mut Reads<'_>) -> Option<Self> {
        let descriptor = doc.dict(font.get(b"FontDescriptor")?)?;
        let mut program = |key: &[u8]| {
            let object = doc.resolve(descriptor.get(key)?);
            let Object::Stream(stream) = object.as_ref() else { return None };
            reads.decode(stream, MAX_SFNT)
        };
        program(b"FontFile").and_then(|bytes| Self::type1(&bytes)).or_else(|| Self::cff(&program(b"FontFile3")?))
    }

    /// What the codes of the program's own encoding show, by the names of their glyphs. `None` where few names are known:
    /// then the names only number the glyphs.
    pub(super) fn texts(&self) -> Option<HashMap<u32, String>> {
        let own = self.own.as_ref()?;
        let texts: HashMap<u32, String> = own.iter().filter_map(|(code, name)| Some((*code, text_of(name)?))).collect();
        (texts.len() * 2 > own.len()).then_some(texts)
    }

    /// The glyphs the codes of simple font `font` draw. A code draws the glyph `/Differences` names, else the one its
    /// base encoding names, else the one the program's own encoding gives it.
    pub(super) fn glyphs(&self, doc: &Document, font: &Dict) -> HashMap<u32, GlyphId> {
        let encoding = font.get(b"Encoding").map(|e| doc.resolve(e));
        let (base, differences) = match encoding.as_deref() {
            Some(Object::Name(name)) => (Some(name.clone()), HashMap::new()),
            Some(Object::Dict(dict)) => (dict.name(b"BaseEncoding").map(<[u8]>::to_vec), differences(doc, dict)),
            _ => (None, HashMap::new()),
        };
        // The no-break space and the soft hyphen are drawn as the space and the hyphen.
        let plain = |c: char| match c {
            '\u{a0}' => ' ',
            '\u{ad}' => '-',
            c => c,
        };
        let mut characters: HashMap<char, GlyphId> = HashMap::new();
        for (character, glyph) in self.names.iter().filter_map(|(name, glyph)| Some((plain(glyph_unicode(name)?), *glyph))) {
            characters.entry(character).and_modify(|known| *known = glyph.min(*known)).or_insert(glyph);
        }
        let named = named_base_table(base.as_deref());
        let table = named.unwrap_or(&crate::encodings::STANDARD);
        let drawn = |code: u32| match (differences.get(&code), &self.own) {
            (Some(name), _) => self.names.get(name).copied(),
            (None, Some(own)) if named.is_none() => self.names.get(own.get(&code)?).copied(),
            (None, _) => {
                let character = table.get(code as usize).copied().filter(|c| *c != 0).and_then(char::from_u32)?;
                characters.get(&plain(character)).copied()
            }
        };
        (0..=255u32).filter_map(|code| Some((code, drawn(code)?))).collect()
    }

    /// The codes of simple font `font` this program has a glyph for. `None` when no code finds one: then the names say
    /// nothing about the codes.
    pub(super) fn codes(&self, doc: &Document, font: &Dict) -> Option<[u64; 4]> {
        let mut bits = [0u64; 4];
        for code in self.glyphs(doc, font).into_keys() {
            if let Some(word) = bits.get_mut(code as usize / 64) {
                *word |= 1u64 << (code % 64);
            }
        }
        (bits != [0; 4]).then_some(bits)
    }
}

/// The codes `glyph` has a glyph for, each with its name.
fn encoded(glyph: impl Fn(u8) -> Option<(GlyphId, String)>) -> HashMap<u32, String> {
    let known =
        |code: u8| glyph(code).filter(|(glyph, name)| *glyph != GlyphId::NOTDEF && name != ".notdef").map(|(_, name)| (u32::from(code), name));
    (0..=255u8).filter_map(known).collect()
}

/// What the glyph called `name` shows: by the names of Latin letters, else by the Adobe Glyph List.
fn text_of(name: &str) -> Option<String> {
    let listed = || Some(read_fonts::ps::agl::name_to_chars(name).collect::<String>()).filter(|text| !text.is_empty());
    super::glyph_text(name).or_else(listed)
}

/// The glyph names `/Differences` gives codes.
fn differences(doc: &Document, encoding: &Dict) -> HashMap<u32, String> {
    let list = encoding.get(b"Differences").map(|d| doc.resolve(d));
    let mut code = 0u32;
    let mut names = HashMap::new();
    for item in list.as_deref().and_then(Object::as_array).into_iter().flatten() {
        match item {
            Object::Int(n) => code = u32::try_from((*n).max(0)).unwrap_or(u32::MAX),
            Object::Name(name) => {
                names.insert(code, String::from_utf8_lossy(name).into_owned());
                code = code.saturating_add(1);
            }
            _ => {}
        }
    }
    names
}

#[cfg(test)]
pub(super) mod tests {
    use pdfcraft_cos::{Dict, Document, Object, Stream};

    use crate::pdf::Metrics;

    /// `data` encrypted as Type 1 programs are, behind four bytes of padding.
    fn sealed(data: &[u8], mut key: u16) -> Vec<u8> {
        let plain = [0u8; 4].iter().chain(data);
        plain
            .map(|byte| {
                let sealed = byte ^ (key >> 8) as u8;
                key = (u16::from(sealed).wrapping_add(key)).wrapping_mul(52845).wrapping_add(22719);
                sealed
            })
            .collect()
    }

    /// A number of a glyph's program.
    fn number(n: i32) -> Vec<u8> {
        match n {
            -107..=107 => vec![(n + 139) as u8],
            108..=1131 => vec![((n - 108) / 256 + 247) as u8, ((n - 108) % 256) as u8],
            _ => vec![((-n - 108) / 256 + 251) as u8, ((-n - 108) % 256) as u8],
        }
    }

    /// The outline of glyph number `nth`: a box 400 wide, and 100 high for the first, 200 for the next.
    fn boxed(nth: usize) -> Vec<u8> {
        let steps = [(0, None), (0, Some(21)), (400, Some(6)), (100 * nth as i32, Some(7)), (-400, Some(6))];
        steps.into_iter().flat_map(|(n, op)| number(n).into_iter().chain(op)).collect()
    }

    /// A Type 1 program with these glyphs, each 500 wide and a [`boxed`] one, whose encoding is `encoding`.
    pub(in crate::pdf) fn type1(names: &[&str], encoding: &str) -> Vec<u8> {
        let mut private =
            format!("dup /Private 8 dict dup begin /lenIV 4 def 2 index /CharStrings {} dict dup begin\n", names.len() + 1).into_bytes();
        for (nth, name) in [".notdef"].iter().chain(names).enumerate() {
            let glyph = sealed(&[number(0), number(500), vec![13], boxed(nth), vec![9, 14]].concat(), 4330);
            private.extend(format!("/{name} {} RD ", glyph.len()).bytes());
            private.extend(&glyph);
            private.extend(b" ND\n");
        }
        private.extend(b"end end readonly put noaccess put dup /FontName get exch definefont pop mark currentfile closefile\n");
        let mut program = format!(
            "%!PS-AdobeFont-1.0: Sample 1.0\n11 dict begin\n/FontType 1 def\n/FontMatrix [0.001 0 0 0.001 0 0] readonly def\n\
             /FontName /Sample def\n/FontBBox {{0 0 500 700}} readonly def\n{encoding}\ncurrentdict end\ncurrentfile eexec\n"
        )
        .into_bytes();
        program.extend(sealed(&private, 55665));
        program.extend(b"\n0000000000000000000000000000000000000000000000000000000000000000\ncleartomark\n");
        program
    }

    fn index(items: &[Vec<u8>]) -> Vec<u8> {
        let mut out = (items.len() as u16).to_be_bytes().to_vec();
        out.push(1);
        let mut at = 1u8;
        out.push(at);
        for item in items {
            at += item.len() as u8;
            out.push(at);
        }
        items.iter().for_each(|item| out.extend(item));
        out
    }

    /// A bare CFF program with a, b and a glyph called `odd`, [`boxed`] ones, in the standard encoding.
    pub(in crate::pdf) fn cff() -> Vec<u8> {
        let number = |n: usize| [vec![28], (n as i16).to_be_bytes().to_vec()].concat();
        // The strings the standard names of a and b have, and the first of the program's own.
        let charset: Vec<u8> = [vec![0], [66u16, 67, 391].iter().flat_map(|sid| sid.to_be_bytes()).collect()].concat();
        let head = |charset: usize, glyphs: usize| {
            let top = [number(charset), vec![15], number(glyphs), vec![17]].concat();
            [vec![1, 0, 4, 1], index(&[b"Sample".to_vec()]), index(&[top]), index(&[b"odd".to_vec()]), vec![0, 0]].concat()
        };
        let at = head(0, 0).len();
        let glyphs: Vec<Vec<u8>> = (0..4).map(|nth| [boxed(nth), vec![14]].concat()).collect();
        [head(at, at + charset.len()), charset, index(&glyphs)].concat()
    }

    /// The metrics of a [`subset`].
    fn metrics(file: &str, program: &[u8], encoding: Option<Object>) -> Metrics {
        let (doc, font) = subset(file, program, encoding);
        Metrics::from_dict(&doc, &font)
    }

    /// A subset font over `program`, which gives every code a width, as its producers do.
    pub(in crate::pdf) fn subset(file: &str, program: &[u8], encoding: Option<Object>) -> (Document, Dict) {
        let mut doc = Document::new_empty();
        let program = doc.add(Object::Stream(Stream::flate(Dict::new(), program)));
        let mut descriptor = Dict::new();
        descriptor.set(b"Flags".to_vec(), Object::Int(4));
        descriptor.set(file.as_bytes().to_vec(), Object::Ref(program));
        let mut font = Dict::new();
        font.set(b"Subtype".to_vec(), Object::name("Type1"));
        font.set(b"BaseFont".to_vec(), Object::name("ABCDEF+Sample"));
        font.set(b"FirstChar".to_vec(), Object::Int(0));
        font.set(b"Widths".to_vec(), Object::Array(vec![Object::Int(500); 256]));
        font.set(b"FontDescriptor".to_vec(), Object::Dict(descriptor));
        if let Some(encoding) = encoding {
            font.set(b"Encoding".to_vec(), encoding);
        }
        (doc, font)
    }

    pub(in crate::pdf) fn differing(from: i64, names: &[&str]) -> Object {
        let mut encoding = Dict::new();
        let names = names.iter().map(|name| Object::name(name));
        encoding.set(b"Differences".to_vec(), Object::Array(std::iter::once(Object::Int(from)).chain(names).collect()));
        Object::Dict(encoding)
    }

    #[test]
    fn a_letter_a_type_1_subset_left_out_is_not_typed_in_it() {
        let program = type1(&["a", "b", "fi"], "/Encoding StandardEncoding def");
        for encoding in [Some(Object::name("WinAnsiEncoding")), Some(differing(97, &["a", "b", "c"])), None] {
            let m = metrics("FontFile", &program, encoding.clone());
            assert_eq!(m.encode("ab").as_deref(), Some(&b"ab"[..]), "{encoding:?}");
            assert_eq!(m.encode("c"), None, "{encoding:?}: it has a width and a code, but no glyph");
            assert_eq!(m.encode(" "), None, "{encoding:?}: a space it has no glyph for is a gap");
            assert_eq!(m.text_of(99).as_deref(), encoding.is_some().then_some("c"), "{encoding:?}: the encoding says what a code means");
        }
    }

    /// TeX leaves `/Encoding` out where the program's own encoding will do.
    #[test]
    fn a_type_1_programs_own_encoding_gives_its_codes() {
        let own = "/Encoding 256 array\n0 1 255 {1 index exch /.notdef put} for\ndup 97 /b put\ndup 98 /a put\nreadonly def";
        let m = metrics("FontFile", &type1(&["a", "b"], own), None);
        let has = |code: u32| m.glyph_codes.is_some_and(|bits| bits[code as usize / 64] >> (code % 64) & 1 == 1);
        assert_eq!([97, 98, 99].map(has), [true, true, false]);
    }

    /// TeX's symbol fonts come without a table of what their codes mean. Their glyphs have names all the same.
    #[test]
    fn a_program_names_what_its_codes_show() {
        let own = "/Encoding 256 array\n0 1 255 {1 index exch /.notdef put} for\ndup 18 /reflexsubset put\ndup 50 /element put\ndup 51 /oddname put\nreadonly def";
        let program = type1(&["reflexsubset", "element", "oddname"], own);
        let m = metrics("FontFile", &program, None);
        let read = |m: &Metrics, code: u32| m.text_of(code).map(|text| text.into_owned());
        assert_eq!([18, 50, 51, 65].map(|code| read(&m, code)), [Some("\u{2286}".into()), Some("\u{2208}".into()), None, None]);
        assert_eq!(m.encode("\u{2208}").as_deref(), Some(&[50][..]));
        // An encoding the document gives says more.
        assert_eq!(read(&metrics("FontFile", &program, Some(Object::name("WinAnsiEncoding"))), 50), Some("2".into()));
        assert_eq!(read(&metrics("FontFile3", &cff(), None), 97), Some("a".into()));
    }

    #[test]
    fn a_letter_a_cff_subset_left_out_is_not_typed_in_it() {
        for encoding in [Some(Object::name("WinAnsiEncoding")), Some(differing(97, &["a", "b", "c"])), None] {
            let m = metrics("FontFile3", &cff(), encoding.clone());
            assert_eq!(m.encode("ab").as_deref(), Some(&b"ab"[..]), "{encoding:?}");
            assert_eq!(m.encode("c"), None, "{encoding:?}");
        }
    }

    /// Names nobody knows still say which glyphs are there, as long as the font uses them.
    #[test]
    fn a_program_whose_names_no_code_finds_says_nothing() {
        let m = metrics("FontFile", &type1(&["G01", "G02"], "/Encoding StandardEncoding def"), Some(Object::name("WinAnsiEncoding")));
        assert_eq!(m.glyph_codes, None);
        let m = metrics("FontFile3", &cff(), Some(differing(97, &["odd", "even"])));
        let has = |code: u32| m.glyph_codes.is_some_and(|bits| bits[code as usize / 64] >> (code % 64) & 1 == 1);
        assert_eq!([97, 98].map(has), [true, false]);
    }
}
