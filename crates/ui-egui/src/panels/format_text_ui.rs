//! Format text: what the inspector sets of a paragraph being edited, of added text and of the text about to be added.
//! The font card stands first for a paragraph ([`crate::panels::font_card`]); under it the font, the size with bold,
//! italic, underline and the scripts, the colour with the document's own colours first, the alignment and the spacing.
//! What added text cannot take yet (line and paragraph spacing, letter width) is not shown for it; a control that
//! this one text cannot take is there and says why ([`unsupported`]).
//!
//! This module maps the controls' values from the thing being formatted ([`values`]) and their edits back onto it
//! ([`apply`]); the fields and their parsing are the framework's.

use std::ops::RangeInclusive;

use craft::behavior::{EditEvent, IconId, Mixed};
#[cfg(not(target_arch = "wasm32"))]
use craft::font_manager::picker::{FontPicker, HostFontGroup, HostFontRow};
use craft::text::ui::character::{
    BaselinePosition, COLOR_KEY, CharacterChange, CharacterValues, CharacterWords, FormatControl, FormatTextChange, FormatTextWords, LineSpacing,
    ParagraphChange, ParagraphValues, ParagraphWords, TextAlign as PanelAlign,
};
use craft::theme::{Rgba, TypeRole};
use craft::ui::buttons::{IconButton, ToggleButton};
use craft::ui::choice::Segmented;
use craft::ui::contract::{Bind, Entry, Gap, Props as _, Show as _, ShowContainer as _, Sizing, TooltipSpec};
use craft::ui::layout_components::Stack;
use craft::ui::pickers::Select;
use craft::ui::runtime::env::{Env, Label, LengthUnits, UnitKind};
use craft::ui::runtime::requests::ColorRequest;
use craft::ui::text::{NumberField, NumberOutput, NumberPick};
use egui::{Rect, Sense, Vec2, pos2, vec2};
use pdfcraft_engine::text_script::Script;
use pdfcraft_engine::{AddedText, FontFamily, TextAlign};

use super::font_card::{CardAsk, FontCard};
use crate::PdfCraftApp;
use crate::content_ui::TextDraft;
use crate::edit_text_ui::{Extras, LineEditor, SelectionFormatting};
use crate::kit::{Board, Brush, Painted, Spot, Weight, ink, quiet_fields};
/// A font picked in the font row. The caller applies it, since keeping the paragraph's own font
/// also means restoring the family it started with.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FontPick {
    /// The fonts the paragraph already uses.
    KeepSource,
    /// One of the page's fonts, by resource name.
    Resource(String),
    /// A standard family.
    Family(FontFamily),
    /// Load font…: pick a font file.
    Load,
    /// Reload: look for installed fonts again.
    Reload,
}

/// The standard families, in the order the font row lists them.
const STANDARD: [FontFamily; 3] = [FontFamily::Helvetica, FontFamily::Times, FontFamily::Courier];

impl FontPick {
    /// The key the font picker reports when the host row of this pick is run.
    fn key(&self) -> String {
        match self {
            FontPick::KeepSource => "keep".to_string(),
            FontPick::Resource(resource) => format!("res:{resource}"),
            FontPick::Family(family) => format!("std:{}", family.label()),
            FontPick::Load => "load".to_string(),
            FontPick::Reload => "reload".to_string(),
        }
    }

    /// The pick a host row's key names; `None` for a key this module did not make.
    fn from_key(key: &str) -> Option<FontPick> {
        match key {
            "keep" => Some(FontPick::KeepSource),
            "load" => Some(FontPick::Load),
            "reload" => Some(FontPick::Reload),
            _ => {
                if let Some(resource) = key.strip_prefix("res:") {
                    return Some(FontPick::Resource(resource.to_string()));
                }
                let label = key.strip_prefix("std:")?;
                STANDARD.into_iter().find(|f| f.label() == label).map(FontPick::Family)
            }
        }
    }
}

/// Which target a colour answer applies to, named when the swatch was clicked: the picker answers on a later
/// pass, when the panel's own target value is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Recolour {
    /// The open paragraph.
    Paragraph,
    /// The box being typed.
    Draft,
    /// The selected added text, by page and place among that page's added content.
    Added(usize, usize),
    /// The style the next text gets.
    Armed,
}

/// Applies the colour a picker answered to what it was asked for, as one change.
fn recolour(ctx: &egui::Context, app: &mut PdfCraftApp, view: usize, which: Recolour, color: craft::theme::Srgba) {
    let rgb = [color.r, color.g, color.b].map(f64::from);
    match which {
        Recolour::Paragraph => {
            if let Some(mut ed) = app.views.get(view).and_then(|v| v.session.line_editor.clone()) {
                ed.look.set_color(rgb);
                app.apply_line_format(ctx, view, ed);
            }
        }
        Recolour::Draft => {
            if let Some(mut style) = app.views.get(view).and_then(|v| v.session.content.draft.as_ref()).map(|d| d.style.clone()) {
                style.set_color(rgb);
                app.restyle_draft(ctx, view, style);
            }
        }
        Recolour::Added(page, index) => {
            let current = app.views.get(view).and_then(|v| app.session.get(v.id)).and_then(|doc| {
                match &doc.added().iter().filter(|a| a.page == page).nth(index)?.content {
                    pdfcraft_engine::AddedContent::Text(text) => Some(text.clone()),
                    _ => None,
                }
            });
            if let Some(mut style) = current {
                style.set_color(rgb);
                // A gray or CMYK ink the new colour no longer shows goes with it (#6440).
                style.drop_stale_ink();
                if app.apply_edit(
                    ctx,
                    pdfcraft_engine::Edit::UpdateContent { page, index, content: pdfcraft_engine::AddedContent::Text(style.clone()) },
                ) {
                    app.text_font_page = style.font_resource.as_ref().map(|_| (app.views[view].id, page));
                    app.text_style = AddedText { text: String::new(), rect: [0.0; 4], aligns: Vec::new(), ..style };
                }
            }
        }
        Recolour::Armed => {
            app.text_style.set_color(rgb);
            app.text_style.drop_stale_ink();
        }
    }
}

/// What Format text formats.
pub(crate) enum Target {
    /// The paragraph open in the editor of the active view, with its look and spacing.
    Paragraph(Box<LineEditor>),
    /// The box of added text being typed.
    Draft(Box<TextDraft>),
    /// The selected added text: its page, its place among that page's added content, and its style.
    Added {
        /// The page.
        page: usize,
        /// The item's place among the page's added content.
        index: usize,
        /// The text's style as the page has it.
        text: AddedText,
    },
    /// Add text is armed: the style the next text gets.
    Armed(AddedText),
}

impl Target {
    /// What a colour picked for this target applies to.
    fn recolour(&self) -> Recolour {
        match self {
            Target::Paragraph(_) => Recolour::Paragraph,
            Target::Draft(_) => Recolour::Draft,
            Target::Added { page, index, .. } => Recolour::Added(*page, *index),
            Target::Armed(_) => Recolour::Armed,
        }
    }

    /// The look the panel shows and changes.
    fn look(&self) -> &AddedText {
        match self {
            Target::Paragraph(ed) => &ed.look,
            Target::Draft(draft) => &draft.style,
            Target::Added { text, .. } | Target::Armed(text) => text,
        }
    }

    /// The spacing a paragraph has beyond the look; added text has none.
    fn extras(&self) -> Option<&Extras> {
        match self {
            Target::Paragraph(ed) => Some(&ed.extras),
            _ => None,
        }
    }

    /// The text being typed in, for the alignment and script buttons; none for text that is not open.
    fn paragraphs(&self) -> Option<Paragraphs<'_>> {
        match self {
            Target::Paragraph(ed) => {
                let selection = ed.selection.as_ref().map(|s| crate::edit_text_ui::selected_bytes(&ed.text, s));
                Some(Paragraphs { text: &ed.text, script: ed.script(), selection, tidy: false })
            }
            Target::Draft(draft) => {
                let selection = draft.selection.as_ref().map(|s| crate::edit_text_ui::selected_bytes(&draft.text, s));
                Some(Paragraphs { text: &draft.text, script: characters_script(&draft.text, selection.as_ref()), selection, tidy: true })
            }
            Target::Added { .. } | Target::Armed(_) => None,
        }
    }
}

/// Text being typed in, for the alignment buttons: with some of it selected, they show and set the
/// alignment of the paragraphs (lines between `\n`s) the selection touches; with none, the box's.
pub(crate) struct Paragraphs<'a> {
    pub text: &'a str,
    /// A byte range of `text`; empty or `None` is nothing selected.
    pub selection: Option<std::ops::Range<usize>>,
    /// The box's own alignment is known (added text), so a paragraph set to it keeps no entry of its
    /// own. An edited paragraph's alignment is only guessed from where its rows sit: its rows keep
    /// every alignment set.
    pub tidy: bool,
    /// The script the selection (all of the text without one) is in: an edited paragraph's runs
    /// are raised or lowered by text rise, added text has the Unicode forms.
    pub script: Option<Script>,
}

