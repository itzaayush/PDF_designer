//! Edit's inspector, and the palette of stamps.

use craft::behavior::{IconId, Selection};
use craft::keymap::mnemonic::literal;
use craft::theme::TypeRole;
use craft::ui::buttons::{Button, IconButton};
use craft::ui::contract::{Bind, CollectionEvent, Entry, Gap, Pad, Scroll, SelectMode, Show as _, ShowCollection as _, ShowContainer as _, Trigger};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::list::ThumbAspect;
use craft::ui::menu::Menu;
use craft::ui::runtime::env::Label;
use craft::ui::sections::{HeaderAction, Panel};
use craft::ui::tile_grid::{CaptionPlace, Tile, TileGrid, TileGroup};
use egui::{Rect, Sense, pos2, vec2};

use super::{PdfCraftApp, ToolItem};
use crate::kit::Brush;
/// How many things of the page are selected together.
fn selected_together(app: &PdfCraftApp) -> usize {
    let editing = app.quick_tool == crate::QuickTool::EditText;
    app.active_ids().filter(|_| editing).and_then(|(index, _)| app.views.get(index)).map_or(0, |view| view.session.objects.count())
}

/// The added text or picture that is selected, if it is one with something to set.
fn selected_added(app: &PdfCraftApp) -> Option<(usize, usize, usize, pdfcraft_engine::AddedContent)> {
    let (view, id) = app.active_ids()?;
    let (page, index) = app.views.get(view)?.session.content.selected?;
    let item = app.session.get(id)?.added().iter().filter(|added| added.page == page).nth(index)?;
    let content = matches!(item.content, pdfcraft_engine::AddedContent::Text(_) | pdfcraft_engine::AddedContent::Image(_));
    content.then(|| (view, page, index, item.content.clone()))
}

/// Whether there is anything to set in Edit: open or selected text, a selected picture that was added, several things
/// selected together, or the text about to be added.
pub(crate) fn has_subject(app: &PdfCraftApp) -> bool {
    let Some(view) = app.active_ids().and_then(|(index, _)| app.views.get(index)) else { return false };
    let session = &view.session;
    // A click from one paragraph to the next closes the first a frame before the second opens: the panel waits.
    let typing = session.line_editor.is_some() || session.pending_text_open.is_some() || session.content.draft.is_some();
    typing || app.quick_tool == crate::QuickTool::AddText || selected_together(app) > 1 || selected_added(app).is_some()
}

/// What the inspector shows in Edit: the format of the text being edited or added, or what lines several things up.
/// Every other tool of Edit is a button of the deck.
pub(crate) fn inspector(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let several = selected_together(app);
    Stack::new().fill().pad(Pad::Tight).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
        if several > 1 {
            arrange_section(ui, several);
        } else {
            format_section(app, ui);
        }
    });
}

/// Several things selected together: how many, and the commands that line them up and space them out.
fn arrange_section(ui: &mut egui::Ui, count: usize) {
    use crate::tools::arrange::Arrange;
    let brush = Brush::new(ui);
    let t = brush.tokens().clone();
    let title = crate::i18n::trn(crate::i18n::current(), count as u64, "{n} item selected", "{n} items selected");
    Stack::new().fill_width().gap(Gap::Tight).show(ui, |ui, _| {
        Text::new(title.clone()).role(TypeRole::Title).show(ui);
        Text::new(tl!("Drag one to move them all. Esc lets them go.")).role(TypeRole::Label).shade(Shade::Muted).show(ui);
    });
    let (lined, spaced): (Vec<_>, Vec<_>) = Arrange::ALL.iter().partition(|(_, how)| how.least() < 3);
    Stack::new().fill_width().gap(Gap::Tight).show(ui, |ui, _| {
        Text::new(tl!("Line up")).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
        let (width, side) = (ui.available_width(), t.size.control.md);
        let (row, _) = ui.allocate_exact_size(vec2(width, side), Sense::hover());
        brush.fill(row, t.shape.radius.button, t.color.surface.sunken);
        // The three across and the three down, a hairline between them.
        let cell = (width - t.space.gap.item) / 6.0;
        for (at, (command, _)) in lined.iter().enumerate() {
            let left = row.left() + cell * at as f32 + if at >= 3 { t.space.gap.item } else { 0.0 };
            let at = Rect::from_min_size(pos2(left, row.top()), vec2(cell, side));
            IconButton::command(IconId::new(command_icon(command)), *command).show_at(ui, at);
        }
        let line = Rect::from_center_size(row.center(), vec2(1.0, side * 0.5));
        brush.fill(line, 0.0, t.color.line.border);
    });
    Stack::new().fill_width().gap(Gap::Tight).show(ui, |ui, _| {
        Text::new(tl!("Space out evenly")).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
        let (width, side) = (ui.available_width(), t.size.button);
        let (row, _) = ui.allocate_exact_size(vec2(width, side), Sense::hover());
        let cell = (width - t.space.gap.item) / 2.0;
        for (at, ((command, _), word)) in spaced.iter().zip([tl!("Across"), tl!("Down")]).enumerate() {
            let at = Rect::from_min_size(pos2(row.left() + (cell + t.space.gap.item) * at as f32, row.top()), vec2(cell, side));
            Button::command(*command).painted(word).icon(IconId::new(command_icon(command))).show_at(ui, at);
        }
    });
}

