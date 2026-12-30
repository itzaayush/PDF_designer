//! Window composition: the title bar, the deck with the modes and their tools, and the stage with the document.

use craft::ui::contract::Bind;
use craft::ui::popover::DropVeil;
use craft::ui::runtime::env::{Env, WindowKey};
use craft::ui::shell::{AppShell, Slot};
use egui::Shape;

use crate::kit::{Painted, soften_bar, square_check};
use crate::{PdfCraftApp, side_panels};

mod deck;
pub(crate) mod doc_tabs;
mod inspector;
mod palette;
mod stage;
pub(crate) mod strip;
mod top_bar;
pub(crate) mod view_island;

/// Compose the window: the title bar, the deck and the stage.
///
/// The shell carries out every screen-mode change; the mode it ends the pass with goes back to the
/// app, which does the presentation work in one place.
pub(crate) fn shell(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    // Production's dialogs end with their buttons: no close x in the title row.
    craft::ui::dialog::set_close_button(ui.ctx(), false);
    let hidden = app.hidden_interface();
    // The start page has its own ways in: the deck is a document's.
    let deck = app.active.is_some() && !hidden.toolbar;
    let window = ui.max_rect();
    let painted = Painted::from_here(ui);
    let out = AppShell::new(WindowKey::main())
        .toast_alignment(egui::Align2::CENTER_BOTTOM)
        .screen_mode(Bind::given(app.screen_mode))
        // A presentation shows the page and nothing else, so no reveal brings the bars back.
        .allow_reveal(false)
        // macOS with a right-to-left system language puts the traffic lights at the right: the title bar mirrors
        // with them, Home beside the lights and the tabs reading from the right (production 4448ee940).
        .title_follows_lights(true)
        .title_bar(|_| None, |ui, _, app: &mut PdfCraftApp| top_bar::show(app, ui))
        .top(Slot::new("deck").visible(deck), |_| None, |ui, _, app: &mut PdfCraftApp| deck::show(app, ui))
        .body(|ui, _, app: &mut PdfCraftApp| window_body(app, ui))
        .show(ui, app);
    finish(ui, painted, window);
    // PLAN: assumed `set_screen_mode(&mut self, ScreenMode)` (pdf-shell-w8)
    app.set_screen_mode(out.screen_mode);
    app.changes.watch(&app.session, &app.views);
}

/// What the shell and its scroll bars have no setting for. A line is drawn under each bar, but the title bar, the deck
/// and the canvas are one surface here, so the lines go: whatever is as wide as the window and no more than a line high.
/// The scroll bars become soft thumbs.
fn finish(ui: &egui::Ui, painted: Painted, window: egui::Rect) {
    let tokens = Env::of(ui).tokens.clone();
    let across = |rect: egui::Rect| rect.width() >= window.width() - 1.0 && rect.height() <= 1.5 && rect.top() > window.top() + 1.0;
    painted.each(ui.ctx(), |shape| {
        soften_bar(shape, &tokens);
        square_check(shape, &tokens);
        let bounds = match shape {
            Shape::Rect(rect) => rect.rect,
            Shape::LineSegment { points, .. } => egui::Rect::from_two_pos(points[0], points[1]),
            _ => return,
        };
        if across(bounds) {
            *shape = Shape::Noop;
        }
    });
}

/// The stage, under the veil that shows files held over the window. Files dropped on the window open as
/// documents; the Combine files tab takes its own through its veil.
fn window_body(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let mut dropped = None;
    let pages = app.dock.layout().panel_state(&side_panels::PanelId::Pages) == craft::behavior::dock::PanelState::Front
        && !app.modal_open()
        && !app.palette_open
        && !app.full_screen_document()
        && !app.hidden_interface().window_ui
        && !app.all_tools_full;
    let positional = app.active_ids().is_some_and(|(index, id)| {
        app.session.get(id).is_some_and(|doc| {
            doc.allows_assembly() && app.views.get(index).is_some_and(|view| view.organize || (pages && doc.read_only_reason.is_none()))
        })
    });
    let veil = DropVeil::new(tl!("Drop to open the files"));
    // Pages thumbnails need a position too, before the window fallback can open the files.
    let veil = if positional { veil.positional() } else { veil };
    let _ = veil.show_with_files(ui, |ui, files| {
        if let Some(files) = files {
            dropped = Some(files.files.clone());
        }
        stage::show(app, ui);
    });
    palette::show(app, ui);
    if let Some(files) = dropped
        && !app.combine_showing()
    {
        // While the page grid shows, it takes files dropped anywhere in the window: one let go off the grid goes
        // in after the last page, as there is no gap under the pointer to say where.
        let grid = app.active_ids().filter(|(_, id)| app.session.get(*id).is_some_and(|doc| doc.allows_assembly())).map(|(index, _)| index);
        match grid.and_then(|index| app.views.get_mut(index)).filter(|view| view.organize) {
            Some(view) => view.dropped_files = Some((usize::MAX, files)),
            None => {
                let ctx = ui.ctx().clone();
                app.open_dropped(&ctx, files);
            }
        }
    }
}
