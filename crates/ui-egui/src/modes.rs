//! The six modes of the window and the tools each offers: a handful as buttons beside the mode switch, the rest
//! under More, by what they are for.

use crate::{LeftPanel, Mode, PdfCraftApp, QuickTool};

/// What a tool's button does.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Does {
    /// Runs a command.
    Runs(&'static str),
    /// Opens a menu of commands.
    Offers(&'static [&'static str]),
}

/// A tool beside the mode switch.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tool {
    /// The word on its button. A screen reader says the command's own, longer name.
    pub word: &'static str,
    pub icon: &'static str,
    pub does: Does,
}

/// Commands under More that belong together.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Group {
    pub title: &'static str,
    pub icon: &'static str,
    pub commands: &'static [&'static str],
}

const fn runs(word: &'static str, icon: &'static str, command: &'static str) -> Tool {
    Tool { word, icon, does: Does::Runs(command) }
}

const fn offers(word: &'static str, icon: &'static str, commands: &'static [&'static str]) -> Tool {
    Tool { word, icon, does: Does::Offers(commands) }
}

const fn group(title: &'static str, icon: &'static str, commands: &'static [&'static str]) -> Group {
    Group { title, icon, commands }
}

impl Tool {
    /// The commands behind the button.
    pub fn commands(&self) -> &[&'static str] {
        match &self.does {
            Does::Runs(command) => std::slice::from_ref(command),
            Does::Offers(commands) => commands,
        }
    }
}

const READ: &[Tool] = &[
    runs("Find", "search", "edit.find"),
    runs("Highlight", "highlighter", "comment.highlight"),
    runs("Note", "sticky-note", "comment.note"),
    runs("Snapshot", "camera", "edit.snapshot"),
    runs("Two pages", "columns-2", "view.layout.two_up"),
    runs("Full screen", "maximize", "view.full_screen"),
    runs("Compare", "git-compare", "doc.compare"),
];
const READ_MORE: &[Group] = &[
    group("Select and move", "mouse_pointer_2", &["view.select_tool", "view.hand_tool", "edit.column_select"]),
    group(
        "Look closer",
        "zoom_in",
        &["view.marquee_zoom", "view.fit_visible", "view.zoom.actual_size", "view.zoom.fit_width", "view.zoom.page_level", "view.rulers"],
    ),
    group("Search further", "file-search", &["edit.advanced_search", "file.word_count", "file.properties"]),
    group("Arrange the window", "columns-2", &["view.split", "view.read_mode", "view.full_screen_with_menu_bar", "view.toggle_interface"]),
];

const EDIT: &[Tool] = &[
    runs("Edit text", "text-cursor-input", "edit.edit_text"),
    runs("Add text", "type", "edit.text"),
    runs("Image", "image-plus", "edit.image"),
    runs("Link", "link", "edit.link"),
    runs("Find & replace", "replace", "edit.replace"),
    offers("Watermark", "stamp", &["edit.watermark", "edit.watermark.update", "edit.watermark.remove"]),
    offers("Header & footer", "heading", &["edit.header_footer", "edit.header_footer.update", "edit.header_footer.remove"]),
];
const EDIT_MORE: &[Group] = &[
    group("Background", "palette", &["edit.background", "edit.background.update", "edit.background.remove"]),
    group("Bates numbering", "hash", &["edit.bates", "edit.bates_files"]),
    group("Links and files", "paperclip", &["edit.links_from_urls", "edit.remove_links", "edit.attach"]),
    group(
        "Scanned pages",
        "scan-text",
        &["ocr.recognize", "ocr.correct", "ocr.enhance", "ocr.enhance_camera", "ocr.recognize_batch", "actions.optimize_scans"],
    ),
    group(
        "Accessibility",
        "accessibility",
        &[
            "a11y.check",
            "a11y.report",
            "a11y.autotag",
            "a11y.autotag_fields",
            "a11y.alt_text",
            "a11y.reading_options",
            "a11y.find_untagged",
            "a11y.tags",
        ],
    ),
    group("Print production", "printer", &["prepress.convert_colors", "prepress.marks", "prepress.marks.remove", "prepress.hairlines"]),
];

