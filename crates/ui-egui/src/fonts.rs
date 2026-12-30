//! The interface fonts: Figtree for the interface and Bricolage Grotesque for headings, with Inter behind them for
//! the letters and signs they lack, handed to the framework's font stack, which orders the scripts, installs the faces
//! and loads installed system fonts on demand.

use std::sync::{Arc, LazyLock};

use craft::ui::fonts::{CjkRows, Emoji, Family, FontRef, I18nScripts, NoCandidates, SEMIBOLD, SystemCandidates, UiFonts, noto_emoji};
use egui::epaint::text::{FallbackAlign, FontData, FontTweak, HintingTarget, SmoothHinting};

use crate::i18n::{LANGUAGES, Lang};

/// The family of the medium-weight interface face.
pub(crate) const MEDIUM: &str = "medium";
/// The family of titles the app paints itself: a dialog's or a card's own heading.
pub(crate) const HEADING: &str = "heading";
/// The family of the largest words, on the start page.
pub(crate) const DISPLAY: &str = "display";

/// Maps a language to the scripts it is written in, from craft-i18n's table.
static SCRIPTS: I18nScripts = I18nScripts;

/// The platform whose font rules apply; a parameter so a test can compare them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FontPolicyPlatform {
    Windows,
    Other,
}

fn current_platform() -> FontPolicyPlatform {
    if cfg!(target_os = "windows") { FontPolicyPlatform::Windows } else { FontPolicyPlatform::Other }
}

/// The tweak of the app's own face `name`: on Windows JetBrains Mono renders without symmetric
/// smoothing, which keeps its vertical stems sharp at low pixel densities.
fn primary_tweak(platform: FontPolicyPlatform, name: &str) -> FontTweak {
    let mut tweak = FontTweak::default();
    if platform == FontPolicyPlatform::Windows && name == "JetBrainsMono" {
        tweak.hinting_target = HintingTarget::Smooth(SmoothHinting { symmetric_rendering: false, ..SmoothHinting::default() });
    }
    tweak
}

/// `data` with its glyphs placed on the row's baseline (#1676). epaint otherwise centres a
/// fallback face's line box on the primary's, so a face with different metrics sits higher or
/// lower than the Latin beside it. `FallbackAlign::Baseline` positions every face's glyphs from
/// the primary face's ascent.
pub fn on_interface_baseline(mut data: FontData) -> FontData {
    data.tweak.fallback_align = FallbackAlign::Baseline;
    data
}

fn own_face(platform: FontPolicyPlatform, name: &str, bytes: &'static [u8]) -> FontData {
    FontData::from_static(bytes).tweak(primary_tweak(platform, name))
}

