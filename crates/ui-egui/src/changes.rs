//! What was changed in a document since it was opened, by name and page: to look at, to go to, and to step back
//! through.

use std::collections::HashMap;

use craft::theme::{TypeRole, Variant};
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Gap, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::layout_components::Stack;
use craft::ui::popover::Popover;
use craft::ui::runtime::env::Env;
use egui::{Align2, Rect, Response, Sense, Ui, Vec2, pos2, vec2};
use pdfcraft_engine::{DocId, HistoryStep, Label, Session};

use crate::kit::{Board, Brush, Spot, Weight, mix};
use crate::{DocView, PdfCraftApp};

/// The command that brings back the file as it was first opened.
const RESTORE: &str = "file.restore_original";
/// How wide the list is, and how many changes show before it scrolls.
const WIDTH: f32 = 316.0;
const SHOWN: usize = 9;

/// The changes made to the open documents.
#[derive(Default)]
pub(crate) struct Changes {
    /// Whether the list shows.
    pub open: bool,
    of: HashMap<DocId, History>,
}

#[derive(Default)]
struct History {
    /// Oldest first, the undone ones last.
    made: Vec<Change>,
    /// How many of them the document has now.
    at: usize,
}

struct Change {
    step: HistoryStep,
    label: Label,
    /// The page that was in view when it was made, 0-based.
    page: usize,
}

impl Changes {
    /// Takes in what was done to the open documents since the last frame.
    pub fn watch(&mut self, session: &Session, views: &[DocView]) {
        self.of.retain(|id, _| session.get(*id).is_some());
        for view in views {
            let Some(doc) = session.get(view.id) else { continue };
            self.of.entry(view.id).or_default().follow(
                doc.undo_step(),
                || Some((doc.undo_label()?.clone(), view.current())),
                |step| doc.holds_step(step),
            );
        }
    }
}

impl History {
    /// The document's last change is `now`: one it had before, or a new one, which `made` tells the name and page of.
    fn follow(&mut self, now: Option<HistoryStep>, made: impl FnOnce() -> Option<(Label, usize)>, held: impl Fn(HistoryStep) -> bool) {
        if self.at.checked_sub(1).and_then(|last| self.made.get(last)).map(|change| change.step) == now {
            return;
        }
        match now {
            None => self.at = 0,
            Some(step) => match self.made.iter().position(|change| change.step == step) {
                Some(at) => self.at = at + 1,
                None => {
                    let Some((label, page)) = made() else { return };
                    self.made.truncate(self.at);
                    self.made.push(Change { step, label, page });
                    self.at = self.made.len();
                }
            },
        }
        // Only so many steps are kept: there is no way back to the ones let go.
        let gone = self.made.iter().take_while(|change| !held(change.step)).count();
        self.made.drain(..gone);
        self.at = self.at.saturating_sub(gone);
    }
}

/// What a press in the list asks for.
enum Ask {
    Page(usize),
    /// The document as it was right after this change; `None` as it was opened.
    Back(Option<HistoryStep>),
}

/// The list, hung from the button `opener` while it is open.
pub(crate) fn popover(app: &mut PdfCraftApp, ui: &mut Ui, opener: &Response) {
    let Some((index, id)) = app.active_ids() else {
        app.changes.open = false;
        return;
    };
    let mut open = app.changes.open;
    let mut ask = None;
    let can_restore = pdfcraft_engine::commands::command(RESTORE).is_some();
    let history = app.changes.of.get(&id);
    Popover::new(tl!("Changes"), Bind::bound(&mut open)).opened_by(opener).show(ui, |ui, _| {
        Stack::new().gap(Gap::Item).show(ui, |ui, _| {
            head(ui, history.map_or(0, |history| history.at));
            match history.filter(|history| !history.made.is_empty()) {
                Some(history) => {
                    let rows = history.made.len() + 1;
                    let row = row_height(ui);
                    let height = row * rows.min(SHOWN) as f32;
                    Stack::new().gap(Gap::None).room_height(height).scroll(Scroll::vertical().overlay()).show(ui, |ui, _| {
                        ask = ask.take().or(list(ui, history, row));
                    });
                }
                None => nothing(ui),
            }
            if can_restore {
                Button::command(RESTORE).variant(Variant::GHOST).show(ui);
            }
        });
    });
    app.changes.open = open;
    match ask {
        Some(Ask::Page(page)) => app.views[index].go_to_page(page),
        Some(Ask::Back(step)) => app.step_to(ui.ctx(), step),
        None => {}
    }
}

