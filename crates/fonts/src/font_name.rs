//! What the `/BaseFont` of a PDF says about the font: the family and style it names, and the name
//! people know it by (`BCDEEE+TimesNewRomanPS-BoldMT` is Times New Roman Bold).

use crate::embedding::face_key;

/// `ABCDEF+Arial` is `Arial`: the name without its subset tag.
pub(crate) fn untagged(base_font: &str) -> &str {
    base_font.rsplit('+').next().unwrap_or(base_font)
}

/// Families whose PostScript names carry the foundry's `PS` and `MT`, which are no part of the
/// name. Other families have an `MT` people do say (Gill Sans MT, Bell MT).
const FOUNDRY_SUFFIXED: [&str; 4] = ["Arial", "TimesNewRoman", "CourierNew", "Symbol"];

/// The family part of a font name and its style part: `Arial-BoldMT` and `Arial,Bold` are both
/// `("Arial", "Bold")`.
fn parts(base_font: &str) -> (&str, &str) {
    let name = untagged(base_font);
    let (family, style) = name.split_once([',', '-']).unwrap_or((name, ""));
    let suffixed = FOUNDRY_SUFFIXED.iter().any(|f| family.starts_with(f));
    let family = if suffixed { family.trim_end_matches("MT").trim_end_matches("PS") } else { family };
    (family, style.trim_end_matches("MT").trim_end_matches("PS"))
}

/// A name with its style in the usual words. URW cuts them short in the copies of Helvetica, Times and Courier that TeX
/// and Ghostscript draw with, and calls the bold of its Times medium: `NimbusRomNo9L-MediItal`.
pub(crate) fn spelled_out(base_font: &str) -> std::borrow::Cow<'_, str> {
    match untagged(base_font).split_once('-') {
        Some((family, style)) if family.starts_with("Nimbus") => {
            let words = style_words(style).into_iter().map(|word| match word.as_str() {
                "Regu" => String::new(),
                "Medi" => "Bold".to_owned(),
                "Ital" => "Italic".to_owned(),
                "Obli" => "Oblique".to_owned(),
                _ => word,
            });
            format!("{family}-{}", words.collect::<String>()).into()
        }
        _ => base_font.into(),
    }
}

/// The family a `/BaseFont` names, for comparing (`TimesNewRomanPS-BoldItalicMT` is
/// `timesnewroman`). A name that says more keeps it (`ArialNarrow`, `ArialRoundedMTBold`,
/// `HelveticaNeue`, `Calibri-Light`), so it is not taken for the family it starts with.
pub fn family_key(base_font: &str) -> String {
    let name = spelled_out(base_font);
    let (family, style) = parts(&name);
    let rest: String = style_words(style).into_iter().filter(|word| !is_plain_style(word)).collect();
    face_key(&format!("{family}{rest}"))
}

/// The face of `base_font`'s family that is bold or italic, by a name [`face_key`] tells it from the others by:
/// `BCDEEE+Calibri` in bold is `Calibri-Bold`. A lighter or heavier cut (`Calibri-Light`) has the family's own bold.
pub fn with_style(base_font: &str, bold: bool, italic: bool) -> String {
    let (family, style) = parts(base_font);
    let weight = |word: &String| WEIGHTS.iter().any(|weight| word.eq_ignore_ascii_case(weight));
    let mut style: String = style_words(style).into_iter().filter(|word| !is_plain_style(word) && !(bold && weight(word))).collect();
    style.push_str(if bold { "Bold" } else { "" });
    style.push_str(if italic { "Italic" } else { "" });
    if style.is_empty() { family.to_owned() } else { format!("{family}-{style}") }
}

/// Weights between and beside regular and bold, as style names word them.
const WEIGHTS: [&str; 9] = ["thin", "light", "semilight", "book", "medium", "semibold", "demi", "demibold", "semi"];

/// [`face_key`] of a font in the words [`with_style`] uses, so `Arial,Bold` and `Arial-BoldMT` are one face.
pub fn style_key(base_font: &str) -> String {
    let (bold, italic) = named_style(base_font);
    face_key(&with_style(base_font, bold, italic))
}

/// Whether a style word is one of the four styles every family has.
fn is_plain_style(word: &str) -> bool {
    ["bold", "italic", "oblique", "regular", "roman", "normal"].iter().any(|plain| word.eq_ignore_ascii_case(plain))
}

/// Splits run-together words: `BoldItalic` is `Bold`, `Italic`, and `MSGothic` is `MS`, `Gothic`.
fn style_words(name: &str) -> Vec<String> {
    let chars: Vec<char> = name.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut fresh = true;
    for (i, c) in chars.iter().enumerate() {
        if !c.is_alphanumeric() {
            fresh = true;
            continue;
        }
        let before = i.checked_sub(1).and_then(|b| chars.get(b));
        let starts = c.is_uppercase() && (before.is_some_and(|b| b.is_lowercase()) || chars.get(i + 1).is_some_and(|n| n.is_lowercase()));
        if fresh || (starts && before.is_some_and(|b| b.is_alphanumeric())) {
            words.push(String::new());
        }
        fresh = false;
        if let Some(word) = words.last_mut() {
            word.push(*c);
        }
    }
    words
}

