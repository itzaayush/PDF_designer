use super::{DocId, LeftPanel, Mode, PdfCraftApp, QuickTool, RightPanel, edit_text_ui};

impl PdfCraftApp {
    /// Run a catalogue command. Commands that aren't implemented yet say which milestone ships them.
    pub fn run_command(&mut self, ctx: &egui::Context, command: &str) {
        if let Some(spec) = pdfcraft_engine::commands::command(command) {
            use pdfcraft_engine::commands::Needs;
            // A tool that needs a document, chosen with none open, asks for the file and then
            // runs on it, instead of only saying to open one first.
            let needs_document = !matches!(spec.needs, Needs::Nothing | Needs::Undo | Needs::Redo);
            let is_tool = pdfcraft_engine::catalog::TOOL_GROUPS
                .iter()
                .flat_map(|g| g.sections.iter().flat_map(|s| s.items.iter()))
                .any(|i| i.command == spec.id);
            if self.active.is_none() && needs_document && is_tool && !self.command_enabled(spec) {
                self.open_then_run(spec);
                return;
            }
            self.execute(ctx, command);
            return;
        }
        // Not implemented yet: say which milestone ships it.
        let when = pdfcraft_engine::catalog::TOOL_GROUPS
            .iter()
            .flat_map(|g| g.sections.iter().flat_map(|s| s.items.iter()))
            .find(|i| i.command == command)
            .map(|i| match i.availability {
                pdfcraft_engine::catalog::Availability::Planned(m) => crate::i18n::fmt(tl!("ships in milestone {m}"), &[("m", m)]),
                pdfcraft_engine::catalog::Availability::Provider => tl!("needs an AI provider (off by default)").to_string(),
                pdfcraft_engine::catalog::Availability::Ready => tl!("is available").to_string(),
            })
            .unwrap_or_else(|| tl!("is not available yet").to_string());
        self.notify_fmt("`{command}` {when}", &[("command", command), ("when", &when)]);
    }

    /// Ask for a file to open, then run `spec` on it once it is open (or unlocked). Nothing runs
    /// when the picker is cancelled or the file doesn't open.
    fn open_then_run(&mut self, spec: &'static pdfcraft_engine::commands::CommandSpec) {
        self.startup_superseded = true;
        let request = craft::host::PickRequest::open("open").title(tl!(spec.label).trim_end_matches('…'));
        let command = spec.id;
        self.pick_file(request, None, move |app, ctx, picked| app.open_picked_then(ctx, picked, command));
    }

    /// Opens the tools panel for a tool that has one. A panel opened this way goes when another mode is chosen.
    pub(crate) fn reveal_tools(&mut self) {
        if !self.left_open() {
            self.set_left_open(true);
            self.tools_revealed = true;
        }
    }

    /// Enter a tool from the catalogue, Home, palette or control channel, and the mode it belongs to. Organize is a
    /// workspace, so opening its panel also opens the page grid (without toggling it off).
    pub(crate) fn select_tool(&mut self, ctx: &egui::Context, id: &'static str) {
        // The tool's panel shows, not the page of all tools over it.
        self.all_tools_full = false;
        self.tool_awaits_document = self.active.is_none();
        if let Some(mode) = Mode::of_group(id) {
            self.leave_read_mode(mode);
            self.mode = mode;
        }
        // Edit a PDF turns on Edit text & images at once, as the Edit mode does (`enter_mode`), so the page is editable
        // without a second click. Leaving it for another mode puts editing down again.
        if id == "edit" {
            self.quick_tool = QuickTool::EditText;
        } else if self.mode != Mode::Edit && matches!(self.quick_tool, QuickTool::EditText | QuickTool::AddText) {
            self.put_down_edit_text(ctx);
        }
        self.left = LeftPanel::Tool(id);
        // In Edit the inspector stands there anyway.
        if id != "edit" {
            self.reveal_tools();
        }
        if let Some(view) = self.active.and_then(|i| self.views.get_mut(i)) {
            if id == "organize" {
                view.open_organize();
            } else {
                view.organize = false;
            }
        }
    }