fn row_height(ui: &Ui) -> f32 {
    Env::of(ui).tokens.size.row.item + Env::of(ui).tokens.space.gap.tight
}

fn head(ui: &mut Ui, count: usize) {
    let brush = Brush::new(ui);
    let t = brush.tokens().clone();
    let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, t.typography.title.line_height), Sense::hover());
    let title =
        brush.text(rect.left_center(), Align2::LEFT_CENTER, tl!("Changes"), brush.heading(t.typography.title.size), t.color.text.normal, WIDTH);
    if count > 0 {
        let at = pos2(title.right() + t.space.gap.item, rect.center().y);
        brush.text(at, Align2::LEFT_CENTER, &count.to_string(), brush.font(TypeRole::Label, Weight::Medium), t.color.text.faint, 60.0);
    }
}

fn nothing(ui: &mut Ui) {
    let brush = Brush::new(ui);
    let t = brush.tokens().clone();
    let words = tl!("Nothing is changed yet. What you do shows up here, and you can step back to any point.");
    let text = brush.lines(words, brush.font(TypeRole::Body, Weight::Regular), crate::kit::ink(t.color.text.muted), WIDTH, 4);
    let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, text.size().y), Sense::hover());
    brush.painter.galley(rect.min, text, egui::Color32::PLACEHOLDER);
}

/// The changes, newest first, down to the document as it was opened: a line joins them, and a full dot marks where the
/// document is.
fn list(ui: &mut Ui, history: &History, row: f32) -> Option<Ask> {
    let brush = Brush::new(ui);
    let t = brush.tokens().clone();
    let c = &t.color;
    let count = history.made.len();
    let size = vec2(WIDTH, row * (count + 1) as f32);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let back = t.size.control.sm;
    // Row `at` from the top shows change `count - 1 - at`; the last row is the document as it was opened.
    let change = |at: usize| count.checked_sub(at + 1).and_then(|index| history.made.get(index));
    let applied = |at: usize| count - at;
    let mut spots = Vec::with_capacity((count + 1) * 2);
    for at in 0..=count {
        let top = row * at as f32;
        let line = Rect::from_min_size(pos2(0.0, top), vec2(WIDTH, row));
        let name = change(at).map_or_else(|| tl!("Opened").to_string(), |change| said(&change.label));
        let place = change(at).map(|change| page_of(change.page));
        let mut spot = Spot::new(line.with_max_x(WIDTH - back - t.space.gap.tight), name.clone()).enabled(place.is_some());
        if let Some(place) = place {
            spot = spot.description(place).tip(tl!("Go to the page"));
        }
        spots.push(spot);
        let button = Rect::from_center_size(pos2(WIDTH - back / 2.0, line.center().y), Vec2::splat(back));
        let here = applied(at) == history.at;
        let words = crate::i18n::fmt(tl!("Go back to: {name}"), &[("name", &name)]);
        spots.push(Spot::new(button, words).tip(tl!("Go back to here")).enabled(!here));
    }
    let out = Board::new(tl!("Changes"), size, &spots).list().show_at(ui, rect);

    let axis = rect.left() + t.space.pad.control;
    let middle = |at: usize| rect.top() + row * (at as f32 + 0.5);
    brush.painter.vline(axis, middle(0)..=middle(count), egui::Stroke::new(1.5, crate::kit::ink(c.line.button_edge)));
    let label = brush.font(TypeRole::Label, Weight::Medium);
    let caption = brush.font(TypeRole::Caption, Weight::Regular);
    for at in 0..=count {
        let line = Rect::from_min_size(pos2(rect.left(), rect.top() + row * at as f32), vec2(WIDTH, row));
        let (lit, button) = (out.lit[at * 2], out.lit[at * 2 + 1]);
        let here = applied(at) == history.at;
        let undone = applied(at) > history.at;
        if lit.hover > 0.0 {
            brush.faded(lit.hover).fill(line.shrink2(vec2(0.0, 1.0)), t.shape.radius.control, c.state.hover);
        }
        let dot = pos2(axis, line.center().y);
        brush.painter.circle_filled(dot, 6.5, crate::kit::ink(c.surface.raised));
        if here {
            brush.painter.circle_filled(dot, 5.0, crate::kit::ink(c.accent.indicator));
        } else {
            brush.painter.circle_stroke(dot, 4.0, egui::Stroke::new(1.5, crate::kit::ink(if undone { c.line.button_edge } else { c.line.mark })));
        }
        let color = if undone { c.text.faint } else { c.text.normal };
        let left = axis + t.space.pad.regular;
        let place = change(at).map(|change| page_of(change.page)).unwrap_or_default();
        let shown = lit.hover.max(button.hover);
        let right = line.right() - (back + t.space.gap.item);
        let end = if place.is_empty() {
            right
        } else {
            brush.text(pos2(right, line.center().y), Align2::RIGHT_CENTER, &place, caption.clone(), c.text.faint, 90.0).left() - t.space.gap.item
        };
        let name = change(at).map_or_else(|| tl!("Opened").to_string(), |change| said(&change.label));
        brush.text(pos2(left, line.center().y), Align2::LEFT_CENTER, &name, label.clone(), color, end - left);
        let square = spots[at * 2 + 1].rect.translate(rect.min.to_vec2());
        if !here && (shown > 0.0 || button.focused) {
            let brush = brush.faded(if button.focused { 1.0 } else { shown });
            if button.hover > 0.0 {
                brush.faded(button.hover).fill(square, t.shape.radius.control, c.state.pressed);
            }
            let icon = if undone { "redo" } else { "undo" };
            brush.icon(square.shrink((square.width() - t.size.icon.sm) / 2.0), icon, mix(c.text.muted, c.text.normal, button.hover));
        }
        if button.focused {
            brush.ring(square, t.shape.radius.control);
        }
        if lit.focused {
            brush.ring(line.shrink(2.0), t.shape.radius.control);
        }
    }
    let picked = out.picked?;
    let at = picked / 2;
    if picked % 2 == 0 { change(at).map(|change| Ask::Page(change.page)) } else { Some(Ask::Back(change(at).map(|change| change.step))) }
}

