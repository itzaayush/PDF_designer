//! The deck under the title bar: what was done, the mode switch with its tools beside it, and what goes out of the app.

use craft::behavior::{IconId, MotionKind, Proposal};
use craft::theme::{TypeRole, Variant};
use craft::ui::buttons::{Button, ControlPlace, IconButton};
use craft::ui::contract::{PopupKind, Props as _, Show as _, ShowContainer as _, Trigger};
use craft::ui::display::Divider;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::runtime::env::{Env, Overrides, with_env};
use egui::{Align, Align2, Layout, Rect, Response, Ui, UiBuilder, Vec2, pos2, vec2};

use crate::kit::{Board, Brush, Spot, Weight, glide, ink, mix, time};
use crate::modes::{self, Does, Group, Tool};
use crate::{Mode, PdfCraftApp, menus};

/// The least room the tools keep before the switch shows only the icons of the modes that are off.
const TOOLS_LEAST: f32 = 400.0;
/// The room More takes, with the gap before it.
const MORE: f32 = 62.0;
/// The window width from which Save says its name.
const NAMED_SAVE_FROM: f32 = 640.0;

/// Draws the deck in the room `ui` has.
pub(super) fn show(app: &mut PdfCraftApp, ui: &mut Ui) {
    let tokens = Env::of(ui).tokens.clone();
    let line = ui.max_rect().shrink2(vec2(tokens.space.gap.item + tokens.space.gap.tight, 0.0));
    let apart = tokens.space.gap.section * 0.75;
    let done = cluster(ui, "history", line, false, |ui| history(app, ui));
    let out = cluster(ui, "output", line, true, |ui| output(app, ui, line.width()));
    let room = Rect::from_min_max(pos2(done.right() + apart, line.top()), pos2(out.left() - apart, line.bottom()));
    let switch = switch(app, ui, room);
    let beside = Rect::from_min_max(pos2(switch.right() + tokens.space.gap.item, line.top()), room.max);
    tools(app, ui, beside);
}

/// Lays `body` out along the middle of `rect`, from its start or its `end`. Returns the room it took.
fn cluster(ui: &mut Ui, key: &str, rect: Rect, end: bool, body: impl FnOnce(&mut Ui)) -> Rect {
    let layout = if end { Layout::right_to_left(Align::Center) } else { Layout::left_to_right(Align::Center) };
    let mut child = ui.new_child(UiBuilder::new().id_salt(("deck", key)).max_rect(rect).layout(layout));
    child.spacing_mut().item_spacing = Vec2::splat(Env::of(ui).tokens.space.gap.tight);
    // Bare buttons stand closer than framed ones.
    let bare = |env: &mut Overrides| {
        let _ = env.values.set(ControlPlace::Ribbon);
    };
    with_env(&mut child, bare, body);
    child.min_rect()
}

fn history(app: &mut PdfCraftApp, ui: &mut Ui) {
    IconButton::command(IconId::new("undo"), "edit.undo").show(ui);
    IconButton::command(IconId::new("redo"), "edit.redo").show(ui);
    let opener = IconButton::new(IconId::new("clock"))
        .label(tl!("Changes"))
        .popup(PopupKind::Dialog)
        .selected(app.changes.open)
        .enabled(app.active.is_some() && !menus::gated(app))
        .show(ui)
        .response;
    if opener.clicked() {
        app.changes.open = !app.changes.open;
    }
    crate::changes::popover(app, ui, &opener);
}

/// Print, Export and Save, from the end. Save is the one filled button of the window, and only while there is something
/// to save.
fn output(app: &mut PdfCraftApp, ui: &mut Ui, room: f32) {
    let unsaved = app.active.is_some_and(|index| app.has_unsaved_work(index));
    let look = if unsaved { Variant::PRIMARY } else { Variant::GHOST };
    if room < NAMED_SAVE_FROM {
        IconButton::command(IconId::new("save"), "file.save").variant(look).show(ui);
    } else {
        Button::command("file.save").painted(tl!("Save")).variant(look).icon(IconId::new("save")).show(ui);
    }
    let free = !menus::gated(app);
    let export = if room < 1120.0 {
        IconButton::new(IconId::new("share-2")).label(tl!("Export")).popup(PopupKind::Menu).enabled(free).show(ui).response
    } else {
        menu_button(tl!("Export"), "share-2").enabled(free).show(ui).response
    };
    Menu::new(tl!("Export")).opened_by(&export, Trigger::Press).show(ui, |ui, _| {
        for (at, group) in modes::EXPORT.iter().enumerate() {
            if at > 0 {
                Divider::horizontal().show(ui);
            }
            MenuItem::heading(tl!(group.title)).show(ui);
            rows(ui, group.commands);
        }
    });
    IconButton::command(IconId::new("printer"), "print.dialog").show(ui);
}