/// The script the characters of `text` in `selection` are in, as Unicode forms.
fn characters_script(text: &str, selection: Option<&std::ops::Range<usize>>) -> Option<Script> {
    [Script::Super, Script::Sub].into_iter().find(|s| pdfcraft_engine::text_script::is_in(text, selection, *s))
}

impl Paragraphs<'_> {
    /// The paragraphs a selection touches, or `None` with nothing selected.
    fn selected(&self) -> Option<std::ops::RangeInclusive<usize>> {
        self.selection.clone().filter(|r| !r.is_empty()).map(|r| pdfcraft_engine::paragraph_align::selected(self.text, r))
    }

    /// The alignment the buttons show: the first selected paragraph's, or the box's.
    fn shown(&self, look: &AddedText) -> TextAlign {
        self.selected().map_or(look.align, |which| look.paragraph_align(*which.start()))
    }

    /// `align` picked: for the selected paragraphs, or the whole box (dropping theirs).
    fn choose(&self, look: &mut AddedText, align: TextAlign) {
        if !self.tidy && self.selected().is_some() {
            return;
        }
        match self.selected() {
            Some(which) => {
                let count = pdfcraft_engine::paragraph_align::count(self.text);
                look.aligns = pdfcraft_engine::paragraph_align::set(&look.aligns, count, which, align, self.tidy.then_some(look.align));
            }
            None => {
                look.align = align;
                look.aligns.clear();
            }
        }
    }
}

const SIZES: [f64; 16] = [4.0, 6.0, 8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 36.0, 48.0, 72.0];
const LINE_SPACINGS: [f64; 7] = [1.0, 1.15, 1.2, 1.5, 2.0, 2.5, 3.0];
const SCALES: [f64; 8] = [50.0, 75.0, 90.0, 100.0, 110.0, 125.0, 150.0, 200.0];
const CHAR_SPACINGS: [f64; 8] = [-1.0, -0.5, 0.0, 0.5, 1.0, 2.0, 3.0, 5.0];
/// What can be typed: horizontal scale in percent, character spacing in points.
const SCALE_RANGE: std::ops::RangeInclusive<f64> = 10.0..=400.0;
const CHAR_SPACING_RANGE: std::ops::RangeInclusive<f64> = -5.0..=50.0;
/// The paragraph spacings the field's menu offers, in points.
const PARAGRAPH_SPACINGS: [f64; 5] = [0.0, 6.0, 12.0, 18.0, 24.0];
/// The space between paragraphs the engine takes, in points: the bound the field shows and `apply` enforces.
const PARAGRAPH_SPACING_RANGE: std::ops::RangeInclusive<f64> = 0.0..=72.0;
/// The sizes the engine takes, in points: the bound the size field shows and `apply` enforces.
const SIZE_RANGE: RangeInclusive<f64> = 1.0..=500.0;

/// What the panel shows for a [`Target`].
pub(crate) struct Values {
    /// The character controls.
    pub character: CharacterValues,
    /// The paragraph controls.
    pub paragraph: ParagraphValues,
    /// The line spacing; `None` for none (added text).
    pub line_spacing: Option<LineSpacing>,
    /// The host font row the font field shows as current; `None` while an installed family or a mix is.
    pub font: Option<FontPick>,
}

/// A colour as the panel's swatch holds it.
fn rgba(color: [f64; 3]) -> Rgba {
    let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgba([byte(color[0]), byte(color[1]), byte(color[2]), 255])
}

fn panel_align(align: TextAlign) -> PanelAlign {
    match align {
        TextAlign::Left => PanelAlign::Left,
        TextAlign::Center => PanelAlign::Center,
        TextAlign::Right => PanelAlign::Right,
        TextAlign::Justify => PanelAlign::JustifyLeft,
    }
}

fn engine_align(align: PanelAlign) -> TextAlign {
    match align {
        PanelAlign::Left => TextAlign::Left,
        PanelAlign::Center => TextAlign::Center,
        PanelAlign::Right => TextAlign::Right,
        _ => TextAlign::Justify,
    }
}

/// The values the panel shows for `target`: the selection's formatting (mixed size, font, bold,
/// italic and colour show empty), the look and its spacing, and the alignment the selection has.
/// `fmt` is the open paragraph's [`LineEditor::selection_formatting`]; `sources` its page's fonts.
pub(crate) fn values(target: &Target, fmt: Option<&SelectionFormatting>, sources: &[(String, String)]) -> Values {
    let look = target.look();
    let extras = target.extras();
    let paragraphs = target.paragraphs();
    let mut character = CharacterValues::default();
    let shown_font = match fmt {
        Some(fmt) if fmt.font_shown != tl!("Mixed") => Some(fmt.font_shown.clone()),
        Some(_) => None,
        None => Some(
            look.font_resource
                .as_ref()
                .and_then(|r| sources.iter().find(|(res, _)| res == r).map(|(_, face)| face.clone()))
                .unwrap_or_else(|| look.family.label().to_string()),
        ),
    };
    character.family = shown_font.clone();
    character.size = match fmt {
        Some(fmt) => fmt.size.map(|s| s as f32),
        None => Some(look.size as f32),
    };
    character.color = match fmt {
        Some(fmt) => fmt.color.map(rgba),
        None => Some(rgba(look.color)),
    };
    let styleable = look.font_resource.is_none();
    character.faux_bold = fmt.map_or(Some(look.bold && styleable), |f| f.bold);
    character.faux_italic = fmt.map_or(Some(look.italic && styleable), |f| f.italic);
    character.underline = Some(extras.is_some_and(|e| e.underline));
    character.position = Some(match paragraphs.as_ref().and_then(|p| p.script) {
        Some(Script::Super) => BaselinePosition::Superscript,
        Some(Script::Sub) => BaselinePosition::Subscript,
        None => BaselinePosition::Normal,
    });
    character.horizontal_scale = Some(extras.map_or(100.0, |e| e.scale as f32));
    character.char_spacing = Some(extras.map_or(look.char_spacing, |e| e.char_spacing) as f32);

    let mut paragraph = ParagraphValues::default();
    let align = paragraphs.as_ref().map_or(look.align, |p| p.shown(look));
    paragraph.align = Some(panel_align(align));
    paragraph.space_after = Some(extras.map_or(0.0, |e| e.paragraph_spacing as f32));

    // A spacing of 0 is the paragraph's own.
    let line_spacing = extras.map(|e| if e.line_spacing == 0.0 { LineSpacing::Auto } else { LineSpacing::Multiple(e.line_spacing as f32) });
    let font = match (target, shown_font) {
        (Target::Paragraph(_), Some(shown)) => {
            if shown == tl!("Keep source fonts") {
                Some(FontPick::KeepSource)
            } else if let Some((resource, _)) = sources.iter().find(|(_, face)| *face == shown) {
                Some(FontPick::Resource(resource.clone()))
            } else {
                STANDARD.into_iter().find(|f| f.label() == shown).map(FontPick::Family)
            }
        }
        (Target::Paragraph(_), None) => None,
        _ => match &look.font_resource {
            Some(resource) if sources.iter().any(|(res, _)| res == resource) => Some(FontPick::Resource(resource.clone())),
            _ => Some(FontPick::Family(look.family)),
        },
    };
    Values { character, paragraph, line_spacing, font }
}

/// The controls `target` can't apply, each with why: the two list buttons always; underline, line
/// and paragraph spacing and scale for added text; bold and italic when added text uses an
/// explicit document font; superscript and subscript for text that is not open for typing;
/// alignment while a paragraph selection is not tidy.
pub(crate) fn unsupported(target: &Target) -> Vec<(FormatControl, Label)> {
    let planned = || Label::from(tl!("Planned").to_string());
    let mut out = vec![(FormatControl::BulletedList, planned()), (FormatControl::NumberedList, planned())];
    let paragraphs = target.paragraphs();
    if target.extras().is_none() {
        out.extend([
            (FormatControl::Underline, planned()),
            (FormatControl::LineSpacing, planned()),
            (FormatControl::ParagraphSpacing, planned()),
            (FormatControl::HorizontalScale, planned()),
        ]);
    }
    if !matches!(target, Target::Paragraph(_)) && target.look().font_resource.is_some() {
        out.extend([
            (FormatControl::Bold, Label::from(tl!("Bold is determined by the selected document font").to_string())),
            (FormatControl::Italic, Label::from(tl!("Italic is determined by the selected document font").to_string())),
        ]);
    }
    if paragraphs.is_none() {
        out.extend([(FormatControl::Superscript, planned()), (FormatControl::Subscript, planned())]);
    }
    if paragraphs.is_some_and(|p| !p.tidy && p.selected().is_some()) {
        out.push((FormatControl::Align, planned()));
    }
    out
}