fn said(label: &Label) -> String {
    label.said(crate::i18n::t(label.wording))
}

fn page_of(page: usize) -> String {
    crate::i18n::fmt(tl!("Page {n}"), &[("n", &(page + 1).to_string())])
}

impl PdfCraftApp {
    /// Undoes or redoes until the document's last change is `step`; until nothing is left to undo for `None`.
    fn step_to(&mut self, ctx: &egui::Context, step: Option<HistoryStep>) {
        let Some((_, id)) = self.active_ids() else { return };
        let forward = self.changes.of.get(&id).is_some_and(|history| {
            let there = history.made.iter().position(|change| Some(change.step) == step).map_or(0, |at| at + 1);
            there > history.at
        });
        // Each turn takes one step, so the history's length bounds them; a step that is refused ends it.
        loop {
            let Some(doc) = self.session.get(id) else { return };
            let now = doc.undo_step();
            if now == step || (if forward { doc.can_redo() } else { doc.can_undo() }).is_none() {
                return;
            }
            if forward {
                self.redo(ctx)
            } else {
                self.undo(ctx)
            }
            if self.session.get(id).is_none_or(|doc| doc.undo_step() == now) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdfcraft_engine::Edit;

    fn turn(app: &mut PdfCraftApp, ctx: &egui::Context, degrees: i64) {
        app.apply_edit(ctx, Edit::RotatePages { pages: vec![0], degrees });
        app.changes.watch(&app.session, &app.views);
    }

    /// The list follows edits, undo and redo, a new edit drops the undone ones, and any point can be gone back to.
    #[test]
    fn the_list_follows_the_document_back_and_forth() -> Result<(), Box<dyn std::error::Error>> {
        let ctx = egui::Context::default();
        let mut app = PdfCraftApp::for_unit_tests();
        let bytes = app.session.create_blank(300.0, 400.0, 2)?;
        app.open_bytes(&ctx, "a.pdf", None, (*bytes).clone())?;
        let id = app.views[0].id;
        for _ in 0..3 {
            turn(&mut app, &ctx, 90);
        }
        let shape = |app: &PdfCraftApp| app.changes.of.get(&id).map(|history| (history.made.len(), history.at));
        assert_eq!(shape(&app), Some((3, 3)));

        let first = app.changes.of[&id].made[0].step;
        app.step_to(&ctx, Some(first));
        app.changes.watch(&app.session, &app.views);
        assert_eq!(shape(&app), Some((3, 1)), "two of the three are undone");

        let last = app.changes.of[&id].made[2].step;
        app.step_to(&ctx, Some(last));
        app.changes.watch(&app.session, &app.views);
        assert_eq!(shape(&app), Some((3, 3)), "and done again");

        app.step_to(&ctx, None);
        app.changes.watch(&app.session, &app.views);
        assert_eq!(shape(&app), Some((3, 0)), "as it was opened");

        turn(&mut app, &ctx, 180);
        assert_eq!(shape(&app), Some((1, 1)), "a new change takes the place of the undone ones");
        Ok(())
    }
}