/// The six modes, a highlight sliding to the one that is on. It stands at the start of `room` and keeps its place.
fn switch(app: &mut PdfCraftApp, ui: &mut Ui, room: Rect) -> Rect {
    let brush = Brush::new(ui);
    let tokens = brush.tokens().clone();
    let font = brush.font(TypeRole::Label, Weight::Medium);
    let (icon, gap, pad) = (tokens.size.icon.sm, tokens.space.gap.inline, tokens.space.pad.control + 2.0);
    let widths = Mode::ALL.map(|mode| brush.width(tl!(mode.word()), font.clone()));
    let whole = |width: f32| pad * 2.0 + icon + gap + width;
    let widest = widths.iter().fold(0.0, |most: f32, width| most.max(whole(*width)));
    let narrow = room.width() - widths.iter().map(|width| whole(*width)).sum::<f32>() < TOOLS_LEAST;
    let (height, rim) = (tokens.size.control.md, tokens.space.gap.tight * 0.75);
    let (bare, others) = (icon + pad * 1.5, Mode::ALL.len() as f32 - 1.0);
    // In the smallest window the switch is six icons in what is left beside More.
    let spare = room.width() - MORE - rim * 2.0;
    let icons = narrow && spare < widest + bare * others;
    let (widest, bare) = if icons { (bare.min(spare / (others + 1.0)), bare.min(spare / (others + 1.0))) } else { (widest, bare) };

    // Under a dialog the switch dims as the buttons beside it do.
    let free = !menus::gated(app);
    let mut spots = Vec::with_capacity(Mode::ALL.len());
    let mut at = rim;
    for (mode, width) in Mode::ALL.into_iter().zip(widths) {
        let on = mode == app.mode;
        // Narrow, only the mode that is on is named, in the room of the longest word, so nothing beside the switch moves.
        let width = match (narrow, on) {
            (false, _) => whole(width),
            (true, true) => widest,
            (true, false) => bare,
        };
        let word = tl!(mode.word());
        let place = Rect::from_min_size(pos2(at, rim), vec2(width, height));
        let spot = Spot::new(place, word).tip(tl!(mode.purpose())).selected(on).enabled(free);
        spots.push(spot);
        at += width;
    }
    let size = vec2(at + rim, height + rim * 2.0);
    let track = Rect::from_min_size(pos2(room.left(), room.center().y - size.y / 2.0), size);
    brush.island(track, size.y / 2.0, false);

    let index = Mode::ALL.iter().position(|mode| *mode == app.mode).unwrap_or(0);
    let id = ui.scope_id().with("mode-switch");
    let c = tokens.color.clone();
    let mark = glide(ui, id, spots[index].rect, time::SLIDE, MotionKind::Travel).translate(track.min.to_vec2());
    brush.fill(mark, mark.height() / 2.0, if free { ink(c.accent.soft) } else { mix(c.surface.panel, c.accent.soft, 0.5) });

    let out = Board::new(tl!("Modes"), size, &spots).tabs().show_at(ui, track);
    for ((mode, spot), lit) in Mode::ALL.into_iter().zip(&spots).zip(&out.lit) {
        let rect = spot.rect.translate(track.min.to_vec2());
        let rest = mix(c.text.muted, c.text.normal, lit.hover);
        let on = crate::kit::fade(ui, id.with(mode.word()), spot.selected);
        let color = if free { rest.lerp_to_gamma(ink(c.accent.on_soft), on) } else { ink(c.text.disabled) };
        if !spot.selected && (lit.hover > 0.0 || lit.pressed) {
            let shade = if lit.pressed { c.state.pressed } else { c.state.hover };
            brush.faded(if lit.pressed { 1.0 } else { lit.hover }).fill(rect.shrink(1.0), rect.height() / 2.0, shade);
        }
        let named = !narrow || spot.selected && !icons;
        let word = tl!(mode.word());
        let content = if named { icon + gap + brush.width(word, font.clone()) } else { icon };
        let left = rect.center().x - content / 2.0;
        brush.icon(Rect::from_center_size(pos2(left + icon / 2.0, rect.center().y), Vec2::splat(icon)), mode.icon(), color);
        if named {
            let at = pos2(left + icon + gap, rect.center().y);
            brush.text(at, Align2::LEFT_CENTER, word, font.clone(), color, f32::INFINITY);
        }
        if lit.focused {
            brush.ring(rect, rect.height() / 2.0);
        }
    }
    if let Some(mode) = out.picked.and_then(|at| Mode::ALL.get(at)).copied() {
        app.switch_mode(ui.ctx(), mode, true);
    }
    track
}