/// The rows the font picker lists above the installed families, as groups of rows: `Keep source
/// fonts` (when `keep_source`, i.e. editing an existing paragraph) and the page's fonts, then the
/// standard three, then `Load font…`, `Reload` and what the installed-font scan found. The caller
/// borrows each group's rows into a `HostFontGroup`.
#[cfg(not(target_arch = "wasm32"))]
fn font_groups(
    sources: Option<&[(String, String)]>,
    keep_source: bool,
    installed: Option<&[pdfcraft_engine::text_fonts::FontFile]>,
) -> Vec<Vec<HostFontRow>> {
    let mut groups = Vec::new();
    if let Some(sources) = sources {
        let mut page = Vec::new();
        if keep_source {
            page.push(HostFontRow::action(FontPick::KeepSource.key(), tl!("Keep source fonts").to_string()));
        }
        for (resource, face) in sources.iter().filter(|(r, _)| !r.starts_with("PCApproved")) {
            page.push(HostFontRow::face(FontPick::Resource(resource.clone()).key(), face.clone(), None));
        }
        if !page.is_empty() {
            groups.push(page);
        }
    }
    groups.push(STANDARD.into_iter().map(|f| HostFontRow::face(FontPick::Family(f).key(), f.label(), None)).collect());
    if sources.is_some() {
        let mut more = vec![
            HostFontRow::action(FontPick::Load.key(), tl!("Load font…").to_string()),
            HostFontRow::action(FontPick::Reload.key(), tl!("Reload").to_string()),
        ];
        match installed {
            None => more.push(HostFontRow::notice(tl!("Finding document fonts…").to_string())),
            Some([]) => more.push(HostFontRow::notice(tl!("No openly licensed document fonts found. Load a font file.").to_string())),
            Some(_) => {}
        }
        groups.push(more);
    }
    groups
}

/// The face's style as the picker's style rows name it: the face without its family's name.
#[cfg(not(target_arch = "wasm32"))]
fn face_style(font: &pdfcraft_engine::text_fonts::FontFile) -> &str {
    font.face.strip_prefix(font.family.as_str()).map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&font.face)
}

/// The installed font file of `family`, in `style` when one is given: the face of that style, else
/// the family's plain face, else its first.
#[cfg(not(target_arch = "wasm32"))]
fn pick_installed<'a>(
    files: &'a [pdfcraft_engine::text_fonts::FontFile],
    family: &str,
    style: Option<&str>,
) -> Option<&'a pdfcraft_engine::text_fonts::FontFile> {
    let of_family = || files.iter().filter(|f| f.family == family);
    let wanted = style.and_then(|style| of_family().find(|f| face_style(f) == style || f.face == style));
    wanted.or_else(|| of_family().find(|f| f.face == f.family || face_style(f) == "Regular")).or_else(|| of_family().next())
}

/// The page's document fonts, by resource and name; `choices` adds the ones that are only there to choose from.
pub(crate) fn page_fonts(app: &PdfCraftApp, view: usize, page: usize, choices: bool) -> Vec<(String, String)> {
    let fonts = app.views.get(view).and_then(|v| app.session.get(v.id)).map(|d| d.text_editor_fonts(page)).unwrap_or_default();
    fonts.into_iter().filter(|f| choices || !f.choice_only).map(|f| (f.resource, f.face)).collect()
}

/// The text open for typing, as [`panel`] takes it.
pub(crate) struct OpenText {
    pub(crate) view: usize,
    pub(crate) target: Target,
    pub(crate) fmt: Option<SelectionFormatting>,
    pub(crate) sources: Vec<(String, String)>,
}

/// What is being typed in: a paragraph of the page, whose formatting applies as it changes, or a box of added text.
pub(crate) fn open_text(app: &PdfCraftApp) -> Option<OpenText> {
    let (view, _) = app.active_ids()?;
    let session = &app.views.get(view)?.session;
    if let Some(mut ed) = session.line_editor.clone() {
        let sources = page_fonts(app, view, ed.page, true);
        let fmt = ed.selection_formatting(&sources);
        ed.sync_selection_look(&fmt);
        return Some(OpenText { view, target: Target::Paragraph(Box::new(ed)), fmt: Some(fmt), sources });
    }
    let draft = session.content.draft.clone()?;
    let sources = page_fonts(app, view, draft.page, false);
    Some(OpenText { view, target: Target::Draft(Box::new(draft)), fmt: None, sources })
}

/// Does what the Bold, Italic or Underline button does, for its key.
pub(crate) fn toggle(ctx: &egui::Context, app: &mut PdfCraftApp, command: &str) {
    let Some(OpenText { view, target, fmt, sources }) = open_text(app) else { return };
    let now = values(&target, fmt.as_ref(), &sources).character;
    let (control, on, change): (_, _, fn(bool) -> CharacterChange) = match command {
        "text.bold" => (FormatControl::Bold, now.faux_bold, CharacterChange::FauxBold),
        "text.italic" => (FormatControl::Italic, now.faux_italic, CharacterChange::FauxItalic),
        _ => (FormatControl::Underline, now.underline, CharacterChange::Underline),
    };
    if !unsupported(&target).iter().any(|(off, _)| *off == control) {
        let change = FormatTextChange::Character(change(on != Some(true)));
        apply(ctx, app, view, target, &[picked_once(change, &Label::from(tl!("Format text")))]);
    }
}

/// Format text for `target`, and its edits applied: the font card of an open paragraph, then the font, the size and
/// style, the colour, the alignment and the spacing. `fmt` is the open paragraph's ([`values`]); `sources` are the
/// page's document fonts. The colour picker's answer is applied to the same target when it comes.
pub(crate) fn panel(
    app: &mut PdfCraftApp,
    ui: &mut egui::Ui,
    view: usize,
    target: Target,
    fmt: Option<&SelectionFormatting>,
    sources: &[(String, String)],
) {
    let card = font_card(app, view, &target);
    let colors = document_colors(app, ui, view, &target);
    #[cfg(not(target_arch = "wasm32"))]
    app.installed_document_fonts(false);
    let shown = Stack::new().label(tl!("Format text")).fill_width().gap(Gap::Item).show(ui, |ui, _| {
        let ask = card.as_ref().and_then(|card| {
            let doc = app.views.get(view).and_then(|view| app.session.get(view.id))?;
            let ask = card.show(ui, doc);
            ui.add_space(Env::of(ui).tokens.space.gap.tight);
            ask
        });
        let controls = Controls {
            v: values(&target, fmt, sources),
            unsupported: unsupported(&target),
            target: &target,
            sources,
            colors: &colors,
            #[cfg(not(target_arch = "wasm32"))]
            installed: app.document_fonts.as_ref(),
        };
        (ask, controls.show(ui))
    });
    let Some((ask, out)) = shown.inner else { return };
    if let Some(CardAsk::FontFile) = ask
        && let Target::Paragraph(ed) = &target
    {
        app.pick_files(crate::files::FilePurpose::TextFont { page: ed.page }, false);
    }
    let which = target.recolour();
    if let Some(request) = out.other_color {
        app.open_colour_picker(crate::colour_picker::PickerHost::App, request, move |app, ctx, color| recolour(ctx, app, view, which, color));
    }
    if let Some(color) = out.color {
        recolour(ui.ctx(), app, view, which, color);
        return;
    }
    apply(ui.ctx(), app, view, target, &out.edits);
}

/// What there is to say about the font of the open paragraph; nothing for text added in this session.
fn font_card(app: &PdfCraftApp, view: usize, target: &Target) -> Option<FontCard> {
    let Target::Paragraph(ed) = target else { return None };
    let view = app.views.get(view)?;
    let doc = app.session.get(view.id)?;
    let base_font = with_blocks(view, doc, ed.page, |blocks| blocks.get(ed.block).map(|block| block.base_font.clone()))?;
    FontCard::of(doc, view.id, ed, &base_font)
}

/// `read` over the paragraphs of `page`: the ones the page view has, when they are of the document as it is.
fn with_blocks<R>(view: &crate::DocView, doc: &pdfcraft_engine::Document, page: usize, read: impl FnOnce(&[pdfcraft_engine::TextBlock]) -> R) -> R {
    match view.session.edit_lines.get(&page) {
        Some((generation, blocks)) if *generation == doc.edit_generation() => read(blocks),
        _ => read(&doc.text_blocks(page)),
    }
}

