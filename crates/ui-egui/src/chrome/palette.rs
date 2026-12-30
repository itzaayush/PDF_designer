//! The search for tools and commands, over the window.

use craft::keymap::CommandRef;
use craft::ui::contract::Bind;
use craft::ui::menu::{HelpEntry, SearchIndex, SearchWords, Synonyms};
use craft::ui::patterns::panels::CommandPalette;
use craft::ui::runtime::env::Env;
use pdfcraft_engine::catalog::{Availability, TOOL_GROUPS};

use crate::{Mode, PdfCraftApp};

/// Shows the palette while it is open.
pub(super) fn show(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    if !app.palette_open {
        return;
    }
    let ctx = ui.ctx().clone();
    let entries = entries(app, &ctx);
    let env = Env::of(ui);
    let view = env.view();
    let index = SearchIndex::new(&view, &entries, &Synonyms::of(&view.words::<SearchWords>()));
    CommandPalette::new(tl!("Find tools and commands"), &entries, &index, Bind::bound(&mut app.palette_open)).show(ui);
}

/// What the palette searches: the menus' commands, what the modes offer, each ready tool group, and the catalogue items
/// that are not commands of their own.
fn entries(app: &PdfCraftApp, ctx: &egui::Context) -> Vec<HelpEntry> {
    let mut entries = app.menu_bar(ctx).help_entries(crate::menus::shell_target(ctx), &crate::menus::layout_options());
    let mut listed = std::collections::HashSet::new();
    for mode in Mode::ALL {
        let tools = mode.tools().iter().flat_map(|tool| tool.commands().iter());
        for command in tools.chain(mode.more().iter().flat_map(|group| group.commands)) {
            if crate::menus::menu_path(command).is_none() && listed.insert(*command) {
                entries.push(HelpEntry::new(*command, crate::commands::control_label(command)).with_path([tl!(mode.word())]));
            }
        }
    }
    for group in TOOL_GROUPS {
        if group.availability == Availability::Ready {
            let select = CommandRef::with_params("tool.group", serde_json::json!({ "group": group.id }));
            entries.push(HelpEntry::new(select, tl!(group.label)).with_path([tl!("Tool")]));
        }
        for item in group.sections.iter().flat_map(|section| section.items) {
            if item.availability == Availability::Ready && pdfcraft_engine::commands::command(item.command).is_none() {
                entries.push(HelpEntry::new(item.command, tl!(item.label)).with_path([tl!(group.label)]));
            }
        }
    }
    entries
}
