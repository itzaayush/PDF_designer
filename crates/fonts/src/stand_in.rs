//! Bundled fonts that draw the letters a document's own font lacks, when that font isn't
//! installed: a free font with the same letter widths when there is one, so lines stay where they
//! are, else the nearest font of the same kind, weight and slant.

use crate::craft::DOCUMENT_FONTS;
use crate::font_name::{family_key, named_style};
use crate::{EmbeddedFace, document_latin_fonts};

/// The font of a document that lacks a letter.
pub struct Wanted<'a> {
    /// Its `/BaseFont`; a subset tag is allowed.
    pub base_font: &'a str,
    pub serif: bool,
    pub mono: bool,
    pub bold: bool,
    pub italic: bool,
    /// The advance of a letter in it, in ems, for the letters it has.
    pub advance: &'a dyn Fn(char) -> Option<f64>,
}

/// A font to draw a missing letter in.
#[derive(Clone, Copy, Debug)]
pub struct StandIn {
    pub face: &'static EmbeddedFace,
    /// Its letters are exactly as wide as the document's font's.
    pub same_widths: bool,
}

/// The bundled family whose letters are as wide as `base_font`'s. Only for a name that asks for
/// that family itself, in one of its four styles: `ArialNarrow`, `TimesTen-Roman` and
/// `Calibri-Light` start with a family's name and have other widths.
fn twin(base_font: &str) -> Option<&'static str> {
    match family_key(base_font).as_str() {
        "arial" | "helvetica" | "arimo" | "nimbussanl" | "nimbussans" | "texgyreheros" => Some("Liberation Sans"),
        "timesnewroman" | "times" | "tinos" | "nimbusromno9l" | "nimbusroman" | "texgyretermes" => Some("Liberation Serif"),
        "couriernew" | "courier" | "cousine" | "nimbusmonl" | "nimbusmonops" | "texgyrecursor" => Some("Liberation Mono"),
        "calibri" => Some("Carlito"),
        "cambria" => Some("Caladea"),
        "georgia" => Some("Gelasio"),
        _ => None,
    }
}

fn style_of(face: &EmbeddedFace) -> (bool, bool) {
    named_style(face.style)
}

fn has(face: &EmbeddedFace, ch: char) -> bool {
    use skrifa::MetadataProvider as _;
    skrifa::FontRef::from_index(face.bytes, face.index).is_ok_and(|f| f.charmap().map(ch).is_some_and(|g| g.to_u32() != 0))
}

/// How far the widths of `face` are from the wanted font's, in ems per letter, over the letters
/// both have. Infinite when they share none.
fn distance(face: &EmbeddedFace, wanted: &Wanted) -> f64 {
    use skrifa::MetadataProvider as _;
    let Ok(font) = skrifa::FontRef::from_index(face.bytes, face.index) else { return f64::INFINITY };
    let (size, at) = (skrifa::instance::Size::unscaled(), skrifa::instance::LocationRef::default());
    let em = f64::from(font.metrics(size, at).units_per_em).max(1.0);
    let (charmap, advances) = (font.charmap(), font.glyph_metrics(size, at));
    let gap = |ch: char| Some(((wanted.advance)(ch)? - f64::from(advances.advance_width(charmap.map(ch)?)?) / em).abs());
    let gaps: Vec<f64> = ('a'..='z').chain('A'..='Z').chain('0'..='9').filter_map(gap).collect();
    if gaps.is_empty() { f64::INFINITY } else { gaps.iter().sum::<f64>() / gaps.len() as f64 }
}

/// The bundled font to draw `ch` in where the font `wanted` lacks it. `None` when none has it.
pub fn stand_in(wanted: &Wanted, ch: char) -> Option<StandIn> {
    let style = (wanted.bold, wanted.italic);
    let family = |name: &str| DOCUMENT_FONTS.iter().find(|f| f.family == name && style_of(f) == style && has(f, ch));
    if let Some(face) = twin(wanted.base_font).and_then(family) {
        return Some(StandIn { face, same_widths: true });
    }
    // The families of its kind, the one with the nearest widths first; the first of equals.
    let kind: &[&str] = match (wanted.mono, wanted.serif) {
        (true, _) => &["Liberation Mono"],
        (_, true) => &["Liberation Serif", "Gelasio", "Caladea"],
        _ => &["Liberation Sans", "Carlito"],
    };
    let nearest = kind.iter().filter_map(|name| family(name)).map(|face| (face, distance(face, wanted))).min_by(|a, b| a.1.total_cmp(&b.1));
    // Then any bundled font that has the letter, its weight before its slant.
    let rank = |face: &EmbeddedFace| {
        let (bold, italic) = style_of(face);
        u8::from(bold != wanted.bold) * 2 + u8::from(italic != wanted.italic)
    };
    let any = || {
        DOCUMENT_FONTS
            .iter()
            .filter(|f| has(f, ch))
            .min_by_key(|f| rank(f))
            .or_else(|| document_latin_fonts(wanted.bold).into_iter().find(|f| has(f, ch)))
    };
    nearest.map(|(face, _)| face).or_else(any).map(|face| StandIn { face, same_widths: false })
}

