//! The inspector: what is being edited, or the panel of the tool that has one. It is there only when there is something
//! to set.

use craft::behavior::IconId;
use craft::ui::buttons::IconButton;
use craft::ui::contract::{Props as _, Show as _};
use egui::{Align, Align2, Layout, Rect, Ui, UiBuilder, pos2, vec2};

use super::strip::close_button;
use crate::kit::{Brush, island};
use crate::panels::side_panels;
use crate::{LeftPanel, Mode, PdfCraftApp, QuickTool};

/// What the inspector shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shows {
    /// The text or picture being edited.
    Edit,
    /// The open panel: a tool's own, or the list of all tools.
    Tools,
}

/// What the inspector is to show now; `None` leaves its room to the document. In Edit it always stands there, so the
/// page keeps its place when a paragraph opens.
pub(super) fn wanted(app: &PdfCraftApp) -> Option<Shows> {
    let edits = app.active.is_some() && (app.mode == Mode::Edit || matches!(app.quick_tool, QuickTool::EditText | QuickTool::AddText));
    let grid = crate::organize_panel::showing(app);
    match app.left_open().then_some(app.left) {
        Some(LeftPanel::Tool("edit")) if app.active.is_some() && !grid => Some(Shows::Edit),
        // The page grid has its own bar: its panel shows only where it was asked for.
        Some(_) => Some(Shows::Tools),
        None if edits && !grid => Some(Shows::Edit),
        None => None,
    }
}

/// The inspector at `rect`.
pub(super) fn show(app: &mut PdfCraftApp, ui: &mut Ui, rect: Rect, shows: Shows) {
    let title = match shows {
        Shows::Edit => tl!("Text and pictures").to_string(),
        Shows::Tools => side_panels::tools_title(app),
    };
    let _ = island(ui, "inspector", &title, rect, |ui, _| {
        let t = Brush::new(ui).tokens().clone();
        let pad = t.space.pad.regular;
        let mut body = rect.shrink2(vec2(1.0, 1.0));
        if shows == Shows::Tools {
            let head = Rect::from_min_size(rect.min + vec2(pad, t.space.gap.item), vec2(rect.width() - pad - t.space.gap.item, t.size.control.md));
            header(app, ui, head, &title);
            body.min.y = head.bottom() + t.space.gap.item;
        }
        let foot = if shows == Shows::Tools && crate::panels::has_footer(app) { t.size.button + t.space.pad.regular * 2.0 } else { 0.0 };
        if foot > 0.0 {
            let at = Rect::from_min_max(pos2(rect.left() + pad, rect.bottom() - foot + pad), rect.max - vec2(pad, pad));
            let mut foot = ui.new_child(UiBuilder::new().id_salt("inspector-foot").max_rect(at));
            crate::panels::footer(app, &mut foot);
            body.max.y = at.top() - pad;
        }
        let mut child = ui.new_child(UiBuilder::new().id_salt("inspector-body").max_rect(body.shrink2(vec2(pad - 1.0, 0.0))));
        child.shrink_clip_rect(body);
        match shows {
            Shows::Edit => crate::panels::edit_inspector(app, &mut child),
            Shows::Tools => crate::panels::left_panel(app, &mut child),
        }
    });
}

/// The way back to the list of all tools, the panel's name and Close.
fn header(app: &mut PdfCraftApp, ui: &mut Ui, rect: Rect, title: &str) {
    let brush = Brush::new(ui);
    let t = brush.tokens().clone();
    let mut start = ui.new_child(UiBuilder::new().id_salt("inspector-start").max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    if app.left == LeftPanel::CalculationOrder {
        crate::calc_order_ui::header(&mut start);
    } else if app.left != LeftPanel::AllTools || crate::organize_panel::showing(app) {
        IconButton::command(IconId::new("chevron_left"), "tools.all").show(&mut start);
    }
    let taken = if start.min_rect().width() > 1.0 { start.min_rect().width() + t.space.gap.tight } else { 0.0 };
    let mut end = ui.new_child(UiBuilder::new().id_salt("inspector-end").max_rect(rect).layout(Layout::right_to_left(Align::Center)));
    end.spacing_mut().item_spacing.x = 0.0;
    if close_button(&mut end, tl!("Close the panel")) {
        app.set_left_open(false);
    }
    if app.left == LeftPanel::AllTools && !crate::organize_panel::showing(app) {
        IconButton::command(IconId::new("maximize_2"), "tools.expand").label(crate::commands::control_label("tools.expand")).show(&mut end);
    }
    let left = rect.left() + taken;
    let room = end.min_rect().left() - left - t.space.gap.tight;
    brush.text(pos2(left, rect.center().y), Align2::LEFT_CENTER, title, brush.heading(t.typography.title.size), t.color.text.normal, room);
}