fn command_icon(command: &str) -> &'static str {
    pdfcraft_engine::commands::command(command).map_or("grid", |spec| spec.icon)
}
/// A tool entry with further commands (Add / Update / Remove): pressing the row `opener` opens a
/// menu (a click or the activation key), and each command is enabled by its own needs. Returns the command chosen.
pub(super) fn actions_menu(app: &PdfCraftApp, ui: &mut egui::Ui, opener: &egui::Response, item: &ToolItem) -> Option<&'static str> {
    let entries: Vec<Entry<usize>> = item
        .actions
        .iter()
        .enumerate()
        .filter_map(|(n, id)| {
            let spec = pdfcraft_engine::commands::command(id)?;
            // Add stays usable with no document open: it asks for a file first.
            let enabled = (n == 0 && app.active.is_none()) || app.command_enabled(spec);
            Some(Entry::new(n, Label::from(literal(&crate::i18n::menu_label(spec.id, spec.label)))).enabled(enabled))
        })
        .collect();
    let picked = Menu::new(tl!(item.label).to_string()).opened_by(opener, Trigger::Click).pick(ui, &entries).picked?;
    item.actions.get(picked).and_then(|id| pdfcraft_engine::commands::command(id)).map(|spec| spec.id)
}

/// The stamps a [`TileGrid`] lists: one tile per kind, in the order of their groups.
struct Stamps(usize);

