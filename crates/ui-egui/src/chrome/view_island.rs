//! The view island: the page box, the zoom and how the pages lie, floating at the lower edge of the document that is in
//! front (or at its upper edge, when the user prefers it there).

use craft::behavior::kurbo::Size;
use craft::behavior::{IconId, Proposal};
use craft::pages::PageDisplay;
use craft::theme::TypeRole;
use craft::ui::buttons::IconButton;
use craft::ui::contract::{Bind, PopupKind, Props as _, Show as _, ShowContainer as _, Trigger};
use craft::ui::display::Divider;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::runtime::env::{Env, Overrides, with_env};
use craft::ui::runtime::{focus, measure};
use craft::ui::text::{FieldLook, NumberLook, TextField, ZoomField, ZoomScale};
use egui::{Align, Align2, Layout, Rect, Role, Sense, Ui, UiBuilder, Vec2, WidgetInfo, vec2};

use crate::PdfCraftApp;
use crate::kit::{Brush, Float, Weight};

/// The commands of the menu that says how the pages lie, by group.
const LAYOUT: [&[&str]; 4] = [
    &["view.layout.single", "view.layout.two_up", "view.continuous", "view.page_gaps", "view.layout.cover"],
    &["view.fit_width_scrolling", "view.fit_one_page", "view.fit_visible", "view.zoom.actual_size", "view.zoom.page_level"],
    &["view.rotate.cw", "view.rotate.ccw", "view.previous_view", "view.next_view"],
    &["view.read_mode", "view.full_screen", "view.rail.top", "view.rail.in_rail"],
];

/// Shows the island over the document in front. Nothing without one, and nothing over the page grid.
pub(crate) fn show(app: &mut PdfCraftApp, ui: &mut Ui) {
    let Some((index, id)) = app.active_ids() else { return };
    let (Some(view), Some(doc)) = (app.views.get(index), app.session.get(id)) else { return };
    // Without a current page there is nothing to view or zoom.
    if view.organize || doc.info.pages.get(view.current()).is_none() || !view.viewport.is_positive() {
        return;
    }
    let area = view.viewport.shrink(Env::of(ui).tokens.space.gap.item + 2.0);
    let lower = !app.rail_controls_top;
    let position = position(app, index);
    let brush = Brush::new(ui);
    // The page box holds the page's label, and the last page's number, so that it stays as it is from page to page.
    let label = doc.info.pages.get(view.current()).map_or("", |page| page.label.as_str());
    let last = doc.info.pages.len().to_string();
    let width = |text: &str| brush.width(text, brush.font(TypeRole::Body, Weight::Regular));
    let label = width(label).max(width(&last));
    let sizes = Sizes::of(ui, label, brush.width(&position, brush.font(TypeRole::Label, Weight::Regular)));
    if area.width() < sizes.whole.x {
        return;
    }
    let _ = Float::new(tl!("Page and zoom"), area, lower).show(ui, |ui, _| {
        let (rect, _) = ui.allocate_exact_size(sizes.whole, Sense::hover());
        // The island's size is known, so a pass that only measures it need not run the fields: they take what the user
        // did once.
        if !measure::active(ui.ctx()) && !ui.is_sizing_pass() {
            controls(app, ui, index, rect, &sizes, &position);
        }
    });
}

/// How wide each part of the island is.
struct Sizes {
    button: f32,
    page: f32,
    count: f32,
    zoom: f32,
    gap: f32,
    rule: f32,
    whole: Vec2,
}

impl Sizes {
    fn of(ui: &mut Ui, label: f32, count: f32) -> Self {
        let t = Env::of(ui).tokens.clone();
        let button = IconButton::command(IconId::new("zoom_in"), "view.zoom.in").measure_in(ui, Proposal::Ideal);
        let (gap, rule) = (t.space.gap.tight * 0.5, t.space.gap.item * 2.0 + 1.0);
        // A longer label than this scrolls in the box, as anything typed there does.
        let page = (label.ceil() + t.space.pad.control * 2.0 + 2.0).clamp(t.size.control.md * 1.375, t.size.control.md * 3.0);
        let zoom = t.size.control.md * 2.0;
        let count = count.ceil() + t.space.gap.inline * 2.0;
        let width = button.x * 6.0 + page + count + zoom + gap * 7.0 + rule * 2.0;
        Self { button: button.x, page, count, zoom, gap, rule, whole: vec2(width, button.y.max(t.size.control.md)) }
    }
}