    /// Select the mode and the tool panel that goes with it, just like the mode switch: a panel the user keeps open
    /// shows the mode's own, one a tool opened goes. The tool goes with the mode as [`Self::enter_mode`] sets it, and
    /// Pages opens the page grid.
    pub(crate) fn select_mode(&mut self, ctx: &egui::Context, mode: Mode) {
        self.enter_mode(ctx, mode);
        if self.tools_revealed {
            self.set_left_open(false);
        }
        self.left = mode.panel();
        if let Some(view) = self.active.and_then(|i| self.views.get_mut(i)) {
            if mode == Mode::Pages {
                view.open_organize();
            } else {
                view.organize = false;
            }
        }
    }

    /// Changes the mode and the tool that goes with it. The mode switch (through [`Self::select_mode`]), the Read mode
    /// command and the tools come here, so they leave Edit alike. Edit turns on Edit text & images at once, as Acrobat
    /// does: every paragraph and image on the page gets its box and is editable with one click. Leaving Edit puts the
    /// editing tools down again and applies a paragraph still open in the editor; a tool that belongs to another mode is
    /// put down as well, since its button is not in sight any more.
    pub(crate) fn enter_mode(&mut self, ctx: &egui::Context, mode: Mode) {
        if mode == Mode::Read && self.mode != Mode::Read {
            self.mode_before_read = self.mode;
        }
        self.mode = mode;
        // Another mode puts the page of all tools away.
        self.all_tools_full = false;
        if mode == Mode::Edit {
            self.quick_tool = QuickTool::EditText;
            #[cfg(not(target_arch = "wasm32"))]
            crate::panels::font_card::warm_up();
        } else if matches!(self.quick_tool, QuickTool::EditText | QuickTool::AddText) {
            self.put_down_edit_text(ctx);
        } else if Mode::of_tool(self.quick_tool).is_some_and(|own| own != mode) {
            self.quick_tool = QuickTool::Select;
        }
        // Reading starts with every tool down.
        if mode == Mode::Read {
            self.quick_tool = QuickTool::Select;
        }
    }

    /// The tool that `command` has just picked up, from a menu, a key or the palette, brings its mode along when the
    /// mode that is on does not have it.
    pub(crate) fn follow_tool(&mut self, ctx: &egui::Context, command: &str) {
        let grid = command == "page.organize" && self.active.and_then(|i| self.views.get(i)).is_some_and(|view| view.organize);
        let own = if grid { Some(Mode::Pages) } else { Mode::of_tool(self.quick_tool) };
        if let Some(mode) = own
            && mode != self.mode
            && !self.mode.offers(command)
            && crate::modes::in_hand(self, command)
        {
            self.leave_read_mode(mode);
            // The page grid is no tool to hold: what another mode has in hand is put down.
            if grid { self.enter_mode(ctx, mode) } else { self.mode = mode }
        }
    }

    /// Leaving Read mode for `mode` brings back the panel that was open before it.
    fn leave_read_mode(&mut self, mode: Mode) {
        if self.mode == Mode::Read && mode != Mode::Read {
            let before = self.right_before_read.take();
            if self.right().is_none() {
                self.set_right(before);
            }
        }
    }

    /// Fill the window with the page of all tools. Text open in the editor is applied first: its page is not in sight.
    pub(crate) fn expand_all_tools(&mut self, ctx: &egui::Context) {
        if matches!(self.quick_tool, QuickTool::EditText | QuickTool::AddText) {
            let tool = self.quick_tool;
            self.put_down_edit_text(ctx);
            self.quick_tool = tool;
        }
        self.all_tools_full = true;
        self.all_tools_tab = self.shown_tab();
    }

    /// The tab at the front: the active document, or else whether Combine files shows over Home.
    pub(super) fn shown_tab(&self) -> (Option<DocId>, bool) {
        (self.active.and_then(|i| self.views.get(i)).map(|v| v.id), self.combine_showing())
    }

