//! The start page: a greeting, one place to open or drop a file, the six things people come for, and the files opened
//! before as cards with a picture of their first page. Tools and folders someone pinned stand there too. It knows only
//! the files opened here, never another app's list.

use std::cell::RefCell;

use craft::behavior::IconId;
use craft::theme::TypeRole;
use craft::theme::variant::Variant;
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Gap, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::fonts::FontRef;
use craft::ui::layout_components::Stack;
use craft::ui::primitives::DocRun;
use craft::ui::runtime::env::Env;
use craft::ui::sections::{HeaderStrength, Section};
use craft::ui::shell::{PinnedFolder, RecentSort, StartAction, StartScreen};
use craft::ui::style::DataColor;
use egui::{Align, Align2, Color32, Layout, Pos2, Rect, Sense, Ui, UiBuilder, Vec2, pos2, vec2};
use pdfcraft_engine::catalog::{self, ToolGroup};

use crate::PdfCraftApp;
use crate::kit::{Board, Brush, Spot, Weight, ink, mix};

mod first_pages;
pub mod folders_ui;
mod recent;

/// Something people open a PDF app for.
struct Intent {
    icon: &'static str,
    title: &'static str,
    does: &'static str,
    /// It asks for a file first when none is open.
    command: &'static str,
}

const INTENTS: [Intent; 6] = [
    Intent { icon: "text-cursor-input", title: "Fix text", does: "Change words in their own font", command: "edit.edit_text" },
    Intent { icon: "files", title: "Combine files", does: "Make one PDF out of several", command: "page.combine" },
    Intent { icon: "signature", title: "Sign", does: "Type, draw or add your signature", command: "sign.fill.signature" },
    Intent { icon: "file-down", title: "Compress", does: "Make a file smaller to send", command: "optimize.reduce" },
    Intent { icon: "shield-check", title: "Protect", does: "Ask for a password to open it", command: "protect.password" },
    Intent { icon: "image", title: "Turn into pictures", does: "Save every page as an image", command: "export.image" },
];

/// The widths of the page from which all six stand in one row, and three.
const SIX_FROM: f32 = 800.0;
const THREE_FROM: f32 = 440.0;

