//! PDFount's own look, "Verdigris": the theme, its sizes and its six accents.
//!
//! Every colour, radius and size the interface draws with comes from `look/verdigris.json` and
//! `look/sizes.json`, so the look changes in one place. `docs/design.md` says what the colours mean.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use craft::theme::{AppSizes, Rgba, ThemeDef};
use egui::Color32;
use serde_json::Value;

const THEME_FILE: &[u8] = include_bytes!("look/verdigris.json");
const SIZES_FILE: &[u8] = include_bytes!("look/sizes.json");

static FILE: LazyLock<Value> = LazyLock::new(|| serde_json::from_slice(THEME_FILE).unwrap_or_default());

/// An accent to choose from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Accent {
    /// What the settings keep: the name in small letters.
    pub id: String,
    pub name: String,
    /// The deeper shade for light panels.
    pub light: Rgba,
    /// The brighter shade for dark ones.
    pub dark: Rgba,
}

/// The accents to choose from; the first is the theme's own.
pub(crate) fn accents() -> &'static [Accent] {
    static ACCENTS: LazyLock<Vec<Accent>> = LazyLock::new(|| {
        let read = |entry: &Value| {
            let name = entry[0].as_str()?.to_owned();
            Some(Accent { id: name.to_lowercase(), light: Rgba::from_hex(entry[1].as_str()?)?, dark: Rgba::from_hex(entry[2].as_str()?)?, name })
        };
        FILE["accents"].as_array().map(|list| list.iter().filter_map(read).collect()).unwrap_or_default()
    });
    &ACCENTS
}

/// The accent saved as `id`; the theme's own for a name there is none of.
pub(crate) fn accent(id: &str) -> Option<&'static Accent> {
    accents().iter().find(|accent| accent.id == id).or_else(|| accents().first())
}

/// The theme in the accent `id`. Made once for each: the runtime knows a theme it has resolved by its allocation.
pub(crate) fn theme(id: &str) -> Option<Arc<ThemeDef>> {
    static MADE: LazyLock<Mutex<HashMap<String, Option<Arc<ThemeDef>>>>> = LazyLock::new(Mutex::default);
    let accent = accent(id)?;
    let mut made = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    made.entry(accent.id.clone()).or_insert_with(|| make(accent)).clone()
}

/// The sizes of every control, gap, corner and line of text.
pub(crate) fn sizes() -> Arc<AppSizes> {
    static SIZES: LazyLock<Arc<AppSizes>> = LazyLock::new(|| Arc::new(AppSizes::parse_or_default(SIZES_FILE)));
    Arc::clone(&SIZES)
}

fn make(accent: &Accent) -> Option<Arc<ThemeDef>> {
    let mut file = FILE.clone();
    if accents().first() != Some(accent) {
        file["id"] = format!("pdfount.{}", accent.id).into();
        for (mode, seed) in [("light", accent.light), ("dark", accent.dark)] {
            let family = family(accent, &file[mode], mode == "dark");
            file[mode].as_object_mut()?.extend(family.into_iter().map(|(token, color)| (token.to_owned(), color.into())));
            file["seeds"]["accent"] = hex(seed).into();
        }
    }
    match craft::theme::format::parse(&serde_json::to_vec(&file).ok()?) {
        Ok(file) => Some(Arc::new(file.theme)),
        Err(errors) => {
            log::error!("the interface theme could not be read: {errors}");
            None
        }
    }
}

/// The colours that go with an accent other than the theme's own, made as the theme's verdigris ones are. What means
/// Exact (`status.good`) stays verdigris whatever the accent.
fn family(accent: &Accent, colors: &Value, dark: bool) -> Vec<(&'static str, String)> {
    let base = |token: &str| colors[token].as_str().and_then(Rgba::from_hex).unwrap_or(WHITE);
    let (seed, panel, sunken) = (if dark { accent.dark } else { accent.light }, base("surface.panel"), base("surface.sunken"));
    let clear = |Rgba([r, g, b, _]): Rgba, alpha: u8| Rgba([r, g, b, alpha]);
    let (soft, text, on, selected, lit, words) = if dark {
        (mix(panel, seed, 0.14), mix(seed, WHITE, 0.25), mix(seed, BLACK, 0.86), mix(panel, seed, 0.15), mix(panel, seed, 0.22), 0x47)
    } else {
        (mix(WHITE, accent.dark, 0.21), mix(seed, BLACK, 0.18), WHITE, mix(sunken, seed, 0.11), mix(sunken, seed, 0.18), 0x38)
    };
    [
        ("surface.primary", seed),
        ("text.on_accent_indicator", on),
        ("text.on_accent_fill", on),
        ("text.on_primary", on),
        ("line.focus", seed),
        ("accent.indicator", seed),
        ("accent.fill", seed),
        ("accent.soft", soft),
        ("accent.border", clear(seed, 0x52)),
        ("accent.text", text),
        ("accent.on_soft", text),
        ("state.selected", selected),
        ("state.selected_hover", lit),
        ("state.text_selection", clear(seed, words)),
    ]
    .map(|(token, color)| (token, hex(color)))
    .to_vec()
}

const WHITE: Rgba = Rgba([255; 4]);
const BLACK: Rgba = Rgba([0, 0, 0, 255]);

/// `a` with the share `t` of `b` in it.
fn mix(Rgba(a): Rgba, Rgba(b): Rgba, t: f32) -> Rgba {
    let at = |i: usize| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8;
    Rgba([at(0), at(1), at(2), 255])
}

