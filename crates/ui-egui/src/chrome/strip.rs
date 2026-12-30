//! What stands beside the document on the side of the pages: a slim strip of small pages, which opens into the side
//! panel with its switcher.

use craft::behavior::{DockSide, IconId, MotionKind};
use craft::pages::ui::PageSource as _;
use craft::theme::{TypeRole, Variant};
use craft::ui::buttons::IconButton;
use craft::ui::contract::{BodyCx, PopupKind, Props as _, Show as _, ShowContainer as _, Trigger};
use craft::ui::display::Divider;
use craft::ui::menu::{Menu, MenuItem, PanelMenu};
use craft::ui::primitives::textures::{Priority, ThumbRequest, ThumbnailOptions, Thumbnails, texture_side};
use egui::{Align, Align2, Layout, Rect, Role, Sense, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2};

use crate::canvas::pictures::DocPages;
use crate::kit::{Board, Brush, Spot, Weight, glide, ink, island, mix, time};
use crate::panels::side_panels::{self, PanelId};
use crate::{PdfCraftApp, RightPanel};

/// The strip's width.
pub(super) const WIDTH: f32 = 84.0;

/// The panels the switcher shows where it has the room; the others are under its last button.
const SHOWN: [RightPanel; 6] =
    [RightPanel::Pages, RightPanel::Bookmarks, RightPanel::Comments, RightPanel::Layers, RightPanel::Attachments, RightPanel::Fields];
const OTHERS: [RightPanel; 6] =
    [RightPanel::Signatures, RightPanel::Tags, RightPanel::Properties, RightPanel::Accessibility, RightPanel::Search, RightPanel::Compare];

/// The strip at `rect`: a button that opens the side panel, the pages, and a button for each panel this document has
/// something in.
pub(super) fn strip(app: &mut PdfCraftApp, ui: &mut Ui, rect: Rect) {
    let _ = island(ui, "page-strip", tl!("Pages"), rect, |ui, _| {
        let brush = Brush::new(ui);
        let t = brush.tokens().clone();
        let button = t.size.control.md;
        let edge = t.space.gap.item;
        let head = Rect::from_center_size(pos2(rect.center().x, rect.top() + edge + button / 2.0), Vec2::splat(button));
        let icon = if app.rail_side == DockSide::End { "panel-right" } else { "panel-left" };
        IconButton::command(IconId::new(icon), "view.side_panel").show_at(ui, head);

        let kept = held(app);
        let foot = kept.len().div_ceil(2) as f32 * button + if kept.is_empty() { 0.0 } else { edge * 2.0 };
        for (at, panel) in kept.iter().enumerate() {
            // Two beside each other; a last one alone stands in the middle.
            let alone = at + 1 == kept.len() && at % 2 == 0;
            let x = if alone { rect.center().x } else { rect.center().x + button * (at % 2) as f32 - button / 2.0 };
            let y = rect.bottom() - foot + edge + button * ((at / 2) as f32 + 0.5);
            let square = Rect::from_center_size(pos2(x, y), Vec2::splat(button));
            IconButton::command(IconId::new(side_panels::side_icon(*panel)), side_panels::command_of(*panel)).show_at(ui, square);
        }
        if foot > 0.0 {
            let line = Rect::from_min_size(pos2(rect.left() + edge, rect.bottom() - foot), vec2(rect.width() - edge * 2.0, 1.0));
            brush.fill(line, 0.0, t.color.line.divider);
        }
        let list = Rect::from_min_max(pos2(rect.left(), head.bottom() + edge), pos2(rect.right(), rect.bottom() - foot - 1.0));
        pages(app, ui, list);
    });
}