/// What was asked for on the page; it runs once the page has been shown.
enum Asked {
    Open,
    Run(&'static str),
    Select(&'static str),
    Unpin(&'static str),
    PinTools,
    Recent(recent::Did),
    Folder(StartAction),
}

/// Shows the start page: one column in the middle of the window, which scrolls as a whole.
pub fn show(app: &mut PdfCraftApp, ui: &mut Ui) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        app.refresh_pinned(ui.input(|i| i.time));
        app.schedule_pinned_rescan(ui.ctx());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let folders = app.pinned_folders(&Env::of(ui));
    #[cfg(target_arch = "wasm32")]
    let folders: Vec<PinnedFolder> = Vec::new();
    let tools: Vec<&'static ToolGroup> = app.pinned_tools.iter().filter_map(|id| catalog::group(id)).collect();
    let recent = app.recent.get(..app.recent_limit).unwrap_or(&app.recent);
    let asked = RefCell::new(Vec::new());
    let page = Env::of(ui).tokens.size.page;
    let window = ui.max_rect().height();
    // With little on it the page stands a little above the middle of a tall window, not at its top.
    let spare = if recent.is_empty() && folders.is_empty() && tools.is_empty() { ((window - 660.0) * 0.36).max(0.0) } else { 0.0 };
    let margin = if window < 660.0 { page.margin * 0.5 } else { page.margin };

    Stack::new().fill().scroll(Scroll::vertical()).show(ui, |ui, _| {
        let room = ui.available_rect_before_wrap();
        let width = (room.width() - page.margin * 2.0).min(page.column);
        let top = room.top() + margin + spare;
        let column = Rect::from_min_size(pos2((room.center().x - width / 2.0).round(), top), vec2(width, room.height()));
        let shown = ui.scope_builder(UiBuilder::new().max_rect(column), |ui| {
            Stack::new().gap(Gap::PageSection).fill_width().show(ui, |ui, _| {
                part(ui, "greeting", greeting);
                part(ui, "way-in", |ui| way_in(ui, (window * 0.25).clamp(156.0, 212.0), &asked));
                part(ui, "intents", |ui| intents(ui, &asked));
                if !tools.is_empty() {
                    section(tl!("Pinned Tools")).show(ui, |ui, _| pinned_tools(ui, &tools, &asked));
                }
                if app.recent_limit > 0 {
                    section(tl!("Recent")).show(ui, |ui, _| {
                        if recent.is_empty() {
                            let words = tl!("Files you open in PDFount appear here. Drop a PDF anywhere to open it.");
                            let _ = Text::new(words).shade(Shade::Muted).show(ui);
                        } else {
                            asked.borrow_mut().extend(recent::cards(ui, recent).map(Asked::Recent));
                        }
                    });
                }
                if !folders.is_empty() {
                    part(ui, "folders", |ui| pinned_folders(ui, &folders, &asked));
                }
                part(ui, "promise", |ui| promise(ui, &asked));
            });
        });
        ui.expand_to_include_y(shown.response.rect.bottom() + margin);
    });
    for ask in asked.into_inner() {
        act(app, ui.ctx(), ask);
    }
}

/// One part of the column, a gap from the others.
fn part(ui: &mut Ui, key: &'static str, mut body: impl FnMut(&mut Ui)) {
    Stack::new().id_salt(key).fill_width().show(ui, |ui, _| body(ui));
}

fn act(app: &mut PdfCraftApp, ctx: &egui::Context, asked: Asked) {
    match asked {
        Asked::Open => app.open_dialog(),
        Asked::Run(command) => app.run_command(ctx, command),
        Asked::Select(id) => app.select_tool(ctx, id),
        Asked::Unpin(id) => app.unpin_tool(id),
        Asked::PinTools => app.open_pin_tools(),
        Asked::Recent(recent::Did::Open(path)) => app.open_recent(&path),
        Asked::Recent(recent::Did::Remove(path)) => app.recent.retain(|r| r.path != path),
        #[cfg(not(target_arch = "wasm32"))]
        Asked::Recent(recent::Did::Reveal(path)) => crate::menus::tab_context::reveal_on_jobs(app, path.into()),
        Asked::Recent(recent::Did::Clear) => {
            app.execute(ctx, "file.clear_recent");
        }
        Asked::Folder(StartAction::OpenPinnedFile(path)) => app.open_recent(&path.to_string_lossy()),
        #[cfg(not(target_arch = "wasm32"))]
        Asked::Folder(StartAction::OpenPinned(path)) => crate::menus::tab_context::reveal_on_jobs(app, path),
        Asked::Folder(StartAction::PinFolder) => app.pin_folder_dialog(),
        Asked::Folder(StartAction::UnpinFolder(path)) => app.unpin_folder(&path.to_string_lossy()),
        Asked::Folder(StartAction::FoldPinned(path)) => app.pinned.toggle_collapsed(&path.to_string_lossy()),
        Asked::Folder(StartAction::ExpandPinned(path)) => app.pinned.toggle_expanded(&path.to_string_lossy()),
        Asked::Folder(_) => {}
    }
}
/// A part of the page under a heading.
fn section(title: &str) -> Section<'static> {
    Section::fixed(title.to_owned()).strength(HeaderStrength::Heading).quiet_header().header_gap(Gap::PageHeading)
}

fn greeting(ui: &mut Ui) {
    let t = Env::of(ui).tokens.clone();
    let (size, color) = (t.typography.display.size, DataColor::new(ink(t.color.text.normal)));
    let words = DocRun::new(tl!("Welcome to PDFount"), FontRef::named(crate::fonts::DISPLAY), size, color);
    let _ = Text::spans(&[words]).show(ui);
    let about = tl!("Edit PDFs in their own fonts. Private, and on your computer only.");
    let _ = Text::new(about).role(TypeRole::BodyLarge).shade(Shade::Muted).show(ui);
}

/// The large place to open a file at. All of it is one button; files dropped anywhere in the window open too.
fn way_in(ui: &mut Ui, height: f32, asked: &RefCell<Vec<Asked>>) {
    let brush = Brush::new(ui);
    let t = brush.tokens().clone();
    let c = &t.color;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let name = tl!("Open a PDF");
    let hint = tl!("or choose one from this computer. Several at once are fine too.");
    let spots = [Spot::new(Rect::from_min_size(Pos2::ZERO, rect.size()), name).description(hint)];
    let out = Board::new(tl!("Open"), rect.size(), &spots).show_at(ui, rect);
    let lit = out.lit[0];
    let radius = t.shape.radius.window;
    brush.fill(rect, radius, mix(c.surface.panel, c.surface.raised, lit.hover));
    brush.dashes(rect, radius, t.stroke.thick * 0.75, mix(c.line.button_edge, c.accent.indicator, lit.hover));
    if lit.focused {
        brush.ring(rect, radius);
    }

    let pad = t.space.pad.roomy * 1.5;
    let (title, line, button) = (t.typography.page_title.line_height, t.typography.body.line_height, t.size.page.action);
    let (near, far) = (t.space.gap.tight, t.space.gap.section);
    let mut at = pos2(rect.left() + pad, rect.center().y - (title + near + line + far + button) / 2.0);
    let room = rect.width() - pad * 2.0;
    brush.text(at, Align2::LEFT_TOP, tl!("Drop a PDF here"), brush.heading(t.typography.page_title.size), c.text.normal, room);
    at.y += title + near;
    brush.text(at, Align2::LEFT_TOP, hint, brush.font(TypeRole::Body, Weight::Regular), c.text.muted, room);
    at.y += line + far;

    let font = brush.font(TypeRole::Body, Weight::Medium);
    let (icon, gap, side) = (t.size.icon.md, t.space.gap.item, t.space.pad.regular * 1.3);
    let face = Rect::from_min_size(at, vec2(side * 2.0 + icon + gap + brush.width(name, font.clone()), button));
    let shade = if lit.pressed { mix(c.surface.primary, c.text.normal, 0.16) } else { mix(c.surface.primary, c.text.normal, lit.hover * 0.08) };
    brush.fill(face, t.shape.radius.button, shade);
    let glyph = Rect::from_center_size(pos2(face.left() + side + icon / 2.0, face.center().y), Vec2::splat(icon));
    brush.icon(glyph, "folder_open", c.text.on_primary);
    brush.text(pos2(glyph.right() + gap, face.center().y), Align2::LEFT_CENTER, name, font, c.text.on_primary, room);
    if let Some(keys) = crate::commands::chord_label(ui.ctx(), "file.open") {
        let width = brush.width(&keys, brush.font(TypeRole::Caption, Weight::Medium)) + gap * 1.5;
        brush.key(pos2(face.right() + gap * 1.5 + width, face.center().y), &keys);
    }
    specimen(&brush, rect, face.right() + gap * 14.0);

    if out.picked.is_some() {
        asked.borrow_mut().push(Asked::Open);
    }
}

/// Two letters of large type in the frame of a paragraph that is open, and the caret after them: what the app is for.
/// Left out where they would come closer than `clear` to the words beside them.
fn specimen(brush: &Brush, area: Rect, clear: f32) {
    let t = brush.tokens();
    let c = &t.color;
    let letters = brush.line("Aa", brush.display(area.height() * 0.62), ink(c.accent.soft), f32::INFINITY);
    let marks = letters.mesh_bounds;
    let pad = t.space.pad.regular;
    let frame = Rect::from_center_size(Pos2::ZERO, marks.size() + vec2(pad * 3.0, pad * 2.0));
    let frame = frame.translate(vec2(area.right() - t.space.pad.roomy * 1.5 - frame.width() / 2.0, area.center().y));
    if frame.left() < clear {
        return;
    }
    brush.edge(frame, t.space.gap.tight, t.stroke.thin, c.accent.border);
    let at = pos2(frame.left() + pad - marks.left(), frame.center().y - marks.center().y);
    brush.painter.galley(at, letters, Color32::PLACEHOLDER);
    let caret = Rect::from_center_size(pos2(frame.right() - pad * 0.9, frame.center().y), vec2(t.stroke.thick * 1.5, marks.height() * 1.12));
    brush.fill(caret, caret.width() / 2.0, c.overlay.caret);
}

/// How many tiles stand in a row on a page `width` wide.
fn columns(width: f32) -> usize {
    [(SIX_FROM, 6), (THREE_FROM, 3)].into_iter().find(|(from, _)| width >= *from).map_or(2, |(_, columns)| columns)
}

/// The six things people come for.
fn intents(ui: &mut Ui, asked: &RefCell<Vec<Asked>>) {
    let brush = Brush::new(ui);
    let t = brush.tokens().clone();
    let c = &t.color;
    let width = ui.available_width();
    let columns = columns(width);
    let (pad, gap, square) = (t.space.pad.regular, t.space.gap.item * 1.5, t.size.control.md + t.space.gap.tight);
    let (title, line) = (t.typography.title.line_height, t.typography.caption.line_height);
    let tile = vec2((width - gap * (columns - 1) as f32) / columns as f32, pad * 2.0 + square + gap + title + t.space.gap.tight + line * 2.0);
    let rows = INTENTS.len().div_ceil(columns);
    let size = vec2(width, tile.y * rows as f32 + gap * (rows - 1) as f32);
    let spots: Vec<Spot> = INTENTS
        .iter()
        .enumerate()
        .map(|(at, intent)| {
            let place = pos2((at % columns) as f32 * (tile.x + gap), (at / columns) as f32 * (tile.y + gap));
            Spot::new(Rect::from_min_size(place, tile), tl!(intent.title)).description(tl!(intent.does))
        })
        .collect();
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let out = Board::new(tl!("What would you like to do?"), size, &spots).show_at(ui, rect);
    let radius = t.shape.radius.panel;
    // The titles are all one size: the smaller one where the longest does not fit its tile.
    let heading = brush.heading(t.typography.title.size);
    let longest = INTENTS.iter().map(|intent| brush.width(tl!(intent.title), heading.clone())).fold(0.0, f32::max);
    let heading = if longest > tile.x - pad * 2.0 { brush.heading(t.typography.label.size) } else { heading };
    for ((intent, spot), lit) in INTENTS.iter().zip(&spots).zip(&out.lit) {
        let face = spot.rect.translate(rect.min.to_vec2());
        brush.shadow(face, radius, lit.hover * 2.0);
        brush.fill(
            face,
            radius,
            if lit.pressed { mix(c.surface.panel, c.state.pressed, 1.0) } else { mix(c.surface.panel, c.surface.raised, lit.hover) },
        );
        brush.edge(face, radius, 1.0, mix(c.line.border, c.line.button_edge, lit.hover));
        if lit.focused {
            brush.ring(face, radius);
        }
        let inner = face.shrink(pad);
        let badge = Rect::from_min_size(inner.min, Vec2::splat(square));
        brush.fill(badge, t.shape.radius.button, c.accent.soft);
        brush.icon(Rect::from_center_size(badge.center(), Vec2::splat(t.size.icon.md)), intent.icon, c.accent.on_soft);
        let at = pos2(inner.left(), badge.bottom() + gap);
        brush.text(at, Align2::LEFT_TOP, tl!(intent.title), heading.clone(), c.text.normal, inner.width());
        let does = brush.lines(tl!(intent.does), brush.font(TypeRole::Caption, Weight::Regular), ink(c.text.muted), inner.width(), 2);
        brush.painter.galley(pos2(at.x, at.y + title + t.space.gap.tight), does, Color32::PLACEHOLDER);
    }
    if let Some(intent) = out.picked.and_then(|at| INTENTS.get(at)) {
        asked.borrow_mut().push(Asked::Run(intent.command));
    }
}

/// The tools someone pinned, in the columns of the tiles above them. Over each shows the button that takes it off.
fn pinned_tools(ui: &mut Ui, groups: &[&'static ToolGroup], asked: &RefCell<Vec<Asked>>) {
    let brush = Brush::new(ui);
    let t = brush.tokens().clone();
    let c = &t.color;
    let (width, gap, pad) = (ui.available_width(), t.space.gap.item * 1.5, t.space.pad.regular);
    let columns = columns(width);
    let tile = vec2((width - gap * (columns - 1) as f32) / columns as f32, t.size.control.md + pad);
    let rows = groups.len().div_ceil(columns);
    let place = |at: usize| Rect::from_min_size(pos2((at % columns) as f32 * (tile.x + gap), (at / columns) as f32 * (tile.y + gap)), tile);
    let side = t.size.control.sm;
    let spots: Vec<Spot> = groups.iter().enumerate().map(|(at, group)| Spot::new(place(at), tl!(group.label))).collect();
    let corner = |at: usize| Rect::from_center_size(pos2(place(at).right() - pad * 0.6 - side / 2.0, place(at).center().y), Vec2::splat(side));
    let corners: Vec<Spot> = (0..groups.len()).map(|at| Spot::new(corner(at), tl!("Unpin from Home")).tip(tl!("Unpin from Home"))).collect();

    let (rect, _) = ui.allocate_exact_size(vec2(width, tile.y * rows as f32 + gap * rows.saturating_sub(1) as f32), Sense::hover());
    let out = Board::new(tl!("Pinned Tools"), rect.size(), &spots).list().show_at(ui, rect);
    let off = Board::new(tl!("Unpin from Home"), rect.size(), &corners).show_at(ui, rect);
    let radius = t.shape.radius.button;
    for (((group, spot), corner), (lit, remove)) in groups.iter().zip(&spots).zip(&corners).zip(out.lit.iter().zip(&off.lit)) {
        let face = spot.rect.translate(rect.min.to_vec2());
        let over = lit.hover.max(remove.hover);
        brush.fill(face, radius, if lit.pressed { mix(c.surface.panel, c.state.pressed, 1.0) } else { mix(c.surface.panel, c.surface.raised, over) });
        brush.edge(face, radius, t.stroke.thin, mix(c.line.border, c.line.button_edge, over));
        if lit.focused {
            brush.ring(face, radius);
        }
        let icon = Rect::from_center_size(pos2(face.left() + pad + t.size.icon.md / 2.0, face.center().y), Vec2::splat(t.size.icon.md));
        brush.icon(icon, group.icon, c.accent.text);
        let left = icon.right() + t.space.gap.item;
        let font = brush.font(TypeRole::Label, Weight::Medium);
        brush.text(pos2(left, face.center().y), Align2::LEFT_CENTER, tl!(group.label), font, c.text.normal, face.right() - pad - left);
        recent::way_off(&brush, corner.rect.translate(rect.min.to_vec2()), over, *remove);
    }
    let group = |at: Option<usize>| at.and_then(|at| groups.get(at)).map(|group| group.id);
    let ask = group(off.picked).map(Asked::Unpin).or_else(|| group(out.picked).map(Asked::Select));
    asked.borrow_mut().extend(ask);
}
/// The folders someone pinned, with their newest files. The framework lists them on a page of their own, so it gets the
/// room that page takes.
fn pinned_folders(ui: &mut Ui, folders: &[PinnedFolder], asked: &RefCell<Vec<Asked>>) {
    let t = Env::of(ui).tokens.clone();
    let rows: usize = folders.iter().map(folder_rows).sum();
    let row = t.typography.label.line_height + t.typography.caption.line_height + t.space.gap.item;
    let height = rows as f32 * row + t.size.control.md + t.space.gap.section * 2.0 + t.space.pad.regular * 2.0;
    let pad = t.space.pad.regular;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    // The page's own padding goes outwards, so that its heading stands in line with the others.
    let mut inside = ui.new_child(UiBuilder::new().id_salt("folders").max_rect(rect.expand2(vec2(pad, 0.0)).translate(vec2(0.0, -pad))));
    let (mut view, mut sort) = (craft::ui::shell::RecentView::List, RecentSort::Opened);
    let shown = StartScreen::new(Bind::bound(&mut view), Bind::bound(&mut sort), &[])
        .max_recent(0)
        .offers_new(false)
        .offers_open(false)
        .heading_sections()
        .pinned_title(tl!("Folders").to_owned())
        .pinned(folders)
        .show(&mut inside);
    asked.borrow_mut().extend(shown.actions.into_iter().map(Asked::Folder));
}

/// The rows a pinned folder takes: itself, the files it shows and the row that shows more of them.
fn folder_rows(folder: &PinnedFolder) -> usize {
    use craft::ui::shell::{FolderListing, PINNED_FILES_SHOWN};
    let files = match &folder.listing {
        Some(FolderListing::Listed { files, .. }) if !folder.folded => files.len(),
        _ => 0,
    };
    let shown = if folder.expanded { files } else { files.min(PINNED_FILES_SHOWN) };
    1 + shown + usize::from(files > PINNED_FILES_SHOWN)
}

/// The foot of the page: what happens to the files, and the ways to put more on the page.
fn promise(ui: &mut Ui, asked: &RefCell<Vec<Asked>>) {
    let t = Env::of(ui).tokens.clone();
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), t.size.control.md), Sense::hover());
    let brush = Brush::new(ui);
    let icon = Rect::from_center_size(pos2(line.left() + t.size.icon.sm / 2.0, line.center().y), Vec2::splat(t.size.icon.sm));
    brush.icon(icon, "shield-check", t.color.accent.text);
    let words = line.with_min_x(icon.right() + t.space.gap.inline);
    let mut left = ui.new_child(UiBuilder::new().id_salt("promise").max_rect(words).layout(Layout::left_to_right(Align::Center)));
    let _ = Text::new(tl!("PDFount works offline. No account, no telemetry, no uploads.")).role(TypeRole::Label).shade(Shade::Muted).show(&mut left);
    let mut right = ui.new_child(UiBuilder::new().id_salt("pins").max_rect(line).layout(Layout::right_to_left(Align::Center)));
    #[cfg(not(target_arch = "wasm32"))]
    {
        let hint = tl!("Lists the newest PDFs of a folder here, such as where your scanner saves them.");
        let pin = Button::command("file.pin_folder").label(tl!("Pin a folder…")).tooltip(hint).icon(IconId::new("folder-plus"));
        pin.variant(Variant::GHOST).show(&mut right);
    }
    let pin = Button::new(tl!("Pin a tool…")).id_salt("pin-a-tool").variant(Variant::GHOST).icon(IconId::new("pin"));
    if pin.show(&mut right).clicks > 0 {
        asked.borrow_mut().push(Asked::PinTools);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tile whose command is not there, or not a tool, would only say that it is not available.
    #[test]
    fn every_tile_runs_a_tool_that_asks_for_its_file() {
        let tools: Vec<&str> = catalog::TOOL_GROUPS.iter().flat_map(|g| g.sections).flat_map(|s| s.items).map(|item| item.command).collect();
        for intent in &INTENTS {
            assert!(pdfcraft_engine::commands::command(intent.command).is_some(), "{}", intent.title);
            assert!(tools.contains(&intent.command), "{}", intent.title);
        }
    }

    #[test]
    fn a_pinned_tool_appears_once() {
        use egui_kittest::kittest::Queryable;
        let label = catalog::group("edit").map_or("", |g| g.label);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1500.0, 1200.0)).build_eframe(|cc| {
            crate::PdfCraftApp::install_runtime(&cc.egui_ctx);
            let info = craft::host::AppInfo { id: "pdfcraft", name: "PDFount", version: "0" };
            let jobs = std::sync::Arc::new(craft::host::ManualJobs::new());
            let host = craft::host::Host::builder(info).jobs(jobs).build();
            let mut app = PdfCraftApp::for_unit_tests_on(std::sync::Arc::new(host));
            app.set_option(&egui::Context::default(), "language", "en").ok();
            app.pinned_tools = vec!["edit".into()];
            app
        });
        h.run_steps(4);
        let grid = h.get_by_role_and_label(egui::accesskit::Role::ListBox, tl!("Pinned Tools"));
        assert_eq!(grid.query_all_by_role_and_label(egui::accesskit::Role::ListItem, tl!(label)).count(), 1, "one tile for the tool");
    }

    /// The room kept for the folders is counted from the rows they show.
    #[test]
    fn a_folder_takes_a_row_for_itself_its_files_and_more() {
        use craft::ui::shell::{FolderListing, PinnedFile};
        let with = |count: usize| {
            let files = (0..count).map(|n| PinnedFile::new(format!("/scans/{n}.pdf"), format!("{n}.pdf"))).collect();
            PinnedFolder::new("/scans", "scans").listing(FolderListing::Listed { files, total: count })
        };
        assert_eq!(folder_rows(&PinnedFolder::new("/scans", "scans")), 1);
        assert_eq!(folder_rows(&with(3)), 4);
        assert_eq!(folder_rows(&with(20)), 10);
        assert_eq!(folder_rows(&with(20).expanded(true)), 22);
        assert_eq!(folder_rows(&with(3).folded(true)), 1);
    }
}