/// The number after the page box: "of 12", or "3 of 12" where the page's label is not its number.
fn position(app: &PdfCraftApp, index: usize) -> String {
    let Some(view) = app.views.get(index) else { return String::new() };
    let Some(doc) = app.session.get(view.id) else { return String::new() };
    let (current, count) = (view.current(), doc.info.pages.len());
    let label = doc.info.pages.get(current).map_or("", |page| page.label.as_str());
    page_position(current, count, label)
}

fn controls(app: &mut PdfCraftApp, ui: &mut Ui, index: usize, rect: Rect, sizes: &Sizes, position: &str) {
    let mut row = ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    row.spacing_mut().item_spacing = Vec2::splat(sizes.gap);
    let ui = &mut row;
    let height = rect.height();
    let button = |ui: &mut Ui, icon: &'static str, command: &'static str| {
        let (at, _) = ui.allocate_exact_size(vec2(sizes.button, height), Sense::hover());
        IconButton::command(IconId::new(icon), command).show_at(ui, at);
    };
    button(ui, "chevron_up", "view.previous_page");
    let (field, _) = ui.allocate_exact_size(vec2(sizes.page, height), Sense::hover());
    page_box(app, ui, index, field);
    let (count, _) = ui.allocate_exact_size(vec2(sizes.count, height), Sense::hover());
    let brush = Brush::new(ui);
    let free = !crate::menus::gated(app);
    let color = if free { brush.tokens().color.text.muted } else { brush.tokens().color.text.disabled };
    let said = brush.text(count.center(), Align2::CENTER_CENTER, position, brush.font(TypeRole::Label, Weight::Regular), color, sizes.count);
    // A screen reader says it too.
    ui.interact(said, ui.scope_id().with("page-count"), Sense::hover()).widget_info(|| WidgetInfo::labeled(Role::Label, true, position));
    button(ui, "chevron_down", "view.next_page");
    rule(ui, sizes, height);
    button(ui, "zoom_out", "view.zoom.out");
    let (field, _) = ui.allocate_exact_size(vec2(sizes.zoom, height), Sense::hover());
    zoom_box(app, ui, index, field);
    button(ui, "zoom_in", "view.zoom.in");
    rule(ui, sizes, height);
    let (fit, _) = ui.allocate_exact_size(vec2(sizes.button, height), Sense::hover());
    IconButton::command(IconId::new("maximize_2"), "view.fit_toggle").label(crate::commands::control_label("view.fit_toggle")).show_at(ui, fit);
    let (layout, _) = ui.allocate_exact_size(vec2(sizes.button, height), Sense::hover());
    let two = app.views.get(index).is_some_and(|view| view.view.display == PageDisplay::TwoUp);
    // The rows' marks come from the commands' checked state (the catalog), not from here.
    let icon = if two { "columns-2" } else { "file-text" };
    let opener = IconButton::new(IconId::new(icon)).label(tl!("Page display")).popup(PopupKind::Menu).enabled(free).show_at(ui, layout);
    let top = app.rail_controls_top;
    Menu::new(tl!("Page display")).opened_by(&opener.response, Trigger::Press).show(ui, |ui, _| {
        for (at, group) in LAYOUT.iter().enumerate() {
            if at > 0 {
                Divider::horizontal().show(ui);
            }
            // Of the island's two places only the other one is offered.
            for command in group.iter().filter(|command| **command != if top { "view.rail.top" } else { "view.rail.in_rail" }) {
                MenuItem::command(*command).show(ui);
            }
        }
    });
}

/// A hairline between two groups.
fn rule(ui: &mut Ui, sizes: &Sizes, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(sizes.rule - sizes.gap, height), Sense::hover());
    let brush = Brush::new(ui);
    let line = Rect::from_center_size(rect.center(), vec2(1.0, height * 0.55));
    brush.fill(line, 0.0, brush.tokens().color.line.border);
}