/// The panels this document has something in, besides its pages.
fn held(app: &PdfCraftApp) -> Vec<RightPanel> {
    let Some(doc) = app.active_ids().and_then(|(_, id)| app.session.get(id)) else { return Vec::new() };
    let info = &doc.info;
    let has = [
        (RightPanel::Bookmarks, !info.outline.is_empty()),
        (RightPanel::Comments, info.annotations.iter().any(|annotation| annotation.is_comment())),
        (RightPanel::Fields, !info.fields.is_empty()),
        (RightPanel::Layers, !info.layers.is_empty()),
        (RightPanel::Attachments, !info.attachments.is_empty()),
        (RightPanel::Signatures, doc.is_signed()),
    ];
    has.into_iter().filter(|(_, has)| *has).map(|(panel, _)| panel).collect()
}

/// The small pages, one under the other, the current one ringed. The list goes along with the page in view.
fn pages(app: &mut PdfCraftApp, ui: &mut Ui, rect: Rect) {
    let Some((index, id)) = app.active_ids() else { return };
    if !rect.is_positive() {
        return;
    }
    let brush = Brush::new(ui);
    let t = brush.tokens().clone();
    let Some(view) = app.views.get(index) else { return };
    let source = DocPages::new(&app.session, id).rotated(view.view.rotation);
    let count = source.page_count();
    let current = view.current();
    // Every cell has the shape of the first page, so the place of any page is known without asking for the others.
    let shape = |page: usize| {
        let size = source.page_size(page);
        (size.width / size.height.max(1.0)).clamp(0.2, 5.0) as f32
    };
    let width = rect.width() - t.space.pad.regular * 2.0;
    let cell = vec2(width, (width / shape(0)).min(width * 1.6));
    let number = t.typography.caption.line_height + t.space.gap.item;
    let pitch = cell.y + number + t.space.gap.item;
    let total = pitch * count as f32 + t.space.gap.item;

    // The list follows the page in view, not the reader's own scrolling of the list.
    let id_of = ui.scope_id().with(("strip", view.view_key()));
    let followed = ui.data(|data| data.get_temp::<usize>(id_of));
    let room = rect.height();
    let middle = (pitch * current as f32 + cell.y / 2.0 - room / 2.0).clamp(0.0, (total - room).max(0.0));
    let target = glide(ui, id_of.with("scroll"), middle, time::SLIDE * 1.4, MotionKind::Travel);
    let mut area = egui::ScrollArea::vertical().id_salt(id_of).auto_shrink([false, false]);
    area = area.scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    if followed != Some(current) || (target - middle).abs() > 0.5 {
        area = area.vertical_scroll_offset(target);
        ui.data_mut(|data| data.insert_temp(id_of, current));
    }

    let mut go = None;
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt("strip-pages"));
    child.shrink_clip_rect(rect);
    area.show_viewport(&mut child, |ui, viewport| {
        ui.set_height(total);
        ui.set_width(rect.width());
        let origin = ui.min_rect().min;
        let first = (viewport.min.y / pitch).floor().max(0.0) as usize;
        let last = ((viewport.max.y / pitch).ceil() as usize).min(count);
        let picture = |page: usize| {
            let room = Rect::from_min_size(pos2(t.space.pad.regular, t.space.gap.item + pitch * page as f32), cell);
            crate::kit::fit(room, shape(page))
        };
        let block = Rect::from_min_size(origin, vec2(rect.width(), total));
        let spots: Vec<Spot> = (first..last)
            .map(|page| {
                let name = crate::i18n::fmt(tl!("Go to page {p}"), &[("p", &source.page_label(page))]);
                let around = Rect::from_min_size(pos2(0.0, t.space.gap.tight + pitch * page as f32), vec2(rect.width(), pitch));
                Spot::new(around, name).selected(page == current)
            })
            .collect();
        let out = Board::new(tl!("Page strip"), block.size(), &spots).list().show_at(ui, block);
        let ctx = ui.ctx().clone();
        let store = Thumbnails::<usize>::in_context(&ctx, "page-thumbnails", ThumbnailOptions::new().max_side(texture_side(&ctx)));
        let request = ThumbRequest::for_cell(cell.max_elem(), ctx.pixels_per_point());
        let brush = Brush::new(ui);
        let caption = brush.font(TypeRole::Caption, Weight::Medium);
        for (page, lit) in (first..last).zip(&out.lit) {
            let at = picture(page).translate(origin.to_vec2());
            let state = store.state(&ctx, &source, &page, &request, Priority::VISIBLE);
            let c = &t.color;
            let on = page == current;
            brush.shadow(at, 3.0, 0.8);
            match state.shown() {
                Some(texture) => brush.picture(at, 3.0, &texture),
                None => {
                    brush.fill(at, 3.0, c.surface.raised);
                    lines(&brush, at, c.line.divider);
                }
            }
            if on || lit.focused {
                let ring = at.expand(3.5);
                brush.edge(ring, 6.0, 2.0, c.accent.indicator);
            } else {
                brush.edge(at, 3.0, 1.0, mix(c.line.border, c.line.button_edge, lit.hover));
            }
            let middle = pos2(rect.center().x, at.center().y.max(origin.y + t.space.gap.item + pitch * page as f32 + cell.y / 2.0));
            let line = pos2(middle.x, origin.y + t.space.gap.item + pitch * page as f32 + cell.y + number / 2.0 + 2.5);
            let label = source.page_label(page);
            if on {
                let words = brush.width(&label, caption.clone());
                let chip = Rect::from_center_size(line, vec2((words + 12.0).max(22.0), t.typography.caption.line_height + 1.0));
                brush.fill(chip, chip.height() / 2.0, c.accent.indicator);
                brush.text(line, Align2::CENTER_CENTER, &label, caption.clone(), c.text.on_accent_indicator, width);
            } else {
                brush.text(line, Align2::CENTER_CENTER, &label, caption.clone(), mix(c.text.faint, c.text.normal, lit.hover), width);
            }
        }
        go = out.picked.map(|at| first + at);
    });
    if let Some(page) = go
        && let Some(view) = app.views.get_mut(index)
    {
        view.go_to_page(page);
    }
}