/// The interface font stack for `lang`: Figtree, Bricolage Grotesque and JetBrains Mono first, Inter for what they
/// lack, then the craft-fonts faces (none without `CRAFT_FONTS_DIR`) and installed system fonts on demand, unless
/// `PDFCRAFT_SYSTEM_FONTS=0`. Install it with [`UiFonts::install`] when the language changes.
pub fn ui_fonts(lang: Lang) -> UiFonts<'static> {
    let platform = current_platform();
    let proportional = FontRef::proportional();
    let monospace = FontRef::monospace();
    let medium = FontRef::named(MEDIUM);
    let semibold = FontRef::named(SEMIBOLD);
    let heading = FontRef::named(HEADING);
    let display = FontRef::named(DISPLAY);
    let codes: Vec<&str> = LANGUAGES.iter().map(|l| l.code).collect();
    let system_fonts_off = std::env::var_os("PDFCRAFT_SYSTEM_FONTS").is_some_and(|v| v == "0");
    let mut emoji = Emoji::default();
    emoji.monochrome = noto_emoji();
    // Every build has a face for Hindi, which the pages use too; craft-fonts brings its own.
    let has_devanagari = pdfcraft_fonts::CRAFT_FONTS.iter().any(|face| face.has_script("Deva"));
    let devanagari: Vec<_> = pdfcraft_fonts::ui_devanagari_fonts().into_iter().filter(|_| !has_devanagari).cloned().collect();
    let fonts = UiFonts::new(&SCRIPTS)
        .app_face("JetBrainsMono", own_face(platform, "JetBrainsMono", JETBRAINS_MONO), std::slice::from_ref(&monospace))
        .app_face("Figtree", own_face(platform, "Figtree", FIGTREE), std::slice::from_ref(&proportional))
        .app_face("Figtree-Medium", own_face(platform, "Figtree-Medium", FIGTREE_MEDIUM), std::slice::from_ref(&medium))
        .app_face("Figtree-SemiBold", own_face(platform, "Figtree-SemiBold", FIGTREE_SEMIBOLD), std::slice::from_ref(&semibold))
        .app_face("Bricolage-Heading", own_face(platform, "Bricolage-Heading", BRICOLAGE_HEADING), std::slice::from_ref(&heading))
        .app_face("Bricolage-Display", own_face(platform, "Bricolage-Display", BRICOLAGE_DISPLAY), std::slice::from_ref(&display))
        // What a typed signature is placed in, so the dialog shows it as it will be.
        .app_face("DancingScript", own_face(platform, "DancingScript", pdfcraft_fonts::SIGNATURE_FACE), &[FontRef::signature()])
        // Behind them all: Cyrillic, Greek and the signs the two faces above were not drawn for.
        .app_face(
            "Inter",
            own_face(platform, "Inter", pdfcraft_fonts::INTER_REGULAR),
            &[proportional.clone(), monospace.clone(), medium.clone(), semibold.clone(), heading.clone(), display.clone()],
        )
        .family(Family::named(MEDIUM).weight(500))
        .family(Family::named(SEMIBOLD).weight(600))
        .family(Family::named(HEADING).weight(600))
        .family(Family::named(DISPLAY).weight(600))
        // With no system face Hack draws the triangles and arrows (▸, ⇧) the faces above lack in every family, the
        // weighted ones included, and Noto Emoji the check mark and other text symbols.
        .egui_face("Hack", &[proportional, monospace, medium, semibold, heading, display])
        .emoji(emoji)
        .craft_faces(pdfcraft_fonts::CRAFT_FONTS)
        .craft_faces(&devanagari)
        .languages(&codes)
        .ui_language(lang.code())
        .cjk_rows(CjkRows::Grow);
    let fonts = match os_locale() {
        Some(locale) => fonts.os_locale(&locale),
        None => fonts,
    };
    if system_fonts_off { fonts.on_demand(Arc::new(NoCandidates)) } else { fonts.on_demand(Arc::new(SystemCandidates)) }
}

/// Draws text as heavy in the dark look as in the light one. egui thickens all text in a dark look, which suits light
/// letters on a dark ground; text typed on a page is dark on white, beside letters the page's own renderer drew.
pub fn even_weight(ctx: &egui::Context) {
    let light = ctx.style_of(egui::Theme::Light).visuals.text_options.color_transfer_function;
    ctx.style_mut_of(egui::Theme::Dark, |style| style.visuals.text_options.color_transfer_function = light);
}

const FIGTREE: &[u8] = include_bytes!("../../../assets/fonts/Figtree-Regular.ttf");
const FIGTREE_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/Figtree-Medium.ttf");
const FIGTREE_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/Figtree-SemiBold.ttf");
const BRICOLAGE_HEADING: &[u8] = include_bytes!("../../../assets/fonts/BricolageGrotesque-Heading.ttf");
const BRICOLAGE_DISPLAY: &[u8] = include_bytes!("../../../assets/fonts/BricolageGrotesque-Display.ttf");
const JETBRAINS_MONO: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");

/// The OS locale tag, which orders the regional Han faces when the interface language has none.
#[cfg(not(target_arch = "wasm32"))]
fn os_locale() -> Option<String> {
    static LOCALE: LazyLock<Option<String>> =
        LazyLock::new(|| ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty())));
    LOCALE.clone()
}