fn hex(Rgba([r, g, b, a]): Rgba) -> String {
    format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
}

/// How the framework's parts are drawn, for the whole window: fine chevrons, filled quiet buttons without an edge, an
/// accent-filled slider, dialogs under a plain title, and one line between things rather than a box around them.
pub(crate) fn parts(values: &mut craft::ui::runtime::env::AppValues) {
    use craft::ui::runtime::env::ZoomPrecision;
    use craft::ui::{buttons, controls::disclosure, dialog, list, menu, pickers, sections, style, tabs, text};
    values
        .set(disclosure::DropdownArrow::Chevron)
        .set(disclosure::SubmenuArrow::Chevron)
        .set(buttons::PushButtonLook::Filled)
        .set(tabs::DocumentTabLook::Shrinking)
        .set(tabs::TabCloseLook::Glyph)
        .set(menu::MenuGutters::Fit)
        .set(menu::MenuTitleLook::Button)
        .set(pickers::PickListHeading::Caption)
        .set(list::CommandHighlight::Hover)
        .set(sections::DialogButtonLook::Quiet)
        .set(dialog::DialogHeaderLook::Flat)
        .set(style::TrackFill::Accent)
        .set(text::NumberLook::Inline)
        .set(ZoomPrecision::Whole)
        .set(style::ScrollBarRest::Thin)
        .set(style::ScrollBarSize::Slim)
        .set(craft::pages::ui::PageInsets::Theme)
        .set(craft::review::ui::thread::NoteReplyLook::Flat);
}

/// A colour of the theme as egui paints it.
pub(crate) fn color(Rgba([r, g, b, a]): Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft::theme::{Appearance, Contrast, Mode, Size, TextSize, contrast_ratio, resolve};

    #[test]
    fn the_files_read() {
        assert_eq!(accents().len(), 6);
        assert_eq!(accents()[0].id, "verdigris");
        for accent in accents() {
            assert!(theme(&accent.id).is_some(), "{}", accent.name);
        }
        assert!(Arc::ptr_eq(&theme("verdigris").unwrap(), &theme("no such accent").unwrap()));
        let sizes = AppSizes::parse(SIZES_FILE).unwrap_or_else(|errors| panic!("{errors}"));
        assert!(!sizes.is_empty());
    }

    /// Text reads at 4.5 to 1 and the edges of controls at 3 to 1, in both modes and every accent.
    #[test]
    fn every_colour_reads_where_it_stands() {
        for accent in accents() {
            for mode in [Mode::Light, Mode::Dark] {
                let look =
                    Appearance { mode, contrast: Contrast::Standard, size: Size::Comfortable, text_size: TextSize::default(), reduced_motion: false };
                let c = resolve(&theme(&accent.id).unwrap(), look, None).tokens.color;
                let s = c.surface;
                let mut pairs = vec![
                    ("words on a primary button", c.text.on_primary, s.primary, 4.5),
                    ("words on the accent", c.text.on_accent_fill, c.accent.fill, 4.5),
                    ("words on the soft accent", c.accent.on_soft, c.accent.soft, 4.5),
                    ("words on a chosen row", c.text.on_selected, c.state.selected, 4.5),
                    ("words on a toast", c.text.on_inverse, s.inverse, 4.5),
                    ("the focus ring", c.line.focus, s.panel, 3.0),
                    ("the focus ring on the canvas", c.line.focus, s.background, 3.0),
                    ("the edge of a field", c.line.control_edge, s.panel, 3.0),
                    ("the edge of a check box on a card", c.line.control_edge, s.raised, 3.0),
                    ("the caret", c.overlay.caret, s.raised, 3.0),
                ];
                for (place, surface) in
                    [("canvas", s.background), ("panel", s.panel), ("card", s.raised), ("field", s.sunken), ("control", s.control)]
                {
                    pairs.push((place, c.text.normal, surface, 4.5));
                    pairs.push((place, c.text.muted, surface, 4.5));
                    pairs.push((place, c.text.faint, surface, 4.5));
                    pairs.push((place, c.accent.text, surface, 4.5));
                }
                for (word, status) in [("exact", &c.status.good), ("close", &c.status.warn), ("substitute", &c.status.bad), ("note", &c.status.info)]
                {
                    pairs.push((word, status.text, status.soft, 4.5));
                    pairs.push((word, status.text, s.panel, 4.5));
                }
                for (what, ink, on, least) in pairs {
                    let ratio = contrast_ratio(ink, on);
                    assert!(ratio >= least, "{}, {mode:?}, {what}: {ink:?} on {on:?} is {ratio:.2} to 1", accent.name);
                }
            }
        }
    }

    /// Exact is verdigris in every accent.
    #[test]
    fn the_accent_does_not_change_what_exact_looks_like() {
        let exact = |id: &str, mode| {
            let look =
                Appearance { mode, contrast: Contrast::Standard, size: Size::Comfortable, text_size: TextSize::default(), reduced_motion: false };
            let c = resolve(&theme(id).unwrap(), look, None).tokens.color;
            (c.status.good.text, c.status.good.soft)
        };
        for mode in [Mode::Light, Mode::Dark] {
            for accent in accents() {
                assert_eq!(exact(&accent.id, mode), exact("verdigris", mode), "{}", accent.name);
            }
        }
    }
}
