//! The stage under the deck, one calm canvas: the page strip or the side panel, the document, and the inspector.

use craft::behavior::{DockSide, MotionKind};
use craft::ui::runtime::env::Env;
use egui::{Rect, Ui, pos2, vec2};

use super::{inspector, strip, view_island};
use crate::kit::{glide, region, time};
use crate::panels::side_panels::{self, PanelId};
use crate::{PdfCraftApp, RightPanel};

/// The width the document keeps before a panel beside it gives way.
const DOCUMENT_LEAST: f32 = 340.0;
/// The widths a panel may be given.
const NARROWEST: f32 = 232.0;
const WIDEST: f32 = 440.0;

/// Draws the stage in the room `ui` has.
pub(super) fn show(app: &mut PdfCraftApp, ui: &mut Ui) {
    let room = ui.max_rect();
    let bare = app.full_screen_document() || app.hidden_interface().window_ui;
    let mut free = room;
    if !bare {
        let margin = Env::of(ui).tokens.space.gap.item + Env::of(ui).tokens.space.gap.tight;
        let band = Rect::from_min_max(pos2(room.left() + margin, room.top()), pos2(room.right() - margin, room.bottom() - margin));
        free = beside(app, ui, band, room);
    }
    let _ = region(ui, "document", tl!("Document"), free, |ui, _| {
        ui.shrink_clip_rect(free);
        side_panels::document_view(app, ui, free);
    });
    strip::grips(ui);
    if !bare && !app.all_tools_full && !app.ocr_verify.open {
        view_island::show(app, ui);
        crate::hotbar::options(app, ui);
    }
}

/// Draws what stands beside the document in `band` and returns the room it leaves of `room`.
fn beside(app: &mut PdfCraftApp, ui: &mut Ui, band: Rect, room: Rect) -> Rect {
    let mut free = room;
    let covered = app.all_tools_full || app.ocr_verify.open;
    // The page grid is all the pages already: the strip, or the panel of small pages, would only show them twice.
    let grid = app.active.and_then(|at| app.views.get(at)).is_some_and(|view| view.organize);
    let open = app.right().filter(|panel| app.active.is_some() && !covered && !(grid && *panel == RightPanel::Pages));
    let strip = app.active.is_some() && !covered && !grid && open.is_none();
    let wanted = inspector::wanted(app).filter(|_| !covered);
    let kept = wanted.is_some() || !covered && inspector::edits(app);

    let given = |width: f32| width.clamp(NARROWEST, WIDEST);
    let mut side = open.map(|panel| given(side_panels::width(app, PanelId::from(panel))));
    let mut tools = kept.then(|| given(side_panels::width(app, PanelId::Tools)));
    // In a narrow window the panels share what the document can spare.
    let fixed = if strip { strip::WIDTH } else { 0.0 };
    let spare = band.width() - DOCUMENT_LEAST - fixed;
    let asked = side.unwrap_or(0.0) + tools.unwrap_or(0.0);
    if asked > spare {
        let share = (spare / asked.max(1.0)).max(0.0);
        for width in [&mut side, &mut tools].into_iter().flatten() {
            *width = (*width * share).max(NARROWEST * 0.5);
        }
    }

    let side_end = app.rail_side == DockSide::End;
    if let Some(width) = side.or(strip.then_some(strip::WIDTH)) {
        let rect = place(band, &mut free, side_end, width);
        match open {
            Some(panel) => {
                strip::panel(app, ui, rect, panel);
                if let Some(width) = strip::grip(ui, "side", rect, !side_end, side_panels::PANEL_WIDTH) {
                    side_panels::set_width(app, PanelId::from(panel), width.clamp(NARROWEST, WIDEST));
                }
            }
            None => strip::strip(app, ui, rect),
        }
    }
    // The inspector fades in from its edge; the room it needs is there already.
    let id = ui.scope_id().with("inspector-here");
    let here = glide(ui, id, f32::from(u8::from(wanted.is_some())), time::ARRIVE, MotionKind::Fade);
    if let Some(width) = tools {
        let end = side_panels::tools_on_right(app);
        let left = Rect::from_x_y_ranges(free.x_range().intersection(band.x_range()), band.y_range());
        let rect = place(left, &mut free, end, width);
        match wanted {
            Some(shows) => {
                let from = (1.0 - here) * Env::of(ui).tokens.space.gap.item;
                let shown = ui.scope(|ui| {
                    ui.multiply_opacity(here);
                    inspector::show(app, ui, rect.translate(vec2(if end { from } else { -from }, 0.0)), shows);
                });
                drop(shown);
                if let Some(width) = strip::grip(ui, "tools", rect, !end, side_panels::TOOLS_WIDTH) {
                    side_panels::set_width(app, PanelId::Tools, width.clamp(NARROWEST, WIDEST));
                }
            }
            None => inspector::hint(ui, rect),
        }
    }
    free
}

/// A place `width` wide at the end or the start of `band`, taken out of `free`.
fn place(band: Rect, free: &mut Rect, end: bool, width: f32) -> Rect {
    if end {
        let rect = Rect::from_min_max(pos2(band.right() - width, band.top()), band.max);
        free.max.x = rect.left();
        rect
    } else {
        let rect = Rect::from_min_max(band.min, pos2(band.left() + width, band.bottom()));
        free.min.x = rect.right();
        rect
    }
}