/// How many colours are offered in one row, the document's own first.
const COLORS: usize = 7;

/// The colours of the page the text stands on, the one with the most text first, then the theme's own to fill the row.
/// Read again only when the document changed.
fn document_colors(app: &PdfCraftApp, ui: &egui::Ui, view: usize, target: &Target) -> Palette {
    let Some(view) = app.views.get(view) else { return Palette::default() };
    let Some(doc) = app.session.get(view.id) else { return Palette::default() };
    let page = match target {
        Target::Paragraph(ed) => ed.page,
        Target::Draft(draft) => draft.page,
        Target::Added { page, .. } => *page,
        Target::Armed(_) => view.current(),
    };
    let key = (format!("{:?}", view.id), doc.edit_generation(), page);
    let id = egui::Id::unique("document-colors");
    if let Some((of, palette)) = ui.data(|data| data.get_temp::<((String, u64, usize), Palette)>(id))
        && of == key
    {
        return palette;
    }
    let mut own: Vec<([u8; 3], usize)> = Vec::new();
    with_blocks(view, doc, page, |blocks| {
        for block in blocks.iter().filter(|block| !block.invisible) {
            let Rgba([r, g, b, _]) = rgba(block.color);
            let letters = block.text.chars().count();
            match own.iter_mut().find(|(color, _)| *color == [r, g, b]) {
                Some((_, count)) => *count += letters,
                None => own.push(([r, g, b], letters)),
            }
        }
    });
    own.sort_by_key(|(_, letters)| std::cmp::Reverse(*letters));
    let palette = Palette::of(own.into_iter().map(|(color, _)| color));
    ui.data_mut(|data| data.insert_temp(id, (key, palette.clone())));
    palette
}

/// The colours offered in one press.
#[derive(Clone, Debug, Default, PartialEq)]
struct Palette {
    colors: Vec<[u8; 3]>,
    /// How many of them, from the first, are the document's own.
    own: usize,
}

impl Palette {
    /// The document's own colours, and the theme's accents after them. Black is always there: it is what text is set in.
    fn of(own: impl IntoIterator<Item = [u8; 3]>) -> Self {
        let mut colors: Vec<[u8; 3]> = own.into_iter().take(COLORS - 2).collect();
        let count = colors.len();
        let others = std::iter::once([0; 3]).chain(crate::look::accents().iter().map(|accent| {
            let Rgba([r, g, b, _]) = accent.light;
            [r, g, b]
        }));
        for color in others {
            if colors.len() < COLORS && !colors.contains(&color) {
                colors.push(color);
            }
        }
        Self { colors, own: count }
    }
}

/// What the controls did in this pass.
#[derive(Default)]
struct Shown {
    edits: Vec<EditEvent<FormatTextChange>>,
    /// One of the offered colours was picked.
    color: Option<craft::theme::Srgba>,
    /// Another colour was asked for.
    other_color: Option<ColorRequest>,
}

/// The controls of the text's look.
struct Controls<'a> {
    v: Values,
    unsupported: Vec<(FormatControl, Label)>,
    target: &'a Target,
    sources: &'a [(String, String)],
    colors: &'a Palette,
    #[cfg(not(target_arch = "wasm32"))]
    installed: Option<&'a crate::files::InstalledFonts>,
}