fn page_box(app: &mut PdfCraftApp, ui: &mut Ui, index: usize, rect: Rect) {
    let free = !crate::menus::gated(app);
    let Some(view) = app.views.get_mut(index) else { return };
    let Some(doc) = app.session.get(view.id) else { return };
    // Taken once, in the pass that shows the field, also while the field is not focused.
    let reselect = std::mem::take(&mut view.page_input_reselect);
    let input = view.page_input_id();
    let focus_page = ui.ctx().data_mut(|data| data.remove_temp::<bool>(input.with("rail-placement-focus"))).unwrap_or_default();
    let field = TextField::new("Current page", Bind::bound(&mut view.page_input)).id(input).look(FieldLook::Quiet).centred();
    let field = field.select_on_focus().select_all(reselect).submits().enabled(free);
    let field = if focus_page { field.request_focus(focus::FocusRequest::Take) } else { field };
    let edit = field.show_at(ui, rect);
    if !edit.events.is_empty() {
        view.page_input_draft = true;
    }
    if edit.submitted {
        let typed = view.page_input.clone();
        let labels: Vec<String> = doc.info.pages.iter().map(|page| page.label.clone()).collect();
        if !view.go_to_typed(&typed, &labels) && !typed.trim().is_empty() {
            app.posted_notices.push(craft::ui::notices::PostedNotice::new(tl!("No page matches what you typed")));
        }
        view.page_input_draft = false;
    }
    if edit.escaped {
        view.page_input_draft = false;
    }
    // Navigation updates the box, never text being typed into it: the field keeps the focus after Enter, and its
    // focus is on its text part, which counts as the field.
    if !(view.page_input_draft && focus::is_focused(ui.ctx(), edit.response.id)) {
        view.page_input_draft = false;
        let label = doc.info.pages.get(view.current()).map(|page| page.label.as_str());
        let shown = view.current_page_label(label);
        if view.page_input != shown {
            view.page_input = shown;
        }
    }
}

fn zoom_box(app: &mut PdfCraftApp, ui: &mut Ui, index: usize, rect: Rect) {
    let free = !crate::menus::gated(app);
    let Some(view) = app.views.get_mut(index) else { return };
    let page = app.session.get(view.id).and_then(|doc| doc.info.pages.get(view.current()));
    let size = page.map_or(Size::new(1.0, 1.0), |page| Size::new(f64::from(page.width.max(1.0)), f64::from(page.height.max(1.0))));
    // A bare number between its two buttons, in the middle; its box shows while it is typed in. The field sets its text
    // at its end, so at rest it takes only the room of the text.
    let shown = view.canvas_view().map_or_else(String::new, |view| format!("{:.0}%", view.zoom * 100.0));
    let brush = Brush::new(ui);
    let text = brush.width(&shown, brush.font(TypeRole::Label, Weight::Regular)) + brush.tokens().space.pad.control * 2.0;
    let resting = Rect::from_center_size(rect.center(), vec2(text.min(rect.width()), rect.height()));
    let typing = ui.scope_id().with("zoom-typing");
    let rect = if ui.data(|data| data.get_temp(typing)).unwrap_or(false) { rect } else { resting };
    let bare = |env: &mut Overrides| {
        let _ = env.values.set(NumberLook::Plain);
    };
    let field = with_env(ui, bare, |ui| ZoomField::new("Zoom", view.canvas_view(), size).scale(ZoomScale::Points).enabled(free).show_at(ui, rect));
    // Asked before the data is locked: the question reads the context too.
    let focused = focus::is_focused(ui.ctx(), field.response.id);
    ui.data_mut(|data| data.insert_temp(typing, focused));
    if let Some(edited) = field.view.committed() {
        view.apply_canvas_view(edited);
    }
}

/// "of 180", or "3 of 180" when the page's label is not its number (front matter numbered i, ii, …) (#2834).
fn page_position(current: usize, count: usize, label: &str) -> String {
    let number = current.saturating_add(1).to_string();
    let count_text = count.to_string();
    if label.is_empty() || label == number || current >= count {
        crate::i18n::fmt(tl!("of {n}"), &[("n", &count_text)])
    } else {
        crate::i18n::fmt(tl!("{p} of {n}"), &[("p", &number), ("n", &count_text)])
    }
}

/// Where the island's middle is, for a pointer that must keep clear of it.
#[cfg(test)]
mod tests {
    use super::page_position;

    #[test]
    fn position_shows_only_when_the_label_is_not_the_page_number() {
        assert_eq!(page_position(0, 180, "i"), "1 of 180");
        assert_eq!(page_position(2, 180, "1"), "3 of 180");
        assert_eq!(page_position(2, 180, "3"), "of 180");
        assert_eq!(page_position(2, 180, ""), "of 180");
        assert_eq!(page_position(0, 0, "i"), "of 0");
        assert_eq!(page_position(usize::MAX, 3, "x"), "of 3");
    }
}
