//! The smallest window (#1913): at `MIN_WINDOW_SIZE` the menus, the command search, the modes and what goes out of the
//! app stay reachable and inside the window, instead of hiding under each other.

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_ui_egui::{MIN_WINDOW_SIZE, PdfCraftApp};

fn harness(size: egui::Vec2) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(size).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app
        }
    });
    h.run_steps(8);
    h
}

/// [`harness`] with a document open, whose deck shows the modes and their tools, and the one Menu a new install has.
fn with_document(size: egui::Vec2) -> Harness<'static, PdfCraftApp> {
    let mut h = harness(size);
    h.state_mut().full_menu_bar = false;
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "doc.pdf", None, fixture(3)).unwrap();
    h.run_steps(8);
    h
}

/// Whether the title bar has a button that closes the window. On a Mac the system draws its own.
const DRAWS_CLOSE: bool = !cfg!(target_os = "macos");

#[test]
fn the_all_tools_heading_aligns_with_its_list_on_home() {
    let h = harness(egui::vec2(1400.0, 900.0));
    let panel = h.get_by_role_and_label(Role::Group, "All tools").rect();
    let list = h.get_by_role_and_label(Role::List, "All tools").rect();
    let painted = h.output().shapes.iter().filter_map(|clipped| match &clipped.shape {
        egui::Shape::Text(text) if text.galley.text() == "All tools" => Some(egui::Rect::from_min_size(text.pos, text.galley.size())),
        _ => None,
    });
    let title = painted.filter(|rect| panel.contains_rect(*rect)).next().expect("the panel's painted heading");
    assert!(title.left() > panel.left(), "the heading touches the panel edge: {title:?}, {panel:?}");
    assert!((title.left() - list.left()).abs() <= 1.0, "the heading and list have different insets: {title:?}, {list:?}");
}

#[test]
fn the_command_search_and_document_buttons_follow_the_window_edge() {
    let mut h = with_document(egui::vec2(1200.0, 800.0));
    for width in [1200.0, 1560.0] {
        h.set_size(egui::vec2(width, 800.0));
        h.run_steps(4);
        let button = |label| h.get_by_role_and_label(Role::Button, label).rect();
        let (search, preferences) = (button("Find tools and commands"), button("Preferences…"));
        let end = if DRAWS_CLOSE { button("Close").left() } else { width };
        let (print, export, save) = (button("Print…"), button("Export"), button("Save"));
        assert!(search.right() <= preferences.left() && preferences.right() <= end, "the title bar's end at {width}");
        assert!(search.bottom() <= save.top(), "the deck covers the search: {search:?}, {save:?}");
        assert!(print.right() <= export.left() && export.right() <= save.left());
        assert!((0.0..print.width()).contains(&(width - save.right())), "Save stays at the end of the row at {width}: {save:?}");
    }
}

#[test]
fn at_the_minimum_width_the_menus_the_modes_and_search_stay_reachable() {
    use egui_kittest::kittest::NodeT;
    let mut h = with_document(egui::vec2(MIN_WINDOW_SIZE[0], MIN_WINDOW_SIZE[1]));
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(MIN_WINDOW_SIZE[0], MIN_WINDOW_SIZE[1]));
    for mode in ["Read", "Edit", "Comment", "Pages", "Forms", "Protect"] {
        crate::support::mode_tab(&h, mode).click();
        h.run_steps(4);
        assert_eq!(crate::support::mode_tab(&h, mode).accesskit_node().is_selected(), Some(true), "{mode} is reachable");
        let mut places = vec![("the menus", h.get_by_role(Role::MenuBar).rect())];
        places.extend(["Read", "Edit", "Comment", "Pages", "Forms", "Protect"].map(|mode| (mode, crate::support::mode_tab(&h, mode).rect())));
        let deck = h.get_by_role_and_label(Role::TabList, "Modes").rect().y_range();
        let on_the_deck = |label| h.query_all_by_role_and_label(Role::Button, label).map(|n| n.rect()).find(|rect| deck.contains(rect.center().y));
        for label in ["Undo", "Redo", "Changes", "More", "Print…", "Export", "Save"] {
            places.push((label, on_the_deck(label).unwrap_or_else(|| panic!("{label} is on the deck"))));
        }
        let close = DRAWS_CLOSE.then_some("Close");
        for label in ["Home", "Open", "Find tools and commands", "Keyboard shortcuts", "Preferences…"].into_iter().chain(close) {
            places.push((label, h.get_by_role_and_label(Role::Group, "Title Bar").get_by_role_and_label(Role::Button, label).rect()));
        }
        for (at, (name, rect)) in places.iter().enumerate() {
            assert!(window.contains_rect(*rect) && rect.width() >= 24.0, "{name} is inside the window in {mode}: {rect:?}");
            for (other, beside) in &places[at + 1..] {
                let over = rect.intersect(*beside);
                assert!(over.width() <= 1.0 || over.height() <= 1.0, "{name} {rect:?} and {other} {beside:?} overlap in {mode}");
            }
        }
    }
}