/// The complete bundled font that is the very font `base_font` names (a document set in Carlito).
pub fn bundled(base_font: &str) -> Option<&'static EmbeddedFace> {
    let key = crate::embedding::face_key(base_font);
    let regular = |f: &&EmbeddedFace| f.style == "Regular" && crate::embedding::face_key(f.family) == key;
    let named = |f: &&EmbeddedFace| {
        crate::embedding::face_key(&f.name()) == key || (f.style == "Regular" && crate::embedding::face_key(&format!("{}Regular", f.family)) == key)
    };
    let known = DOCUMENT_FONTS.iter().find(named).or_else(|| DOCUMENT_FONTS.iter().find(regular));
    // The interface's own fonts are bundled too, and documents are set in them.
    known.or_else(|| [false, true].into_iter().flat_map(document_latin_fonts).find(|f| named(f) || regular(f)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(base_font: &str, serif: bool, mono: bool, ch: char) -> (String, bool) {
        let (bold, italic) = named_style(base_font);
        let found = stand_in(&Wanted { base_font, serif, mono, bold, italic, advance: &|_| None }, ch).unwrap();
        (format!("{} {}", found.face.family, found.face.style), found.same_widths)
    }

    #[test]
    fn a_font_with_a_twin_takes_it_in_its_weight_and_slant() {
        for (name, twin) in [
            ("ABCDEF+ArialMT", "Liberation Sans Regular"),
            ("Arial-BoldItalicMT", "Liberation Sans Bold Italic"),
            ("Helvetica-Oblique", "Liberation Sans Italic"),
            ("TimesNewRomanPS-BoldMT", "Liberation Serif Bold"),
            ("Times-Roman", "Liberation Serif Regular"),
            ("CourierNewPSMT", "Liberation Mono Regular"),
            ("Calibri,Bold", "Carlito Bold"),
            ("Cambria-Italic", "Caladea Italic"),
            ("Georgia-BoldItalic", "Gelasio Bold Italic"),
            // The copies of Helvetica, Times and Courier that TeX and Ghostscript draw with.
            ("VILBCW+NimbusSanL-Bold", "Liberation Sans Bold"),
            ("NimbusSanL-ReguItal", "Liberation Sans Italic"),
            ("NimbusSans-Regular", "Liberation Sans Regular"),
            ("NimbusRomNo9L-Regu", "Liberation Serif Regular"),
            ("NimbusRomNo9L-Medi", "Liberation Serif Bold"),
            ("NimbusRomNo9L-MediItal", "Liberation Serif Bold Italic"),
            ("NimbusRoman-BoldItalic", "Liberation Serif Bold Italic"),
            ("NimbusMonL-ReguObli", "Liberation Mono Italic"),
            ("TeXGyreHeros-Bold", "Liberation Sans Bold"),
            ("TeXGyreTermes-Regular", "Liberation Serif Regular"),
            ("TeXGyreCursor-Regular", "Liberation Mono Regular"),
        ] {
            assert_eq!(pick(name, false, false, 'Q'), (twin.to_owned(), true), "{name}");
        }
    }

    #[test]
    fn a_font_without_a_twin_takes_the_nearest_of_its_kind() {
        assert_eq!(pick("Garamond-Bold", true, false, 'Q'), ("Liberation Serif Bold".into(), false));
        assert_eq!(pick("Consolas", false, true, 'Q'), ("Liberation Mono Regular".into(), false));
        // Other widths under a known name are no twin.
        assert_eq!(pick("ArialNarrow", false, false, 'Q'), ("Liberation Sans Regular".into(), false));
        assert_eq!(pick("NimbusSanL-ReguCond", false, false, 'Q'), ("Liberation Sans Regular".into(), false));
        assert_eq!(pick("NirmalaUI", false, false, 'क').0, "Noto Sans Devanagari Regular");
        // A letter the twin lacks comes from another font, and says so.
        assert_eq!(pick("Cambria", true, false, 'Ж'), ("Liberation Serif Regular".into(), false));
        assert!(stand_in(&Wanted { base_font: "Arial", serif: false, mono: false, bold: false, italic: false, advance: &|_| None }, '中').is_none());
    }

    /// Among the fonts of its kind, the one whose letters are the most alike in width.
    #[test]
    fn widths_decide_between_fonts_of_a_kind() {
        use skrifa::MetadataProvider as _;
        let carlito = bundled("Carlito").unwrap();
        let font = skrifa::FontRef::new(carlito.bytes).unwrap();
        let advances = font.glyph_metrics(skrifa::instance::Size::unscaled(), skrifa::instance::LocationRef::default());
        let advance = |c: char| Some(f64::from(advances.advance_width(font.charmap().map(c)?)?) / 2048.0);
        let wanted = Wanted { base_font: "HouseSans", serif: false, mono: false, bold: false, italic: false, advance: &advance };
        assert_eq!(stand_in(&wanted, 'Q').unwrap().face.family, "Carlito");
    }

    #[test]
    fn every_bundled_font_can_be_embedded_and_is_found_by_its_own_name() {
        assert_eq!(DOCUMENT_FONTS.len(), 25);
        for face in DOCUMENT_FONTS {
            crate::embedding::validate(face.bytes).unwrap_or_else(|e| panic!("{}: {e}", face.name()));
            assert!(std::ptr::eq(bundled(&format!("ABCDEF+{}", face.name().replace(' ', ""))).unwrap(), face), "{}", face.name());
        }
        assert_eq!(bundled("LiberationSans").unwrap().style, "Regular");
        assert!(bundled("Liberation").is_none());
    }
}