impl Controls<'_> {
    /// Why `control` cannot be used for this text; `None` when it can.
    fn reason(&self, control: FormatControl) -> Option<&Label> {
        self.unsupported.iter().find(|(c, _)| *c == control).map(|(_, reason)| reason)
    }

    /// Whether `control` is there: what this kind of text cannot take yet is not shown.
    fn offers(&self, control: FormatControl) -> bool {
        self.reason(control).is_none()
    }

    fn show(&self, ui: &mut egui::Ui) -> Shown {
        let env = Env::of(ui);
        let mut out = Shown::default();
        let t = env.tokens.clone();
        let (width, height, gap) = (ui.available_width(), t.size.control.md, t.space.gap.item);
        let row = |ui: &mut egui::Ui| ui.allocate_exact_size(vec2(width, height), Sense::hover()).0;
        let painted = Painted::from_here(ui);

        let font = row(ui);
        self.font(ui, &env, font, &mut out);

        let line = row(ui);
        let toggles = height * 5.0;
        let size = Rect::from_min_max(line.min, pos2(line.right() - toggles - gap, line.bottom()));
        self.size(ui, &env, size.with_max_x(size.right().min(size.left() + t.size.length.number.md)), &mut out);
        self.style(ui, &env, Rect::from_min_max(pos2(line.right() - toggles, line.top()), line.max), &mut out);

        let line = row(ui);
        self.color(ui, &env, line, &mut out);
        let line = row(ui);
        self.align(ui, &env, line, &mut out);
        ui.add_space(t.space.gap.tight);
        self.spacing(ui, &env, width, &mut out);
        quiet_fields(ui, painted);
        out
    }

    /// The font: the page's own fonts, the standard three and the installed ones.
    fn font(&self, ui: &mut egui::Ui, env: &Env, rect: Rect, out: &mut Shown) {
        let words = env.words::<CharacterWords>();
        let family = self.v.character.family.clone().map_or(Mixed::Mixed, Mixed::Same);
        #[cfg(not(target_arch = "wasm32"))]
        {
            static EMPTY_CATALOG: std::sync::OnceLock<std::sync::Arc<craft::font_catalog::Catalog>> = std::sync::OnceLock::new();
            let keep_source = matches!(self.target, Target::Paragraph(_));
            let rows = font_groups(Some(self.sources), keep_source, self.installed.map(|i| i.files.as_slice()));
            let groups: Vec<HostFontGroup<'_>> = rows.iter().map(|rows| HostFontGroup::new(None, rows)).collect();
            let catalog = match self.installed {
                Some(installed) => &installed.catalog,
                None => EMPTY_CATALOG.get_or_init(|| {
                    let catalog = std::sync::Arc::new(craft::font_catalog::Catalog::of_files(Vec::new()));
                    let _ = catalog.families();
                    catalog
                }),
            };
            let picker = FontPicker::new(words.family.clone(), Bind::given(family), catalog).host(&groups);
            let picker = match self.v.font.as_ref() {
                Some(pick) => picker.current_host(pick.key()),
                None => picker,
            };
            let picked = picker.show_at(ui, rect);
            let ends = |event: &EditEvent<String>| matches!(event, EditEvent::Commit { .. } | EditEvent::Set { .. });
            let families = picked.edit.events.into_iter().filter(ends);
            out.edits.extend(families.map(|event| event.map(|name| FormatTextChange::Character(CharacterChange::Family(name)))));
            if let Some(style) = picked.picked_style {
                out.edits.push(picked_once(FormatTextChange::Character(CharacterChange::Style(style)), &words.style));
            }
            if let Some(key) = picked.host_picked {
                out.edits.push(picked_once(FormatTextChange::HostFont(key), &words.family));
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let entries: Vec<Entry<String>> = STANDARD.iter().map(|f| Entry::new(f.label().to_owned(), f.label())).collect();
            let picked = Select::new(words.family.clone(), Bind::given(family), &entries).placeholder("—").show_at(ui, rect);
            out.edits.extend(picked.events.into_iter().map(|event| event.map(|name| FormatTextChange::Character(CharacterChange::Family(name)))));
        }
    }

    fn size(&self, ui: &mut egui::Ui, env: &Env, rect: Rect, out: &mut Shown) {
        let words = env.words::<CharacterWords>();
        let presets = lengths(env, &SIZES);
        let field = points(words.size.clone(), self.v.character.size, SIZE_RANGE, &presets);
        numbers(field.show_at(ui, rect), out, |v| FormatTextChange::Character(CharacterChange::Size(v)));
    }

    /// Bold, italic, underline, superscript and subscript.
    fn style(&self, ui: &mut egui::Ui, env: &Env, rect: Rect, out: &mut Shown) {
        let words = env.words::<FormatTextWords>();
        let cw = env.words::<CharacterWords>();
        let position = |of: BaselinePosition| self.v.character.position.map(|position| position == of);
        let raise = |of: BaselinePosition| move |on: bool| CharacterChange::Position(if on { of } else { BaselinePosition::Normal });
        let toggles: [(&Label, &'static str, Option<bool>, FormatControl, &dyn Fn(bool) -> CharacterChange); 5] = [
            (&words.bold, "text_bold", self.v.character.faux_bold, FormatControl::Bold, &CharacterChange::FauxBold),
            (&words.italic, "text_italic", self.v.character.faux_italic, FormatControl::Italic, &CharacterChange::FauxItalic),
            (&cw.underline, "text_underline", self.v.character.underline, FormatControl::Underline, &CharacterChange::Underline),
            (
                &cw.superscript,
                "text_superscript",
                position(BaselinePosition::Superscript),
                FormatControl::Superscript,
                &raise(BaselinePosition::Superscript),
            ),
            (&cw.subscript, "text_subscript", position(BaselinePosition::Subscript), FormatControl::Subscript, &raise(BaselinePosition::Subscript)),
        ];
        let side = rect.height();
        for (at, (name, icon, on, control, change)) in toggles.into_iter().enumerate() {
            let square = Rect::from_min_size(pos2(rect.left() + side * at as f32, rect.top()), Vec2::splat(side));
            let button = ToggleButton::new(name.clone(), Bind::given(on.map_or(Mixed::Mixed, Mixed::Same))).icon(IconId::new(icon)).icon_only();
            let button = match self.reason(control) {
                Some(why) => button.enabled(false).tooltip(TooltipSpec::new(name.clone()).disabled_text(why.clone())),
                None => button,
            };
            let events = button.show_at(ui, square).edit.events;
            out.edits.extend(events.into_iter().map(|event| event.map(|on| FormatTextChange::Character(change(on)))));
        }
    }

    /// The document's own colours as dots, a few more after a gap, and the way to any other colour.
    fn color(&self, ui: &mut egui::Ui, env: &Env, rect: Rect, out: &mut Shown) {
        let words = env.words::<CharacterWords>();
        let now = self.v.character.color;
        let well = Rect::from_min_max(pos2(rect.right() - rect.height(), rect.top()), rect.max);
        let brush = Brush::new(ui);
        let t = brush.tokens().clone();
        let (dot, gap) = (t.size.icon.lg, t.space.gap.item);
        let count = self.colors.colors.len();
        let split = if self.colors.own > 0 && self.colors.own < count { gap } else { 0.0 };
        // Room for the ring of the first dot, whose edge lines up with the fields.
        let ring = 5.0;
        let pitch = ((well.left() - gap - rect.left() - split - ring) / count.max(1) as f32).min(dot + gap);
        let place = |at: usize| {
            let x = ring + dot / 2.0 + pitch * at as f32 + if at >= self.colors.own { split } else { 0.0 };
            Rect::from_center_size(pos2(x, rect.height() / 2.0), vec2(pitch, rect.height()))
        };
        let same = |color: [u8; 3]| now.is_some_and(|Rgba([r, g, b, _])| [r, g, b] == color);
        let spots: Vec<Spot> = self
            .colors
            .colors
            .iter()
            .enumerate()
            .map(|(at, [r, g, b])| {
                let color = format!("#{r:02X}{g:02X}{b:02X}");
                let own = at < self.colors.own;
                let name = if own { tl!("{color}, a colour of this document") } else { tl!("Colour {color}") };
                let name = crate::i18n::fmt(name, &[("color", &color)]);
                Spot::new(place(at), name.clone()).tip(name).selected(same([*r, *g, *b]))
            })
            .collect();
        let board = Board::new(tl!("Colours"), rect.size(), &spots).choices().show_at(ui, rect);
        for ((color, spot), lit) in self.colors.colors.iter().zip(&spots).zip(&board.lit) {
            let center = spot.rect.translate(rect.min.to_vec2()).center();
            let [r, g, b] = *color;
            let radius = dot / 2.0;
            // Under the pointer a dot grows a little; the chosen one has a ring round it.
            brush.painter.circle_filled(center, radius + lit.hover, egui::Color32::from_rgb(r, g, b));
            brush.painter.circle_stroke(center, radius + lit.hover, egui::Stroke::new(1.0, ink(t.color.line.button_edge)));
            if spot.selected || lit.focused {
                let color = if spot.selected { t.color.accent.indicator } else { t.color.line.focus };
                brush.painter.circle_stroke(center, radius + 3.0, egui::Stroke::new(t.stroke.focus, ink(color)));
            }
        }
        if let Some([r, g, b]) = board.picked.and_then(|at| self.colors.colors.get(at)).copied() {
            out.color = Some(craft::theme::Srgba::from(Rgba([r, g, b, 255])));
        }
        let other = IconButton::new(IconId::new("palette")).label(words.text_color.clone()).tooltip(tl!("Another colour…"));
        if other.show_at(ui, well).clicked() {
            out.other_color = Some(ColorRequest::new(COLOR_KEY, now.map(craft::theme::Srgba::from)).title(words.text_color.clone()));
        }
    }

    fn align(&self, ui: &mut egui::Ui, env: &Env, rect: Rect, out: &mut Shown) {
        let words = env.words::<ParagraphWords>();
        let entries = [
            (PanelAlign::Left, "align_left", &words.left),
            (PanelAlign::Center, "align_center", &words.center),
            (PanelAlign::Right, "align_right", &words.right),
            (PanelAlign::JustifyLeft, "align_justify", &words.justify_left),
        ]
        .map(|(align, icon, name)| Entry::new(align, name.clone()).icon(IconId::new(icon)));
        let value = self.v.paragraph.align.map_or(Mixed::Mixed, Mixed::Same);
        let brush = Brush::new(ui);
        brush.fill(rect, brush.tokens().shape.radius.button, brush.tokens().color.surface.sunken);
        let strip = Segmented::new(words.alignment.clone(), Bind::given(value), &entries).sizing(Sizing::FillWidth);
        let strip = match self.reason(FormatControl::Align) {
            Some(why) => strip.enabled(false).tooltip(TooltipSpec::new(words.alignment.clone()).disabled_text(why.clone())),
            None => strip,
        };
        if let Some(align) = strip.show_at(ui, rect).events.landed().copied() {
            out.edits.push(picked_once(FormatTextChange::Paragraph(ParagraphChange::Align(align)), &words.alignment));
        }
    }

    /// Two by two: the space between lines and between letters, between paragraphs, and how wide the letters are.
    fn spacing(&self, ui: &mut egui::Ui, env: &Env, width: f32, out: &mut Shown) {
        let words = env.words::<FormatTextWords>();
        let brush = Brush::new(ui);
        let t = brush.tokens().clone();
        let (caption, height, gap) = (t.typography.caption.line_height + t.space.gap.tight, t.size.control.md, t.space.gap.item);
        let half = (width - gap) / 2.0;
        let offered: Vec<FormatControl> =
            [FormatControl::LineSpacing, FormatControl::CharSpacing, FormatControl::ParagraphSpacing, FormatControl::HorizontalScale]
                .into_iter()
                .filter(|control| self.offers(*control))
                .collect();
        for pair in offered.chunks(2) {
            let (line, _) = ui.allocate_exact_size(vec2(width, caption + height), Sense::hover());
            for (at, control) in pair.iter().enumerate() {
                let left = line.left() + (half + gap) * at as f32;
                let field = Rect::from_min_size(pos2(left, line.top() + caption), vec2(half, height));
                let name = match control {
                    FormatControl::LineSpacing => words.line_spacing.clone(),
                    FormatControl::ParagraphSpacing => words.paragraph_spacing.clone(),
                    FormatControl::CharSpacing => tl!("Letter spacing").into(),
                    _ => tl!("Letter width").into(),
                };
                let font = brush.font(TypeRole::Caption, Weight::Regular);
                let at = pos2(left + 1.0, line.top());
                brush.text(at, egui::Align2::LEFT_TOP, env.view().resolve(&name).as_str(), font, t.color.text.muted, half);
                self.spacing_field(ui, env, *control, name, field, out);
            }
        }
    }

    fn spacing_field(&self, ui: &mut egui::Ui, env: &Env, control: FormatControl, name: Label, rect: Rect, out: &mut Shown) {
        match control {
            FormatControl::LineSpacing => {
                let units = env.units();
                let mut offered = vec![LineSpacing::Auto];
                offered.extend(LINE_SPACINGS.iter().map(|times| LineSpacing::Multiple(*times as f32)));
                // With nothing to set it on it still reads Auto, not a mix.
                let now = self.v.line_spacing.unwrap_or(LineSpacing::Auto);
                if !offered.contains(&now) {
                    offered.push(now);
                }
                let entries: Vec<Entry<LineSpacing>> = offered
                    .into_iter()
                    .map(|spacing| match spacing {
                        LineSpacing::Multiple(times) => Entry::new(spacing, units.number(f64::from(times), 0..=2)),
                        _ => Entry::new(spacing, tl!("As it is")),
                    })
                    .collect();
                let picked = Select::new(name.clone(), Bind::given(now), &entries).show_at(ui, rect);
                out.edits.extend(picked.events.into_iter().map(|event| event.map(FormatTextChange::LineSpacing)));
            }
            FormatControl::ParagraphSpacing => {
                let presets = lengths(env, &PARAGRAPH_SPACINGS);
                let field = points(name, self.v.paragraph.space_after, PARAGRAPH_SPACING_RANGE, &presets);
                numbers(field.show_at(ui, rect), out, |v| FormatTextChange::Paragraph(ParagraphChange::SpaceAfter(v)));
            }
            FormatControl::CharSpacing => {
                let presets = lengths(env, &CHAR_SPACINGS);
                let field = points(name, self.v.character.char_spacing, CHAR_SPACING_RANGE, &presets);
                numbers(field.show_at(ui, rect), out, |v| FormatTextChange::Character(CharacterChange::CharSpacing(v)));
            }
            _ => {
                let units = env.units();
                let presets: Vec<Entry<NumberPick>> =
                    SCALES.iter().map(|scale| Entry::new(NumberPick::Number(*scale), units.text(UnitKind::Percent, *scale, 0..=0))).collect();
                let field = NumberField::new(name, Bind::given(number(self.v.character.horizontal_scale)))
                    .range(SCALE_RANGE)
                    .unit_kind(UnitKind::Percent)
                    .step(UnitKind::Percent.step())
                    .max_decimals(1)
                    .presets(&presets)
                    .sizing(Sizing::FillWidth);
                numbers(field.show_at(ui, rect), out, |v| FormatTextChange::Character(CharacterChange::HorizontalScale(v)));
            }
        }
    }
}

/// A field over a length in points, with the lengths its menu offers.
fn points<'a>(name: Label, value: Option<f32>, range: RangeInclusive<f64>, presets: &'a [Entry<NumberPick>]) -> NumberField<'a> {
    let units = LengthUnits::new(UnitKind::Points, UnitKind::Points, UnitKind::POINTS_PER_INCH);
    NumberField::length(name, Bind::given(number(value)), units).range(range).presets(presets).mixed_word(true).sizing(Sizing::FillWidth)
}