impl craft::behavior::DisplayOrder<usize> for Stamps {
    fn len(&self) -> usize {
        self.0
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn index_of(&self, key: &usize) -> Option<usize> {
        (*key < self.0).then_some(*key)
    }
}

impl craft::behavior::ItemSource<usize> for Stamps {
    /// Every stamp is a wide strip, as production draws them: six parts wide to one high.
    fn size_hint(&self, _at: usize) -> craft::behavior::SizeHint {
        craft::behavior::SizeHint::Aspect(6.0)
    }
}

/// Add a stamp: Dynamic, Sign Here and Standard Business stamps; click one, then click on the
/// page to place it.
pub(super) fn stamp_palette(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    use pdfcraft_engine::{StampGroup, StampKind};
    // The dock's group header already names the tool and closes it; a second title here showed "Add a stamp" twice.
    let shown = Panel::new(tl!("Add a stamp").to_string()).show(ui, |ui, _| {
        Stack::new().scroll(Scroll::vertical()).show(ui, |ui, _| {
            Text::new(tl!("Choose a stamp, then click on the page to place it.").to_string()).shade(Shade::Faint).show(ui);
            let titles = [
                (StampGroup::Dynamic, tl!("Dynamic")),
                (StampGroup::SignHere, tl!("Sign Here")),
                (StampGroup::StandardBusiness, tl!("Standard Business")),
            ];
            // The kinds in group order, and the headers' keys after every tile's.
            let mut kinds: Vec<(StampGroup, StampKind)> = Vec::new();
            let mut groups = Vec::new();
            for (n, (group, title)) in titles.iter().enumerate() {
                let start = kinds.len();
                kinds.extend(StampKind::ALL.into_iter().filter(|k| k.group() == *group).map(|k| (*group, k)));
                groups.push(TileGroup::new(1_000_000 + n, start, kinds.len() - start, title.to_uppercase()));
            }
            let mut selection = match app.quick_tool {
                crate::QuickTool::Stamp(current) => kinds.iter().position(|(_, kind)| *kind == current).map(Selection::single).unwrap_or_default(),
                _ => Selection::default(),
            };
            let before = selection.clone();
            let out = TileGrid::<usize>::new(tl!("Stamps").to_string())
                .natural_height(true)
                .justified()
                // Pictures this high keep every strip, the last of a group included, at one size across the panel.
                .zoom(craft::ui::tile_grid::GridZoom::Fixed(0.22))
                .caption(CaptionPlace::None)
                .select(SelectMode::Single)
                .selection(Bind::bound(&mut selection))
                .groups(&groups)
                .show_items(ui, &Stamps(kinds.len()), &mut |key, _| {
                    let Some((group, kind)) = kinds.get(*key).copied() else { return Tile::new(String::new()) };
                    let [r, g, b] = kind.color().map(|v| (v * 255.0) as u8);
                    let color = egui::Color32::from_rgb(r, g, b);
                    let (label, by) = (kind.label().to_string(), tl!("By name at time, date").to_string());
                    Tile::new(label.clone()).thumb(ThumbAspect::new(6, 1), move |cx, rect| paint_chip(cx, rect, group, &label, &by, color))
                });
            let chosen = selection.items.first().copied().filter(|_| selection != before).or_else(|| {
                out.response.events.into_iter().rev().find_map(|event| match event {
                    CollectionEvent::Activate(at) => Some(at),
                    _ => None,
                })
            });
            if let Some((_, kind)) = chosen.and_then(|at| kinds.get(at)) {
                app.quick_tool = crate::QuickTool::Stamp(*kind);
            }
            crate::stamps_ui::palette_section(app, ui);
        });
    });
    if shown.output.closed.is_some() || shown.output.action == Some(HeaderAction::Close) {
        app.set_left_open(false);
    }
}

/// A stamp's chip: its colour as a tinted frame (Sign Here as a pentagon pointing left, with the label
/// in white), the label, and the Dynamic stamps' second line.
fn paint_chip(
    cx: &craft::ui::primitives::ContentPainterCx<'_>,
    chip: egui::Rect,
    group: pdfcraft_engine::StampGroup,
    label: &str,
    by: &str,
    col: egui::Color32,
) {
    use craft::ui::primitives::{PaintShape, StrokeWidth};
    use craft::ui::style::DataColor;
    use egui::vec2;
    use pdfcraft_engine::StampGroup;
    // Sizes follow the chip's height, so the chip scales with its tile.
    let height = chip.height();
    let line = cx.stroke_width(StrokeWidth::Thin);
    let chip = chip.shrink2(vec2(0.0, line));
    if group == StampGroup::SignHere {
        let tip = height * 0.45;
        let pts =
            vec![chip.left_center(), chip.left_top() + vec2(tip, 0.0), chip.right_top(), chip.right_bottom(), chip.left_bottom() + vec2(tip, 0.0)];
        cx.with_draw(|draw| draw.data_fill(&PaintShape::Polygon(pts), DataColor::new(col)));
        centred_text(cx, chip.center() + vec2(tip / 2.0, 0.0), label, height * 0.28, egui::Color32::WHITE);
    } else {
        let shape = PaintShape::Rect(chip, egui::CornerRadius::same((height * 0.12).round().clamp(0.0, 255.0) as u8));
        cx.with_draw(|draw| {
            draw.data_fill(&shape, DataColor::new(col.gamma_multiply(0.1)));
            draw.stroke(&shape, StrokeWidth::Thin, DataColor::new(col));
        });
        let y = if group == StampGroup::Dynamic { chip.center().y - height * 0.1 } else { chip.center().y };
        centred_text(cx, egui::pos2(chip.center().x, y), label, height * 0.28, col);
        if group == StampGroup::Dynamic {
            centred_text(cx, egui::pos2(chip.center().x, chip.bottom() - height * 0.15), by, height * 0.19, col);
        }
    }
}

/// `text` in the proportional face, centred on `at`, in a colour from the stamp's data.
fn centred_text(cx: &craft::ui::primitives::ContentPainterCx<'_>, at: egui::Pos2, text: &str, size: f32, color: egui::Color32) {
    use craft::ui::fonts::FontRef;
    use craft::ui::primitives::{DocRun, DocText};
    use craft::ui::style::DataColor;
    let runs = [DocRun::new(text, FontRef::proportional(), size, DataColor::new(color))];
    let layout = cx.layout(&DocText::new(&runs));
    let pos = at - layout.galley.size() / 2.0;
    cx.with_draw(|draw| draw.galley(pos, &layout));
}

/// Edit a PDF ▸ Format text: for the selected added text (one undoable change), or the style
/// new text gets.
fn format_section(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    use crate::format_text_ui::{Target, panel};
    let page_fonts = |app: &PdfCraftApp, view: usize, page: usize, include_choice_only: bool| -> Vec<(String, String)> {
        app.views
            .get(view)
            .and_then(|v| app.session.get(v.id))
            .map(|d| d.text_editor_fonts(page))
            .unwrap_or_default()
            .into_iter()
            .filter(|f| include_choice_only || !f.choice_only)
            .map(|f| (f.resource, f.face))
            .collect()
    };
    // Editing a paragraph of existing text: its formatting, applied as it changes.
    if let Some((i, _)) = app.active_ids()
        && let Some(ed) = app.views.get(i).and_then(|v| v.session.line_editor.clone())
    {
        let mut ed = ed;
        let sources = page_fonts(app, i, ed.page, true);
        let fmt = ed.selection_formatting(&sources);
        ed.sync_selection_look(&fmt);
        panel(app, ui, i, Target::Paragraph(Box::new(ed)), Some(&fmt), &sources);
        return;
    }
    // Typing added text: the box's formatting, and alignment for the lines a selection touches.
    if let Some(i) = app.active_ids().map(|(i, _)| i)
        && let Some(draft) = app.views.get(i).and_then(|v| v.session.content.draft.clone())
    {
        if draft.index.is_none() && app.quick_tool == crate::QuickTool::AddText {
            crate::content_ui::hint(ui);
        }
        let sources = page_fonts(app, i, draft.page, false);
        panel(app, ui, i, Target::Draft(Box::new(draft)), None, &sources);
        return;
    }
    match selected_added(app) {
        Some((_, page, index, pdfcraft_engine::AddedContent::Image(img))) => match crate::content_ui::image_panel(ui, &img) {
            Some(crate::content_ui::ImageAction::Update(content)) => {
                app.apply_edit(ui.ctx(), pdfcraft_engine::Edit::UpdateContent { page, index, content });
            }
            Some(crate::content_ui::ImageAction::Replace) => app.replace_image_dialog(page, index),
            None => {}
        },
        Some((view, page, index, pdfcraft_engine::AddedContent::Text(text))) => {
            let sources = page_fonts(app, view, page, false);
            panel(app, ui, view, Target::Added { page, index, text }, None, &sources);
        }
        None if app.quick_tool == crate::QuickTool::AddText => {
            crate::content_ui::hint(ui);
            let mut armed = app.text_style.clone();
            let owner = app.active_ids().map(|(i, id)| (id, app.views[i].current()));
            if owner != app.text_font_page {
                armed.font_resource = None;
            }
            let (view, sources) = match app.active_ids().and_then(|(i, _)| app.views.get(i).map(|v| (i, v.current()))) {
                Some((i, page)) => (i, page_fonts(app, i, page, false)),
                None => (0, Vec::new()),
            };
            panel(app, ui, view, Target::Armed(armed), None, &sources);
        }
        _ => {}
    }
}

impl PdfCraftApp {
    /// Format text changed while added text is being typed in view `index`: the box takes the new
    /// style at once and stays open. Text already on the page is updated with what has been typed,
    /// as one undoable change; new text waits until it is finished. Text typed after this styling
    /// starts from it too.
    pub(crate) fn restyle_draft(&mut self, ctx: &egui::Context, index: usize, mut style: pdfcraft_engine::AddedText) {
        // A gray or CMYK ink the colour no longer shows goes now (#6440): kept, the draft would
        // differ from the item the page reads back without it, and a later pick of the ink's
        // look would bring it back.
        style.drop_stale_ink();
        let Some(view) = self.views.get_mut(index) else { return };
        let Some(d) = view.session.content.draft.as_mut() else { return };
        let committed = d.style.clone();
        // `text` and `rect` stay what the page has; the rest is the new style.
        d.style = pdfcraft_engine::AddedText { text: committed.text.clone(), rect: committed.rect, ..style };
        d.focus = true;
        self.text_font_page = d.style.font_resource.as_ref().map(|_| (view.id, d.page));
        self.text_style = pdfcraft_engine::AddedText { text: String::new(), rect: [0.0; 4], aligns: Vec::new(), ..d.style.clone() };
        let (page, item, raw_text, rect, next_style) = (d.page, d.index, d.text.clone(), d.rect, d.style.clone());
        // Text the selected font can't draw stays in the box, unwritten, until it is corrected (#125).
        let blocked = view.session.content.blocked().is_some();
        let text = raw_text.trim_end().to_string();
        let Some(item) = item.filter(|_| !text.trim().is_empty() && !blocked) else { return };
        let aligns = pdfcraft_engine::paragraph_align::remap(&raw_text, &text, &next_style.aligns);
        // Typing the page doesn't have yet goes in first, in the style the item has, as its own step, so Undo takes
        // back the restyle alone (#9549). Its rows keep the alignments from before the restyle, carried over to the
        // typed text. A font the restyle brings may be what the typed characters need: then both go in as one step.
        let typing = (text != committed.text && next_style.font_resource == committed.font_resource).then(|| pdfcraft_engine::AddedText {
            text: text.clone(),
            rect,
            aligns: pdfcraft_engine::paragraph_align::remap(&raw_text, &text, &committed.aligns),
            ..committed.clone()
        });
        let typed = typing.is_some();
        let before = match typing {
            Some(typing) => {
                let edit = pdfcraft_engine::Edit::UpdateContent { page, index: item, content: pdfcraft_engine::AddedContent::Text(typing.clone()) };
                if !self.apply_edit(ctx, edit) {
                    return;
                }
                typing
            }
            None => committed,
        };
        let updated = pdfcraft_engine::AddedText { text, rect, aligns, ..next_style };
        // A restyle that changes nothing (the colour the text had) adds no step, after the typing either.
        let written = if updated == before {
            typed.then_some(before)
        } else {
            let edit = pdfcraft_engine::Edit::UpdateContent { page, index: item, content: pdfcraft_engine::AddedContent::Text(updated.clone()) };
            self.apply_edit(ctx, edit).then_some(updated)
        };
        if let Some(now) = written
            && let Some(d) = self.views.get_mut(index).and_then(|v| v.session.content.draft.as_mut())
        {
            // What the page has now. The aligns stay those of the text in the box.
            d.style = pdfcraft_engine::AddedText { aligns: std::mem::take(&mut d.style.aligns), ..now };
            // The page has the box's text: its typing history restarts from it, even when the
            // restyle left the text as it was, so a Redo can't put undone typing back.
            let now = crate::edit_text_ui::Typed::of(d.text.clone(), d.selection, d.style.aligns.clone());
            d.history.restart(now);
        }
    }