/// Whether a `/BaseFont` names a bold and an italic face.
pub fn named_style(base_font: &str) -> (bool, bool) {
    let key = face_key(&spelled_out(base_font));
    (key.contains("bold"), key.contains("italic") || key.contains("oblique"))
}

/// The font as people know it: `Calibri`, `Times New Roman Bold`, `Segoe UI Semibold`. Empty for
/// a font without a name.
pub fn display_name(base_font: &str) -> String {
    let (family, style) = parts(base_font);
    let mut words = style_words(family);
    // A brand whose capital inside the word is no word break.
    if words.first().is_some_and(|w| w == "Deja") && words.get(1).is_some_and(|w| w == "Vu") {
        words.splice(..2, ["DejaVu".to_owned()]);
    }
    words.extend(style_words(style).into_iter().filter(|word| !["Regular", "Roman", "Normal"].contains(&word.as_str())));
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_base_font_reads_as_the_name_people_know() {
        for (base_font, name) in [
            ("BCDEEE+Calibri", "Calibri"),
            ("BCDHEE+Calibri-Bold", "Calibri Bold"),
            ("TimesNewRomanPSMT", "Times New Roman"),
            ("TimesNewRomanPS-BoldItalicMT", "Times New Roman Bold Italic"),
            ("TimesNewRoman,Bold", "Times New Roman Bold"),
            ("AAAAAA+Arial-BoldMT", "Arial Bold"),
            ("ArialMT", "Arial"),
            ("Arial-Black", "Arial Black"),
            ("SymbolMT", "Symbol"),
            ("SegoeUI-Semibold", "Segoe UI Semibold"),
            ("NirmalaUI", "Nirmala UI"),
            ("MSGothic", "MS Gothic"),
            ("GillSansMT-Italic", "Gill Sans MT Italic"),
            ("DejaVuSans", "DejaVu Sans"),
            ("Georgia-Regular", "Georgia"),
            ("Open Sans", "Open Sans"),
            ("ABCDEF+", ""),
        ] {
            assert_eq!(display_name(base_font), name, "{base_font}");
        }
    }

    #[test]
    fn a_face_is_named_in_another_style_of_its_family() {
        for (base_font, bold, italic, name) in [
            ("BCDEEE+Calibri", true, false, "Calibri-Bold"),
            ("BCDEEE+Calibri,Bold", false, false, "Calibri"),
            ("Calibri-Bold", true, true, "Calibri-BoldItalic"),
            ("Calibri-Light", true, false, "Calibri-Bold"),
            ("Calibri-Light", false, true, "Calibri-LightItalic"),
            ("ArialMT", true, false, "Arial-Bold"),
            ("Arial-BoldItalicMT", false, true, "Arial-Italic"),
            ("TimesNewRomanPSMT", false, true, "TimesNewRoman-Italic"),
            ("Helvetica-Oblique", true, false, "Helvetica-Bold"),
            ("ArialNarrow", true, false, "ArialNarrow-Bold"),
        ] {
            assert_eq!(with_style(base_font, bold, italic), name, "{base_font}");
        }
        assert_eq!(style_key("ABCDEF+Arial-BoldMT"), style_key("Arial,Bold"));
        assert_eq!(style_key("TimesNewRomanPS-BoldItalicMT"), "timesnewromanbolditalic");
    }

    #[test]
    fn a_family_is_compared_without_its_style_but_with_what_else_it_says() {
        for name in ["TimesNewRomanPSMT", "ABCDEF+TimesNewRomanPS-BoldItalicMT", "TimesNewRoman,Italic"] {
            assert_eq!(family_key(name), "timesnewroman", "{name}");
        }
        for (name, key) in [
            ("ArialNarrow-Bold", "arialnarrow"),
            ("Arial-Black", "arialblack"),
            ("ArialRoundedMTBold", "arialroundedmtbold"),
            ("HelveticaNeue-Italic", "helveticaneue"),
            ("Calibri-Light", "calibrilight"),
            ("Calibri-LightItalic", "calibrilight"),
            ("Helvetica-BoldOblique", "helvetica"),
            ("Times-Roman", "times"),
        ] {
            assert_eq!(family_key(name), key, "{name}");
        }
        assert_eq!(named_style("Arial-BoldItalicMT"), (true, true));
        assert_eq!(named_style("Helvetica-Oblique"), (false, true));
        assert_eq!(named_style("Georgia"), (false, false));
        assert_eq!(family_key("ABCDEF+NimbusRomNo9L-MediItal"), "nimbusromno9l");
        assert_eq!(named_style("ABCDEF+NimbusRomNo9L-MediItal"), (true, true));
        assert_eq!(named_style("NimbusRomNo9L-Regu"), (false, false));
    }
}