/// The grey lines of a page whose picture is on its way.
fn lines(brush: &Brush, page: Rect, color: impl Into<crate::kit::Ink>) {
    let color = color.into();
    let room = page.shrink2(page.size() * 0.16);
    for (at, share) in [0.55, 1.0, 1.0, 0.8].into_iter().enumerate() {
        let top = room.top() + room.height() * 0.16 * at as f32;
        let line = Rect::from_min_size(pos2(room.left(), top), vec2(room.width() * share, 2.5));
        brush.fill(line, 1.2, color.0);
    }
}

/// The side panel at `rect`: the switcher, the open panel's name with how much is in it, and the panel.
pub(super) fn panel(app: &mut PdfCraftApp, ui: &mut Ui, rect: Rect, open: RightPanel) {
    let _ = island(ui, "side-panel", &side_panels::side_label(open), rect, |ui, cx| {
        let t = Brush::new(ui).tokens().clone();
        let edge = t.space.gap.item;
        let inner = rect.shrink(edge);
        let bar = Rect::from_min_size(inner.min, vec2(inner.width(), t.size.control.md));
        switcher(app, ui, bar, open);
        let head = Rect::from_min_size(pos2(inner.left(), bar.bottom() + edge), vec2(inner.width(), t.size.control.md));
        header(app, ui, head, open);
        let body = Rect::from_min_max(pos2(rect.left() + 1.0, head.bottom() + t.space.gap.tight), rect.max - vec2(1.0, edge));
        body_of(app, ui, cx, body, open);
    });
}

/// How many of the first panels the switcher shows in `places` places, and whether the open one takes the last place
/// because it is not among them.
fn shown(places: usize, open: RightPanel) -> (usize, bool) {
    let count = places.clamp(1, SHOWN.len());
    if SHOWN[..count].contains(&open) { (count, false) } else { (count.min(places.saturating_sub(1)), true) }
}