fn fixture(n: usize) -> Vec<u8> {
    let mut objs: Vec<String> = vec!["<< /Type /Catalog /Pages 2 0 R >>".into()];
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} /MediaBox [0 0 200 300] >>", kids.join(" ")));
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    for i in 0..n {
        objs.push(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>", 5 + 2 * i));
        let body = format!("BT /F1 24 Tf 20 150 Td (Page {}) Tj ET", i + 1);
        objs.push(format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len()));
    }
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

fn protected(user: &str, owner: &str, permissions: i32) -> Vec<u8> {
    protected_with(pdfcraft_cos::Algorithm::Aes256, user, owner, permissions)
}

fn protected_with(algorithm: pdfcraft_cos::Algorithm, user: &str, owner: &str, permissions: i32) -> Vec<u8> {
    let mut doc = pdfcraft_cos::Document::open(std::sync::Arc::new(fixture(2))).unwrap();
    doc.set_encryption(&pdfcraft_cos::NewEncryption {
        algorithm,
        user_password: user,
        owner_password: owner,
        permissions,
        encrypt_metadata: true,
        seed: [4; 32],
    })
    .unwrap();
    pdfcraft_cos::write_full(&doc, &Default::default()).unwrap()
}

#[test]
fn word_count_refusal_hides_options_when_copying_is_forbidden() {
    let mut h = harness(egui::vec2(1200.0, 900.0));
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "locked.pdf", None, protected("", "owner", 0b0100)).unwrap();
    h.state_mut().run_command(&ctx, "file.word_count");
    h.run_steps(4);
    assert!(h.query_by_label("Current page only").is_none(), "options are unavailable when copying is forbidden");
    assert!(h.query_by_label_contains("security settings don't allow copying").is_some(), "the refusal explains why");
}

/// A narrow window: the stacked notice bar keeps both buttons inside the window and apart.
#[test]
fn the_stacked_notice_keeps_its_buttons_in_view() {
    fn message_rect(shape: &egui::Shape) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().find_map(message_rect),
            egui::Shape::Text(text) if text.galley.text().starts_with("This document is secured") => {
                Some(egui::Rect::from_min_size(text.pos, text.galley.size()))
            }
            _ => None,
        }
    }
    let mut h = Harness::builder().with_size(egui::vec2(MIN_WINDOW_SIZE[0], MIN_WINDOW_SIZE[1])).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "locked.pdf", None, protected("", "owner", 0b0100)).unwrap();
            app
        }
    });
    h.run_steps(8);
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(MIN_WINDOW_SIZE[0], MIN_WINDOW_SIZE[1]));
    let msg = h.output().shapes.iter().find_map(|shape| message_rect(&shape.shape)).expect("the notice message is painted");
    let (unlock, settings) = (h.get_by_label("Unlock…").rect(), h.get_by_label("Security settings").rect());
    for (name, r) in [("unlock", unlock), ("settings", settings)] {
        assert!(window.contains_rect(r), "{name} stays inside the window: {r:?}");
        assert!(r.left() >= msg.left() - 30.0, "{name} is not cut off at the bar's left edge: {r:?} vs {msg:?}");
        assert!(r.top() >= msg.bottom() - 0.5 || r.bottom() <= msg.top() + 0.5, "{name} does not cover the message");
    }
    assert!(!unlock.intersects(settings), "the buttons do not overlap: {unlock:?} {settings:?}");
}

/// A document with the list of all tools and the bookmarks open, the two panels a window can have at once.
fn with_panels(size: egui::Vec2) -> Harness<'static, PdfCraftApp> {
    let mut h = with_document(size);
    h.state_mut().choose_right_panel(Some(pdfcraft_ui_egui::RightPanel::Bookmarks));
    h.run_steps(4);
    h
}

/// The rects of the tools panel, the pages and the side panel.
fn panel_rects(h: &Harness<'static, PdfCraftApp>) -> [egui::Rect; 3] {
    [(Role::Group, "All tools"), (Role::Canvas, "Pages"), (Role::Group, "Bookmarks")].map(|(role, label)| h.get_by_role_and_label(role, label).rect())
}

/// The least width a panel may be cut to in a small window.
const HARD_FLOOR: f32 = 48.0;

