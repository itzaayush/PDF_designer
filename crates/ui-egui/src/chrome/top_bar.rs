//! The title bar: the mark that goes to the start page, the menus, the open documents, the search for tools, and the
//! window's own buttons.

use craft::behavior::{Cursor, CursorIcon, CursorPriority, IconId};
use craft::keymap::CommandRef;
use craft::menu::ThemeChoice;
use craft::theme::{ModeChoice, TypeRole};
use craft::ui::buttons::IconButton;
use craft::ui::contract::{Outcome as _, Pad, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Picture, PictureSize};
use craft::ui::layout_components::Row;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::runtime::commands::{FireSource, fire};
use craft::ui::runtime::windows::{WindowHit, WindowHost};
use craft::ui::runtime::{cursor, pointer};
use craft::ui::shell::TitleBar;
use craft::ui::style::SurfaceKind;
use egui::{Align2, Rect, Sense, Shape, Ui, UiBuilder, Vec2, pos2, vec2};

use super::doc_tabs;
use crate::PdfCraftApp;
use crate::kit::{Board, Brush, Painted, Spot, Weight, mix};
use crate::panes::Place;

/// The window widths from which the search for tools is a field, and a wide one.
const FIELD_FROM: f32 = 960.0;
const WIDE_FROM: f32 = 1240.0;

/// Draws the title bar.
pub(super) fn show(app: &mut PdfCraftApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let (theme_icon, theme_label) = match app.theme_preference {
        ModeChoice::System => ("monitor", tl!("Use system setting")),
        ModeChoice::Light => ("sun", tl!("Light")),
        ModeChoice::Dark => ("moon", tl!("Dark")),
    };
    // The button names the choice it shows; a click steps to the next one.
    let theme_label = format!("{}: {theme_label}", tl!("Display theme"));
    let window = ui.max_rect().width();
    let menus = app.native_menu.is_none() && !app.hidden_interface().menubar;
    let out = TitleBar::new()
        .surface(SurfaceKind::Background)
        .edge_pad(Pad::Control)
        .trailing(|ui, _| {
            search(ui, window);
            let theme_button = IconButton::command(IconId::new(theme_icon), ThemeChoice::NextMode.command()).label(theme_label.clone()).show(ui);
            let opener = theme_button.response().clone();
            Menu::context(tl!("Appearance"), &opener).show(ui, |ui, _| {
                let appearance = CommandRef::with_params("app.preferences", serde_json::json!({ "tab": "appearance" }));
                MenuItem::command(appearance).label(tl!("Appearance settings…")).show(ui);
            });
            IconButton::command(IconId::new("circle-help"), "help.shortcuts").show(ui);
            IconButton::command(IconId::new("settings"), "app.preferences").show(ui);
        })
        .show(ui, |ui, _| {
            mark(app, ui);
            if menus {
                menu(app, ui);
            }
            doc_tabs::strip(app, ui, Place::Main);
        })
        .output;
    // The current pin can report the move cursor under controls. Reuse the platform hit regions,
    // which already exclude controls from the move band and identify the resize edges.
    if let Some(at) = pointer::with_pass_pointer(&ctx, |pass| pass.hover)
        && out.response.rect.contains(at)
        && let Some(regions) = WindowHost::of(&ctx).caption_regions(ctx.viewport_id())
        && !matches!(regions.hit(at), Some(WindowHit::Move | WindowHit::Resize(_)))
    {
        cursor::request(&ctx, Cursor::System(CursorIcon::Default), CursorPriority::Part);
    }
    if out.close_requested {
        app.request_quit(&ctx);
    }
}

/// The app's mark. A press goes to the start page.
fn mark(app: &mut PdfCraftApp, ui: &mut Ui) {
    let brush = Brush::new(ui);
    let t = brush.tokens().clone();
    let side = t.size.control.md + t.space.gap.tight;
    let rect = place(ui, Vec2::splat(side));
    let home = app.active.is_none() && !app.combine_showing();
    let spots = [Spot::new(Rect::from_min_size(egui::Pos2::ZERO, rect.size()), tl!("Home")).tip(tl!("Home")).selected(home)];
    let out = Board::new(tl!("PDFount"), rect.size(), &spots).show_at(ui, rect);
    let lit = out.lit[0];
    let radius = t.shape.radius.button;
    if home {
        brush.fill(rect, radius, t.color.accent.soft);
    } else if lit.hover > 0.0 {
        brush.faded(lit.hover).fill(rect, radius, if lit.pressed { t.color.state.pressed } else { t.color.state.hover });
    }
    if lit.focused {
        brush.ring(rect, radius);
    }
    let picture = Rect::from_center_size(rect.center(), Vec2::splat(side * 0.68));
    let mut inside = ui.new_child(UiBuilder::new().id_salt("mark").max_rect(picture));
    let _ = Picture::svg(String::new(), crate::brand::MARK).extent(PictureSize::Fit).show(&mut inside);
    if out.picked.is_some() {
        app.active = None;
        app.combine_tab.focused = false;
    }
}