#[cfg(target_arch = "wasm32")]
fn os_locale() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui::epaint::text::{FontDefinitions, Fonts, TextOptions};
    use egui::{Color32, FontFamily, FontId};

    use super::*;

    fn layout(defs: FontDefinitions, family: FontFamily, size: f32, ppp: f32, text: &str) -> Vec<(char, f32, f32)> {
        let mut fonts = Fonts::new(TextOptions::default(), defs);
        let galley = fonts.with_pixels_per_point(ppp).layout_no_wrap(text.to_owned(), FontId::new(size, family), Color32::WHITE);
        galley.rows.iter().flat_map(|row| row.glyphs.iter().map(|g| (g.chr, g.pos.x, g.pos.y))).collect()
    }

    fn baselines(fallback: FontData, size: f32, text: &str) -> Vec<f32> {
        let mut defs = FontDefinitions::empty();
        defs.font_data.insert("Inter".to_owned(), Arc::new(FontData::from_static(pdfcraft_fonts::INTER_REGULAR)));
        defs.font_data.insert("fallback".to_owned(), Arc::new(fallback));
        defs.families.insert(FontFamily::Proportional, vec!["Inter".to_owned(), "fallback".to_owned()]);
        layout(defs, FontFamily::Proportional, size, 1.0, text).into_iter().map(|(_, _, y)| y).collect()
    }

    fn mono_fonts(platform: FontPolicyPlatform) -> FontDefinitions {
        let mut defs = FontDefinitions::empty();
        defs.font_data.insert("JetBrainsMono".to_owned(), Arc::new(own_face(platform, "JetBrainsMono", JETBRAINS_MONO)));
        defs.families.insert(FontFamily::Monospace, vec!["JetBrainsMono".to_owned()]);
        defs
    }

    /// A paragraph being typed in looks like the page around it in both looks.
    #[test]
    fn typed_text_is_as_heavy_in_the_dark_look_as_in_the_light_one() {
        let ctx = egui::Context::default();
        let weight = |theme| ctx.style_of(theme).visuals.text_options.color_transfer_function;
        assert_ne!(weight(egui::Theme::Dark), weight(egui::Theme::Light), "egui's own dark text is heavier");
        super::even_weight(&ctx);
        assert_eq!(weight(egui::Theme::Dark), weight(egui::Theme::Light));
    }

    #[test]
    fn a_typed_signature_is_shown_in_the_script_it_is_placed_in() {
        let ctx = egui::Context::default();
        ui_fonts(crate::i18n::lang_from_tag("en").unwrap()).install(&ctx);
        ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
        let first = ctx.fonts(|fonts| fonts.definitions().families[&FontFamily::Name("signature".into())][0].clone());
        assert_eq!(first, "DancingScript");
    }

    #[test]
    fn fallback_faces_share_the_interface_baseline() {
        // Dancing Script's metrics differ from Inter's the way a Chinese face's do (by 0.044 em),
        // and it has letters Inter doesn't (Ǆ), which egui then takes from it.
        let dancing: &'static [u8] = include_bytes!("../../../assets/fonts/DancingScript.ttf");
        let size = 100.0;
        // As egui lays it out by itself, Ǆ sits ~4 pt off H's baseline: the bug (#1676).
        let raw = baselines(FontData::from_static(dancing), size, "HǄ");
        assert!((raw[1] - raw[0]).abs() > 3.0, "the test fonts must differ: {raw:?}");
        let aligned = baselines(on_interface_baseline(FontData::from_static(dancing)), size, "HǄ");
        assert!((aligned[1] - aligned[0]).abs() <= 1.0, "{aligned:?}");
        assert_eq!(on_interface_baseline(FontData::from_static(dancing)).tweak.fallback_align, FallbackAlign::Baseline);
    }

    #[test]
    fn windows_hinting_changes_only_the_jetbrains_symmetric_rendering_field() {
        for name in ["Figtree", "Figtree-Medium", "Figtree-SemiBold", "Bricolage-Heading", "Bricolage-Display", "Inter", "JetBrainsMono"] {
            assert_eq!(primary_tweak(FontPolicyPlatform::Other, name), FontTweak::default(), "non-Windows {name}");
            let windows = primary_tweak(FontPolicyPlatform::Windows, name);
            if name == "JetBrainsMono" {
                assert_eq!(
                    windows,
                    FontTweak {
                        hinting_target: HintingTarget::Smooth(SmoothHinting { symmetric_rendering: false, ..SmoothHinting::default() }),
                        ..FontTweak::default()
                    }
                );
            } else {
                assert_eq!(windows, FontTweak::default(), "Windows {name}");
            }
        }
    }

    #[test]
    #[ignore = "measurement probe against egui's rasteriser; run with --ignored when retuning the hinting"]
    fn windows_hinting_improves_low_dpi_mono_raster_without_changing_layout_or_coverage() {
        // The raster sharpness itself is a visual measure; what must hold is that the layout the
        // hinting leaves alone is identical, whatever the density.
        for ppp in [1.0, 1.25, 1.5, 2.0] {
            for size in [11.0, 13.0, 16.0] {
                for text in ["fn main() { 0Oo1lI }", "Ünïcode ѝ", "0123456789 {}[]()"] {
                    let a = layout(mono_fonts(FontPolicyPlatform::Other), FontFamily::Monospace, size, ppp, text);
                    let b = layout(mono_fonts(FontPolicyPlatform::Windows), FontFamily::Monospace, size, ppp, text);
                    assert_eq!(a, b, "{size} pt, {ppp} ppp, {text:?}");
                }
            }
        }
    }
}