const COMMENT: &[Tool] = &[
    runs("Highlight", "highlighter", "comment.highlight"),
    runs("Underline", "text_underline", "comment.underline"),
    runs("Strike out", "text_strikethrough", "comment.strikeout"),
    runs("Note", "sticky-note", "comment.note"),
    runs("Text box", "type", "comment.freetext"),
    runs("Draw", "pencil", "comment.ink"),
    offers(
        "Shapes",
        "square",
        &[
            "comment.square",
            "comment.circle",
            "comment.line",
            "comment.arrow",
            "comment.polygon",
            "comment.polyline",
            "comment.cloud",
            "comment.callout",
        ],
    ),
    runs("Stamp", "stamp", "comment.stamp"),
];
const COMMENT_MORE: &[Group] = &[
    group("Mark up text", "spline", &["comment.squiggly", "comment.freehand_highlight", "comment.caret", "comment.replace"]),
    group("Drawings and files", "eraser", &["comment.eraser", "comment.attach"]),
    group(
        "Measure",
        "ruler",
        &["measure.distance", "measure.perimeter", "measure.area", "measure.scale", "measure.info", "measure.snap", "measure.export"],
    ),
    group(
        "All comments",
        "message-square-text",
        &[
            "comment.list",
            "comment.hide_all",
            "comment.summarize",
            "comment.import",
            "comment.export",
            "comment.copy",
            "comment.paste",
            "comment.flatten",
        ],
    ),
];

const PAGES: &[Tool] = &[
    runs("All pages", "layout_grid", "page.organize"),
    offers("Rotate", "rotate_cw", &["page.rotate", "page.rotate_ccw", "page.rotate_dialog"]),
    offers("Insert", "file-plus-2", &["page.insert", "page.insert_blank", "page.duplicate_before", "page.duplicate"]),
    runs("Delete", "trash-2", "page.delete"),
    runs("Extract", "file-output", "page.extract"),
    runs("Split", "scissors", "page.split"),
    runs("Crop", "crop", "page.crop"),
    runs("Combine", "files", "page.combine"),
];
const PAGES_MORE: &[Group] = &[
    group("Copy and paste", "copy", &["page.copy", "page.cut", "page.paste"]),
    group("Change pages", "replace", &["page.replace", "page.reverse", "page.scale", "page.boxes", "page.properties"]),
    group("Numbers and bookmarks", "bookmark-plus", &["page.number", "bookmark.add", "bookmark.from_structure", "bookmark.from_text_styles"]),
];

const FORMS: &[Tool] = &[
    runs("Text", "type", "sign.fill.text"),
    offers("Tick", "check", &["sign.fill.check", "sign.fill.cross", "sign.fill.dot", "sign.fill.line"]),
    runs("Date", "clock-3", "sign.fill.date"),
    runs("Sign", "signature", "sign.fill.signature"),
    runs("Initials", "pen-line", "sign.fill.initials"),
    runs("Build a form", "text-cursor-input", "form.prepare"),
];
const FORMS_MORE: &[Group] = &[
    group(
        "Saved signature",
        "signature",
        &["sign.fill.signature.change", "sign.fill.initials.change", "sign.fill.signature.remove", "sign.fill.initials.remove"],
    ),
    group(
        "Add a field",
        "square",
        &[
            "form.detect",
            "form.add.text",
            "form.add.text_table",
            "form.add.checkbox",
            "form.add.radio",
            "form.add.combo",
            "form.add.list",
            "form.add.button",
            "form.add.image",
            "form.add.date",
            "form.add.signature",
        ],
    ),
    group(
        "Fields",
        "list",
        &[
            "form.fields",
            "form.field.properties",
            "form.calculation_order",
            "form.tab_order.row",
            "form.tab_order.column",
            "form.tab_order.structure",
            "form.flatten",
        ],
    ),
    group("Form data", "file-spreadsheet", &["form.clear", "form.import_data", "form.export_data", "form.merge_data"]),
];

const PROTECT: &[Tool] = &[
    runs("Password", "lock", "protect.password"),
    runs("Redact", "rectangle", "redact.mark"),
    runs("Find & redact", "file-search", "redact.search"),
    runs("Clean", "eye_off", "protect.remove_hidden"),
    runs("Certificate", "badge-check", "sign.digital"),
    runs("Check signatures", "shield-check", "sign.validate"),
];
const PROTECT_MORE: &[Group] = &[
    group("Redaction", "rectangle", &["redact.pages", "redact.apply", "redact.clear", "redact.properties", "redact.sanitize"]),
    group("Security", "lock_open", &["protect.properties", "protect.unlock", "protect.remove"]),
    group("Certify", "signature", &["sign.certify", "sign.certify_invisible", "sign.panel"]),
    group("Several files", "list-checks", &["actions.wizard", "actions.distribution"]),
];