    /// Back to the Select tool from an editing tool. A paragraph still open in the editor is
    /// applied, as clicking away from it does; left open, its page would keep showing the
    /// paragraph's text removed with no editor over it.
    pub(crate) fn put_down_edit_text(&mut self, ctx: &egui::Context) {
        self.quick_tool = QuickTool::Select;
        if let Some(ed) = self.active.and_then(|i| self.views.get_mut(i)).and_then(|v| v.session.line_editor.take())
            && let Some(edit) = edit_text_ui::finished_edit(ed)
        {
            self.apply_edit(ctx, edit);
        }
    }

    /// Applies the text box open on the page (added text, a paragraph in the editor) once Add
    /// text or Edit text is put down, however that happened: a toolbar button, a key, a menu, a
    /// command. Left open, the document stayed unmodified, with no undo step, until a click on
    /// the page or a save applied it. Text that can't be applied keeps its tool up, so it stays
    /// shown, as Undo leaves it. Read mode keeps every tool down (`enter_mode`), so there the
    /// text and its warning are kept without the tool.
    pub(crate) fn apply_text_of_put_down_tool(&mut self, ctx: &egui::Context) {
        let up = matches!(self.quick_tool, QuickTool::EditText | QuickTool::AddText).then_some(self.quick_tool);
        let Some(was) = std::mem::replace(&mut self.text_tool_up, up) else { return };
        if up.is_some() {
            return;
        }
        let Some((i, id)) = self.active_ids() else { return };
        if !self.close_text_editors(ctx, i, id) && self.mode != Mode::Read {
            self.quick_tool = was;
            self.text_tool_up = Some(was);
        }
    }

    /// Switches the mode because the user chose to (mode switch, Read mode command). Entering Read
    /// mode closes the side panel, as Acrobat's Read mode hides its panes, and leaving it reopens
    /// that panel. The page strip stays in Read mode, and its buttons open panels there too (#932).
    pub(crate) fn switch_mode(&mut self, ctx: &egui::Context, mode: Mode, select_tools: bool) {
        let was_read = self.mode == Mode::Read;
        if select_tools {
            self.select_mode(ctx, mode);
        } else {
            self.enter_mode(ctx, mode);
        }
        if mode == Mode::Read && !was_read {
            self.right_before_read = self.right();
            self.set_right(None);
            // An editing tool is put down so its open paragraph is applied, as `select_mode` does.
            if matches!(self.quick_tool, QuickTool::EditText | QuickTool::AddText) {
                self.put_down_edit_text(ctx);
            } else {
                self.quick_tool = QuickTool::Select;
            }
        } else if mode != Mode::Read && was_read {
            let before = self.right_before_read.take();
            if self.right().is_none() {
                self.set_right(before);
            }
        }
    }

    /// Opens a right panel, or closes it with `None`, because the user chose to. Closing Comments
    /// keeps comment tools from reopening it; opening it again lets them (#225). A choice made in
    /// Read mode replaces the pane saved on the way in, so leaving Read mode doesn't undo it.
    pub fn choose_right_panel(&mut self, panel: Option<RightPanel>) {
        self.right_panel_chosen(self.right(), panel);
        self.set_right(panel);
    }

    /// What the user's choice of the right panel, from `before` to `panel`, is remembered as: here
    /// or in the dock (its tabs and Close button).
    pub(crate) fn right_panel_chosen(&mut self, before: Option<RightPanel>, panel: Option<RightPanel>) {
        if self.mode == Mode::Read {
            self.right_before_read = None;
        }
        if panel == Some(RightPanel::Comments) {
            self.comments_panel_closed = false;
        } else if panel.is_none() && before == Some(RightPanel::Comments) {
            self.comments_panel_closed = true;
        }
        if panel.is_some() {
            self.right_panel_closed = false;
        } else if before.is_some() {
            self.right_panel_closed = true;
        }
    }

    /// F4: closes the side panel, or reopens the one open last.
    pub(crate) fn toggle_side_panel(&mut self) {
        self.choose_right_panel(if self.right().is_some() { None } else { Some(self.last_right) });
    }
}