/// The mode's tools as buttons, as many as `room` holds, and More for the rest.
fn tools(app: &mut PdfCraftApp, ui: &mut Ui, room: Rect) {
    let (tools, groups) = (app.mode.tools(), app.mode.more());
    let mut all = false;
    cluster(ui, "tools", room, false, |ui| {
        let gap = ui.spacing().item_spacing.x;
        let widths: Vec<f32> = tools.iter().map(|tool| tool_button(app, tool).measure_in(ui, Proposal::Ideal).x + gap).collect();
        let more = menu_button(tl!("More"), "").measure_in(ui, Proposal::Ideal).x;
        let shown = fitting(&widths, room.width() - more);
        for tool in &tools[..shown] {
            let button = tool_button(app, tool).show(ui).response;
            if let Does::Offers(commands) = tool.does {
                Menu::new(tl!(tool.word)).opened_by(&button, Trigger::Press).show(ui, |ui, _| rows(ui, commands));
            }
        }
        let opener = menu_button(tl!("More"), "").enabled(!menus::gated(app)).show(ui).response;
        all = more_menu(ui, &opener, &tools[shown..], groups);
    });
    if all {
        app.expand_all_tools(ui.ctx());
    }
}

/// How many of `widths`, from the first, `room` holds.
fn fitting(widths: &[f32], room: f32) -> usize {
    let mut used = 0.0;
    widths
        .iter()
        .take_while(|width| {
            used += **width;
            used <= room
        })
        .count()
}

/// The menu under More: the tools there was no room for, what else the mode does by subject, and the list of all tools.
fn more_menu(ui: &mut Ui, opener: &Response, hidden: &[Tool], groups: &'static [Group]) -> bool {
    let mut all = false;
    Menu::new(tl!("More")).opened_by(opener, Trigger::Press).show(ui, |ui, _| {
        for tool in hidden {
            match tool.does {
                Does::Runs(command) => {
                    MenuItem::command(command).show(ui);
                }
                Does::Offers(commands) => {
                    Menu::submenu_row(ui, tl!(tool.word), |ui, _| rows(ui, commands));
                }
            }
        }
        if !hidden.is_empty() {
            Divider::horizontal().show(ui);
        }
        for group in groups {
            Menu::submenu_row(ui, tl!(group.title), |ui, _| rows(ui, group.commands));
        }
        Divider::horizontal().show(ui);
        all |= MenuItem::new(tl!("All tools…")).show(ui).ran;
    });
    all
}

fn rows(ui: &mut Ui, commands: &[&'static str]) {
    for command in commands {
        MenuItem::command(*command).show(ui);
    }
}

fn tool_button(app: &PdfCraftApp, tool: &Tool) -> Button<'static> {
    let on = tool.commands().iter().any(|command| modes::in_hand(app, command));
    match tool.does {
        Does::Runs(command) => Button::command(command).painted(tl!(tool.word)).variant(Variant::GHOST).icon(IconId::new(tool.icon)).selected(on),
        Does::Offers(_) => menu_button(tl!(tool.word), tool.icon).selected(on).enabled(!menus::gated(app)),
    }
}

/// A quiet button named `word` that opens a menu.
fn menu_button(word: &'static str, icon: &'static str) -> Button<'static> {
    let button = Button::new(word).variant(Variant::GHOST).trailing_icon(IconId::new("chevron_down"));
    if icon.is_empty() { button } else { button.icon(IconId::new(icon)) }
}

#[cfg(test)]
mod tests {
    use super::fitting;

    #[test]
    fn the_first_tools_stay_when_there_is_little_room() {
        let widths = [90.0, 80.0, 70.0];
        assert_eq!(fitting(&widths, 300.0), 3);
        assert_eq!(fitting(&widths, 239.0), 2);
        assert_eq!(fitting(&widths, 89.0), 0);
        assert_eq!(fitting(&widths, -10.0), 0);
    }
}