/// What the Export button offers: another kind of file, a smaller one or one to keep.
pub(crate) const EXPORT: &[Group] = &[
    group("To edit elsewhere", "file-text", &["export.docx", "export.pptx", "export.rtf", "export.html", "export.text"]),
    group("As pictures", "image", &["export.image", "export.all_images"]),
    group("As a PDF", "file-down", &["optimize.reduce", "optimize.advanced", "optimize.audit", "standards.pdfa", "file.save_as"]),
];

impl Mode {
    /// In the order of the switch.
    pub const ALL: [Mode; 6] = [Mode::Read, Mode::Edit, Mode::Comment, Mode::Pages, Mode::Forms, Mode::Protect];

    /// The name the settings and the control channel use.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Mode::Read => "read",
            Mode::Edit => "edit",
            Mode::Comment => "comment",
            Mode::Pages => "pages",
            Mode::Forms => "forms",
            Mode::Protect => "protect",
        }
    }

    /// The word on the switch.
    pub fn word(self) -> &'static str {
        match self {
            Mode::Read => "Read",
            Mode::Edit => "Edit",
            Mode::Comment => "Comment",
            Mode::Pages => "Pages",
            Mode::Forms => "Forms",
            Mode::Protect => "Protect",
        }
    }

    pub(crate) fn icon(self) -> &'static str {
        match self {
            Mode::Read => "book-open",
            Mode::Edit => "text-cursor-input",
            Mode::Comment => "message-square-text",
            Mode::Pages => "files",
            Mode::Forms => "pen-line",
            Mode::Protect => "shield-check",
        }
    }

    /// What it is for, in one line.
    pub(crate) fn purpose(self) -> &'static str {
        match self {
            Mode::Read => "Read, search and mark",
            Mode::Edit => "Change the text and pictures",
            Mode::Comment => "Highlight, write notes and draw",
            Mode::Pages => "Move, turn, add and remove pages",
            Mode::Forms => "Fill in, sign or build a form",
            Mode::Protect => "Lock, redact and sign with a certificate",
        }
    }

    /// The buttons beside the switch, the first ones first where there is little room.
    pub(crate) fn tools(self) -> &'static [Tool] {
        match self {
            Mode::Read => READ,
            Mode::Edit => EDIT,
            Mode::Comment => COMMENT,
            Mode::Pages => PAGES,
            Mode::Forms => FORMS,
            Mode::Protect => PROTECT,
        }
    }

    /// The rest, under More.
    pub(crate) fn more(self) -> &'static [Group] {
        match self {
            Mode::Read => READ_MORE,
            Mode::Edit => EDIT_MORE,
            Mode::Comment => COMMENT_MORE,
            Mode::Pages => PAGES_MORE,
            Mode::Forms => FORMS_MORE,
            Mode::Protect => PROTECT_MORE,
        }
    }

    /// Whether `command` is one of the mode's own.
    pub(crate) fn offers(self, command: &str) -> bool {
        self.tools().iter().any(|tool| tool.commands().contains(&command)) || self.more().iter().any(|group| group.commands.contains(&command))
    }

    /// The panel of the catalogue that goes with the mode, when its tools have one.
    pub(crate) fn panel(self) -> LeftPanel {
        match self {
            Mode::Read => LeftPanel::AllTools,
            Mode::Edit => LeftPanel::Tool("edit"),
            Mode::Comment => LeftPanel::Tool("comment"),
            Mode::Pages => LeftPanel::Tool("organize"),
            Mode::Forms => LeftPanel::Tool("fill_sign"),
            Mode::Protect => LeftPanel::Tool("protect"),
        }
    }

    /// The mode a tool group of the catalogue belongs to; `None` for one that serves them all.
    pub(crate) fn of_group(id: &str) -> Option<Mode> {
        Some(match id {
            "edit" => Mode::Edit,
            "comment" | "stamp" | "measure" => Mode::Comment,
            "organize" => Mode::Pages,
            "fill_sign" | "form" => Mode::Forms,
            "protect" | "redact" | "certificate" => Mode::Protect,
            _ => return None,
        })
    }

    /// The mode the tool in hand belongs to; `None` for one that every mode has.
    pub(crate) fn of_tool(tool: QuickTool) -> Option<Mode> {
        match tool {
            QuickTool::Select | QuickTool::Hand | QuickTool::MarqueeZoom | QuickTool::Snapshot | QuickTool::ColumnSelect => None,
            QuickTool::EditText | QuickTool::AddText | QuickTool::Link | QuickTool::EnhanceCamera => Some(Mode::Edit),
            QuickTool::Comment(_) | QuickTool::Measure(_) | QuickTool::Stamp(_) | QuickTool::CustomStamp(_) => Some(Mode::Comment),
            QuickTool::Crop => Some(Mode::Pages),
            QuickTool::Fill(_) | QuickTool::Field(_) => Some(Mode::Forms),
            QuickTool::Redact | QuickTool::SignArea { .. } => Some(Mode::Protect),
        }
    }
}