/// The menus: one button that opens them all, or a title for each for whoever prefers that. The button is a menu bar
/// with one title, so F10, Alt and the arrow keys work on it as on any.
fn menu(app: &mut PdfCraftApp, ui: &mut Ui) {
    if app.full_menu_bar {
        app.menu_bar_ui(ui);
        return;
    }
    let brush = Brush::new(ui);
    let t = brush.tokens().clone();
    let (font, icon, gap) = (brush.font(TypeRole::Label, Weight::Regular), t.size.icon.sm, t.space.gap.inline);
    let title = brush.width(crate::menus::all_menus_title(), font.clone()) + t.space.gap.tight * 2.0;
    let rect = place(ui, vec2(title + t.space.pad.control, t.size.control.md));
    // While the search for tools is open it would point here for every command, as they are all in these menus.
    if !app.palette_open {
        let mut inside = ui.new_child(UiBuilder::new().id_salt("menus").max_rect(rect));
        let painted = Painted::from_here(&inside);
        Row::new().fill().show(&mut inside, |ui, _| app.menu_bar_ui(ui));
        // The title has no room for an icon beside its words: an icon and one word take their place on it.
        painted.each(ui.ctx(), |shape| {
            if !matches!(shape, Shape::Rect(_)) {
                *shape = Shape::Noop;
            }
        });
    }
    let color = if crate::menus::gated(app) { t.color.text.disabled } else { t.color.text.normal };
    let word = tl!("Menu");
    let button = Rect::from_min_size(rect.min, vec2(title, rect.height()));
    let left = button.center().x - (icon + gap + brush.width(word, font.clone())) / 2.0;
    brush.icon(Rect::from_center_size(pos2(left + icon / 2.0, button.center().y), Vec2::splat(icon)), "menu", color);
    brush.text(pos2(left + icon + gap, button.center().y), Align2::LEFT_CENTER, word, font, color, f32::INFINITY);
}

/// Takes `size` from the row in the middle of the bar's height.
fn place(ui: &mut Ui, size: Vec2) -> Rect {
    let bar = ui.max_rect();
    let (room, _) = ui.allocate_exact_size(vec2(size.x, bar.height()), Sense::hover());
    Rect::from_center_size(pos2(room.center().x, bar.center().y), size)
}

/// The search for tools and commands: a field with its shortcut, or its icon where the window is narrow.
fn search(ui: &mut Ui, window: f32) {
    let brush = Brush::new(ui);
    let t = brush.tokens().clone();
    let name = tl!("Find tools and commands");
    if window < FIELD_FROM {
        IconButton::command(IconId::new("search"), "view.palette").label(name).show(ui);
        return;
    }
    let width = if window < WIDE_FROM { 220.0 } else { 300.0 };
    let rect = place(ui, vec2(width, t.size.control.md));
    let spots = [Spot::new(Rect::from_min_size(egui::Pos2::ZERO, rect.size()), name)];
    let out = Board::new(tl!("Search"), rect.size(), &spots).show_at(ui, rect);
    let lit = out.lit[0];
    let (c, round) = (t.color.clone(), rect.height() / 2.0);
    brush.island(rect, round, false);
    if lit.hover > 0.0 {
        brush.faded(lit.hover).edge(rect, round, 1.0, c.line.button_edge);
    }
    if lit.focused {
        brush.ring(rect, round);
    }
    let icon = Rect::from_center_size(pos2(rect.left() + round, rect.center().y), Vec2::splat(t.size.icon.sm));
    brush.icon(icon, "search", mix(c.text.faint, c.text.normal, lit.hover));
    let end = match crate::commands::chord_label(ui.ctx(), "view.palette") {
        Some(keys) => brush.key(pos2(rect.right() - round * 0.6, rect.center().y), &keys).left(),
        None => rect.right() - round,
    };
    let left = icon.right() + t.space.gap.item;
    let font = brush.font(TypeRole::Label, Weight::Regular);
    brush.text(pos2(left, rect.center().y), Align2::LEFT_CENTER, tl!("Find a tool or command"), font, c.text.faint, end - left - t.space.gap.item);
    if out.picked.is_some() {
        fire(ui.ctx(), "view.palette", FireSource::Pointer);
    }
}