/// The panels by icon, a highlight on the open one, and at the end what closes the panel.
fn switcher(app: &mut PdfCraftApp, ui: &mut Ui, bar: Rect, open: RightPanel) {
    // More and Close have a place each.
    let places = (bar.width() / Brush::new(ui).tokens().size.control.md) as usize;
    let (count, last) = shown(places.saturating_sub(2), open);
    let mut row = ui.new_child(UiBuilder::new().id_salt("switcher").max_rect(bar).layout(Layout::left_to_right(Align::Center)));
    row.spacing_mut().item_spacing.x = 0.0;
    for panel in &SHOWN[..count] {
        IconButton::command(IconId::new(side_panels::side_icon(*panel)), side_panels::command_of(*panel)).selected(*panel == open).show(&mut row);
    }
    if last {
        let name = side_panels::side_label(open);
        IconButton::new(IconId::new(side_panels::side_icon(open))).label(name).selected(true).show(&mut row);
    }
    let more = IconButton::new(IconId::new("more")).label(tl!("More panels")).popup(PopupKind::Menu).show(&mut row).response;
    let report = side_panels::has_report(app);
    Menu::new(tl!("More panels")).opened_by(&more, Trigger::Press).show(&mut row, |ui, _| {
        for panel in SHOWN[count..].iter().chain(&OTHERS).copied() {
            // The checker's results, a search and a comparison have nothing to show until they were run.
            let empty = match panel {
                RightPanel::Accessibility => !report,
                RightPanel::Compare => app.compare.is_none(),
                _ => false,
            };
            if !empty {
                MenuItem::command(side_panels::command_of(panel)).label(side_panels::side_label(panel)).show(ui);
            }
        }
        Divider::horizontal().show(ui);
        for command in ["view.rail.left", "view.rail.right"] {
            if (command == "view.rail.left") == (app.rail_side == DockSide::End) {
                MenuItem::command(command).show(ui);
            }
        }
        MenuItem::command("ui.dock.reset").show(ui);
    });
    let mut end = ui.new_child(UiBuilder::new().id_salt("switcher-end").max_rect(bar).layout(Layout::right_to_left(Align::Center)));
    let icon = if app.rail_side == DockSide::End { "chevrons_right" } else { "chevrons_left" };
    if IconButton::new(IconId::new(icon)).label(tl!("Close the side panel")).show(&mut end).clicked() {
        app.choose_right_panel(None);
    }
}

/// The open panel's name, how much is in it, its own buttons and its menu.
fn header(app: &mut PdfCraftApp, ui: &mut Ui, rect: Rect, open: RightPanel) {
    let brush = Brush::new(ui);
    let t = brush.tokens().clone();
    let rows = side_panels::panel_rows(app, open);
    let mut end = ui.new_child(UiBuilder::new().id_salt("panel-head").max_rect(rect).layout(Layout::right_to_left(Align::Center)));
    end.spacing_mut().item_spacing.x = 0.0;
    if !rows.is_empty() {
        let menu = IconButton::new(IconId::new("ellipsis-vertical")).label(tl!("Panel Menu")).popup(PopupKind::Menu).show(&mut end).response;
        Menu::new(tl!("Panel Menu")).opened_by(&menu, Trigger::Press).show(&mut end, |ui, _| {
            let _ = PanelMenu::new(rows.clone(), Vec::new()).show(ui);
        });
    }
    side_panels::panel_buttons(app, &mut end, open);
    let left = rect.left() + t.space.gap.item;
    let room = end.min_rect().left() - left - t.space.gap.item;
    let name = side_panels::side_label(open);
    let font = brush.heading(t.typography.title.size);
    let title = brush.text(pos2(left, rect.center().y), Align2::LEFT_CENTER, &name, font, t.color.text.normal, room);
    if let Some(count) = side_panels::count(app, open).filter(|count| *count > 0) {
        let at = pos2(title.right() + t.space.gap.item, rect.center().y + 1.0);
        let font = brush.font(TypeRole::Label, Weight::Medium);
        let number = count.to_string();
        let place = brush.text(at, Align2::LEFT_CENTER, &number, font, t.color.text.faint, 60.0);
        // A screen reader says the number too.
        ui.interact(place, ui.scope_id().with("panel-count"), Sense::hover()).widget_info(|| WidgetInfo::labeled(Role::Label, true, &number));
    }
}