/// Whether the tool `command` picks up is the one in hand, or what it switches is on.
pub(crate) fn in_hand(app: &PdfCraftApp, command: &str) -> bool {
    let view = app.active.and_then(|index| app.views.get(index));
    match (command, app.quick_tool) {
        ("view.select_tool", QuickTool::Select) | ("view.hand_tool", QuickTool::Hand) => true,
        ("edit.edit_text", QuickTool::EditText) | ("edit.text", QuickTool::AddText) | ("edit.link", QuickTool::Link) => true,
        ("edit.snapshot", QuickTool::Snapshot) | ("edit.column_select", QuickTool::ColumnSelect) => true,
        ("view.marquee_zoom", QuickTool::MarqueeZoom) | ("ocr.enhance_camera", QuickTool::EnhanceCamera) => true,
        ("page.crop", QuickTool::Crop) | ("redact.mark", QuickTool::Redact) => true,
        ("comment.stamp", QuickTool::Stamp(_) | QuickTool::CustomStamp(_)) => true,
        ("sign.digital", QuickTool::SignArea { certify }) => !certify,
        ("sign.certify", QuickTool::SignArea { certify }) => certify,
        (_, QuickTool::Comment(tool)) if command == tool.command() => true,
        (_, QuickTool::Fill(tool)) if command == tool.command() => true,
        ("page.organize", _) => view.is_some_and(|view| view.organize),
        ("edit.find", _) => view.is_some_and(|view| view.find.is_some()),
        ("view.layout.two_up", _) => view.is_some_and(|view| view.view.display == craft::pages::PageDisplay::TwoUp),
        ("view.full_screen", _) => app.full_screen(),
        ("form.prepare", _) => app.is_preparing(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdfcraft_engine::catalog::{Availability, TOOL_GROUPS};
    use pdfcraft_engine::commands::command;

    fn offered() -> Vec<&'static str> {
        let modes = Mode::ALL.into_iter().flat_map(|mode| {
            let tools = mode.tools().iter().flat_map(|tool| tool.commands().iter().copied());
            tools.chain(mode.more().iter().flat_map(|group| group.commands.iter().copied()))
        });
        modes.chain(EXPORT.iter().flat_map(|group| group.commands.iter().copied())).collect()
    }

    #[test]
    fn a_mode_offers_only_commands_there_are() {
        for id in offered() {
            assert!(command(id).is_some(), "{id} is no command");
        }
    }

    /// Whatever the catalogue calls ready has a place in a mode, under Export, or in the File menu's Create.
    #[test]
    fn every_ready_tool_has_a_place() {
        let offered = offered();
        for group in TOOL_GROUPS {
            for item in group.sections.iter().flat_map(|section| section.items).filter(|item| item.availability == Availability::Ready) {
                for id in std::iter::once(item.command).chain(item.actions.iter().copied()) {
                    let placed = offered.contains(&id) || command(id).is_some_and(|spec| spec.menu == Some("File"));
                    assert!(placed, "{id} ({}) is in no mode", item.label);
                }
            }
        }
    }

    /// Between five and eight buttons, whose words fit one, and no command twice in a mode.
    #[test]
    fn a_mode_shows_a_handful_of_tools() {
        for mode in Mode::ALL {
            assert!((5..=8).contains(&mode.tools().len()), "{mode:?}");
            assert!(mode.tools().iter().all(|tool| tool.word.chars().count() <= 16), "{mode:?}");
            let mut all: Vec<&str> = mode.tools().iter().flat_map(|tool| tool.commands().to_vec()).collect();
            all.extend(mode.more().iter().flat_map(|group| group.commands));
            let count = all.len();
            all.sort_unstable();
            all.dedup();
            assert_eq!(all.len(), count, "{mode:?} offers a command twice");
        }
    }
}