/// The rows of a length field's menu.
fn lengths(env: &Env, points: &[f64]) -> Vec<Entry<NumberPick>> {
    let units = env.units();
    points.iter().map(|p| Entry::new(NumberPick::Number(*p), units.text(UnitKind::Points, *p, 0..=2))).collect()
}

/// A number as a field holds it; a missing one is a mix.
fn number(value: Option<f32>) -> Mixed<Option<f64>> {
    value.map_or(Mixed::Mixed, |value| Mixed::Same(Some(f64::from(value))))
}

/// Takes what a number field did as changes; a cleared field is none.
fn numbers(field: NumberOutput, out: &mut Shown, change: impl Fn(f32) -> FormatTextChange) {
    let set = field.edit.events.into_iter().filter(|event| !matches!(event.value(), Some(None)));
    out.edits.extend(set.map(|event| event.map(|value| change(value.unwrap_or_default() as f32))));
}

/// A press that makes one change, as the event of it.
fn picked_once(change: FormatTextChange, name: &Label) -> EditEvent<FormatTextChange> {
    EditEvent::set(Mixed::Mixed, change, name.as_str().into(), None)
}
/// What a step of one change leaves for the caller, beyond the look and spacing it changed in place.
enum Special {
    /// Superscript or Subscript, for the selected paragraphs' text.
    Script(Script),
    /// A size to commit, within [`SIZE_RANGE`].
    Size(f64),
    /// A font picked in the font row.
    Font(FontPick),
    /// An installed family picked (a family not among the standard three).
    Family(String),
    /// A style row picked for the family.
    Style(String),
}

/// One change applied to `look` (and `extras`, for a paragraph): what it sets in place, or what it
/// asks of the caller. A value outside what the engine takes changes nothing.
fn step(look: &mut AddedText, extras: Option<&mut Extras>, paragraphs: Option<&Paragraphs<'_>>, change: &FormatTextChange) -> Option<Special> {
    let finite = |v: f32, range: &RangeInclusive<f64>| {
        let v = f64::from(v);
        v.is_finite().then(|| v.clamp(*range.start(), *range.end()))
    };
    match change {
        FormatTextChange::Character(change) => match change {
            CharacterChange::Size(v) => {
                let v = f64::from(*v);
                (v.is_finite() && SIZE_RANGE.contains(&v)).then_some(Special::Size(v))
            }
            CharacterChange::FauxBold(on) => {
                if look.font_resource.is_none() {
                    look.bold = *on;
                }
                None
            }
            CharacterChange::FauxItalic(on) => {
                if look.font_resource.is_none() {
                    look.italic = *on;
                }
                None
            }
            CharacterChange::Underline(on) => {
                if let Some(extras) = extras {
                    extras.underline = *on;
                }
                None
            }
            CharacterChange::Position(position) => {
                let paragraphs = paragraphs?;
                let on = |script| paragraphs.script == Some(script);
                match position {
                    BaselinePosition::Superscript => Some(Special::Script(Script::Super)),
                    BaselinePosition::Subscript => Some(Special::Script(Script::Sub)),
                    // Pressing the pressed one: back to the baseline (or to plain characters).
                    _ if on(Script::Super) => Some(Special::Script(Script::Super)),
                    _ if on(Script::Sub) => Some(Special::Script(Script::Sub)),
                    _ => None,
                }
            }
            CharacterChange::HorizontalScale(v) => {
                if let (Some(extras), Some(v)) = (extras, finite(*v, &SCALE_RANGE)) {
                    extras.scale = v;
                }
                None
            }
            CharacterChange::CharSpacing(v) => {
                if let Some(v) = finite(*v, &CHAR_SPACING_RANGE) {
                    match extras {
                        Some(extras) => extras.char_spacing = v,
                        None => look.char_spacing = v,
                    }
                }
                None
            }
            CharacterChange::Family(name) => match STANDARD.into_iter().find(|f| f.label() == name) {
                Some(family) => Some(Special::Font(FontPick::Family(family))),
                None => Some(Special::Family(name.clone())),
            },
            CharacterChange::Style(style) => Some(Special::Style(style.clone())),
            _ => None,
        },
        FormatTextChange::HostFont(key) => FontPick::from_key(key).map(Special::Font),
        FormatTextChange::Paragraph(ParagraphChange::Align(align)) => {
            let align = engine_align(*align);
            match paragraphs {
                Some(p) => p.choose(look, align),
                None => {
                    look.align = align;
                    look.aligns.clear();
                }
            }
            None
        }
        FormatTextChange::Paragraph(ParagraphChange::SpaceAfter(space)) => {
            if let (Some(extras), Some(space)) = (extras, finite(*space, &PARAGRAPH_SPACING_RANGE)) {
                extras.paragraph_spacing = space;
            }
            None
        }
        FormatTextChange::LineSpacing(spacing) => {
            if let Some(extras) = extras {
                match spacing {
                    LineSpacing::Auto => extras.line_spacing = 0.0,
                    LineSpacing::Multiple(times) if times.is_finite() && *times > 0.0 => extras.line_spacing = f64::from(*times),
                    _ => {}
                }
            }
            None
        }
        _ => None,
    }
}

/// The changes of one pass that take effect: a gesture's last value (`Commit`) and a one-step pick
/// (`Set`). `Begin`, `Update` and `Cancel` preview nothing; production applies on commit.
fn committed(edits: &[EditEvent<FormatTextChange>]) -> Vec<&FormatTextChange> {
    edits
        .iter()
        .filter_map(|edit| match edit {
            EditEvent::Commit { after, .. } | EditEvent::Set { after, .. } => Some(after),
            _ => None,
        })
        .collect()
}

/// Deferred host actions collected while applying a pass's changes to added text.
#[derive(Default)]
struct AddedFontAction {
    load: bool,
    reload: bool,
    installed_family: Option<String>,
    installed_style: Option<String>,
}

impl AddedFontAction {
    /// Applies a font or size [`Special`] to `style`, recording any host action (picker, reload,
    /// installed font) to run after the style update.
    fn take(&mut self, style: &mut AddedText, special: Special) {
        match special {
            Special::Size(size) => style.size = size,
            Special::Font(pick) => match pick {
                FontPick::KeepSource => style.font_resource = None,
                FontPick::Resource(resource) => {
                    style.font_resource = Some(resource);
                    style.bold = false;
                    style.italic = false;
                }
                FontPick::Family(family) => {
                    style.family = family;
                    style.font_resource = None;
                }
                FontPick::Load => self.load = true,
                FontPick::Reload => self.reload = true,
            },
            Special::Family(name) => self.installed_family = Some(name),
            Special::Style(name) => self.installed_style = Some(name),
            Special::Script(_) => {}
        }
    }