/// Open panels share a small window with the pages: no panel is drawn over another or over the pages, nothing leaves
/// the window, the pages keep a usable width and each panel keeps room to show something.
fn assert_pages_keep_their_room(h: &Harness<'static, PdfCraftApp>, window: f32) {
    let all = panel_rects(h);
    for (i, a) in all.iter().enumerate() {
        assert!(a.left() >= -1.0 && a.right() <= window + 1.0, "a panel leaves the {window} wide window: {a:?}");
        for b in &all[i + 1..] {
            let overlap = a.right().min(b.right()) - a.left().max(b.left());
            assert!(overlap <= 1.0, "two panels overlap by {overlap}: {a:?} {b:?} in {all:?}");
        }
    }
    let [tools, page, side] = all;
    assert!(page.width() >= (0.4 * window).min(320.0) - 1.0, "the pages are a sliver of the {window} wide window: {page:?}");
    for panel in [tools, side] {
        assert!(panel.width() >= HARD_FLOOR - 1.0, "a panel is crushed in the {window} wide window: {panel:?}");
    }
}

/// What the harness draws, kept for looking at (`PDFCRAFT_SHOTS=dir`).
fn save_render(h: &mut Harness<'static, PdfCraftApp>, name: &str) {
    if let Some(dir) = std::env::var_os("PDFCRAFT_SHOTS") {
        h.render().expect("the render").save(std::path::Path::new(&dir).join(name)).expect("the screenshot is saved");
    }
}

#[test]
fn open_panels_leave_the_pages_a_usable_width_in_a_small_window() {
    for width in [700.0, 560.0, MIN_WINDOW_SIZE[0]] {
        let mut h = with_panels(egui::vec2(width, 520.0));
        assert_pages_keep_their_room(&h, width);
        save_render(&mut h, &format!("panels_{width}.png"));
    }
}

/// In a narrow side panel the switcher shows the open panel, More and Close beside each other, and More holds the rest.
#[test]
fn a_narrow_side_panel_keeps_every_panel_reachable() {
    let mut h = with_panels(egui::vec2(MIN_WINDOW_SIZE[0], MIN_WINDOW_SIZE[1]));
    let side = h.get_by_role_and_label(Role::Group, "Bookmarks").rect();
    let names = ["Bookmarks", "More panels", "Close the side panel"];
    let [open, more, close] = names.map(|label| h.get_by_role_and_label(Role::Button, label).rect());
    assert!(side.contains_rect(open) && side.contains_rect(more) && side.contains_rect(close), "{open:?} {more:?} {close:?} in {side:?}");
    assert!(open.right() <= more.left() + 1.0 && more.right() <= close.left() + 1.0, "{open:?} {more:?} {close:?}");
    for panel in ["Layers", "Fields"] {
        h.get_by_label("More panels").click();
        h.run_steps(3);
        h.get_by_role_and_label(Role::MenuItemCheckBox, if panel == "Fields" { "Form fields" } else { panel }).click();
        h.run_steps(4);
        assert_eq!(format!("{:?}", crate::support::right(h.state())), format!("Some({panel})"));
    }
}

/// A width saved by an earlier version, or by hand, that no panel may take is brought to the nearest one that it may.
#[test]
fn a_saved_tools_width_is_kept_within_what_a_panel_may_take() {
    use craft::behavior::Axis;
    use craft::behavior::dock::{Column, DockEdge, Group, Layout, Node, SplitSize, Workspace};
    use pdfcraft_ui_egui::side_panels::PanelId;

    for (saved, shown) in [(53.0, 232.0), (300.0, 300.0), (900.0, 440.0)] {
        let mut h = with_document(egui::vec2(1400.0, 900.0));
        let tools = Column::new(vec![Group::new(vec![PanelId::Tools], 0)]).with_width(saved);
        let root = Node::split(Axis::X, SplitSize::Ratio(0.2), Node::dock(DockEdge::Start, vec![tools]), Node::tabs(vec![PanelId::Document], 0));
        let dock = serde_json::to_string(&Workspace::new(Layout::new(Some(root), Vec::new()))).expect("save the dock");
        h.state_mut().dock = std::sync::Arc::new(serde_json::from_str(&dock).expect("restore the dock"));
        h.run_steps(8);
        let tools = h.get_by_role_and_label(Role::Group, "All tools").rect();
        assert!((tools.width() - shown).abs() <= 1.0, "a saved width of {saved} shows as {shown}: {tools:?}");
    }
}

#[test]
fn shrinking_the_window_makes_the_panels_give_way_and_widening_it_gives_the_room_back() {
    let mut h = with_panels(egui::vec2(1400.0, 800.0));
    let wide = panel_rects(&h);
    h.set_size(egui::vec2(560.0, 520.0));
    h.run_steps(8);
    assert_pages_keep_their_room(&h, 560.0);
    let narrow = panel_rects(&h);
    assert!(narrow[0].width() < wide[0].width() && narrow[2].width() < wide[2].width(), "the panels give way: {wide:?} then {narrow:?}");
    h.set_size(egui::vec2(1400.0, 800.0));
    h.run_steps(8);
    assert_eq!(panel_rects(&h), wide, "the panels keep their widths once the room is back");
}