    /// Apply the open paragraph's formatting as one change; the paragraph stays open.
    pub(crate) fn apply_line_format(&mut self, ctx: &egui::Context, index: usize, mut ed: crate::edit_text_ui::LineEditor) {
        // Typing the page doesn't have yet goes in first, as its own step, so Undo takes back the format alone (#9549).
        let typed = match ed.typing_style() {
            Some(style) => {
                let typing = pdfcraft_engine::Edit::EditTextBlock { page: ed.page, block: ed.block, text: ed.text.clone(), style };
                if !self.apply_edit(ctx, typing) {
                    self.views[index].session.line_editor = Some(ed);
                    return;
                }
                // The format names the paragraph by its place: it must still hold the typed text there (its words:
                // the page breaks the rows where they fit, so its breaks can differ from the box's). Typing can make
                // more than one paragraph of it (a new list row starts one): then the typing step is taken back, and
                // typing and format go in as one step, as before.
                let id = self.views[index].id;
                let kept = self
                    .session
                    .get(id)
                    .and_then(|doc| doc.text_blocks(ed.page).get(ed.block).map(|b| b.editor_text.split_whitespace().eq(ed.text.split_whitespace())))
                    .unwrap_or(false);
                if kept {
                    ed.typing_applied();
                } else if self.session.undo(id).is_err() {
                    self.views[index].session.line_editor = Some(ed);
                    return;
                }
                kept
            }
            None => false,
        };
        let style = ed.style();
        // A format that changed nothing (the colour the text had) adds no step after the typing.
        let unchanged = typed && style == pdfcraft_engine::BlockStyle::default();
        let edit = pdfcraft_engine::Edit::EditTextBlock { page: ed.page, block: ed.block, text: ed.text.clone(), style };
        if unchanged || self.apply_edit(ctx, edit) {
            ed.applied();
            if let Some(doc) = self.session.get(self.views[index].id)
                && let Some(block) = doc.text_blocks(ed.page).get(ed.block)
            {
                ed.refresh_source(block, doc.text_lines(ed.page));
                // The page has the paragraph's text: its typing history restarts from it.
                let now = crate::edit_text_ui::Typed::of(ed.text.clone(), ed.selection, ed.look.aligns.clone());
                ed.history.restart(now);
            }
        }
        self.views[index].session.line_editor = Some(ed);
    }
}