    /// Runs any deferred font picker, installed-font load or rescan for `page`.
    fn finish(self, ctx: &egui::Context, app: &mut PdfCraftApp, page: Option<usize>) {
        if self.load
            && let Some(page) = page
        {
            app.pick_files(crate::files::FilePurpose::TextFont { page }, false);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.reload {
                let _ = app.installed_document_fonts(true);
            }
            if let (Some(family), Some(page)) = (self.installed_family, page) {
                let path = app
                    .installed_document_fonts(false)
                    .and_then(|i| pick_installed(&i.files, &family, self.installed_style.as_deref()).map(|f| f.path.clone()));
                if let Some(path) = path {
                    app.use_paths(ctx, crate::files::FilePurpose::TextFont { page }, &[path]);
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = (ctx, self.reload, self.installed_family, self.installed_style);
    }
}

/// Applies the edits of one pass to `target`: the engine edit that follows is one undoable change
/// (`apply_line_format`, `restyle_draft` or an `UpdateContent`), made only when something changed.
/// Only this pass's own edits are applied, so a second pass in a frame applies nothing again.
pub(crate) fn apply(ctx: &egui::Context, app: &mut PdfCraftApp, view: usize, target: Target, edits: &[EditEvent<FormatTextChange>]) {
    let changes = committed(edits);
    if changes.is_empty() {
        return;
    }
    match target {
        Target::Paragraph(mut ed) => {
            if apply_paragraph(ctx, app, &mut ed, &changes) {
                app.apply_line_format(ctx, view, *ed);
            }
        }
        Target::Draft(draft) => {
            let page = Some(draft.page);
            let mut style = draft.style.clone();
            let mut toggled = None;
            let mut actions = AddedFontAction::default();
            for change in &changes {
                let selection = draft.selection.as_ref().map(|s| crate::edit_text_ui::selected_bytes(&draft.text, s));
                let paragraphs = Paragraphs { text: &draft.text, script: characters_script(&draft.text, selection.as_ref()), selection, tidy: true };
                match step(&mut style, None, Some(&paragraphs), change) {
                    Some(Special::Script(script)) => {
                        let mut next = toggled.take().unwrap_or_else(|| (*draft).clone());
                        if crate::edit_text_ui::toggle_script(&mut next.text, &mut next.selection, script) {
                            toggled = Some(next);
                        }
                    }
                    Some(special) => actions.take(&mut style, special),
                    None => {}
                }
            }
            if let Some(next) = toggled
                && let Some(slot) = app.views.get_mut(view)
            {
                slot.session.content.draft = Some(next);
            }
            if style != draft.style {
                app.restyle_draft(ctx, view, style);
            }
            actions.finish(ctx, app, page);
        }
        Target::Added { page, index, text } => {
            let mut style = text.clone();
            let mut actions = AddedFontAction::default();
            for change in &changes {
                if let Some(special) = step(&mut style, None, None, change) {
                    actions.take(&mut style, special);
                }
            }
            if style != text {
                // The reusable style follows the selection only when the edit took, so a refused one adds nothing odd later.
                if app.apply_edit(
                    ctx,
                    pdfcraft_engine::Edit::UpdateContent { page, index, content: pdfcraft_engine::AddedContent::Text(style.clone()) },
                ) {
                    app.text_style = AddedText { text: String::new(), rect: [0.0; 4], aligns: Vec::new(), ..style };
                }
            }
            actions.finish(ctx, app, Some(page));
        }
        Target::Armed(text) => {
            let page = app.views.get(view).map(|v| v.current());
            let mut style = text.clone();
            let mut actions = AddedFontAction::default();
            for change in &changes {
                if let Some(special) = step(&mut style, None, None, change) {
                    actions.take(&mut style, special);
                }
            }
            if style != text {
                app.text_font_page = page.and_then(|p| style.font_resource.as_ref().map(|_| (app.views[view].id, p)));
                app.text_style = style;
            }
            actions.finish(ctx, app, page);
        }
    }
}

/// The open paragraph's changes applied to its editor; whether anything changed, so the caller
/// applies the paragraph.
fn apply_paragraph(ctx: &egui::Context, app: &mut PdfCraftApp, ed: &mut LineEditor, changes: &[&FormatTextChange]) -> bool {
    let before = (ed.look.clone(), ed.extras);
    let mut changed = false;
    // An installed family and its style row arrive as two changes of the same pass.
    let mut family = None;
    let mut style = None;
    for change in changes {
        let special = {
            let selection = ed.selection.as_ref().map(|s| crate::edit_text_ui::selected_bytes(&ed.text, s));
            let paragraphs = Paragraphs { text: &ed.text, script: ed.script(), selection, tidy: false };
            step(&mut ed.look, Some(&mut ed.extras), Some(&paragraphs), change)
        };
        match special {
            Some(Special::Size(size)) => {
                ed.choose_size(size);
                changed = true;
            }
            Some(Special::Script(script)) => {
                let raised = ed.toggle_rise(script);
                // Nothing is raised for text too small to read as off the baseline: say so, as text_script does.
                if !raised && ed.script_too_small(script) {
                    app.notify(match script {
                        pdfcraft_engine::text_script::Script::Super => tl!("The text is too small to draw as superscript.").to_string(),
                        pdfcraft_engine::text_script::Script::Sub => tl!("The text is too small to draw as subscript.").to_string(),
                    });
                }
                changed |= raised;
            }
            Some(Special::Font(pick)) => match pick {
                FontPick::KeepSource => {
                    ed.keep_source_font();
                    changed = true;
                }
                FontPick::Resource(resource) => {
                    ed.font_resource = Some(resource);
                    changed = true;
                }
                FontPick::Family(f) => {
                    ed.choose_family(f);
                    changed = true;
                }
                FontPick::Load => app.pick_files(crate::files::FilePurpose::TextFont { page: ed.page }, false),
                FontPick::Reload => {
                    #[cfg(not(target_arch = "wasm32"))]
                    let _ = app.installed_document_fonts(true);
                }
            },
            Some(Special::Family(name)) => family = Some(name),
            Some(Special::Style(name)) => style = Some(name),
            None => {}
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(family) = family {
        let path = app.installed_document_fonts(false).and_then(|i| pick_installed(&i.files, &family, style.as_deref()).map(|f| f.path.clone()));
        if let Some(path) = path {
            app.use_paths(ctx, crate::files::FilePurpose::TextFont { page: ed.page }, &[path]);
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (family, style, ctx);
    changed || (ed.look.clone(), ed.extras) != before
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use super::*;

    /// A change as the panel reports a one-step pick.
    fn set(change: FormatTextChange) -> EditEvent<FormatTextChange> {
        EditEvent::set(craft::behavior::Mixed::Mixed, change, "Format text".into(), None)
    }

    /// A one-page document with a proper xref table.
    fn one_page_pdf() -> Vec<u8> {
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>",
            "<< /Type /Page /Parent 2 0 R >>",
        ];
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for o in offsets {
            out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
        out
    }

    /// An app with one added text, "Proof", on page 0.
    fn app_with_text() -> PdfCraftApp {
        let mut app = PdfCraftApp::for_unit_tests();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "a.pdf", None, one_page_pdf()).unwrap();
        let text = AddedText { rect: [20.0, 200.0, 180.0, 220.0], text: "Proof".into(), size: 12.0, ..Default::default() };
        assert!(app.apply_edit(&egui::Context::default(), pdfcraft_engine::Edit::AddText { page: 0, text }));
        app
    }

    /// The added text as the page has it.
    fn item(app: &PdfCraftApp) -> AddedText {
        match &app.session.get(app.views[0].id).unwrap().added()[0].content {
            pdfcraft_engine::AddedContent::Text(t) => t.clone(),
            other => panic!("{other:?}"),
        }
    }

    /// How many changes the document has to undo.
    fn undo_depth(app: &PdfCraftApp) -> usize {
        app.session.get(app.views[0].id).unwrap().undo_depth()
    }

    fn open_draft(app: &mut PdfCraftApp) -> TextDraft {
        let stored = item(app);
        let draft = TextDraft::new(0, Some(0), stored.rect, stored.text.clone(), stored);
        app.views[0].session.content.draft = Some(draft.clone());
        draft
    }

    #[test]
    fn a_size_pick_makes_one_edit_per_target_and_a_size_outside_1_to_500_none() {
        let size = |v: f32| vec![set(FormatTextChange::Character(CharacterChange::Size(v)))];
        for (name, bad) in [("in range", false), ("zero", true), ("too big", true), ("not a number", true)] {
            let value = match name {
                "in range" => 24.0,
                "zero" => 0.0,
                "too big" => 501.0,
                _ => f32::NAN,
            };
            // Selected added text.
            let mut app = app_with_text();
            let depth = undo_depth(&app);
            let text = item(&app);
            apply(&egui::Context::default(), &mut app, 0, Target::Added { page: 0, index: 0, text }, &size(value));
            assert_eq!(item(&app).size, if bad { 12.0 } else { 24.0 }, "added text, {name}");
            assert_eq!(undo_depth(&app), depth + usize::from(!bad), "one edit for added text, {name}");

            // The box being typed.
            let mut app = app_with_text();
            let depth = undo_depth(&app);
            let draft = open_draft(&mut app);
            apply(&egui::Context::default(), &mut app, 0, Target::Draft(Box::new(draft)), &size(value));
            assert_eq!(item(&app).size, if bad { 12.0 } else { 24.0 }, "draft, {name}");
            assert_eq!(undo_depth(&app), depth + usize::from(!bad), "one edit for the draft, {name}");

            // The style the next text gets.
            let mut app = app_with_text();
            let armed = app.text_style.clone();
            apply(&egui::Context::default(), &mut app, 0, Target::Armed(armed.clone()), &size(value));
            assert_eq!(app.text_style.size, if bad { armed.size } else { 24.0 }, "armed, {name}");

            // A preview of a gesture changes nothing; only its commit does.
            let mut app = app_with_text();
            let text = item(&app);
            let update = EditEvent::update(craft::behavior::GestureId::new(1), FormatTextChange::Character(CharacterChange::Size(value)));
            apply(&egui::Context::default(), &mut app, 0, Target::Added { page: 0, index: 0, text }, &[update]);
            assert_eq!(item(&app).size, 12.0, "a preview, {name}");
        }
    }

    #[test]
    fn a_paragraph_family_alignment_pick_follows_the_selection() {
        let at = |text: &'static str, selection: Option<Range<usize>>, tidy| Paragraphs { text, selection, tidy, script: None };
        let fresh = || AddedText { align: TextAlign::Left, ..Default::default() };

        // A caret sets the box's alignment and clears the paragraphs' own.
        let mut look = fresh();
        look.aligns = vec![Some(TextAlign::Right)];
        at("one\ntwo", None, false).choose(&mut look, TextAlign::Center);
        assert_eq!((look.align, look.aligns.is_empty()), (TextAlign::Center, true), "a caret aligns the whole box");

        // A selection on an untidy paragraph is refused.
        let mut look = fresh();
        at("one\ntwo", Some(4..7), false).choose(&mut look, TextAlign::Right);
        assert_eq!(look, fresh(), "an edited paragraph's selection changes nothing");

        // A selection on a tidy draft sets only the paragraphs it touches.
        let mut look = fresh();
        let tidy = at("one\ntwo\nthree", Some(4..7), true);
        tidy.choose(&mut look, TextAlign::Right);
        assert_eq!(look.align, TextAlign::Left, "the box's own alignment stays");
        assert_eq!(
            (look.paragraph_align(0), look.paragraph_align(1), look.paragraph_align(2)),
            (TextAlign::Left, TextAlign::Right, TextAlign::Left),
            "only the touched paragraph takes it"
        );
        assert_eq!(tidy.shown(&look), TextAlign::Right, "the buttons show the first selected paragraph's");

        // The same pick through `apply` on a draft with a caret sets the whole box.
        let mut app = app_with_text();
        let draft = open_draft(&mut app);
        let pick = vec![set(FormatTextChange::Paragraph(ParagraphChange::Align(PanelAlign::Center)))];
        apply(&egui::Context::default(), &mut app, 0, Target::Draft(Box::new(draft)), &pick);
        assert_eq!(item(&app).align, TextAlign::Center);
    }

    #[test]
    fn custom_document_font_applies_to_added_text_draft_and_armed_style() {
        let ctx = egui::Context::default();
        let mut app = app_with_text();
        let id = app.views[0].id;
        assert!(
            app.session
                .apply(id, pdfcraft_engine::Edit::RegisterTextFont { page: 0, bytes: std::sync::Arc::new(pdfcraft_fonts::INTER_REGULAR.to_vec()) })
                .is_ok()
        );
        let font = app
            .session
            .get(id)
            .unwrap()
            .text_editor_fonts(0)
            .into_iter()
            .find(|f| !f.resource.starts_with("PCApproved") && !f.choice_only)
            .expect("registered font");
        let sources = vec![(font.resource.clone(), font.face.clone())];

        // Picking a document font on a selected added item sets font_resource, clears bold/italic,
        // and records one undoable edit.
        let depth = undo_depth(&app);
        let mut bold_text = item(&app);
        bold_text.bold = true;
        let pick = vec![set(FormatTextChange::HostFont(FontPick::Resource(font.resource.clone()).key()))];
        apply(&ctx, &mut app, 0, Target::Added { page: 0, index: 0, text: bold_text }, &pick);
        let updated = item(&app);
        assert_eq!(updated.font_resource.as_deref(), Some(font.resource.as_str()));
        assert!(!updated.bold && !updated.italic);
        assert_eq!(app.text_style.font_resource.as_deref(), Some(font.resource.as_str()));
        assert_eq!(undo_depth(&app), depth + 1);

        // Values and unsupported reflect the custom document font.
        let target = Target::Added { page: 0, index: 0, text: updated.clone() };
        let v = values(&target, None, &sources);
        assert_eq!(v.character.family.as_deref(), Some(font.face.as_str()));
        assert_eq!(v.font, Some(FontPick::Resource(font.resource.clone())));
        let disabled = unsupported(&target);
        assert!(disabled.iter().any(|(c, _)| *c == FormatControl::Bold));
        assert!(disabled.iter().any(|(c, _)| *c == FormatControl::Italic));

        // Picking a standard family clears font_resource.
        let std_pick = vec![set(FormatTextChange::HostFont(FontPick::Family(FontFamily::Times).key()))];
        apply(&ctx, &mut app, 0, Target::Added { page: 0, index: 0, text: updated }, &std_pick);
        assert_eq!(item(&app).font_resource, None);
        assert_eq!(item(&app).family, FontFamily::Times);

        // Greek text on an open draft is drawn with bundled Inter by default (#9016), so it is not blocked; picking a document font
        // still applies it.
        let mut draft = open_draft(&mut app);
        draft.text = "γραφή φ".into();
        app.views[0].session.content.draft = Some(draft.clone());
        assert_eq!(app.views[0].session.content.blocked(), None, "the default font draws Greek phi with bundled Inter");
        apply(&ctx, &mut app, 0, Target::Draft(Box::new(draft)), &pick);
        assert_eq!(app.views[0].session.content.blocked(), None, "custom font keeps Greek phi unblocked");
        assert_eq!(item(&app).text, "γραφή φ");
        assert_eq!(item(&app).font_resource.as_deref(), Some(font.resource.as_str()));

        // Picking a document font while Add text is armed sets app.text_style.
        app.text_style.font_resource = None;
        let armed = app.text_style.clone();
        apply(&ctx, &mut app, 0, Target::Armed(armed), &pick);
        assert_eq!(app.text_style.font_resource.as_deref(), Some(font.resource.as_str()));
    }

    #[test]
    fn loaded_text_font_applies_to_armed_draft_and_selected_added_text() {
        let ctx = egui::Context::default();
        let font_file = || vec![("Inter-Regular.ttf".into(), pdfcraft_fonts::INTER_REGULAR.to_vec())];

        // Armed Add text (nothing selected, no draft).
        let mut app = app_with_text();
        app.use_files(&ctx, crate::files::FilePurpose::TextFont { page: 0 }, font_file());
        let armed_res = app.text_style.font_resource.clone().expect("armed style gets loaded font");

        // Selected added text.
        let mut app = app_with_text();
        app.views[0].session.content.selected = Some((0, 0));
        app.use_files(&ctx, crate::files::FilePurpose::TextFont { page: 0 }, font_file());
        assert_eq!(item(&app).font_resource.as_deref(), Some(armed_res.as_str()));
        assert_eq!(app.text_style.font_resource.as_deref(), Some(armed_res.as_str()));

        // Open draft.
        let mut app = app_with_text();
        let mut draft = open_draft(&mut app);
        draft.text = "φ".into();
        app.views[0].session.content.draft = Some(draft);
        app.use_files(&ctx, crate::files::FilePurpose::TextFont { page: 0 }, font_file());
        assert_eq!(app.views[0].session.content.draft.as_ref().and_then(|d| d.style.font_resource.as_deref()), Some(armed_res.as_str()));
        assert_eq!(item(&app).text, "φ");
        assert_eq!(item(&app).font_resource.as_deref(), Some(armed_res.as_str()));
    }
}