fn body_of(app: &mut PdfCraftApp, ui: &mut Ui, cx: &mut BodyCx<'_>, rect: Rect, open: RightPanel) {
    let pad = Brush::new(ui).tokens().space.gap.item;
    let mut body = ui.new_child(UiBuilder::new().id_salt(("panel", PanelId::from(open).name())).max_rect(rect.shrink2(vec2(pad, 0.0))));
    body.shrink_clip_rect(rect);
    side_panels::side_body(app, &mut body, cx, open);
}

/// The places to drag asked for in this pass: [`grips`] puts them over the document.
fn grip_places(ui: &Ui) -> egui::Id {
    ui.scope_id().with("panel-grips")
}

/// A place to drag on the inner edge of a panel at `rect`, on its `end` or its start: reports the width the panel gets.
/// A double click gives it its first width back. It lies on the edge itself: the document's scroll bar is right beside it.
pub(super) fn grip(ui: &mut Ui, key: &'static str, rect: Rect, end: bool, first: f32) -> Option<f32> {
    let x = if end { rect.right() } else { rect.left() };
    let zone = Rect::from_center_size(pos2(x, rect.center().y), vec2(8.0, rect.height() - 24.0));
    let (id, places) = (ui.scope_id().with(("panel-grip", key)), grip_places(ui));
    ui.data_mut(|data| data.get_temp_mut_or_default::<Vec<(egui::Id, Rect)>>(places).push((id, zone)));
    let grip = ui.ctx().read_response(id)?;
    if grip.double_clicked() {
        return Some(first);
    }
    let pointer = grip.interact_pointer_pos().filter(|_| grip.dragged())?;
    Some(if end { pointer.x - rect.left() } else { rect.right() - pointer.x })
}

/// The places [`grip`] asked for, over the document they lie on, which would take the pointer from them.
pub(super) fn grips(ui: &mut Ui) {
    let places = grip_places(ui);
    for (id, zone) in ui.data_mut(|data| data.remove_temp::<Vec<(egui::Id, Rect)>>(places)).unwrap_or_default() {
        let grip = ui.interact(zone, id, Sense::click_and_drag());
        if grip.hovered() || grip.dragged() {
            crate::kit::resize_cursor(ui);
            let brush = Brush::new(ui);
            let lit = if grip.dragged() { brush.tokens().color.accent.indicator } else { brush.tokens().color.line.button_edge };
            brush.fill(Rect::from_center_size(zone.center(), vec2(3.0, 44.0)), 1.5, lit);
        }
    }
}

/// The button that shows or hides an island, as a quiet one.
pub(super) fn close_button(ui: &mut Ui, label: &str) -> bool {
    IconButton::new(IconId::new("close")).label(label.to_owned()).variant(Variant::GHOST).show(ui).clicked()
}

/// Kept here so the strip and the start page draw a page on its way alike.
pub(crate) fn page_on_its_way(brush: &Brush, page: Rect) {
    let c = brush.tokens().color.clone();
    lines(brush, page, ink(c.line.divider));
}

#[cfg(test)]
mod tests {
    use super::{SHOWN, shown};
    use crate::RightPanel;

    #[test]
    fn the_switcher_keeps_the_open_panel_in_sight_in_any_room() {
        for places in 1..=8 {
            for open in [RightPanel::Pages, RightPanel::Fields, RightPanel::Signatures] {
                let (count, last) = shown(places, open);
                assert!(count + usize::from(last) <= places, "{open:?} in {places} places");
                assert!(last != SHOWN[..count].contains(&open), "{open:?} once in {places} places");
            }
        }
        assert_eq!(shown(6, RightPanel::Fields), (6, false));
        assert_eq!(shown(6, RightPanel::Signatures), (5, true));
        assert_eq!(shown(0, RightPanel::Bookmarks), (0, true));
    }
}
