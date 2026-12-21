//! Desktop workspace: Home/Backstage window, one native window per document, tile canvas and
//! engine dialogs. One document window owns one `Session`/core process (A4).

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use egui::{Align, Layout, RichText, Ui};
use pho_docs_engine::{EngineConfig, EngineError};
use pho_docs_protocol::{KeyEventKind, MouseEventKind};
use pho_theme::ControlSize;
use pho_ui::buttons::Button;
use pho_ui::contract::{Bind, Pad, Props as _, Show as _, ShowContainer as _};
use pho_ui::dialog::{Alert, Dialog};
use pho_ui::shell::embed::CloseDecision;
use pho_ui::style::Variant;
use pho_window::{Document, WindowId, WindowList, WindowMenu};

use crate::commands::{
    Availability, CommandId, CommandState, backstage_availability, command_actionable, command_availability, command_spec, command_tooltip,
    consume_shortcut, contextual_tabs, ribbon_groups, search_commands,
};
use crate::document::{
    AUTOSAVE_DELAY, Alignment, BackstagePage, DocumentWindow, FONT_FAMILIES, HIGHLIGHTS, InsertPanel, LineSpacing, Notice, PageOrientation, PageSize,
    ParagraphStyle, PathPanelKind, RibbonTab, TEXT_COLORS, TWIPS_PER_PIXEL, ZoomPreset, key_edits, lok_key_code,
};
use crate::i18n;
use crate::state::{self, OptionsPage, UiPreferences};
use crate::theme;
use crate::versions;

/// The root window is the Home/Backstage launcher; each document gets its own viewport.
pub(crate) struct Workspace {
    windows: WindowList<DocumentWindow>,
    next_session: u64,
    next_untitled: u64,
    config_override: Option<EngineConfig>,
    path_input: String,
    initial_paths: Vec<PathBuf>,
    started: bool,
    exit_requested: bool,
    exit_focus_sent: bool,
    root_dialog: Option<Notice>,
    root_status: Option<String>,
    backstage_page: BackstagePage,
    options_page: OptionsPage,
    prefs: Arc<Mutex<UiPreferences>>,
    file_root: Option<PathBuf>,
    recent: Vec<PathBuf>,
    pinned: Vec<PathBuf>,
    sample_preview: Option<PathBuf>,
    #[cfg(target_os = "linux")]
    handoff: Option<crate::handoff::HandoffServer>,
}

impl Workspace {
    #[cfg(test)]
    pub(crate) fn new(initial_path: Option<PathBuf>, config_override: Option<EngineConfig>) -> Self {
        Self::new_with_paths(initial_path.into_iter().collect(), config_override)
    }

    pub(crate) fn new_with_paths(initial_paths: Vec<PathBuf>, config_override: Option<EngineConfig>) -> Self {
        let file_root = config_override.as_ref().map(|config| config.state_root.clone()).or_else(|| state_root().ok());
        let (prefs, recent, pinned) = match file_root.as_deref() {
            Some(root) => (state::load_preferences(root), state::load_recent(root), state::load_pinned(root)),
            None => (UiPreferences::default(), Vec::new(), Vec::new()),
        };
        Self {
            windows: WindowList::new(),
            next_session: 0,
            next_untitled: 1,
            config_override,
            path_input: String::new(),
            initial_paths,
            started: false,
            exit_requested: false,
            exit_focus_sent: false,
            root_dialog: None,
            root_status: None,
            backstage_page: BackstagePage::Home,
            options_page: OptionsPage::General,
            prefs: Arc::new(Mutex::new(prefs)),
            file_root,
            recent,
            pinned,
            sample_preview: None,
            #[cfg(target_os = "linux")]
            handoff: None,
        }
    }

    pub(crate) fn attach_handoff(&mut self, server: Option<crate::handoff::HandoffServer>) {
        #[cfg(target_os = "linux")]
        {
            self.handoff = server;
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = server;
        }
    }

    #[cfg(target_os = "linux")]
    fn poll_handoffs(&mut self) {
        let events = match &mut self.handoff {
            Some(server) => server.poll(),
            None => return,
        };
        for event in events {
            if let Some(error) = event.error {
                self.root_dialog = Some(Notice {
                    title: i18n::t("Document handoff failed").to_owned(),
                    body: i18n::tf("The document handoff request was rejected: {detail}", &[("detail", &error)]),
                });
            }
            for path in event.paths {
                match self.open_path(&path) {
                    Ok(id) => {
                        self.windows.focus(id);
                        self.root_status = Some(i18n::t("Opened a document from another launch").to_owned());
                    }
                    Err(error) => self.root_dialog = Some(open_error_notice(error)),
                }
            }
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn poll_handoffs(&mut self) {}

    /// Runs startup (CLI/sample open), draws the root Home window and shows each document viewport.
    pub(crate) fn show(&mut self, ui: &mut Ui) {
        self.startup();
        self.poll_handoffs();
        #[cfg(target_os = "linux")]
        if self.handoff.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
        let ctx = ui.ctx().clone();
        self.show_root(ui);
        self.show_documents(&ctx);
    }

    fn startup(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        let paths = std::mem::take(&mut self.initial_paths);
        let mut first_error: Option<Notice> = None;
        let mut failures = 0_usize;
        for path in paths {
            if let Err(error) = self.open_path(&path) {
                failures += 1;
                if first_error.is_none() {
                    first_error = Some(open_error_notice(error));
                }
            }
        }
        if let Some(mut notice) = first_error {
            if failures > 1 {
                let more = (failures - 1).to_string();
                let suffix = i18n::tf("{count} more document(s) could not be opened", &[("count", &more)]);
                notice.body = format!("{} {suffix}", notice.body);
            }
            self.root_dialog = Some(notice);
        }
    }

    /// Whether the root window may close. With open documents the close is held and focused so
    /// each document window asks about unsaved changes safely.
    pub(crate) fn root_close_decision(&mut self) -> CloseDecision {
        if self.windows.is_empty() {
            CloseDecision::Close
        } else {
            self.exit_requested = true;
            CloseDecision::Hold
        }
    }

    fn window_menu(&self) -> WindowMenu {
        WindowMenu::new(&self.windows, |_, doc| Document { key: doc.session_id.clone(), name: doc.name.clone(), dirty: doc.is_dirty() })
    }

    fn config_for_open(&self) -> Result<EngineConfig, EngineError> {
        match &self.config_override {
            Some(config) => Ok(config.clone()),
            None => resolve_config(),
        }
    }

    fn next_session_id(&mut self) -> String {
        let id = format!("pho-docs-{}-{}", std::process::id(), self.next_session);
        self.next_session = self.next_session.saturating_add(1);
        id
    }

    fn open_path(&mut self, path: &Path) -> Result<WindowId, EngineError> {
        let absolute = absolute_path(path)?;
        let config = self.config_for_open()?;
        let session_id = self.next_session_id();
        let mut document = DocumentWindow::open(config, session_id, &absolute, Arc::clone(&self.prefs), self.file_root.clone())?;
        document.apply_default_preferences();
        let recent_status = self.remember_recent(&absolute);
        let id = self.windows.open(document);
        self.root_status = recent_status.err();
        Ok(id)
    }

    fn remember_recent(&mut self, path: &Path) -> Result<(), String> {
        let Some(root) = &self.file_root else { return Ok(()) };
        if path.starts_with(root.join("pho-docs")) {
            return Ok(());
        }
        self.recent.retain(|entry| entry != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(state::MAX_RECENT);
        state::save_recent(root, &self.recent)
    }

    fn toggle_pinned(&mut self, path: &Path) {
        let Some(root) = &self.file_root else { return };
        if let Some(index) = self.pinned.iter().position(|entry| entry == path) {
            self.pinned.remove(index);
        } else {
            self.pinned.insert(0, path.to_path_buf());
            self.pinned.truncate(state::MAX_PINNED);
        }
        if let Err(error) = state::save_pinned(root, &self.pinned) {
            self.root_status = Some(error);
        }
    }

    fn open_blank(&mut self) -> Result<WindowId, EngineError> {
        let config = self.config_for_open()?;
        let state = pho_docs_engine::resolve_state_root(&config.state_root)?;
        loop {
            let serial = self.next_untitled;
            self.next_untitled = serial.checked_add(1).ok_or_else(|| EngineError::InvalidDocument("new-document serial overflow".into()))?;
            match pho_docs_engine::create_blank_document(&state, serial) {
                Ok(seed) => {
                    let session_id = self.next_session_id();
                    match DocumentWindow::open_seed(config.clone(), session_id, &seed, serial, Arc::clone(&self.prefs), self.file_root.clone()) {
                        Ok(mut document) => {
                            document.apply_default_preferences();
                            let id = self.windows.open(document);
                            self.root_status = Some(i18n::t("New blank document").to_owned());
                            return Ok(id);
                        }
                        Err(error) => {
                            let _ = std::fs::remove_file(&seed);
                            return Err(error);
                        }
                    }
                }
                Err(EngineError::Io(error)) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
    }

    fn open_input(&mut self) {
        let trimmed = self.path_input.trim().to_owned();
        if trimmed.is_empty() {
            self.root_dialog = Some(Notice {
                title: i18n::t("No document path").to_owned(),
                body: i18n::t("Enter the absolute path of an ODT, DOCX, RTF or TXT document.").to_owned(),
            });
            return;
        }
        match self.open_path(Path::new(&trimmed)) {
            Ok(_) => self.path_input.clear(),
            Err(error) => self.root_dialog = Some(open_error_notice(error)),
        }
    }

    fn open_sample(&mut self) {
        let Some(path) = sample_document() else {
            self.root_dialog = Some(Notice {
                title: i18n::t("Sample document unavailable").to_owned(),
                body: i18n::t("The bundled sample document could not be located.").to_owned(),
            });
            return;
        };
        if let Err(error) = self.open_path(&path) {
            self.root_dialog = Some(open_error_notice(error));
        }
    }

    fn show_root(&mut self, ui: &mut Ui) {
        let tokens = theme::tokens(ui);
        let mut open_input = false;
        let mut open_sample = false;
        let mut open_blank = false;
        let mut open_path: Option<PathBuf> = None;
        let mut toggle_pin: Option<PathBuf> = None;
        let mut language_change: Option<String> = None;
        let mut focus: Option<WindowId> = None;
        let menu = self.window_menu();
        let prefs = Arc::clone(&self.prefs);
        let file_root = self.file_root.clone();
        let recent = self.recent.clone();
        let pinned = self.pinned.clone();
        let mut options_page = self.options_page;
        let mut sample_preview = self.sample_preview.clone();
        let initial_root_status = self.root_status.clone();
        let mut options_status = initial_root_status.clone();
        let options_ctx = ui.ctx().clone();
        let registry_state = CommandState {
            core_crashed: false,
            untitled: false,
            has_recovery_draft: false,
            selection_context: crate::commands::SelectionContext::default(),
        };
        let language = i18n::language();
        let next_language = if language == "vi" { "en" } else { "vi" };
        let language_label = if language == "vi" { i18n::t("Tiếng Việt") } else { i18n::t("English") };
        let page = self.backstage_page;
        let mut new_page: Option<BackstagePage> = None;

        egui::Panel::top("pho-docs-root-top").exact_size(theme::size::TOP_BAR).show_separator_line(false).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new("PHO Docs").strong().color(tokens.text_primary));
                ui.label(RichText::new(i18n::t("File")).color(tokens.text_secondary));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let output = Button::new(language_label).variant(Variant::GHOST).size(ControlSize::Sm).show(ui);
                    let clicked = output.clicked();
                    output.response.on_hover_text(i18n::t("Language"));
                    if clicked {
                        language_change = Some(next_language.to_owned());
                    }
                });
            });
        });

        egui::Panel::left("pho-docs-root-nav").exact_size(theme::size::NAV).resizable(false).show_separator_line(true).show(ui, |ui| {
            ui.add_space(theme::spacing::SM);
            ui.vertical(|ui| {
                for entry in BackstagePage::ALL {
                    let availability = backstage_availability(entry, registry_state);
                    let enabled = matches!(availability, Availability::Enabled);
                    let variant = if entry == page { Variant::PRIMARY } else { Variant::GHOST };
                    let response = ui.add_enabled_ui(enabled, |ui| button(ui, entry.label(), variant));
                    let tooltip = match availability {
                        Availability::Disabled(reason) => reason.to_owned(),
                        Availability::Enabled => entry.label().to_owned(),
                    };
                    response.response.on_hover_text(tooltip);
                    if response.inner && enabled {
                        new_page = Some(entry);
                    }
                }
            });
        });

        egui::CentralPanel::default().frame(egui::Frame::new().fill(tokens.surface)).show(ui, |ui| {
            ui.add_space(theme::spacing::XL);
            match page {
                BackstagePage::Home => {
                    ui.heading("PHO Docs");
                    ui.label(
                        RichText::new(i18n::t(
                            "Open a document in its own window. Editing, tile rendering, Save and Export PDF use the local document core.",
                        ))
                        .color(tokens.text_secondary),
                    );
                    ui.add_space(theme::spacing::MD);
                    if button(ui, i18n::t("Open"), Variant::PRIMARY) {
                        new_page = Some(BackstagePage::Open);
                    }
                    if button(ui, i18n::t("Open sample"), Variant::GHOST) {
                        open_sample = true;
                    }
                    if button(ui, i18n::t("Blank document"), Variant::PRIMARY) {
                        open_blank = true;
                    }
                    for (title, paths) in [(i18n::t("Pinned"), &pinned), (i18n::t("Recent"), &recent)] {
                        if paths.is_empty() {
                            continue;
                        }
                        ui.add_space(theme::spacing::MD);
                        ui.label(RichText::new(title).strong().color(tokens.text_primary));
                        for path in paths {
                            ui.horizontal(|ui| {
                                let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("?").to_owned();
                                ui.label(&name).on_hover_text(path.to_string_lossy());
                                if button(ui, i18n::t("Open"), Variant::GHOST) {
                                    open_path = Some(path.clone());
                                }
                                let is_pinned = pinned.contains(path);
                                let pin_label = if is_pinned { i18n::t("Unpin") } else { i18n::t("Pin") };
                                if button(ui, pin_label, Variant::GHOST) {
                                    toggle_pin = Some(path.clone());
                                }
                            });
                        }
                    }
                    if let Some(status) = &self.root_status {
                        ui.label(RichText::new(status).color(tokens.text_secondary));
                    }
                    if self.exit_requested {
                        ui.add_space(theme::spacing::MD);
                        ui.label(RichText::new(i18n::t("Close all document windows to exit PHO Docs.")).color(tokens.text_secondary));
                    }
                }
                BackstagePage::New => {
                    ui.heading(i18n::t("New"));
                    ui.label(
                        RichText::new(i18n::t("Create a blank local document; Save As chooses where it is written.")).color(tokens.text_secondary),
                    );
                    ui.add_space(theme::spacing::MD);
                    if button(ui, i18n::t("Blank document"), Variant::PRIMARY) {
                        open_blank = true;
                    }
                    ui.add_space(theme::spacing::SM);
                    ui.label(RichText::new(i18n::t("Local sample gallery (bundled sample/p0 files only)")).strong().color(tokens.text_primary));
                    let samples = local_samples();
                    if samples.is_empty() {
                        ui.label(RichText::new(i18n::t("No local sample documents are available.")).color(tokens.text_secondary));
                    }
                    for entry in samples {
                        ui.horizontal(|ui| {
                            ui.label(&entry.name);
                            ui.label(RichText::new(entry.format).color(tokens.text_secondary));
                            if button(ui, i18n::t("Preview"), Variant::GHOST) {
                                sample_preview = Some(entry.path.clone());
                            }
                            if button(ui, i18n::t("Open"), Variant::GHOST) {
                                open_path = Some(entry.path.clone());
                            }
                        });
                    }
                    if let Some(selected) = &sample_preview
                        && let Some(entry) = samples.iter().find(|entry| &entry.path == selected)
                    {
                        ui.separator();
                        ui.label(RichText::new(i18n::t("Sample preview")).strong().color(tokens.text_primary));
                        ui.label(&entry.name);
                        ui.label(RichText::new(sample_details(entry)).color(tokens.text_secondary));
                    }
                }
                BackstagePage::Open => {
                    ui.heading(i18n::t("Open"));
                    ui.label(RichText::new(i18n::t("Open a document from its absolute path.")).color(tokens.text_secondary));
                    ui.add_space(theme::spacing::SM);
                    ui.label(RichText::new(i18n::t("Document path")).strong().color(tokens.text_primary));
                    ui.horizontal(|ui| {
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut self.path_input)
                                .desired_width(520.0)
                                .hint_text(i18n::t("Absolute path to an ODT, DOCX, RTF or TXT file")),
                        );
                        if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                            open_input = true;
                        }
                        if button(ui, i18n::t("Open"), Variant::PRIMARY) {
                            open_input = true;
                        }
                        if button(ui, i18n::t("Open sample"), Variant::GHOST) {
                            open_sample = true;
                        }
                    });
                }
                BackstagePage::Recent => {
                    ui.heading(i18n::t("Recent"));
                    ui.label(RichText::new(i18n::t("Open documents")).strong().color(tokens.text_primary));
                    if menu.entries().is_empty() {
                        ui.label(RichText::new(i18n::t("No document is open.")).color(tokens.text_secondary));
                    }
                    for entry in menu.entries() {
                        let label = if entry.dirty { format!("{} *", entry.title) } else { entry.title.clone() };
                        let variant = if entry.active { Variant::PRIMARY } else { Variant::GHOST };
                        if button(ui, &label, variant) {
                            focus = Some(entry.id);
                        }
                    }
                    for (title, paths) in [(i18n::t("Pinned"), &pinned), (i18n::t("Recent"), &recent)] {
                        if paths.is_empty() {
                            continue;
                        }
                        ui.add_space(theme::spacing::SM);
                        ui.label(RichText::new(title).strong().color(tokens.text_primary));
                        for path in paths {
                            ui.horizontal(|ui| {
                                let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("?").to_owned();
                                ui.label(&name).on_hover_text(path.to_string_lossy());
                                if button(ui, i18n::t("Open"), Variant::GHOST) {
                                    open_path = Some(path.clone());
                                }
                                let is_pinned = pinned.contains(path);
                                let pin_label = if is_pinned { i18n::t("Unpin") } else { i18n::t("Pin") };
                                if button(ui, pin_label, Variant::GHOST) {
                                    toggle_pin = Some(path.clone());
                                }
                            });
                        }
                    }
                }
                BackstagePage::Info => {
                    ui.heading(i18n::t("Info"));
                    ui.label(
                        RichText::new(i18n::t(
                            "PHO Docs prototype: clean-room Office-style shell over LibreOfficeKit, local-first with no network access.",
                        ))
                        .color(tokens.text_secondary),
                    );
                    ui.add_space(theme::spacing::SM);
                    if let Some(root) = &file_root {
                        let root_text = root.to_string_lossy();
                        ui.label(i18n::tf("Local state directory: {path}", &[("path", &root_text)]));
                    }
                    ui.label(i18n::t("Open a document to see local Inspect Document information."));
                }
                BackstagePage::Save | BackstagePage::SaveAs | BackstagePage::Print | BackstagePage::ExportPdf => {
                    ui.heading(page.label());
                    ui.label(RichText::new(i18n::t("Saving and export need an open document.")).color(tokens.text_secondary));
                    if button(ui, i18n::t("Open"), Variant::PRIMARY) {
                        new_page = Some(BackstagePage::Open);
                    }
                }
                BackstagePage::Options => {
                    ui.heading(i18n::t("Options"));
                    let mut no_ruler = |_value: bool| {};
                    render_options_page(ui, &mut options_page, &prefs, file_root.as_deref(), &mut options_status, &options_ctx, &mut no_ruler);
                }
            }
        });

        self.options_page = options_page;
        self.sample_preview = sample_preview;
        if let Some(language) = language_change {
            update_preferences(&prefs, file_root.as_deref(), &mut options_status, |next| next.language = Some(language.clone()));
            apply_language_preference(Some(&language), ui.ctx());
        }
        if options_status != initial_root_status {
            self.root_status = options_status;
        }
        if let Some(path) = toggle_pin {
            self.toggle_pinned(&path);
        }
        if let Some(path) = open_path {
            match self.open_path(&path) {
                Ok(id) => {
                    self.windows.focus(id);
                    if let Some(document) = self.windows.get(id) {
                        ui.ctx().send_viewport_cmd_to(document.viewport_id, egui::ViewportCommand::Focus);
                    }
                }
                Err(error) => self.root_dialog = Some(open_error_notice(error)),
            }
        }
        if let Some(page) = new_page {
            self.backstage_page = page;
        }
        if let Some(id) = focus {
            self.windows.focus(id);
            if let Some(document) = self.windows.get(id) {
                ui.ctx().send_viewport_cmd_to(document.viewport_id, egui::ViewportCommand::Focus);
            }
        }
        if open_input {
            self.open_input();
        }
        if open_sample {
            self.open_sample();
        }
        if open_blank {
            if let Err(error) = self.open_blank() {
                self.root_dialog = Some(open_error_notice(error));
            }
            ui.ctx().request_repaint();
        }
        if self.exit_requested {
            if self.windows.is_empty() {
                self.exit_requested = false;
                self.exit_focus_sent = false;
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            } else if !self.exit_focus_sent {
                self.exit_focus_sent = true;
                let id = self.windows.active().or_else(|| self.windows.ids().next());
                if let Some(id) = id {
                    self.windows.focus(id);
                    if let Some(document) = self.windows.get(id) {
                        ui.ctx().send_viewport_cmd_to(document.viewport_id, egui::ViewportCommand::Focus);
                    }
                }
            }
        }
        if let Some(notice) = self.root_dialog.clone() {
            let output = Alert::new(notice.title, notice.body).show(ui);
            if output.closed.is_some() {
                self.root_dialog = None;
            }
        }
    }

    fn show_documents(&mut self, ctx: &egui::Context) {
        let menu = self.window_menu();
        let mut actions: Vec<(WindowId, DocAction)> = Vec::new();
        for (id, document) in self.windows.iter_mut() {
            let title = document.window_title();
            if document.last_title.as_deref() != Some(title.as_str()) {
                ctx.send_viewport_cmd_to(document.viewport_id, egui::ViewportCommand::Title(title.clone()));
                document.last_title = Some(title.clone());
            }
            let viewport_id = document.viewport_id;
            let mut builder = egui::ViewportBuilder::default()
                .with_app_id(crate::APP_ID)
                .with_title(title)
                .with_inner_size([1100.0, 800.0])
                .with_min_inner_size([640.0, 480.0]);
            if document.activate_once {
                builder = builder.with_active(true);
                document.activate_once = false;
            }
            ctx.show_viewport_immediate(viewport_id, builder, |ui, _class| {
                if let Some(action) = show_document(document, ui, &menu) {
                    actions.push((id, action));
                }
            });
        }
        for (id, action) in actions {
            self.apply_doc_action(ctx, id, action);
        }
        if self.exit_requested && self.windows.is_empty() {
            self.exit_requested = false;
            self.exit_focus_sent = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn apply_doc_action(&mut self, ctx: &egui::Context, id: WindowId, action: DocAction) {
        match action {
            DocAction::Close => self.close_window(ctx, id),
            DocAction::OpenPath(path) => match self.open_path(&path) {
                Ok(_) => {}
                Err(error) => {
                    if let Some(document) = self.windows.get_mut(id) {
                        show_open_error(document, error);
                    }
                }
            },
            DocAction::NewBlank => {
                if let Err(error) = self.open_blank() {
                    self.root_dialog = Some(open_error_notice(error));
                }
                ctx.request_repaint();
            }
            DocAction::Focus(target) => {
                let viewport = self.windows.get_mut(target).map(|document| {
                    document.activate_once = false;
                    document.viewport_id
                });
                if let Some(viewport) = viewport {
                    self.windows.focus(target);
                    ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Focus);
                }
            }
        }
    }

    fn close_window(&mut self, ctx: &egui::Context, id: WindowId) {
        let Some(closed) = self.windows.close(id) else { return };
        let mut document = closed.data;
        ctx.send_viewport_cmd_to(document.viewport_id, egui::ViewportCommand::Close);
        document.close();
        if let Some(next) = closed.focus
            && let Some(next_viewport) = self.windows.get(next).map(|document| document.viewport_id)
        {
            self.windows.focus(next);
            ctx.send_viewport_cmd_to(next_viewport, egui::ViewportCommand::Focus);
        }
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let ids: Vec<WindowId> = self.windows.ids().collect();
        for id in ids {
            if let Some(closed) = self.windows.close(id) {
                let mut document = closed.data;
                document.close();
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DocAction {
    Close,
    OpenPath(PathBuf),
    NewBlank,
    Focus(WindowId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToolbarAction {
    Save,
    SaveAs,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Bold,
    Italic,
    Underline,
    Strikeout,
    GrowFont,
    ShrinkFont,
    FontName(&'static str),
    FontColor(&'static str, i64),
    Highlight(&'static str, i64),
    Align(Alignment),
    Bullet,
    Numbering,
    Style(ParagraphStyle),
    LineSpacing(LineSpacing),
    ZoomOut,
    ZoomIn,
    ZoomReset,
    ZoomPageWidth,
    ZoomPage,
    DiscardDraft,
    Find,
    Replace,
    InsertPagebreak,
    ToggleNavPane,
    ToggleStylesPane,
    NewBlank,
    PrintPreview,
    SubScript,
    SuperScript,
    IndentIncrease,
    IndentDecrease,
    HangingIndent,
    ParagraphSpacingIncrease,
    ParagraphSpacingDecrease,
    ClearFormatting,
    FormattingMarks,
    InsertTableDialog,
    InsertPictureDialog,
    Orientation(PageOrientation),
    PageSize(PageSize),
    ToggleRuler,
    ToggleReadMode,
    ToggleFocusMode,
    ToggleVerticalRuler,
    ToggleOutlineView,
    ToggleDraftView,
    OpenWordCount,
    OpenFontParagraph,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FindAction {
    Next,
    Previous,
    Replace,
    ReplaceAll,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UnsavedChoice {
    Save,
    Discard,
    Cancel,
}

enum CloseReply {
    Open,
    Dismissed,
    Picked(UnsavedChoice),
}

fn modal_overlay_open(document: &DocumentWindow) -> bool {
    document.close_dialog
        || document.recovery_dialog
        || document.dialog.is_some()
        || document.action_panel.is_some()
        || document.insert_panel.is_some()
        || document.font_paragraph_dialog
        || document.word_count_dialog
}

fn canvas_input_blocked(document: &DocumentWindow) -> bool {
    modal_overlay_open(document) || document.command_search_open
}

fn document_shortcuts_blocked(document: &DocumentWindow) -> bool {
    document.read_only_view || document.outline_view || document.draft_view || modal_overlay_open(document)
}

fn auxiliary_exit_blocked(document: &DocumentWindow) -> bool {
    modal_overlay_open(document) || document.find_open || document.command_search_open
}

fn show_document(document: &mut DocumentWindow, ui: &mut Ui, menu: &WindowMenu) -> Option<DocAction> {
    let tokens = theme::tokens(ui);

    if ui.input(|input| input.viewport().close_requested()) {
        if document.is_dirty() {
            if !document.close_dialog {
                document.close_dialog = true;
            }
            ui.ctx().send_viewport_cmd_to(document.viewport_id, egui::ViewportCommand::CancelClose);
        } else {
            return Some(DocAction::Close);
        }
    }

    if document.text_fallback {
        return show_text_fallback(document, ui, menu);
    }

    if let Some(page) = document.backstage {
        let action = show_backstage(document, page, ui, menu);
        run_autosave_if_due(document, ui);
        let close = show_overlays(document, ui);
        return close.or(action);
    }

    if (document.read_only_view || document.focus_mode || document.outline_view || document.draft_view)
        && !auxiliary_exit_blocked(document)
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        document.exit_auxiliary_views();
        ui.ctx().request_repaint();
    }

    if !document_shortcuts_blocked(document) {
        let open_find = ui.input_mut(|input| consume_shortcut(input, CommandId::Find));
        let open_replace = ui.input_mut(|input| consume_shortcut(input, CommandId::Replace));
        if open_find || open_replace {
            document.open_find(open_replace);
            ui.ctx().request_repaint();
        }
        let open_search = ui.input_mut(|input| input.consume_key(egui::Modifiers::ALT, egui::Key::Q));
        if open_search {
            document.open_command_search();
            ui.ctx().request_repaint();
        }
    }

    let mut toolbar: Option<ToolbarAction> = None;
    let mut window_focus: Option<WindowId> = None;
    let mut tab_request: Option<RibbonTab> = None;
    let mut backstage_request: Option<BackstagePage> = None;
    let compact_chrome = document.read_only_view || document.focus_mode || document.outline_view || document.draft_view;
    let hidden_tabs = document.prefs.lock().unwrap_or_else(|poison| poison.into_inner()).hidden_tabs.clone();
    let visible_tabs = visible_ribbon_tabs(&hidden_tabs);
    if !visible_tabs.contains(&document.active_tab) {
        document.active_tab = visible_tabs.first().copied().unwrap_or(RibbonTab::Home);
    }
    let active_tab = document.active_tab;

    // Office-style Quick Access Toolbar row (top of the document window).
    egui::Panel::top(("pho-docs-doc-qat", &document.session_id)).exact_size(theme::size::TOP_BAR).show_separator_line(false).show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.label(RichText::new(&document.name).strong().color(tokens.text_primary));
            ui.separator();
            if compact_chrome {
                if document.read_only_view {
                    if button(ui, i18n::t("Exit Read Mode"), Variant::PRIMARY) {
                        document.read_only_view = false;
                        ui.ctx().request_repaint();
                    }
                    ui.label(RichText::new(i18n::t("Read-only view")).color(tokens.text_secondary));
                }
                if document.focus_mode {
                    if button(ui, i18n::t("Exit Focus"), Variant::PRIMARY) {
                        document.focus_mode = false;
                        ui.ctx().request_repaint();
                    }
                    ui.label(RichText::new(i18n::t("Focus mode")).color(tokens.text_secondary));
                }
                if document.outline_view {
                    if button(ui, i18n::t("Exit Outline View"), Variant::PRIMARY) {
                        document.outline_view = false;
                        ui.ctx().request_repaint();
                    }
                    ui.label(RichText::new(i18n::t("Outline view (read-only)")).color(tokens.text_secondary));
                }
                if document.draft_view {
                    if button(ui, i18n::t("Exit Draft View"), Variant::PRIMARY) {
                        document.draft_view = false;
                        document.fallback_lines.clear();
                        document.fallback_index = 0;
                        document.fallback_scroll_to = None;
                        ui.ctx().request_repaint();
                    }
                    ui.label(RichText::new(i18n::t("Draft view (read-only)")).color(tokens.text_secondary));
                }
            } else {
                for command in document.qat_commands() {
                    let active = command == CommandId::Save;
                    if command_button(ui, document, command, active)
                        && let Some(action) = toolbar_action_for_command(command)
                    {
                        toolbar = Some(action);
                    }
                }
                if button(ui, i18n::t("Search commands (Alt+Q)"), Variant::GHOST) {
                    document.open_command_search();
                    ui.ctx().request_repaint();
                }
                let ribbon_label = if document.ribbon_collapsed { i18n::t("Expand ribbon") } else { i18n::t("Collapse ribbon") };
                if button(ui, ribbon_label, Variant::GHOST) {
                    document.toggle_ribbon();
                    ui.ctx().request_repaint();
                }
            }
            if document.is_dirty() {
                ui.label(RichText::new(i18n::t("Modified")).color(tokens.text_secondary));
            }
            ui.menu_button(i18n::t("Window"), |ui| {
                for entry in menu.entries() {
                    let label = if entry.dirty { format!("{} *", entry.title) } else { entry.title.clone() };
                    if ui.selectable_label(entry.active, label).clicked() {
                        window_focus = Some(entry.id);
                    }
                }
            });
        });
    });

    // Ribbon tab row: File opens Backstage; other tabs select the ribbon.
    if !compact_chrome {
        egui::Panel::top(("pho-docs-doc-tabs", &document.session_id)).exact_size(theme::size::TAB_BAR).show_separator_line(true).show(ui, |ui| {
            egui::ScrollArea::horizontal().id_salt(("pho-docs-doc-tabs-scroll", &document.session_id)).auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let file_label = if document.key_tips { format!("{} [F]", i18n::t("File")) } else { i18n::t("File").to_owned() };
                    if button(ui, &file_label, Variant::GHOST) {
                        backstage_request = Some(BackstagePage::Home);
                    }
                    for tab in &visible_tabs {
                        let tab = *tab;
                        let variant = if tab == active_tab { Variant::PRIMARY } else { Variant::GHOST };
                        let label = if document.key_tips { format!("{} [{}]", tab.label(), tab_key(tab)) } else { tab.label().to_owned() };
                        if button(ui, &label, variant) {
                            tab_request = Some(tab);
                        }
                    }
                    let contextual = contextual_tabs(document.selection_context);
                    let state = CommandState::for_document(document);
                    for tab in &contextual {
                        let reason = command_tooltip(tab.commands[0], state);
                        let label = i18n::t(tab.label);
                        let response = ui.add_enabled_ui(false, |ui| button(ui, label, Variant::GHOST));
                        response.response.on_hover_text(reason);
                    }
                });
            });
        });
    }

    // Ribbon body: rendered from the command registry (implemented commands plus truthful
    // disabled placeholders with their reason tooltip).
    if !compact_chrome && !document.ribbon_collapsed {
        egui::Panel::top(("pho-docs-doc-ribbon", &document.session_id)).exact_size(theme::size::RIBBON).show_separator_line(true).show(ui, |ui| {
            egui::ScrollArea::horizontal().id_salt(("pho-docs-doc-ribbon-scroll", &document.session_id)).auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(theme::spacing::XS);
                render_ribbon(document, ui, active_tab, &mut toolbar);
                ui.add_space(theme::spacing::XS);
            });
        });
    }

    if document.find_open {
        let mut find_action: Option<FindAction> = None;
        render_find_bar(document, ui, &mut find_action);
        if let Some(action) = find_action {
            apply_find_action(document, action);
            ui.ctx().request_repaint();
        }
        if document.find_open && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            document.close_find();
            ui.ctx().request_repaint();
        }
    }

    if document.command_search_open {
        let mut palette_action: Option<ToolbarAction> = None;
        egui::Panel::top(("pho-docs-command-search", &document.session_id)).show_separator_line(true).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(i18n::t("Command Search")).strong().color(tokens.text_primary));
                let query = ui.add(
                    egui::TextEdit::singleline(&mut document.command_search_query)
                        .desired_width(260.0)
                        .hint_text(i18n::t("Search commands and shortcuts")),
                );
                if document.command_search_focus {
                    query.request_focus();
                    document.command_search_focus = false;
                }
                if button(ui, i18n::t("Close"), Variant::GHOST) {
                    document.close_command_search();
                }
            });
            ui.label(RichText::new(i18n::t("Search the command registry; Ctrl+F finds document text.")).color(tokens.text_secondary));
            let results: Vec<CommandId> = search_commands(&document.command_search_query).into_iter().take(12).collect();
            if !document.command_search_query.trim().is_empty() && results.is_empty() {
                ui.label(RichText::new(i18n::t("No matching commands.")).color(tokens.text_secondary));
            }
            egui::ScrollArea::vertical().max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
                for id in results {
                    let spec = command_spec(id);
                    let state = CommandState::for_document(document);
                    let availability = command_availability(id, state);
                    let shortcut = spec.shortcuts.first().map(|shortcut| format!(" ({})", shortcut.label())).unwrap_or_default();
                    let label = format!("{}{shortcut}", i18n::t(spec.label));
                    let actionable = toolbar_action_for_command(id).is_some();
                    match availability {
                        Availability::Disabled(reason) => {
                            let label = format!("{label} — {}", i18n::t("Unavailable"));
                            let response = ui.add_enabled_ui(false, |ui| button(ui, &label, Variant::GHOST));
                            response.response.on_hover_text(reason);
                        }
                        Availability::Enabled if actionable => {
                            if button(ui, &label, Variant::GHOST) {
                                palette_action = toolbar_action_for_command(id);
                            }
                        }
                        Availability::Enabled => {
                            let response = ui.add_enabled_ui(false, |ui| button(ui, &label, Variant::GHOST));
                            response.response.on_hover_text(i18n::t("Choose this list command from the ribbon."));
                        }
                    }
                }
            });
            if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                document.close_command_search();
            }
        });
        if let Some(action) = palette_action {
            document.close_command_search();
            if let Some(close) = apply_toolbar_action(document, action, ui.ctx()) {
                return Some(close);
            }
            ui.ctx().request_repaint();
        }
    }

    if let Some(tab) = tab_request {
        document.active_tab = tab;
        ui.ctx().request_repaint();
    }
    if let Some(page) = backstage_request {
        document.open_backstage(page);
        ui.ctx().request_repaint();
        return None;
    }
    if document.backstage.is_some() {
        ui.ctx().request_repaint();
        return None;
    }

    // Status bar: status, real LOK page/word callbacks, real zoom controls, language and dirty state.
    let mut language_change: Option<String> = None;
    let mut autosave_toggle = false;
    let autosave_on = document.autosave_enabled();
    egui::Panel::bottom(("pho-docs-doc-status", &document.session_id)).exact_size(theme::size::STATUS_BAR).show_separator_line(true).show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            let status = document.status.clone().unwrap_or_else(|| i18n::t("Ready").to_owned());
            ui.label(status);
            ui.separator();
            let page = document.page_number.map_or_else(|| "—".to_owned(), |page| page.to_string());
            ui.label(i18n::tf("Page {page}", &[("page", &page)]));
            ui.separator();
            let words = document.word_count.map_or_else(|| "—".to_owned(), |words| words.to_string());
            ui.label(i18n::tf("Words: {count}", &[("count", &words)]));
            ui.separator();
            let percent = (document.zoom * 100.0).round() as i32;
            let percent_text = percent.to_string();
            ui.label(i18n::tf("Zoom {percent}%", &[("percent", &percent_text)]));
            let zoom_field = pho_ui::form::SliderField::new(i18n::t("Zoom"), Bind::given(f64::from(document.zoom) * 100.0), 50.0..=300.0)
                .step(1.0)
                .layout(pho_ui::form::SliderFieldLayout::Inline)
                .unit_kind(pho_ui::runtime::env::UnitKind::Percent)
                .short(true)
                .id_salt(("pho-docs-zoom", &document.session_id))
                .show(ui);
            if let Some(next) = zoom_field.value().copied() {
                let next = (next / 100.0).clamp(0.5, 3.0) as f32;
                if (next - document.zoom).abs() > 0.0005 {
                    document.zoom = next;
                    document.clear_zoom_preset();
                    ui.ctx().request_repaint();
                }
            }
            for (label, preset, active) in [
                (i18n::t("Page Width"), Some(ZoomPreset::PageWidth), document.zoom_preset == Some(ZoomPreset::PageWidth)),
                (i18n::t("Fit Page"), Some(ZoomPreset::WholePage), document.zoom_preset == Some(ZoomPreset::WholePage)),
                ("100%", None, document.zoom_preset.is_none() && (document.zoom - 1.0).abs() < 0.001),
            ] {
                let variant = if active { Variant::PRIMARY } else { Variant::GHOST };
                if button(ui, label, variant) {
                    match preset {
                        Some(preset) => document.set_zoom_preset(preset),
                        None => document.reset_zoom(),
                    }
                    ui.ctx().request_repaint();
                }
            }
            if let Some(chars) = document.char_count {
                ui.separator();
                let text = chars.to_string();
                ui.label(i18n::tf("Characters: {count}", &[("count", &text)]));
            }
            let fallback_label = if document.text_fallback { i18n::t("Leave text mode") } else { i18n::t("Text mode") };
            let fallback_variant = if document.text_fallback { Variant::PRIMARY } else { Variant::GHOST };
            if button(ui, fallback_label, fallback_variant) {
                if document.text_fallback {
                    document.leave_text_fallback();
                } else if let Err(error) = document.load_text_fallback() {
                    document.handle_error(error);
                }
                ui.ctx().request_repaint();
            }
            ui.separator();
            let language = i18n::language();
            let next_language = if language == "vi" { "en" } else { "vi" };
            let language_label = if language == "vi" { i18n::t("Tiếng Việt") } else { i18n::t("English") };
            let output = Button::new(language_label).variant(Variant::GHOST).size(ControlSize::Sm).show(ui);
            let clicked = output.clicked();
            output.response.on_hover_text(i18n::t("Language"));
            if clicked {
                language_change = Some(next_language.to_owned());
            }
            ui.separator();
            let autosave_label = if autosave_on { i18n::t("AutoSave: On") } else { i18n::t("AutoSave: Off") };
            let autosave_button = Button::new(autosave_label).variant(Variant::GHOST).size(ControlSize::Sm).show(ui);
            let autosave_clicked = autosave_button.clicked();
            autosave_button.response.on_hover_text(i18n::t("Local recovery-draft autosave (no cloud AutoSave)"));
            if autosave_clicked {
                autosave_toggle = true;
            }
            ui.separator();
            let state_label = if document.is_dirty() {
                if document.recovery_draft_present {
                    i18n::t("Modified — recovery draft saved")
                } else if autosave_on {
                    i18n::t("Modified — AutoSave on")
                } else {
                    i18n::t("Modified — AutoSave off")
                }
            } else {
                i18n::t("Saved")
            };
            ui.label(state_label);
            if document.tile_truncated {
                ui.separator();
                ui.label(RichText::new(i18n::t("Only part of the document is rendered (tile limit).")).color(tokens.text_secondary));
            }
        });
    });

    if autosave_toggle {
        let prefs = Arc::clone(&document.prefs);
        let root = document.file_root.clone();
        let mut status = document.status.clone();
        update_preferences(&prefs, root.as_deref(), &mut status, |next| next.autosave = !next.autosave);
        document.status = status;
        ui.ctx().request_repaint();
    }
    if let Some(language) = language_change {
        let prefs = Arc::clone(&document.prefs);
        let root = document.file_root.clone();
        let mut status = document.status.clone();
        update_preferences(&prefs, root.as_deref(), &mut status, |next| next.language = Some(language.clone()));
        document.status = status;
        apply_language_preference(Some(&language), ui.ctx());
    }
    if !compact_chrome && document.nav_open {
        egui::Panel::left(("pho-docs-nav-pane", &document.session_id))
            .exact_size(theme::size::NAV)
            .resizable(false)
            .show_separator_line(true)
            .show(ui, |ui| render_navigation_pane(document, ui));
    }
    if !compact_chrome && document.styles_open {
        egui::Panel::right(("pho-docs-styles-pane", &document.session_id))
            .exact_size(theme::size::NAV)
            .resizable(false)
            .show_separator_line(true)
            .show(ui, |ui| render_styles_pane(document, ui, &mut toolbar));
    }
    if let Some(action) = toolbar
        && let Some(close) = apply_toolbar_action(document, action, ui.ctx())
    {
        return Some(close);
    }

    let mut canvas_action: Option<DocAction> = None;
    egui::CentralPanel::default().frame(egui::Frame::new().fill(tokens.surface)).show(ui, |ui| {
        if document.outline_view {
            render_outline_view(document, ui);
        } else if document.draft_view {
            render_draft_view(document, ui);
        } else if document.text_fallback {
            render_text_fallback(document, ui);
        } else {
            canvas_action = render_canvas(document, ui);
        }
    });

    if document.repaint_requested {
        document.repaint_requested = false;
        ui.ctx().request_repaint();
    }
    run_autosave_if_due(document, ui);
    if let Some(action) = canvas_action {
        return Some(action);
    }
    if let Some(target) = window_focus {
        return Some(DocAction::Focus(target));
    }
    show_overlays(document, ui)
}

fn render_find_bar(document: &mut DocumentWindow, ui: &mut Ui, action: &mut Option<FindAction>) {
    let tokens = theme::tokens(ui);
    let mut focused = false;
    egui::Panel::top(("pho-docs-find-bar", &document.session_id)).show_separator_line(true).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(i18n::t("Find")).strong().color(tokens.text_primary));
            let query = ui.add(egui::TextEdit::singleline(&mut document.find_query).desired_width(180.0).hint_text(i18n::t("Find text")));
            if document.find_focus_query {
                query.request_focus();
                document.find_focus_query = false;
            }
            if query.has_focus() {
                focused = true;
            }
            if button(ui, i18n::t("Previous"), Variant::GHOST) {
                *action = Some(FindAction::Previous);
            }
            if button(ui, i18n::t("Next"), Variant::GHOST) {
                *action = Some(FindAction::Next);
            }
            if document.find_replace {
                ui.separator();
                ui.label(RichText::new(i18n::t("Replace")).color(tokens.text_secondary));
                let replacement =
                    ui.add(egui::TextEdit::singleline(&mut document.find_replacement).desired_width(180.0).hint_text(i18n::t("Replace with")));
                if replacement.has_focus() {
                    focused = true;
                }
                if button(ui, i18n::t("Replace"), Variant::GHOST) {
                    *action = Some(FindAction::Replace);
                }
                if button(ui, i18n::t("Replace All"), Variant::GHOST) {
                    *action = Some(FindAction::ReplaceAll);
                }
            }
            if button(ui, i18n::t("Close"), Variant::GHOST) {
                *action = Some(FindAction::Close);
            }
            if focused {
                if ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    *action = Some(if ui.input(|input| input.modifiers.shift) { FindAction::Previous } else { FindAction::Next });
                }
                if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                    *action = Some(FindAction::Close);
                }
            }
            if let Some(status) = &document.find_status {
                ui.separator();
                ui.label(RichText::new(status).color(tokens.text_secondary));
            }
        });
    });
    document.find_text_focused = focused;
}

fn apply_find_action(document: &mut DocumentWindow, action: FindAction) {
    let result = match action {
        FindAction::Next => document.find_next(false).map(|_| ()),
        FindAction::Previous => document.find_next(true).map(|_| ()),
        FindAction::Replace => document.replace_current().map(|_| ()),
        FindAction::ReplaceAll => document.replace_all(),
        FindAction::Close => {
            document.close_find();
            Ok(())
        }
    };
    if let Err(error) = result {
        document.handle_error(error);
    } else if !matches!(action, FindAction::Close) {
        paint_if_needed(document);
    }
}

fn show_backstage(document: &mut DocumentWindow, page: BackstagePage, ui: &mut Ui, menu: &WindowMenu) -> Option<DocAction> {
    let tokens = theme::tokens(ui);
    let mut leave = false;
    let mut new_page: Option<BackstagePage> = None;
    let mut focus: Option<WindowId> = None;
    let mut action: Option<DocAction> = None;

    egui::Panel::top(("pho-docs-backstage-top", &document.session_id)).exact_size(theme::size::TOP_BAR).show_separator_line(false).show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            if button(ui, i18n::t("Back"), Variant::GHOST) {
                leave = true;
            }
            ui.add_space(theme::spacing::MD);
            ui.label(RichText::new(i18n::t("File")).strong().color(tokens.text_primary));
            ui.separator();
            ui.label(RichText::new(&document.name).color(tokens.text_secondary));
        });
    });
    if leave {
        document.leave_backstage();
        return None;
    }

    egui::Panel::left(("pho-docs-backstage-nav", &document.session_id)).exact_size(theme::size::NAV).resizable(false).show_separator_line(true).show(
        ui,
        |ui| {
            ui.add_space(theme::spacing::SM);
            ui.vertical(|ui| {
                let state = CommandState::for_document(document);
                for entry in BackstagePage::ALL {
                    let availability = backstage_availability(entry, state);
                    let enabled = matches!(availability, Availability::Enabled);
                    let variant = if entry == page { Variant::PRIMARY } else { Variant::GHOST };
                    let response = ui.add_enabled_ui(enabled, |ui| button(ui, entry.label(), variant));
                    let tooltip = match availability {
                        Availability::Disabled(reason) => reason.to_owned(),
                        Availability::Enabled => entry.label().to_owned(),
                    };
                    response.response.on_hover_text(tooltip);
                    if response.inner && enabled {
                        new_page = Some(entry);
                    }
                }
            });
        },
    );
    if let Some(next) = new_page {
        document.open_backstage(next);
        ui.ctx().request_repaint();
        return None;
    }

    let options_prefs = Arc::clone(&document.prefs);
    let options_root = document.file_root.clone();
    let mut options_page = document.options_page;
    let mut options_status = document.status.clone();
    let mut ruler_change: Option<bool> = None;
    let options_ctx = ui.ctx().clone();
    let (pinned_paths, recent_paths) = if page == BackstagePage::Recent {
        document.file_root.as_deref().map(|root| (state::load_pinned(root), state::load_recent(root))).unwrap_or_default()
    } else {
        (Vec::new(), Vec::new())
    };
    let snapshot_root = document.version_root().to_path_buf();
    let snapshot_doc = document.destination_path().to_path_buf();
    let snapshots = if page == BackstagePage::Info { versions::list_snapshots(&snapshot_root, &snapshot_doc) } else { Vec::new() };

    egui::CentralPanel::default().frame(egui::Frame::new().fill(tokens.surface)).show(ui, |ui| {
        ui.add_space(theme::spacing::XL);
        ui.heading(page.label());
        ui.add_space(theme::spacing::SM);
        match page {
            BackstagePage::Home => {
                ui.label(
                    RichText::new(i18n::t("Backstage is the File view: open, save, export and see document information."))
                        .color(tokens.text_secondary),
                );
                ui.add_space(theme::spacing::MD);
                if button(ui, i18n::t("Back to document"), Variant::PRIMARY) {
                    leave = true;
                }
            }
            BackstagePage::New => {
                ui.label(
                    RichText::new(i18n::t("Create a blank local document; Save As chooses where it is written."))
                        .color(tokens.text_secondary),
                );
                ui.add_space(theme::spacing::MD);
                if button(ui, i18n::t("Blank document"), Variant::PRIMARY) {
                    action = Some(DocAction::NewBlank);
                }
                ui.add_space(theme::spacing::SM);
                ui.label(RichText::new(i18n::t("Local sample gallery (bundled sample/p0 files only)")).strong().color(tokens.text_primary));
                let samples = local_samples();
                if samples.is_empty() {
                    ui.label(RichText::new(i18n::t("No local sample documents are available.")).color(tokens.text_secondary));
                }
                for entry in samples {
                    ui.horizontal(|ui| {
                        ui.label(&entry.name);
                        ui.label(RichText::new(entry.format).color(tokens.text_secondary));
                        if button(ui, i18n::t("Preview"), Variant::GHOST) {
                            document.sample_preview = Some(entry.path.clone());
                        }
                        if button(ui, i18n::t("Open"), Variant::GHOST) {
                            action = Some(DocAction::OpenPath(entry.path.clone()));
                        }
                    });
                }
                if let Some(selected) = &document.sample_preview
                    && let Some(entry) = samples.iter().find(|entry| &entry.path == selected)
                {
                    ui.separator();
                    ui.label(RichText::new(i18n::t("Sample preview")).strong().color(tokens.text_primary));
                    ui.label(&entry.name);
                    ui.label(RichText::new(sample_details(entry)).color(tokens.text_secondary));
                }
            }
            BackstagePage::Open => {
                ui.label(RichText::new(i18n::t("Open a document from its absolute path.")).color(tokens.text_secondary));
                ui.add_space(theme::spacing::SM);
                ui.label(RichText::new(i18n::t("Document path")).strong().color(tokens.text_primary));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut document.backstage_open_path)
                            .desired_width(520.0)
                            .hint_text(i18n::t("Absolute path to an ODT, DOCX, RTF or TXT file")),
                    );
                    if button(ui, i18n::t("Open"), Variant::PRIMARY) {
                        let trimmed = document.backstage_open_path.trim().to_owned();
                        if trimmed.is_empty() {
                            document.dialog = Some(Notice {
                                title: i18n::t("No document path").to_owned(),
                                body: i18n::t("Enter the absolute path of an ODT, DOCX, RTF or TXT document.").to_owned(),
                            });
                        } else {
                            action = Some(DocAction::OpenPath(PathBuf::from(trimmed)));
                        }
                    }
                });
            }
            BackstagePage::Recent => {
                ui.label(RichText::new(i18n::t("Open documents")).strong().color(tokens.text_primary));
                for entry in menu.entries() {
                    let label = if entry.dirty { format!("{} *", entry.title) } else { entry.title.clone() };
                    let variant = if menu.entries().first().is_some_and(|first| first.id == entry.id) { Variant::PRIMARY } else { Variant::GHOST };
                    if button(ui, &label, variant) {
                        focus = Some(entry.id);
                    }
                }
                for (title, paths) in [(i18n::t("Pinned"), &pinned_paths), (i18n::t("Recent"), &recent_paths)] {
                    if paths.is_empty() {
                        continue;
                    }
                    ui.add_space(theme::spacing::SM);
                    ui.label(RichText::new(title).strong().color(tokens.text_primary));
                    for path in paths {
                        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("?").to_owned();
                        let response = ui.add_enabled_ui(!document.core_crashed, |ui| button(ui, &name, Variant::GHOST));
                        response.response.on_hover_text(path.to_string_lossy());
                        if response.inner && !document.core_crashed {
                            action = Some(DocAction::OpenPath(path.clone()));
                        }
                    }
                }
            }
            BackstagePage::Info => {
                ui.label(RichText::new(&document.name).strong().color(tokens.text_primary));
                ui.label(RichText::new(document.destination_display()).color(tokens.text_secondary));
                ui.add_space(theme::spacing::SM);
                ui.label(if document.is_dirty() { i18n::t("Modified") } else { i18n::t("Saved") });
                ui.add_space(theme::spacing::MD);
                ui.heading(i18n::t("Inspect Document"));
                ui.label(i18n::tf("Name: {value}", &[("value", &document.name)]));
                let destination = document.destination_display();
                ui.label(i18n::tf("Location: {value}", &[("value", &destination)]));
                let width = document.document_width_px.to_string();
                let height = document.document_height_px.to_string();
                ui.label(i18n::tf("Page size: {width} × {height} px", &[("width", &width), ("height", &height)]));
                let pages = document.page_number.map_or_else(|| i18n::t("not reported").to_owned(), |pages| pages.to_string());
                ui.label(i18n::tf("Pages: {value}", &[("value", &pages)]));
                let words = document.word_count.map_or_else(|| i18n::t("not reported").to_owned(), |words| words.to_string());
                ui.label(i18n::tf("Words: {value}", &[("value", &words)]));
                let core = if document.core_crashed { i18n::t("stopped") } else { i18n::t("running") };
                ui.label(i18n::tf("Document core: {value}", &[("value", core)]));
                ui.add_space(theme::spacing::MD);
                ui.heading(i18n::t("Properties"));
                let blocker = i18n::t("Document properties are unavailable: pinned LibreOfficeKit exposes no ODT metadata read/write API.");
                ui.label(RichText::new(blocker).color(tokens.text_secondary));
                let disabled = ui.add_enabled_ui(false, |ui| {
                    for field in [i18n::t("Title"), i18n::t("Author"), i18n::t("Subject"), i18n::t("Tags")] {
                        ui.horizontal(|ui| {
                            ui.label(field);
                            ui.label("—");
                        });
                    }
                });
                disabled.response.on_hover_text(blocker);
                ui.add_space(theme::spacing::MD);
                ui.heading(i18n::t("Version History"));
                ui.label(
                    RichText::new(i18n::t(
                        "Local snapshots are created on a user Save or on request; only the newest 10 per document and 50 total are kept under the private state area.",
                    ))
                    .color(tokens.text_secondary),
                );
                if document.is_untitled() {
                    ui.label(RichText::new(i18n::t("Save As this new document before creating or restoring snapshots.")).color(tokens.text_secondary));
                } else if document.is_dirty() {
                    let note = i18n::t("Save the document first; snapshots capture the saved file on disk.");
                    ui.label(RichText::new(note).color(tokens.text_secondary));
                    let disabled = ui.add_enabled_ui(false, |ui| button(ui, i18n::t("Create snapshot of saved file"), Variant::PRIMARY));
                    disabled.response.on_hover_text(note);
                } else if document.can_create_snapshot()
                    && button(ui, i18n::t("Create snapshot of saved file"), Variant::PRIMARY)
                {
                    match versions::create_snapshot(&snapshot_root, &snapshot_doc) {
                        Ok(versions::SnapshotOutcome::Created { info, cleanup_warning }) => {
                            document.status = Some(match cleanup_warning {
                                Some(detail) => i18n::tf("Version snapshot created, but cleanup failed: {detail}", &[("detail", &detail)]),
                                None => i18n::tf("Version snapshot created: {name}", &[("name", &info.file_name)]),
                            });
                        }
                        Ok(versions::SnapshotOutcome::SkippedLarge { .. }) => {
                            document.status = Some(i18n::t("Version snapshot skipped: file is larger than the 64 MiB snapshot cap.").to_owned());
                        }
                        Err(error) => {
                            document.dialog = Some(Notice { title: i18n::t("Version snapshot failed").to_owned(), body: error });
                        }
                    }
                }
                if snapshots.is_empty() {
                    ui.label(RichText::new(i18n::t("No version snapshots for this document.")).color(tokens.text_secondary));
                } else {
                    for snapshot in &snapshots {
                        ui.horizontal(|ui| {
                            ui.label(&snapshot.file_name);
                            let bytes = snapshot.bytes.to_string();
                            ui.label(RichText::new(i18n::tf("{size} bytes", &[("size", &bytes)])).color(tokens.text_secondary));
                            if button(ui, i18n::t("Restore as copy"), Variant::GHOST) {
                                match versions::restore_copy(&snapshot_root, &snapshot_doc, &snapshot.file_name) {
                                    Ok(path) => action = Some(DocAction::OpenPath(path)),
                                    Err(error) => {
                                        document.dialog = Some(Notice { title: i18n::t("Restore from snapshot failed").to_owned(), body: error });
                                    }
                                }
                            }
                        });
                    }
                }
            }
            BackstagePage::Save => {
                if document.is_untitled() {
                    ui.label(
                        RichText::new(i18n::t("A new blank document needs a Save As destination before it can be saved."))
                            .color(tokens.text_secondary),
                    );
                    ui.add_space(theme::spacing::MD);
                    if button(ui, i18n::t("Save As"), Variant::PRIMARY) {
                        document.open_backstage(BackstagePage::SaveAs);
                    }
                } else {
                    ui.label(RichText::new(i18n::t("Save changes to the original file.")).color(tokens.text_secondary));
                    ui.add_space(theme::spacing::MD);
                    if button(ui, i18n::t("Save"), Variant::PRIMARY) {
                        match document.save() {
                            Ok(_) => {
                                document.leave_backstage();
                            }
                            Err(error) => {
                                document.handle_error(error);
                            }
                        }
                    }
                }
            }
            BackstagePage::SaveAs | BackstagePage::ExportPdf => {
                render_backstage_path(document, page, ui);
            }
            BackstagePage::Print => {
                ui.label(
                    RichText::new(i18n::t(
                        "Print preview generates a PDF in the per-user state area. The system printer dialog is not wired in this prototype; print that PDF from your OS.",
                    ))
                    .color(tokens.text_secondary),
                );
                ui.add_space(theme::spacing::MD);
                if button(ui, i18n::t("Generate PDF preview"), Variant::PRIMARY) {
                    let preview = document.state_area_root().join(format!("print-preview-{}.pdf", document.session_id));
                    if let Err(error) = document.generate_print_preview(&preview) {
                        document.handle_error(error);
                    }
                }
                if button(ui, i18n::t("Export PDF…"), Variant::GHOST) {
                    document.open_backstage(BackstagePage::ExportPdf);
                }
                if let Some(preview) = &document.print_preview {
                    ui.add_space(theme::spacing::SM);
                    let path = preview.to_string_lossy();
                    ui.label(i18n::tf("PDF preview: {path}", &[("path", &path)]));
                }
            }
            BackstagePage::Options => {
                let mut ruler_callback = |value: bool| ruler_change = Some(value);
                render_options_page(
                    ui,
                    &mut options_page,
                    &options_prefs,
                    options_root.as_deref(),
                    &mut options_status,
                    &options_ctx,
                    &mut ruler_callback,
                );
            }
        }
    });

    document.options_page = options_page;
    if options_status != document.status {
        document.status = options_status;
    }
    if let Some(value) = ruler_change {
        document.ruler_open = value;
    }
    if leave {
        document.leave_backstage();
    }
    if let Some(id) = focus {
        action = Some(DocAction::Focus(id));
    }
    action
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SampleEntry {
    path: PathBuf,
    name: String,
    format: &'static str,
    bytes: u64,
}

fn sample_entry(path: &Path) -> Option<SampleEntry> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 10 * 1024 * 1024 {
        return None;
    }
    let format = match path.extension().and_then(|ext| ext.to_str()) {
        Some("odt") => "ODT",
        Some("docx") => "DOCX",
        Some("rtf") => "RTF",
        Some("txt") => "TXT",
        _ => return None,
    };
    let name = path.file_name()?.to_str()?.to_owned();
    Some(SampleEntry { path: path.to_path_buf(), name, format, bytes: meta.len() })
}

fn sample_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = env_path("PHO_DOCS_SAMPLE_DIR") {
        dirs.push(dir);
    }
    if let Some(file) = env_path("PHO_DOCS_SAMPLE")
        && let Some(parent) = file.parent()
    {
        dirs.push(parent.to_path_buf());
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for relative in ["sample/p0", "share/pho-docs/sample/p0", "../share/pho-docs/sample/p0", "../Resources/sample/p0"] {
            dirs.push(dir.join(relative));
        }
    }
    if let Some(root) = Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent) {
        dirs.push(root.join("sample").join("p0"));
    }
    dirs
}

fn local_samples() -> &'static [SampleEntry] {
    static SAMPLES: OnceLock<Vec<SampleEntry>> = OnceLock::new();
    SAMPLES
        .get_or_init(|| {
            for dir in sample_dirs() {
                let Ok(meta) = std::fs::symlink_metadata(&dir) else { continue };
                if meta.file_type().is_symlink() || !meta.is_dir() {
                    continue;
                }
                let Ok(entries) = std::fs::read_dir(&dir) else { continue };
                let mut samples: Vec<SampleEntry> = entries.filter_map(|entry| entry.ok()).filter_map(|entry| sample_entry(&entry.path())).collect();
                if !samples.is_empty() {
                    samples.sort_by(|a, b| a.name.cmp(&b.name));
                    return samples;
                }
            }
            Vec::new()
        })
        .as_slice()
}

fn sample_details(entry: &SampleEntry) -> String {
    let path = entry.path.to_string_lossy();
    let size = entry.bytes.to_string();
    i18n::tf("{format}, {size} bytes — {path}", &[("format", entry.format), ("size", &size), ("path", &path)])
}

fn update_preferences(
    prefs: &Arc<Mutex<UiPreferences>>,
    file_root: Option<&Path>,
    status: &mut Option<String>,
    change: impl FnOnce(&mut UiPreferences),
) -> Option<UiPreferences> {
    let mut guard = prefs.lock().unwrap_or_else(|poison| poison.into_inner());
    let mut next = guard.clone();
    change(&mut next);
    if next == *guard {
        return None;
    }
    let saved = match file_root {
        Some(root) => state::save_preferences(root, &next),
        None => Err(i18n::t("UI preferences cannot be saved: a private state directory is unavailable.").to_owned()),
    };
    if let Err(error) = saved {
        *status = Some(error);
        return None;
    }
    *guard = next.clone();
    Some(next)
}

fn apply_language_preference(language: Option<&str>, ctx: &egui::Context) {
    match language {
        Some("vi") => {
            if i18n::set_language("vi") {
                crate::install_ui_fonts(ctx, "vi");
            }
        }
        Some("en") => {
            if i18n::set_language("en") {
                crate::install_ui_fonts(ctx, "en");
            }
        }
        _ => {
            i18n::use_system_language();
            crate::install_ui_fonts(ctx, i18n::language());
        }
    }
    ctx.request_repaint();
}

fn render_options_page(
    ui: &mut Ui,
    page: &mut OptionsPage,
    prefs: &Arc<Mutex<UiPreferences>>,
    file_root: Option<&Path>,
    status: &mut Option<String>,
    ctx: &egui::Context,
    on_ruler: &mut dyn FnMut(bool),
) {
    let tokens = theme::tokens(ui);
    ui.horizontal_wrapped(|ui| {
        for entry in OptionsPage::ALL {
            let enabled = entry.disabled_reason().is_none();
            let variant = if entry == *page { Variant::PRIMARY } else { Variant::GHOST };
            let response = ui.add_enabled_ui(enabled, |ui| button(ui, entry.label(), variant));
            if let Some(reason) = entry.disabled_reason() {
                response.response.on_hover_text(reason);
            }
            if response.inner && enabled {
                *page = entry;
            }
        }
    });
    ui.separator();
    if let Some(message) = status.as_deref() {
        ui.label(RichText::new(message).color(tokens.text_secondary));
    }
    if let Some(reason) = page.disabled_reason() {
        ui.label(RichText::new(reason).color(tokens.text_secondary));
        return;
    }
    let current = prefs.lock().unwrap_or_else(|poison| poison.into_inner()).clone();
    match *page {
        OptionsPage::General => {
            ui.label(RichText::new(i18n::t("Local-first prototype: document processing runs through the bundled LibreOfficeKit core; no network access, accounts or automatic macros.")).color(tokens.text_secondary));
            ui.label(RichText::new(i18n::t("On Unix, preferences and lists are stored only under the per-user state directory with private permissions (0700 directory, 0600 files, bounded size); other platforms use the per-user state directory ACLs until platform hardening.")).color(tokens.text_secondary));
        }
        OptionsPage::Display => {
            let ruler_default = current.ruler_default;
            let shown = pho_ui::choice::Checkbox::new(Bind::given(ruler_default))
                .label(i18n::t("Show ruler by default"))
                .id_salt("pho-docs-ruler-default")
                .show(ui);
            let next = shown.value().copied().unwrap_or(ruler_default);
            if next != ruler_default && update_preferences(prefs, file_root, status, |prefs| prefs.ruler_default = next).is_some() {
                on_ruler(next);
            }
            ui.label(RichText::new(i18n::t("Zoom presets (Page Width, Fit Page, 100%) are on the status bar.")).color(tokens.text_secondary));
        }
        OptionsPage::Save => {
            let autosave = current.autosave;
            let shown = pho_ui::choice::Checkbox::new(Bind::given(autosave))
                .label(i18n::t("Enable local recovery autosave"))
                .id_salt("pho-docs-options-autosave")
                .show(ui);
            let next = shown.value().copied().unwrap_or(autosave);
            if next != autosave {
                update_preferences(prefs, file_root, status, |next_prefs| next_prefs.autosave = next);
            }
            ui.label(RichText::new(i18n::t("Saving is explicit: Save writes to the document path; a new document uses Save As. Autosave updates only the private recovery draft; no cloud AutoSave is used.")).color(tokens.text_secondary));
            ui.label(
                RichText::new(i18n::t("Save locations, backup copies and cloud storage are not part of this local-first prototype."))
                    .color(tokens.text_secondary),
            );
        }
        OptionsPage::Language => {
            ui.label(RichText::new(i18n::t("Interface language")).strong().color(tokens.text_primary));
            ui.horizontal_wrapped(|ui| {
                for (label, value) in [(i18n::t("System"), None), (i18n::t("English"), Some("en")), (i18n::t("Tiếng Việt"), Some("vi"))] {
                    let active = current.language.as_deref() == value;
                    let variant = if active { Variant::PRIMARY } else { Variant::GHOST };
                    if button(ui, label, variant) {
                        update_preferences(prefs, file_root, status, |next| next.language = value.map(str::to_owned));
                        apply_language_preference(value, ctx);
                    }
                }
            });
            ui.label(RichText::new(i18n::t("The language choice is saved locally and applied immediately.")).color(tokens.text_secondary));
        }
        OptionsPage::Keyboard => {
            let tokens = theme::tokens(ui);
            ui.label(RichText::new(i18n::t("Quick Access Toolbar")).strong().color(tokens.text_primary));
            for command in &current.qat {
                ui.horizontal(|ui| {
                    let label = i18n::t(command_spec(*command).label);
                    ui.label(label);
                    if button(ui, i18n::t("Remove"), Variant::GHOST) {
                        update_preferences(prefs, file_root, status, |next| {
                            next.remove_qat(*command);
                        });
                    }
                });
            }
            if button(ui, i18n::t("Reset Quick Access Toolbar"), Variant::GHOST) {
                update_preferences(prefs, file_root, status, |next| next.qat = UiPreferences::default().qat);
            }
            ui.separator();
            let at_limit = current.qat.len() >= state::MAX_QAT;
            ui.label(
                RichText::new(i18n::tf("Add a command (maximum {count})", &[("count", &state::MAX_QAT.to_string())])).color(tokens.text_secondary),
            );
            egui::ScrollArea::vertical().id_salt("pho-docs-options-qat-add").max_height(180.0).auto_shrink([false, true]).show(ui, |ui| {
                for spec in crate::commands::COMMAND_SPECS {
                    if !spec.implemented || current.qat.contains(&spec.id) || !command_actionable(spec.id) {
                        continue;
                    }
                    let enabled = !at_limit;
                    let response = ui.add_enabled_ui(enabled, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(i18n::t(spec.label));
                            button(ui, i18n::t("Add"), Variant::GHOST)
                        })
                    });
                    if response.inner.inner {
                        update_preferences(prefs, file_root, status, |next| {
                            next.add_qat(spec.id);
                        });
                    }
                }
            });
            ui.label(
                RichText::new(i18n::t("Quick Access Toolbar changes apply to open document windows and are saved locally."))
                    .color(tokens.text_secondary),
            );
        }
        OptionsPage::Proofing => {
            let reason = i18n::t("Local proofing is unavailable: no offline dictionary engine is wired and network proofing is never used.");
            ui.label(RichText::new(reason).color(tokens.text_secondary));
            let disabled = ui.add_enabled_ui(false, |ui| {
                pho_ui::choice::Checkbox::new(Bind::given(false))
                    .label(i18n::t("Check spelling and grammar while typing"))
                    .id_salt("pho-docs-options-proofing")
                    .show(ui)
            });
            disabled.response.on_hover_text(reason);
        }
        OptionsPage::CustomizeRibbon => {
            ui.label(RichText::new(i18n::t("Visible ribbon tabs")).strong().color(tokens.text_primary));
            for (key, label) in [
                ("Insert", i18n::t("Insert")),
                ("Layout", i18n::t("Layout")),
                ("References", i18n::t("References")),
                ("Review", i18n::t("Review")),
                ("View", i18n::t("View")),
            ] {
                let visible = !current.hidden_tabs.iter().any(|hidden| hidden == key);
                let shown = pho_ui::choice::Checkbox::new(Bind::given(visible))
                    .label(i18n::tf("Show {tab} tab", &[("tab", label)]))
                    .id_salt(("pho-docs-options-tab", key))
                    .show(ui);
                let next = shown.value().copied().unwrap_or(visible);
                if next != visible {
                    update_preferences(prefs, file_root, status, |next_prefs| next_prefs.set_tab_hidden(key, !next));
                }
            }
            ui.label(
                RichText::new(i18n::t("Home stays visible; tab changes apply to open document windows and are saved locally."))
                    .color(tokens.text_secondary),
            );
        }
        OptionsPage::TrustCenter => {
            ui.label(RichText::new(i18n::t("Local security model")).strong().color(tokens.text_primary));
            ui.label(
                RichText::new(i18n::t(
                    "Macros are disabled, no network requests are made, and documents are processed by the local LibreOfficeKit core. Cloud accounts, active content and add-ins are not used.",
                ))
                .color(tokens.text_secondary),
            );
        }
        _ => {}
    }
}

fn render_backstage_path(document: &mut DocumentWindow, page: BackstagePage, ui: &mut Ui) {
    let tokens = theme::tokens(ui);
    let hint = i18n::t("Absolute destination path");
    let (submit_label, is_save_as) = match page {
        BackstagePage::SaveAs => (i18n::t("Save"), true),
        _ => (i18n::t("Export PDF"), false),
    };
    let expected = if is_save_as { PathPanelKind::SaveAs } else { PathPanelKind::ExportPdf };
    let needs_panel = !matches!(&document.action_panel, Some(panel) if panel.kind == expected);
    if needs_panel {
        document.prepare_backstage_page(page);
    }
    if !is_save_as {
        ui.label(
            RichText::new(i18n::t("Export format: PDF (implemented). Other export formats and options are planned for P4c3."))
                .color(tokens.text_secondary),
        );
        ui.add_space(theme::spacing::SM);
    }
    let panel = document.action_panel.take();
    if let Some(mut panel) = panel {
        let mut submit = false;
        let mut cancel = false;
        ui.label(RichText::new(i18n::t("Absolute destination path")).color(tokens.text_secondary));
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut panel.text).desired_width(520.0).hint_text(hint));
            if button(ui, submit_label, Variant::PRIMARY) {
                submit = true;
            }
            if button(ui, i18n::t("Cancel"), Variant::GHOST) {
                cancel = true;
            }
        });
        if cancel {
            document.leave_backstage();
        } else if submit {
            let path = PathBuf::from(panel.text.trim());
            let result = if is_save_as { document.save_as(&path).map(|_| ()) } else { document.export_pdf(&path).map(|_| ()) };
            match result {
                Ok(()) => document.leave_backstage(),
                Err(error) => {
                    document.action_panel = Some(panel);
                    document.handle_error(error);
                }
            }
        } else {
            document.action_panel = Some(panel);
        }
    }
}

fn run_autosave_if_due(document: &mut DocumentWindow, ui: &mut Ui) {
    if !document.autosave_enabled() {
        return;
    }
    if let Some(now) = document.last_edit {
        let wait = AUTOSAVE_DELAY.saturating_sub(Instant::now().saturating_duration_since(now));
        ui.ctx().request_repaint_after(wait);
        if let Err(error) = document.autosave_if_due(Instant::now()) {
            document.handle_error(error);
        }
    }
}

fn show_insert_panel(document: &mut DocumentWindow, ui: &mut Ui) {
    let Some(panel) = document.insert_panel.clone() else { return };
    let mut open = true;
    let mut submit = false;
    let mut cancel = false;
    let mut edited = panel.clone();
    let title = match panel {
        InsertPanel::Table { .. } => i18n::t("Insert Table"),
        InsertPanel::Picture { .. } => i18n::t("Insert Picture"),
    };
    let _shown = Dialog::new(title).pad(Pad::Control).opened(Bind::bound(&mut open)).show(ui, |ui, _cx| {
        let measuring = pho_ui::runtime::measure::active(ui.ctx());
        let draw = |ui: &mut Ui, edited: &mut InsertPanel, submit: &mut bool, cancel: &mut bool| {
            match edited {
                InsertPanel::Table { rows, columns } => {
                    ui.label(i18n::t("Rows (1-20)"));
                    ui.add(egui::TextEdit::singleline(rows).desired_width(80.0));
                    ui.label(i18n::t("Columns (1-20)"));
                    ui.add(egui::TextEdit::singleline(columns).desired_width(80.0));
                }
                InsertPanel::Picture { path } => {
                    ui.label(i18n::t("Local image path (PNG/JPEG/GIF/BMP, absolute, <=10 MiB)"));
                    ui.add(egui::TextEdit::singleline(path).desired_width(480.0).hint_text(i18n::t("Absolute image path")));
                    ui.label(
                        RichText::new(i18n::t("The image is copied into the private session before insertion."))
                            .color(theme::tokens(ui).text_secondary),
                    );
                }
            }
            ui.add_space(theme::spacing::MD);
            ui.horizontal(|ui| {
                if button(ui, i18n::t("Insert"), Variant::PRIMARY) {
                    *submit = true;
                }
                if button(ui, i18n::t("Cancel"), Variant::GHOST) {
                    *cancel = true;
                }
            });
        };
        if measuring {
            ui.push_id("measuring", |ui| {
                let mut ignored_submit = false;
                let mut ignored_cancel = false;
                draw(ui, &mut edited, &mut ignored_submit, &mut ignored_cancel);
            });
        } else {
            draw(ui, &mut edited, &mut submit, &mut cancel);
        }
        let _ = ui.allocate_space(egui::vec2(1.0, theme::spacing::MD));
    });
    if cancel || (!open && !submit) {
        document.close_insert_panel();
        return;
    }
    if !submit {
        document.insert_panel = Some(edited);
        return;
    }
    let result = match &edited {
        InsertPanel::Table { rows, columns } => match (rows.trim().parse::<u32>(), columns.trim().parse::<u32>()) {
            (Ok(rows), Ok(columns)) => document.insert_table(columns, rows),
            _ => Err(EngineError::InvalidDocument("table columns and rows must be whole numbers 1..=20".into())),
        },
        InsertPanel::Picture { path } => {
            let trimmed = path.trim();
            if trimmed.is_empty() {
                Err(EngineError::InvalidDocument("image path is empty".into()))
            } else {
                document.insert_picture(Path::new(trimmed))
            }
        }
    };
    match result {
        Ok(()) => {
            document.close_insert_panel();
            paint_if_needed(document);
        }
        Err(error) => {
            document.insert_panel = Some(edited);
            document.handle_error(error);
        }
    }
}

fn show_word_count_dialog(document: &mut DocumentWindow, ui: &mut Ui) -> Option<DocAction> {
    if !document.word_count_dialog {
        return None;
    }
    let mut open = true;
    let mut close_clicked = false;
    let words = document.word_count.map_or_else(|| i18n::t("not reported").to_owned(), |value| value.to_string());
    let chars = document.char_count.map_or_else(|| i18n::t("not reported").to_owned(), |value| value.to_string());
    let page = document.page_number.map_or_else(|| i18n::t("not reported").to_owned(), |value| value.to_string());
    let title = i18n::t("Word Count");
    let _ = Dialog::new(title).pad(Pad::Control).opened(Bind::bound(&mut open)).show(ui, |ui, _cx| {
        let measuring = pho_ui::runtime::measure::active(ui.ctx());
        let draw = |ui: &mut Ui, close_clicked: &mut bool| {
            ui.label(i18n::tf("Words: {value}", &[("value", &words)]));
            ui.label(i18n::tf("Characters: {count}", &[("count", &chars)]));
            ui.label(i18n::tf("Current page: {value}", &[("value", &page)]));
            ui.label(
                RichText::new(i18n::t("Statistics come from local LibreOfficeKit state callbacks; no network or document upload is used."))
                    .color(theme::tokens(ui).text_secondary),
            );
            ui.add_space(theme::spacing::MD);
            if button(ui, i18n::t("Close"), Variant::PRIMARY) {
                *close_clicked = true;
            }
        };
        if measuring {
            ui.push_id("measuring", |ui| {
                let mut ignored = false;
                draw(ui, &mut ignored);
            });
        } else {
            draw(ui, &mut close_clicked);
        }
        let _ = ui.allocate_space(egui::vec2(1.0, theme::spacing::MD));
    });
    if close_clicked || !open {
        document.word_count_dialog = false;
    }
    None
}

fn show_font_paragraph_dialog(document: &mut DocumentWindow, ui: &mut Ui) -> Option<DocAction> {
    if !document.font_paragraph_dialog {
        return None;
    }
    let mut open = true;
    let mut close_clicked = false;
    let mut pending: Option<ToolbarAction> = None;
    let title = i18n::t("Font and Paragraph");
    let _ = Dialog::new(title).pad(Pad::Control).opened(Bind::bound(&mut open)).show(ui, |ui, _cx| {
        let measuring = pho_ui::runtime::measure::active(ui.ctx());
        let draw = |ui: &mut Ui, pending: &mut Option<ToolbarAction>, close_clicked: &mut bool| {
            ui.label(RichText::new(i18n::t("Verified formatting controls")).strong().color(theme::tokens(ui).text_primary));
            ui.horizontal_wrapped(|ui| {
                for id in [
                    CommandId::FontFamily,
                    CommandId::GrowFont,
                    CommandId::ShrinkFont,
                    CommandId::Bold,
                    CommandId::Italic,
                    CommandId::Underline,
                    CommandId::Strikeout,
                    CommandId::SubScript,
                    CommandId::SuperScript,
                    CommandId::FontColor,
                    CommandId::Highlight,
                    CommandId::AlignLeft,
                    CommandId::AlignCenter,
                    CommandId::AlignRight,
                    CommandId::AlignJustify,
                    CommandId::Bullet,
                    CommandId::Numbering,
                    CommandId::IndentDecrease,
                    CommandId::IndentIncrease,
                    CommandId::HangingIndent,
                    CommandId::LineSpacing,
                    CommandId::ParagraphSpacingIncrease,
                    CommandId::ParagraphSpacingDecrease,
                    CommandId::ParagraphStyle,
                    CommandId::ClearFormatting,
                ] {
                    render_command_control(document, ui, id, pending);
                }
            });
            ui.separator();
            ui.label(
                RichText::new(i18n::t(
                    "Absolute font size, first-line/right indent, separate before/after paragraph spacing and At least line spacing stay disabled with blockers in pinned LibreOfficeKit. Styles creation/modification is not offered (P4c1 probe showed no non-interactive effect).",
                ))
                .color(theme::tokens(ui).text_secondary),
            );
            ui.add_space(theme::spacing::MD);
            if button(ui, i18n::t("Close"), Variant::PRIMARY) {
                *close_clicked = true;
            }
        };
        if measuring {
            ui.push_id("measuring", |ui| {
                let mut ignored = None;
                let mut ignored_close = false;
                draw(ui, &mut ignored, &mut ignored_close);
            });
        } else {
            draw(ui, &mut pending, &mut close_clicked);
        }
        let _ = ui.allocate_space(egui::vec2(1.0, theme::spacing::MD));
    });
    if close_clicked || !open {
        document.font_paragraph_dialog = false;
    }
    if let Some(action) = pending
        && let Some(close) = apply_toolbar_action(document, action, ui.ctx())
    {
        return Some(close);
    }
    None
}

fn show_overlays(document: &mut DocumentWindow, ui: &mut Ui) -> Option<DocAction> {
    if document.recovery_dialog {
        match show_recovery_dialog(document, ui) {
            RecoveryReply::Restore => {
                if let Err(error) = document.restore_recovery_draft() {
                    document.handle_error(error);
                }
            }
            RecoveryReply::Discard => {
                if let Err(error) = document.discard_recovery_draft() {
                    document.handle_error(error);
                }
            }
            RecoveryReply::Keep | RecoveryReply::Dismissed => {
                document.recovery_dialog = false;
            }
            RecoveryReply::Open => {}
        }
    }
    if document.close_dialog {
        match show_unsaved_dialog(document, ui) {
            CloseReply::Picked(UnsavedChoice::Save) => {
                document.close_dialog = false;
                if document.is_untitled() {
                    document.open_backstage(BackstagePage::SaveAs);
                    document.status = Some(i18n::t("Choose a destination for the new document (Save As).").to_owned());
                } else {
                    match document.save() {
                        Ok(_) => return Some(DocAction::Close),
                        Err(error) => {
                            document.handle_error(error);
                        }
                    }
                }
            }
            CloseReply::Picked(UnsavedChoice::Discard) => {
                if let Err(error) = document.discard_draft() {
                    document.handle_error(error);
                } else {
                    document.close_dialog = false;
                    return Some(DocAction::Close);
                }
            }
            CloseReply::Picked(UnsavedChoice::Cancel) | CloseReply::Dismissed => {
                document.close_dialog = false;
            }
            CloseReply::Open => {}
        }
    }
    show_insert_panel(document, ui);
    if let Some(close) = show_word_count_dialog(document, ui) {
        return Some(close);
    }
    if let Some(close) = show_font_paragraph_dialog(document, ui) {
        return Some(close);
    }
    if let Some(notice) = document.dialog.clone() {
        let output = Alert::new(notice.title, notice.body).show(ui);
        if output.closed.is_some() {
            document.dialog = None;
        }
    }
    None
}

fn apply_toolbar_action(document: &mut DocumentWindow, action: ToolbarAction, ctx: &egui::Context) -> Option<DocAction> {
    match action {
        ToolbarAction::Save => {
            if document.is_untitled() {
                document.open_backstage(BackstagePage::SaveAs);
            } else if let Err(error) = document.save() {
                document.handle_error(error);
            }
            ctx.request_repaint();
        }
        ToolbarAction::SaveAs => {
            document.open_backstage(BackstagePage::SaveAs);
            ctx.request_repaint();
        }
        ToolbarAction::Undo => run_command(document, ".uno:Undo", None),
        ToolbarAction::Redo => run_command(document, ".uno:Redo", None),
        ToolbarAction::Cut => copy_or_cut_to_clipboard(document, true, ctx),
        ToolbarAction::Copy => copy_or_cut_to_clipboard(document, false, ctx),
        ToolbarAction::Paste => {
            ctx.send_viewport_cmd_to(document.viewport_id, egui::ViewportCommand::RequestPaste);
        }
        ToolbarAction::SelectAll => run_command(document, ".uno:SelectAll", None),
        ToolbarAction::Bold => after_format(document, |d| d.toggle_bold()),
        ToolbarAction::Italic => after_format(document, |d| d.toggle_italic()),
        ToolbarAction::Underline => after_format(document, |d| d.toggle_underline()),
        ToolbarAction::Strikeout => after_format(document, |d| d.toggle_strikeout()),
        ToolbarAction::GrowFont => after_format(document, |d| d.grow_font()),
        ToolbarAction::ShrinkFont => after_format(document, |d| d.shrink_font()),
        ToolbarAction::FontName(name) => after_format(document, |d| d.set_font_name(name)),
        ToolbarAction::FontColor(label, value) => after_format(document, |d| d.set_font_color(label, value)),
        ToolbarAction::Highlight(label, value) => after_format(document, |d| d.set_highlight(label, value)),
        ToolbarAction::Align(alignment) => after_format(document, |d| d.set_alignment(alignment)),
        ToolbarAction::Bullet => after_format(document, |d| d.toggle_bullet()),
        ToolbarAction::Numbering => after_format(document, |d| d.toggle_numbering()),
        ToolbarAction::Style(style) => after_format(document, |d| d.apply_paragraph_style(style)),
        ToolbarAction::LineSpacing(spacing) => after_format(document, |d| d.apply_line_spacing(spacing)),
        ToolbarAction::ZoomOut => {
            document.clear_zoom_preset();
            document.zoom = (document.zoom - 0.1).max(0.5);
            ctx.request_repaint();
        }
        ToolbarAction::ZoomIn => {
            document.clear_zoom_preset();
            document.zoom = (document.zoom + 0.1).min(3.0);
            ctx.request_repaint();
        }
        ToolbarAction::ZoomReset => {
            document.reset_zoom();
            ctx.request_repaint();
        }
        ToolbarAction::ZoomPageWidth => {
            document.set_zoom_preset(ZoomPreset::PageWidth);
            ctx.request_repaint();
        }
        ToolbarAction::ZoomPage => {
            document.set_zoom_preset(ZoomPreset::WholePage);
            ctx.request_repaint();
        }
        ToolbarAction::DiscardDraft => {
            if let Err(error) = document.discard_draft() {
                document.handle_error(error);
            }
        }
        ToolbarAction::Find => {
            document.open_find(false);
            ctx.request_repaint();
        }
        ToolbarAction::Replace => {
            document.open_find(true);
            ctx.request_repaint();
        }
        ToolbarAction::InsertPagebreak => after_format(document, |d| d.insert_page_break()),
        ToolbarAction::ToggleNavPane => {
            if let Err(error) = document.toggle_navigation_pane() {
                document.handle_error(error);
            } else {
                paint_if_needed(document);
            }
            ctx.request_repaint();
        }
        ToolbarAction::ToggleStylesPane => {
            document.toggle_styles_pane();
            ctx.request_repaint();
        }
        ToolbarAction::NewBlank => return Some(DocAction::NewBlank),
        ToolbarAction::PrintPreview => {
            document.open_backstage(BackstagePage::Print);
            ctx.request_repaint();
        }
        ToolbarAction::SubScript => after_format(document, |d| d.toggle_subscript()),
        ToolbarAction::SuperScript => after_format(document, |d| d.toggle_superscript()),
        ToolbarAction::IndentIncrease => after_format(document, |d| d.adjust_indent(true)),
        ToolbarAction::IndentDecrease => after_format(document, |d| d.adjust_indent(false)),
        ToolbarAction::HangingIndent => after_format(document, |d| d.hanging_indent()),
        ToolbarAction::ParagraphSpacingIncrease => after_format(document, |d| d.adjust_paragraph_spacing(true)),
        ToolbarAction::ParagraphSpacingDecrease => after_format(document, |d| d.adjust_paragraph_spacing(false)),
        ToolbarAction::ClearFormatting => after_format(document, |d| d.clear_formatting()),
        ToolbarAction::FormattingMarks => after_format(document, |d| d.toggle_formatting_marks()),
        ToolbarAction::InsertTableDialog => {
            document.open_insert_table();
            ctx.request_repaint();
        }
        ToolbarAction::InsertPictureDialog => {
            document.open_insert_picture();
            ctx.request_repaint();
        }
        ToolbarAction::Orientation(orientation) => after_format(document, |d| d.set_page_orientation(orientation)),
        ToolbarAction::PageSize(size) => after_format(document, |d| d.set_page_size(size)),
        ToolbarAction::ToggleRuler => {
            document.toggle_ruler();
            ctx.request_repaint();
        }
        ToolbarAction::ToggleReadMode => {
            document.read_only_view = !document.read_only_view;
            if document.read_only_view {
                document.focus_mode = false;
                document.outline_view = false;
                document.draft_view = false;
                document.close_command_search();
                document.close_find();
            }
            ctx.request_repaint();
        }
        ToolbarAction::ToggleFocusMode => {
            document.focus_mode = !document.focus_mode;
            if document.focus_mode {
                document.read_only_view = false;
                document.outline_view = false;
                document.draft_view = false;
            }
            ctx.request_repaint();
        }
        ToolbarAction::ToggleVerticalRuler => {
            document.toggle_vertical_ruler();
            ctx.request_repaint();
        }
        ToolbarAction::ToggleOutlineView => {
            if let Err(error) = document.toggle_outline_view() {
                document.handle_error(error);
            } else if document.outline_view {
                document.read_only_view = false;
                document.focus_mode = false;
                document.close_command_search();
                document.close_find();
            }
            ctx.request_repaint();
        }
        ToolbarAction::ToggleDraftView => {
            if let Err(error) = document.toggle_draft_view() {
                document.handle_error(error);
            } else if document.draft_view {
                document.read_only_view = false;
                document.focus_mode = false;
                document.close_command_search();
                document.close_find();
            }
            ctx.request_repaint();
        }
        ToolbarAction::OpenWordCount => {
            document.word_count_dialog = true;
            ctx.request_repaint();
        }
        ToolbarAction::OpenFontParagraph => {
            document.font_paragraph_dialog = true;
            ctx.request_repaint();
        }
    }
    None
}

fn run_command(document: &mut DocumentWindow, command: &str, args: Option<String>) {
    if let Err(error) = document.send_command(command, args) {
        document.handle_error(error);
    } else {
        paint_if_needed(document);
    }
}

fn paint_if_needed(document: &mut DocumentWindow) {
    if !document.needs_paint || document.core_crashed {
        return;
    }
    for _ in 0..2 {
        let before = (document.document_width_px, document.document_height_px);
        if let Err(error) = document.refresh_tiles() {
            document.handle_error(error);
            return;
        }
        if (document.document_width_px, document.document_height_px) == before {
            break;
        }
    }
}

fn after_format(document: &mut DocumentWindow, change: impl FnOnce(&mut DocumentWindow) -> Result<(), EngineError>) {
    if let Err(error) = change(document) {
        document.handle_error(error);
    } else {
        paint_if_needed(document);
    }
}

fn visible_ribbon_tabs(hidden: &[String]) -> Vec<RibbonTab> {
    RibbonTab::ALL.iter().copied().filter(|tab| *tab == RibbonTab::Home || !hidden.iter().any(|entry| entry == tab_name(*tab))).collect()
}

fn tab_name(tab: RibbonTab) -> &'static str {
    match tab {
        RibbonTab::Home => "Home",
        RibbonTab::Insert => "Insert",
        RibbonTab::Layout => "Layout",
        RibbonTab::References => "References",
        RibbonTab::Review => "Review",
        RibbonTab::View => "View",
    }
}

fn tab_key(tab: RibbonTab) -> char {
    match tab {
        RibbonTab::Home => 'H',
        RibbonTab::Insert => 'I',
        RibbonTab::Layout => 'L',
        RibbonTab::References => 'R',
        RibbonTab::Review => 'E',
        RibbonTab::View => 'V',
    }
}

fn toggled(ui: &mut Ui, label: &str, active: bool) -> bool {
    button(ui, label, if active { Variant::PRIMARY } else { Variant::GHOST })
}

fn command_button(ui: &mut Ui, document: &DocumentWindow, id: CommandId, active: bool) -> bool {
    let state = CommandState::for_document(document);
    let availability = command_availability(id, state);
    let enabled = matches!(availability, Availability::Enabled);
    let label = i18n::t(command_spec(id).label);
    let tooltip = command_tooltip(id, state);
    let variant = if active { Variant::PRIMARY } else { Variant::GHOST };
    let response = ui.add_enabled_ui(enabled, |ui| button(ui, label, variant));
    response.response.on_hover_text(tooltip);
    response.inner && enabled
}

fn command_active(document: &DocumentWindow, id: CommandId) -> bool {
    match id {
        CommandId::Bold => document.format.bold,
        CommandId::Italic => document.format.italic,
        CommandId::Underline => document.format.underline,
        CommandId::Strikeout => document.format.strikeout,
        CommandId::AlignLeft => document.format.alignment == Alignment::Left,
        CommandId::AlignCenter => document.format.alignment == Alignment::Center,
        CommandId::AlignRight => document.format.alignment == Alignment::Right,
        CommandId::AlignJustify => document.format.alignment == Alignment::Justify,
        CommandId::SubScript => document.format.subscript,
        CommandId::SuperScript => document.format.superscript,
        CommandId::FormattingMarks => document.format.control_codes,
        CommandId::ToggleNavPane => document.nav_open,
        CommandId::ToggleStylesPane => document.styles_open,
        CommandId::Ruler => document.ruler_open,
        CommandId::ReadMode => document.read_only_view,
        CommandId::FocusMode => document.focus_mode,
        CommandId::VerticalRuler => document.vertical_ruler_open,
        CommandId::OutlineView => document.outline_view,
        CommandId::DraftView => document.draft_view,
        _ => false,
    }
}

fn toolbar_action_for_command(id: CommandId) -> Option<ToolbarAction> {
    Some(match id {
        CommandId::Save => ToolbarAction::Save,
        CommandId::SaveAs => ToolbarAction::SaveAs,
        CommandId::Undo => ToolbarAction::Undo,
        CommandId::Redo => ToolbarAction::Redo,
        CommandId::Cut => ToolbarAction::Cut,
        CommandId::Copy => ToolbarAction::Copy,
        CommandId::Paste => ToolbarAction::Paste,
        CommandId::SelectAll => ToolbarAction::SelectAll,
        CommandId::Bold => ToolbarAction::Bold,
        CommandId::Italic => ToolbarAction::Italic,
        CommandId::Underline => ToolbarAction::Underline,
        CommandId::Strikeout => ToolbarAction::Strikeout,
        CommandId::GrowFont => ToolbarAction::GrowFont,
        CommandId::ShrinkFont => ToolbarAction::ShrinkFont,
        CommandId::AlignLeft => ToolbarAction::Align(Alignment::Left),
        CommandId::AlignCenter => ToolbarAction::Align(Alignment::Center),
        CommandId::AlignRight => ToolbarAction::Align(Alignment::Right),
        CommandId::AlignJustify => ToolbarAction::Align(Alignment::Justify),
        CommandId::Bullet => ToolbarAction::Bullet,
        CommandId::Numbering => ToolbarAction::Numbering,
        CommandId::IndentIncrease => ToolbarAction::IndentIncrease,
        CommandId::IndentDecrease => ToolbarAction::IndentDecrease,
        CommandId::HangingIndent => ToolbarAction::HangingIndent,
        CommandId::ParagraphSpacingIncrease => ToolbarAction::ParagraphSpacingIncrease,
        CommandId::ParagraphSpacingDecrease => ToolbarAction::ParagraphSpacingDecrease,
        CommandId::SubScript => ToolbarAction::SubScript,
        CommandId::SuperScript => ToolbarAction::SuperScript,
        CommandId::ClearFormatting => ToolbarAction::ClearFormatting,
        CommandId::FormattingMarks => ToolbarAction::FormattingMarks,
        CommandId::InsertTable => ToolbarAction::InsertTableDialog,
        CommandId::InsertPicture => ToolbarAction::InsertPictureDialog,
        CommandId::OrientationLandscape => ToolbarAction::Orientation(PageOrientation::Landscape),
        CommandId::OrientationPortrait => ToolbarAction::Orientation(PageOrientation::Portrait),
        CommandId::PageSizeA4 => ToolbarAction::PageSize(PageSize::A4),
        CommandId::PageSizeLetter => ToolbarAction::PageSize(PageSize::Letter),
        CommandId::PageSizeA5 => ToolbarAction::PageSize(PageSize::A5),
        CommandId::PageSizeLegal => ToolbarAction::PageSize(PageSize::Legal),
        CommandId::Ruler => ToolbarAction::ToggleRuler,
        CommandId::ReadMode => ToolbarAction::ToggleReadMode,
        CommandId::FocusMode => ToolbarAction::ToggleFocusMode,
        CommandId::VerticalRuler => ToolbarAction::ToggleVerticalRuler,
        CommandId::OutlineView => ToolbarAction::ToggleOutlineView,
        CommandId::DraftView => ToolbarAction::ToggleDraftView,
        CommandId::WordCountDialog => ToolbarAction::OpenWordCount,
        CommandId::FontParagraphDialog => ToolbarAction::OpenFontParagraph,
        CommandId::ZoomOut => ToolbarAction::ZoomOut,
        CommandId::ZoomIn => ToolbarAction::ZoomIn,
        CommandId::ZoomReset => ToolbarAction::ZoomReset,
        CommandId::ZoomPageWidth => ToolbarAction::ZoomPageWidth,
        CommandId::ZoomPage => ToolbarAction::ZoomPage,
        CommandId::DiscardDraft => ToolbarAction::DiscardDraft,
        CommandId::Find => ToolbarAction::Find,
        CommandId::Replace => ToolbarAction::Replace,
        CommandId::InsertPagebreak => ToolbarAction::InsertPagebreak,
        CommandId::ToggleNavPane => ToolbarAction::ToggleNavPane,
        CommandId::ToggleStylesPane => ToolbarAction::ToggleStylesPane,
        CommandId::NewBlank => ToolbarAction::NewBlank,
        CommandId::PrintPreview => ToolbarAction::PrintPreview,
        _ => return None,
    })
}

fn render_command_control(document: &DocumentWindow, ui: &mut Ui, id: CommandId, action: &mut Option<ToolbarAction>) {
    let state = CommandState::for_document(document);
    let availability = command_availability(id, state);
    let enabled = matches!(availability, Availability::Enabled);
    let tooltip = command_tooltip(id, state);
    match id {
        CommandId::FontFamily => {
            let response = ui.add_enabled_ui(enabled, |ui| {
                egui::ComboBox::from_id_salt(("pho-docs-font-family", &document.session_id)).selected_text(document.format.font_name).show_ui(
                    ui,
                    |ui| {
                        for font in FONT_FAMILIES {
                            if ui.selectable_label(document.format.font_name == font, font).clicked() {
                                *action = Some(ToolbarAction::FontName(font));
                            }
                        }
                    },
                );
            });
            response.response.on_hover_text(tooltip);
        }
        CommandId::FontColor => {
            let response = ui.add_enabled_ui(enabled, |ui| {
                egui::ComboBox::from_id_salt(("pho-docs-text-color", &document.session_id))
                    .selected_text(i18n::t(document.format.text_color))
                    .show_ui(ui, |ui| {
                        for (label, value) in TEXT_COLORS {
                            if ui.selectable_label(document.format.text_color == label, i18n::t(label)).clicked() {
                                *action = Some(ToolbarAction::FontColor(label, value));
                            }
                        }
                    });
            });
            response.response.on_hover_text(tooltip);
        }
        CommandId::Highlight => {
            let response = ui.add_enabled_ui(enabled, |ui| {
                egui::ComboBox::from_id_salt(("pho-docs-highlight", &document.session_id)).selected_text(i18n::t(document.format.highlight)).show_ui(
                    ui,
                    |ui| {
                        for (label, value) in HIGHLIGHTS {
                            if ui.selectable_label(document.format.highlight == label, i18n::t(label)).clicked() {
                                *action = Some(ToolbarAction::Highlight(label, value));
                            }
                        }
                    },
                );
            });
            response.response.on_hover_text(tooltip);
        }
        CommandId::ParagraphStyle => {
            let response = ui.add_enabled_ui(enabled, |ui| {
                egui::ComboBox::from_id_salt(("pho-docs-style", &document.session_id)).selected_text(document.format.style.label()).show_ui(
                    ui,
                    |ui| {
                        for style in ParagraphStyle::ALL {
                            if ui.selectable_label(document.format.style == style, style.label()).clicked() {
                                *action = Some(ToolbarAction::Style(style));
                            }
                        }
                    },
                );
            });
            response.response.on_hover_text(tooltip);
        }
        CommandId::LineSpacing => {
            let response = ui.add_enabled_ui(enabled, |ui| {
                egui::ComboBox::from_id_salt(("pho-docs-line-spacing", &document.session_id))
                    .selected_text(document.format.line_spacing.label())
                    .show_ui(ui, |ui| {
                        for spacing in LineSpacing::ALL {
                            if ui.selectable_label(document.format.line_spacing == spacing, spacing.label()).clicked() {
                                *action = Some(ToolbarAction::LineSpacing(spacing));
                            }
                        }
                    });
            });
            response.response.on_hover_text(tooltip);
        }
        _ => {
            let active = command_active(document, id);
            if command_button(ui, document, id, active)
                && let Some(command) = toolbar_action_for_command(id)
            {
                *action = Some(command);
            }
        }
    }
}

fn render_ribbon(document: &mut DocumentWindow, ui: &mut Ui, tab: RibbonTab, action: &mut Option<ToolbarAction>) {
    let tokens = theme::tokens(ui);
    ui.horizontal_wrapped(|ui| {
        for group in ribbon_groups(tab) {
            ui.vertical(|ui| {
                ui.label(RichText::new(i18n::t(group.label)).color(tokens.text_secondary));
                ui.horizontal_wrapped(|ui| {
                    for command in group.commands {
                        render_command_control(document, ui, *command, action);
                    }
                });
            });
            ui.separator();
        }
    });
}

fn render_navigation_pane(document: &mut DocumentWindow, ui: &mut Ui) {
    let tokens = theme::tokens(ui);
    ui.add_space(theme::spacing::SM);
    ui.horizontal(|ui| {
        ui.label(RichText::new(i18n::t("Navigation")).strong().color(tokens.text_primary));
        if button(ui, i18n::t("Refresh"), Variant::GHOST) {
            if let Err(error) = document.refresh_navigation_outline() {
                document.handle_error(error);
            } else {
                paint_if_needed(document);
            }
        }
    });
    ui.label(
        RichText::new(i18n::t("Text outline (bounded, read-only; heading jump is not available in this prototype).")).color(tokens.text_secondary),
    );
    if !document.nav_loaded {
        ui.label(RichText::new(i18n::t("Refresh to read the document outline.")).color(tokens.text_secondary));
        return;
    }
    if document.nav_truncated {
        ui.label(RichText::new(i18n::t("Outline truncated at the 256 KiB text cap.")).color(tokens.text_secondary));
    }
    if document.nav_lines_truncated {
        ui.label(RichText::new(i18n::t("Outline limited to the first 100 text lines.")).color(tokens.text_secondary));
    }
    if document.nav_chars_truncated {
        ui.label(RichText::new(i18n::t("Long outline lines were shortened to 80 characters.")).color(tokens.text_secondary));
    }
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        if document.nav_outline.is_empty() {
            ui.label(RichText::new(i18n::t("The document has no text.")).color(tokens.text_secondary));
        }
        for (index, line) in document.nav_outline.iter().enumerate() {
            ui.label(RichText::new(format!("{}. {line}", index + 1)).color(tokens.text_primary));
        }
    });
}

fn render_styles_pane(document: &mut DocumentWindow, ui: &mut Ui, action: &mut Option<ToolbarAction>) {
    let tokens = theme::tokens(ui);
    let state = CommandState::for_document(document);
    let enabled = matches!(command_availability(CommandId::ParagraphStyle, state), Availability::Enabled);
    ui.add_space(theme::spacing::SM);
    ui.label(RichText::new(i18n::t("Styles")).strong().color(tokens.text_primary));
    ui.label(RichText::new(i18n::t("Paragraph styles")).color(tokens.text_secondary));
    ui.add_enabled_ui(enabled, |ui| {
        for style in ParagraphStyle::ALL {
            if toggled(ui, style.label(), document.format.style == style) {
                *action = Some(ToolbarAction::Style(style));
            }
        }
    });
}

fn show_text_fallback(document: &mut DocumentWindow, ui: &mut Ui, menu: &WindowMenu) -> Option<DocAction> {
    let tokens = theme::tokens(ui);
    let mut window_focus: Option<WindowId> = None;
    let mut leave = false;
    egui::Panel::top(("pho-docs-fallback-top", &document.session_id)).exact_size(theme::size::TOP_BAR).show_separator_line(false).show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.label(RichText::new(&document.name).strong().color(tokens.text_primary));
            ui.label(RichText::new(i18n::t("Text mode (read-only)")).color(tokens.text_secondary));
            ui.menu_button(i18n::t("Window"), |ui| {
                for entry in menu.entries() {
                    let label = if entry.dirty { format!("{} *", entry.title) } else { entry.title.clone() };
                    if ui.selectable_label(entry.active, label).clicked() {
                        window_focus = Some(entry.id);
                    }
                }
            });
        });
    });
    egui::Panel::bottom(("pho-docs-fallback-status", &document.session_id)).exact_size(theme::size::STATUS_BAR).show_separator_line(true).show(
        ui,
        |ui| {
            ui.horizontal_centered(|ui| {
                if button(ui, i18n::t("Leave text mode"), Variant::PRIMARY) {
                    leave = true;
                }
                ui.separator();
                if document.is_dirty() {
                    ui.label(RichText::new(i18n::t("Modified")).color(tokens.text_secondary));
                } else {
                    ui.label(i18n::t("Saved"));
                }
            });
        },
    );
    egui::CentralPanel::default().frame(egui::Frame::new().fill(tokens.surface)).show(ui, |ui| {
        render_text_fallback(document, ui);
    });
    if leave {
        document.leave_text_fallback();
        ui.ctx().request_repaint();
        return None;
    }
    if let Some(target) = window_focus {
        return Some(DocAction::Focus(target));
    }
    show_overlays(document, ui)
}

fn render_fallback_lines(ui: &mut Ui, lines: &[String], current: usize, scroll_to: Option<usize>) {
    let tokens = theme::tokens(ui);
    if lines.is_empty() {
        ui.label(RichText::new(i18n::t("The document has no text.")).color(tokens.text_secondary));
        return;
    }
    egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, 20.0, lines.len(), |ui, row_range| {
        for index in row_range {
            let line = &lines[index];
            let selected = index == current;
            let marker = if selected { "› " } else { "  " };
            let text = format!("{marker}{}: {line}", index + 1);
            let rich = if selected { RichText::new(text).strong().color(tokens.accent) } else { RichText::new(text).color(tokens.text_primary) };
            let response = ui.label(rich);
            if selected && scroll_to == Some(index) {
                response.scroll_to_me(Some(Align::Center));
            }
        }
    });
}

fn render_text_fallback(document: &mut DocumentWindow, ui: &mut Ui) {
    let tokens = theme::tokens(ui);
    let blocked = document.close_dialog || document.dialog.is_some() || document.action_panel.is_some();
    if !blocked {
        let events = ui.input_mut(|input| {
            let events = input.events.clone();
            input.events.retain(|event| {
                !matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::Escape
                            | egui::Key::ArrowUp
                            | egui::Key::ArrowDown
                            | egui::Key::PageUp
                            | egui::Key::PageDown
                            | egui::Key::Home
                            | egui::Key::End,
                        pressed: true,
                        ..
                    }
                )
            });
            events
        });
        for event in events {
            if let egui::Event::Key { key, pressed: true, .. } = event {
                match key {
                    egui::Key::Escape => {
                        document.leave_text_fallback();
                        ui.ctx().request_repaint();
                        return;
                    }
                    egui::Key::ArrowUp => document.move_fallback(false, -1),
                    egui::Key::ArrowDown => document.move_fallback(false, 1),
                    egui::Key::PageUp => document.move_fallback(true, -1),
                    egui::Key::PageDown => document.move_fallback(true, 1),
                    egui::Key::Home => document.set_fallback_index(0),
                    egui::Key::End => document.set_fallback_index(document.fallback_lines.len().saturating_sub(1)),
                    _ => {}
                }
            }
        }
    }
    let scroll_target = document.fallback_scroll_to.take();
    ui.vertical(|ui| {
        ui.label(RichText::new(i18n::t("Text mode (read-only)")).strong().color(tokens.text_primary));
        ui.label(
            RichText::new(i18n::t("Use Up, Down, Page Up, Page Down, Home and End to read lines; Escape leaves Text mode."))
                .color(tokens.text_secondary),
        );
        ui.separator();
        render_fallback_lines(ui, &document.fallback_lines, document.fallback_index, scroll_target);
    });
}

fn render_ruler(document: &DocumentWindow, ui: &mut Ui) {
    let tokens = theme::tokens(ui);
    let available = (ui.available_width() - theme::spacing::SM).max(1.0);
    let page_width = (document.document_width_px as f32 * document.zoom).max(1.0);
    let width = page_width.min(available);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, theme::size::RULER), egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), i18n::t("Ruler")));
    response.on_hover_text(i18n::t("Ruler (page size geometry from LibreOfficeKit; margin editing is unavailable)"));
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, tokens.raised);
    let baseline = rect.bottom() - 1.0;
    painter.line_segment([egui::pos2(rect.left(), baseline), egui::pos2(rect.right(), baseline)], egui::Stroke::new(1.0, tokens.separator));
    let inch = 96.0 * document.zoom;
    if inch >= 8.0 {
        let mut x = rect.left();
        let mut inches: usize = 0;
        while x <= rect.right() + 0.5 {
            let major = inches.is_multiple_of(4);
            let height = if major { theme::size::RULER * 0.55 } else { theme::size::RULER * 0.3 };
            painter.line_segment([egui::pos2(x, baseline), egui::pos2(x, baseline - height)], egui::Stroke::new(1.0, tokens.separator));
            x += inch;
            inches += 1;
        }
    }
    if let Some(metrics) = document.ruler_metrics
        && metrics.page_width > 0.0
    {
        let width = rect.width();
        for margin in [metrics.margin1, metrics.margin2] {
            let x = rect.left() + (margin / metrics.page_width).clamp(0.0, 1.0) * width;
            painter.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, baseline)], egui::Stroke::new(1.0, tokens.accent));
        }
    }
}

fn preset_zoom(preset: ZoomPreset, page_width: f32, page_height: f32, available_width: f32, available_height: f32) -> f32 {
    let usable_width = (available_width - theme::spacing::MD * 2.0).max(1.0);
    let usable_height = (available_height - theme::spacing::MD * 2.0).max(1.0);
    let width_zoom = usable_width / page_width.max(1.0);
    let zoom = match preset {
        ZoomPreset::PageWidth => width_zoom,
        ZoomPreset::WholePage => width_zoom.min(usable_height / page_height.max(1.0)),
    };
    zoom.clamp(0.5, 3.0)
}

fn canvas_fit_size(available: egui::Vec2, horizontal_ruler: bool, vertical_ruler: bool, scroll: egui::style::ScrollStyle) -> egui::Vec2 {
    let bars = if scroll.floating { scroll.floating_allocated_width } else { scroll.bar_width + scroll.bar_outer_margin };
    let horizontal = if horizontal_ruler { theme::size::RULER } else { 0.0 };
    let vertical = if vertical_ruler { theme::size::RULER } else { 0.0 };
    egui::vec2((available.x - vertical - bars).max(1.0), (available.y - horizontal - bars).max(1.0))
}

fn render_vertical_ruler(document: &DocumentWindow, ui: &mut Ui, ruler_rect: egui::Rect, canvas_rect: egui::Rect) {
    let tokens = theme::tokens(ui);
    let response = ui.interact(ruler_rect, egui::Id::unique(("pho-docs-vertical-ruler-label", &document.session_id)), egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), i18n::t("Vertical Ruler")));
    response.on_hover_text(i18n::t("Vertical ruler (page height geometry from LibreOfficeKit; margin handles are unavailable)"));
    let painter = ui.painter_at(ruler_rect);
    painter.rect_filled(ruler_rect, 0.0, tokens.raised);
    let baseline = ruler_rect.right() - 1.0;
    painter
        .line_segment([egui::pos2(baseline, ruler_rect.top()), egui::pos2(baseline, ruler_rect.bottom())], egui::Stroke::new(1.0, tokens.separator));
    let inch = 96.0 * document.zoom;
    if inch >= 8.0 {
        let mut y = canvas_rect.top();
        let mut inches: usize = 0;
        while y <= ruler_rect.bottom() + 0.5 && inches < 10_000 {
            if y >= ruler_rect.top() - 0.5 {
                let major = inches.is_multiple_of(4);
                let reach = if major { theme::size::RULER * 0.55 } else { theme::size::RULER * 0.3 };
                painter.line_segment([egui::pos2(baseline, y), egui::pos2(baseline - reach, y)], egui::Stroke::new(1.0, tokens.separator));
            }
            y += inch;
            inches += 1;
        }
    }
}

struct MiniToolbarState {
    pos: egui::Pos2,
    rect: egui::Rect,
    entries: Vec<(CommandId, bool, bool, String)>,
}

fn mini_toolbar_state(document: &DocumentWindow, canvas_rect: egui::Rect, ctx: &egui::Context) -> Option<MiniToolbarState> {
    let (caret_x, caret_y) = document.caret_position?;
    if !document.has_text_selection {
        return None;
    }
    let read_only = document.read_only_view;
    let state = CommandState::for_document(document);
    let ids: &[CommandId] =
        if read_only { &[CommandId::Copy] } else { &[CommandId::Bold, CommandId::Italic, CommandId::Underline, CommandId::Copy, CommandId::Cut] };
    let entries: Vec<(CommandId, bool, bool, String)> = ids
        .iter()
        .map(|id| {
            (*id, matches!(command_availability(*id, state), Availability::Enabled), command_active(document, *id), command_tooltip(*id, state))
        })
        .collect();
    let doc_pos = canvas_rect.min
        + egui::vec2(caret_x.max(0) as f32 / TWIPS_PER_PIXEL as f32 * document.zoom, caret_y.max(0) as f32 / TWIPS_PER_PIXEL as f32 * document.zoom);
    let screen = ctx.content_rect();
    let pos = egui::pos2(
        doc_pos.x.clamp(screen.left() + 4.0, (screen.right() - 300.0).max(screen.left() + 4.0)),
        (doc_pos.y - 34.0).max(screen.top() + 4.0),
    );
    let rect = egui::Rect::from_min_size(pos, egui::vec2(entries.len() as f32 * 78.0 + 24.0, 34.0));
    Some(MiniToolbarState { pos, rect, entries })
}

fn render_outline_view(document: &mut DocumentWindow, ui: &mut Ui) {
    let tokens = theme::tokens(ui);
    ui.add_space(theme::spacing::SM);
    ui.horizontal(|ui| {
        ui.heading(i18n::t("Outline View"));
        if button(ui, i18n::t("Refresh"), Variant::GHOST)
            && let Err(error) = document.refresh_navigation_outline()
        {
            document.handle_error(error);
        }
    });
    ui.label(
        RichText::new(i18n::t(
            "Bounded read-only text outline from local LOK text (no heading levels or click navigation from pinned LibreOfficeKit).",
        ))
        .color(tokens.text_secondary),
    );
    if document.nav_truncated {
        ui.label(RichText::new(i18n::t("Outline truncated at the 256 KiB text cap.")).color(tokens.text_secondary));
    }
    if document.nav_lines_truncated {
        ui.label(RichText::new(i18n::t("Outline limited to the first 100 text lines.")).color(tokens.text_secondary));
    }
    if document.nav_chars_truncated {
        ui.label(RichText::new(i18n::t("Long outline lines were shortened to 80 characters.")).color(tokens.text_secondary));
    }
    ui.separator();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        if document.nav_outline.is_empty() {
            ui.label(RichText::new(i18n::t("The document has no text.")).color(tokens.text_secondary));
        }
        for (index, line) in document.nav_outline.iter().enumerate() {
            ui.label(RichText::new(format!("{}. {line}", index + 1)).color(tokens.text_primary));
        }
    });
}

fn render_draft_view(document: &DocumentWindow, ui: &mut Ui) {
    let tokens = theme::tokens(ui);
    ui.add_space(theme::spacing::SM);
    ui.heading(i18n::t("Draft View"));
    ui.label(
        RichText::new(i18n::t("Read-only bounded text preview; pinned LibreOfficeKit does not expose a non-interactive draft layout mode."))
            .color(tokens.text_secondary),
    );
    if document.draft_truncated {
        ui.label(RichText::new(i18n::t("Draft preview truncated at the 256 KiB text cap.")).color(tokens.text_secondary));
    }
    ui.separator();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, 20.0, document.fallback_lines.len(), |ui, row_range| {
        if document.fallback_lines.is_empty() {
            ui.label(RichText::new(i18n::t("The document has no text.")).color(tokens.text_secondary));
        }
        for index in row_range {
            let line = &document.fallback_lines[index];
            ui.label(RichText::new(format!("{}. {line}", index + 1)).color(tokens.text_primary));
        }
    });
}

fn render_canvas(document: &mut DocumentWindow, ui: &mut Ui) -> Option<DocAction> {
    let ctx = ui.ctx().clone();
    let mut doc_action: Option<DocAction> = None;
    let available = ui.available_size();
    let fit = canvas_fit_size(available, document.ruler_open, document.vertical_ruler_open, ui.spacing().scroll);
    if let Some(preset) = document.zoom_preset {
        document.zoom = preset_zoom(preset, document.document_width_px.max(1) as f32, document.document_height_px.max(1) as f32, fit.x, fit.y);
    }
    if document.ruler_open {
        render_ruler(document, ui);
    }
    let mut vertical_ruler_rect: Option<egui::Rect> = None;
    if document.vertical_ruler_open {
        let response = egui::Panel::left(("pho-docs-vertical-ruler", &document.session_id))
            .exact_size(theme::size::RULER)
            .resizable(false)
            .show_separator_line(true)
            .show(ui, |ui| {
                ui.allocate_space(ui.available_size());
            });
        vertical_ruler_rect = Some(response.response.rect);
    }
    let mut canvas_rect_for_ruler: Option<egui::Rect> = None;
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        let (extent_width, extent_height) = document.rendered_extent_px();
        let size = egui::vec2(extent_width as f32 * document.zoom, extent_height as f32 * document.zoom).max(egui::vec2(1.0, 1.0));
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        canvas_rect_for_ruler = Some(rect);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Document, ui.is_enabled(), i18n::t("Document canvas")));

        let blocked = canvas_input_blocked(document);
        let mini_state = if blocked { None } else { mini_toolbar_state(document, rect, &ctx) };
        let mini_rect = mini_state.as_ref().map(|mini| mini.rect);
        if !blocked {
            doc_action = process_canvas_input(document, ui, rect, mini_rect);
        }

        let painter = ui.painter_at(rect);
        for (index, tile) in document.tiles.iter_mut().enumerate() {
            let texture = tile.texture_id(&ctx, format!("pho-docs-tile-{}-{index}", document.session_id));
            let min = rect.min + egui::vec2(tile.x_px as f32 * document.zoom, tile.y_px as f32 * document.zoom);
            let tile_size = egui::vec2(tile.width as f32 * document.zoom, tile.height as f32 * document.zoom);
            painter.image(
                texture,
                egui::Rect::from_min_size(min, tile_size),
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                theme::image_tint(),
            );
        }
        if response.clicked() {
            response.request_focus();
        }
        if let Some(mini) = mini_state {
            let mut mini_action: Option<ToolbarAction> = None;
            egui::Area::new(egui::Id::unique(("pho-docs-selection-mini-toolbar", &document.session_id)))
                .order(egui::Order::Foreground)
                .fixed_pos(mini.pos)
                .show(&ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (id, enabled, active, tooltip) in &mini.entries {
                                let variant = if *active { Variant::PRIMARY } else { Variant::GHOST };
                                let added = ui.add_enabled_ui(*enabled, |ui| button(ui, i18n::t(command_spec(*id).label), variant));
                                added.response.on_hover_text(tooltip.clone());
                                if added.inner && *enabled {
                                    mini_action = toolbar_action_for_command(*id);
                                }
                            }
                        });
                    });
                });
            if let Some(action) = mini_action {
                let result = apply_toolbar_action(document, action, &ctx);
                if result.is_some() {
                    doc_action = result;
                }
            }
        }
        let mut menu_action: Option<ToolbarAction> = None;
        let read_only = document.read_only_view;
        response.context_menu(|ui| {
            ui.label(RichText::new(i18n::t("Clipboard")).strong());
            if !read_only {
                if button(ui, i18n::t("Cut"), Variant::GHOST) {
                    menu_action = Some(ToolbarAction::Cut);
                }
                if button(ui, i18n::t("Copy"), Variant::GHOST) {
                    menu_action = Some(ToolbarAction::Copy);
                }
                if button(ui, i18n::t("Paste"), Variant::GHOST) {
                    menu_action = Some(ToolbarAction::Paste);
                }
                ui.menu_button(i18n::t("Paste options"), |ui| {
                    if button(ui, i18n::t("Keep Text Only"), Variant::GHOST) {
                        menu_action = Some(ToolbarAction::Paste);
                    }
                    let blocked = ui.add_enabled_ui(false, |ui| button(ui, i18n::t("Keep Source Formatting"), Variant::GHOST));
                    blocked.response.on_hover_text(i18n::t("Rich HTML/RTF paste is disabled: it requires a sanitized R3 clipboard backend."));
                });
            } else if button(ui, i18n::t("Copy"), Variant::GHOST) {
                menu_action = Some(ToolbarAction::Copy);
            }
            if button(ui, i18n::t("Select All"), Variant::GHOST) {
                menu_action = Some(ToolbarAction::SelectAll);
            }
        });
        if let Some(action) = menu_action {
            let result = apply_toolbar_action(document, action, &ctx);
            if result.is_some() {
                doc_action = result;
            }
        }
    });
    if let (Some(ruler_rect), Some(canvas_rect)) = (vertical_ruler_rect, canvas_rect_for_ruler) {
        render_vertical_ruler(document, ui, ruler_rect, canvas_rect);
    }
    doc_action
}

fn shortcut_allowed_in_view(read_only: bool, command: CommandId) -> bool {
    !read_only || matches!(command, CommandId::Copy | CommandId::SelectAll)
}

fn pointer_in_mini_toolbar(pos: egui::Pos2, mini_toolbar: Option<egui::Rect>) -> bool {
    mini_toolbar.is_some_and(|rect| rect.contains(pos))
}

fn process_canvas_input(document: &mut DocumentWindow, ui: &mut Ui, rect: egui::Rect, blocked_pointer_rect: Option<egui::Rect>) -> Option<DocAction> {
    let read_only = document.read_only_view;
    let events = ui.input(|input| input.events.clone());
    let shortcut = ui.input_mut(|input| {
        crate::commands::SHORTCUT_COMMANDS
            .iter()
            .copied()
            .find(|command| shortcut_allowed_in_view(read_only, *command) && consume_shortcut(input, *command))
    });
    if let Some(command) = shortcut {
        return toolbar_action_for_command(command).and_then(|action| apply_toolbar_action(document, action, ui.ctx()));
    }

    for event in events {
        if find_owns_canvas_event(document, &event) {
            continue;
        }
        if let egui::Event::PointerButton { pos, .. } = &event
            && pointer_in_mini_toolbar(*pos, blocked_pointer_rect)
        {
            continue;
        }
        // Read Mode keeps pointer selection (drag) and Copy/Select All shortcuts, but blocks
        // text/IME/paste/key editing and formatting input.
        if read_only && !matches!(&event, egui::Event::PointerButton { pos, .. } if rect.contains(*pos)) {
            continue;
        }
        if let egui::Event::Key { key, pressed: true, modifiers, .. } = &event {
            if matches!(key, egui::Key::AltLeft | egui::Key::AltRight) {
                document.toggle_key_tips();
                ui.ctx().request_repaint();
                continue;
            }
            if document.key_tips && modifiers.alt && key_tip_action(document, *key) {
                document.key_tips = false;
                ui.ctx().request_repaint();
                continue;
            }
            if document.key_tips && matches!(key, egui::Key::Escape) {
                document.key_tips = false;
                ui.ctx().request_repaint();
                continue;
            }
        }
        let result = match event {
            egui::Event::Text(text) if !text.is_empty() => document.insert_text(&text),
            egui::Event::Ime(egui::ImeEvent::Commit(text)) => document.insert_text(&text),
            egui::Event::Paste(text) => document.paste_clipboard_text(&text),
            egui::Event::Key { key, pressed, modifiers, .. } => {
                if let Some(key_code) = lok_key_code(key) {
                    let event = if pressed { KeyEventKind::KeyInput } else { KeyEventKind::KeyUp };
                    document.send_key(event, key_code, pressed && key_edits(key), key_modifiers(modifiers))
                } else {
                    Ok(())
                }
            }
            egui::Event::PointerButton { pos, button, pressed, modifiers } if rect.contains(pos) => {
                let (x, y) = twips_from_pos(rect.min, pos, document.zoom);
                let event = if pressed { MouseEventKind::ButtonDown } else { MouseEventKind::ButtonUp };
                let modifiers = mouse_modifiers(modifiers);
                document.send_mouse(event, x, y, 1, mouse_button(button), modifiers)
            }
            _ => Ok(()),
        };
        if let Err(error) = result {
            document.handle_error(error);
            return None;
        }
    }
    if ui.input(|input| input.pointer.primary_down())
        && let Some(pos) = ui.input(|input| input.pointer.interact_pos())
        && rect.contains(pos)
        && !pointer_in_mini_toolbar(pos, blocked_pointer_rect)
    {
        let (x, y) = twips_from_pos(rect.min, pos, document.zoom);
        let modifiers = mouse_modifiers(ui.input(|input| input.modifiers));
        if let Err(error) = document.send_mouse(MouseEventKind::Move, x, y, 1, 0, modifiers) {
            document.handle_error(error);
            return None;
        }
    }
    paint_if_needed(document);
    None
}

/// While Find is open, canvas shortcuts/pointer keep working; only typed key/text/IME/paste
/// input aimed at the focused find fields is withheld, and Escape is never forwarded to the canvas.
fn find_owns_canvas_event(document: &DocumentWindow, event: &egui::Event) -> bool {
    if !document.find_open {
        return false;
    }
    match event {
        egui::Event::Key { key: egui::Key::Escape, .. } => true,
        egui::Event::Text(_) | egui::Event::Key { .. } | egui::Event::Ime(_) | egui::Event::Paste(_) => document.find_text_focused,
        _ => false,
    }
}

fn key_tip_action(document: &mut DocumentWindow, key: egui::Key) -> bool {
    match key {
        egui::Key::F => document.open_backstage(BackstagePage::Home),
        egui::Key::H => document.active_tab = RibbonTab::Home,
        egui::Key::I => document.active_tab = RibbonTab::Insert,
        egui::Key::L => document.active_tab = RibbonTab::Layout,
        egui::Key::R => document.active_tab = RibbonTab::References,
        egui::Key::E => document.active_tab = RibbonTab::Review,
        egui::Key::V => document.active_tab = RibbonTab::View,
        _ => return false,
    }
    true
}

fn twips_from_pos(origin: egui::Pos2, pos: egui::Pos2, zoom: f32) -> (i32, i32) {
    let local = pos - origin;
    let zoom = zoom.max(0.01);
    let x = (local.x.max(0.0) / zoom * TWIPS_PER_PIXEL as f32).round().min(i32::MAX as f32) as i32;
    let y = (local.y.max(0.0) / zoom * TWIPS_PER_PIXEL as f32).round().min(i32::MAX as f32) as i32;
    (x, y)
}

fn mouse_button(button: egui::PointerButton) -> i32 {
    match button {
        egui::PointerButton::Primary => 0,
        egui::PointerButton::Middle => 1,
        egui::PointerButton::Secondary => 2,
        _ => 0,
    }
}

fn key_modifiers(modifiers: egui::Modifiers) -> u32 {
    let mut flags = 0;
    if modifiers.shift {
        flags |= pho_docs_protocol::KEY_MODIFIER_SHIFT;
    }
    if modifiers.ctrl || modifiers.command {
        flags |= pho_docs_protocol::KEY_MODIFIER_CTRL;
    }
    if modifiers.alt {
        flags |= pho_docs_protocol::KEY_MODIFIER_ALT;
    }
    flags
}

fn mouse_modifiers(modifiers: egui::Modifiers) -> i32 {
    let mut value = 0;
    if modifiers.shift {
        value |= 1;
    }
    if modifiers.ctrl {
        value |= 2;
    }
    if modifiers.alt {
        value |= 4;
    }
    value
}

fn write_clipboard_text(ctx: &egui::Context, text: &str) -> Result<(), String> {
    let clipboard = pho_ui::runtime::commands::ClipboardHandle::of(ctx);
    clipboard.offer(&[pho_ui::runtime::commands::ClipItem::Text(std::sync::Arc::from(text))]).map(|_| ()).map_err(|error| error.to_string())
}

fn copy_or_cut_to_clipboard(document: &mut DocumentWindow, cut: bool, ctx: &egui::Context) {
    match document.selected_text() {
        Err(error) => {
            document.handle_error(error);
        }
        Ok(selection) => {
            if let Some(text) = selection
                && let Err(detail) = write_clipboard_text(ctx, &text)
            {
                let notice = Notice {
                    title: i18n::t("Clipboard unavailable").to_owned(),
                    body: i18n::tf("The system clipboard could not be updated: {detail}", &[("detail", &detail)]),
                };
                document.status = Some(notice.title.clone());
                document.dialog = Some(notice);
                ctx.request_repaint();
                return;
            }
            if let Err(error) = document.finish_clipboard_command(cut) {
                document.handle_error(error);
            } else {
                paint_if_needed(document);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RecoveryReply {
    Open,
    Dismissed,
    Restore,
    Discard,
    Keep,
}

fn show_recovery_dialog(document: &DocumentWindow, ui: &mut Ui) -> RecoveryReply {
    let mut open = true;
    let mut picked: Option<RecoveryReply> = None;
    let title = i18n::t("Recovery draft available");
    let message =
        i18n::tf("A recovery draft exists for {name}. Restore it into the editor, discard it, or keep it for later.", &[("name", &document.name)]);
    let shown = Dialog::new(title).pad(Pad::Control).opened(Bind::bound(&mut open)).show(ui, |ui, _cx| {
        let measuring = pho_ui::runtime::measure::active(ui.ctx());
        let draw = |ui: &mut Ui, picked: &mut Option<RecoveryReply>| {
            ui.label(message.clone());
            ui.add_space(theme::spacing::MD);
            ui.horizontal(|ui| {
                if button(ui, i18n::t("Restore"), Variant::PRIMARY) {
                    *picked = Some(RecoveryReply::Restore);
                }
                if button(ui, i18n::t("Discard"), Variant::GHOST) {
                    *picked = Some(RecoveryReply::Discard);
                }
                if button(ui, i18n::t("Keep draft"), Variant::GHOST) {
                    *picked = Some(RecoveryReply::Keep);
                }
            });
        };
        if measuring {
            ui.push_id("measuring", |ui| {
                let mut ignored = None;
                draw(ui, &mut ignored);
            });
        } else {
            draw(ui, &mut picked);
        }
        let _ = ui.allocate_space(egui::vec2(1.0, theme::spacing::MD));
    });
    if let Some(choice) = picked {
        choice
    } else if !open || shown.output.closed.is_some() {
        RecoveryReply::Dismissed
    } else {
        RecoveryReply::Open
    }
}

fn show_unsaved_dialog(document: &DocumentWindow, ui: &mut Ui) -> CloseReply {
    let mut open = true;
    let mut picked: Option<UnsavedChoice> = None;
    let title = i18n::t("Unsaved changes");
    let message = i18n::tf("Save changes to {name} before closing?", &[("name", &document.name)]);
    let shown = Dialog::new(title).pad(Pad::Control).opened(Bind::bound(&mut open)).show(ui, |ui, _cx| {
        let measuring = pho_ui::runtime::measure::active(ui.ctx());
        let draw = |ui: &mut Ui, picked: &mut Option<UnsavedChoice>| {
            ui.label(message.clone());
            ui.add_space(theme::spacing::MD);
            ui.horizontal(|ui| {
                if button(ui, i18n::t("Save"), Variant::PRIMARY) {
                    *picked = Some(UnsavedChoice::Save);
                }
                if button(ui, i18n::t("Discard"), Variant::GHOST) {
                    *picked = Some(UnsavedChoice::Discard);
                }
                if button(ui, i18n::t("Cancel"), Variant::GHOST) {
                    *picked = Some(UnsavedChoice::Cancel);
                }
            });
        };
        if measuring {
            ui.push_id("measuring", |ui| {
                let mut ignored = None;
                draw(ui, &mut ignored);
            });
        } else {
            draw(ui, &mut picked);
        }
        let _ = ui.allocate_space(egui::vec2(1.0, theme::spacing::MD));
    });
    if let Some(choice) = picked {
        CloseReply::Picked(choice)
    } else if !open || shown.output.closed.is_some() {
        CloseReply::Dismissed
    } else {
        CloseReply::Open
    }
}

fn button(ui: &mut Ui, label: &str, variant: Variant) -> bool {
    Button::new(label.to_owned()).variant(variant).size(ControlSize::Sm).show(ui).clicked()
}

pub(crate) fn absolute_path(path: &Path) -> Result<PathBuf, EngineError> {
    let joined = if path.is_absolute() { path.to_path_buf() } else { std::env::current_dir()?.join(path) };
    let mut clean = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            other => clean.push(other.as_os_str()),
        }
    }
    Ok(clean)
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from)
}

pub(crate) fn state_root() -> Result<PathBuf, EngineError> {
    if let Some(path) = env_path("PHO_DOCS_STATE_DIR") {
        return Ok(path);
    }
    if let Some(path) = env_path("XDG_STATE_HOME") {
        return Ok(path);
    }
    if let Some(home) = env_path("HOME") {
        return Ok(home.join(".local").join("state"));
    }
    Err(EngineError::Config("cannot resolve the per-user state directory (set PHO_DOCS_STATE_DIR)".into()))
}

fn regular_file_under(root: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(root) else { return false };
    let Ok(root_meta) = std::fs::symlink_metadata(root) else { return false };
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return false;
    }
    let components: Vec<_> = rel.components().collect();
    if components.is_empty() {
        return false;
    }
    let mut current = root.to_path_buf();
    for (index, component) in components.iter().enumerate() {
        current.push(component.as_os_str());
        let Ok(meta) = std::fs::symlink_metadata(&current) else { return false };
        if meta.file_type().is_symlink() {
            return false;
        }
        if index + 1 == components.len() {
            if !meta.is_file() || meta.len() == 0 {
                return false;
            }
        } else if !meta.is_dir() {
            return false;
        }
    }
    true
}

fn lo_install_root(program: &Path) -> Option<PathBuf> {
    let parent = program.parent()?;
    if program.file_name()? == "program" && parent.file_name()? == "libreoffice" && parent.parent()?.file_name()? == "lib" {
        parent.parent()?.parent().map(Path::to_path_buf)
    } else {
        Some(parent.to_path_buf())
    }
}

fn resolve_runtime_paths(
    exe_dir: &Path,
    dev_cache_program: Option<&Path>,
    env_core: Option<PathBuf>,
    env_lo: Option<PathBuf>,
    env_fontconfig: Option<PathBuf>,
) -> Result<(PathBuf, PathBuf, PathBuf), EngineError> {
    let install_program = exe_dir.join("lib").join("libreoffice").join("program");
    let (lo_program, program_overridden) = if let Some(path) = env_lo {
        (path, true)
    } else if install_program.is_dir() {
        (install_program, false)
    } else if let Some(path) = dev_cache_program.filter(|path| path.is_dir()) {
        (path.to_path_buf(), false)
    } else {
        (install_program, false)
    };
    let bridge = env_core.unwrap_or_else(|| exe_dir.join("pho-docs-core"));
    let program_root = lo_install_root(&lo_program);
    let program_font = program_root.as_ref().map(|root| root.join("share").join("fonts").join("pho-fonts.conf"));
    let fontconfig = if let Some(path) = env_fontconfig {
        let Some(parent) = path.parent() else {
            return Err(EngineError::Config(format!("fontconfig has no parent directory: {}", path.display())));
        };
        if regular_file_under(parent, &path) {
            path
        } else {
            return Err(EngineError::Config(format!("fontconfig is missing, empty, non-regular or has a symlink component: {}", path.display())));
        }
    } else if program_overridden {
        let (Some(root), Some(candidate)) = (program_root.as_ref(), program_font.as_ref()) else {
            return Err(EngineError::Config("cannot resolve fontconfig for PHO_DOCS_LO_PROGRAM override".into()));
        };
        if regular_file_under(root, candidate) {
            candidate.clone()
        } else {
            return Err(EngineError::Config(format!(
                "bundled fontconfig for PHO_DOCS_LO_PROGRAM is missing or has a symlink component: {}",
                candidate.display()
            )));
        }
    } else {
        let installed = exe_dir.join("share").join("fonts").join("pho-fonts.conf");
        if regular_file_under(exe_dir, &installed) {
            installed
        } else if let (Some(root), Some(candidate)) = (program_root.as_ref(), program_font.as_ref())
            && regular_file_under(root, candidate)
        {
            candidate.clone()
        } else {
            return Err(EngineError::Config(format!(
                "bundled application-font-only Fontconfig config is missing (expected {} or derived from {})",
                installed.display(),
                lo_program.display()
            )));
        }
    };
    Ok((bridge, lo_program, fontconfig))
}

#[cfg(debug_assertions)]
fn dev_cache_lo_program() -> Option<PathBuf> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let suite_root = manifest.parent()?.parent()?.parent()?;
    let candidate = suite_root.join(".cache/pho-docs/libreoffice-26.8.3/minimal-root-curated/opt/libreoffice26.8/program");
    candidate.is_dir().then_some(candidate)
}

#[cfg(not(debug_assertions))]
fn dev_cache_lo_program() -> Option<PathBuf> {
    None
}

fn resolve_config() -> Result<EngineConfig, EngineError> {
    let state_root = state_root()?;
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .ok_or_else(|| EngineError::Config("cannot resolve the application directory".into()))?;
    let dev_cache = dev_cache_lo_program();
    let (bridge, lo_program, fontconfig) = resolve_runtime_paths(
        &exe_dir,
        dev_cache.as_deref(),
        env_path("PHO_DOCS_CORE"),
        env_path("PHO_DOCS_LO_PROGRAM"),
        env_path("PHO_DOCS_FONT_CONFIG"),
    )?;
    Ok(EngineConfig::new(state_root, bridge, lo_program).with_fontconfig(fontconfig))
}

fn sample_document() -> Option<PathBuf> {
    if let Some(path) = env_path("PHO_DOCS_SAMPLE") {
        return Some(path);
    }
    let samples = local_samples();
    samples.iter().find(|entry| entry.name == "hello.odt").or_else(|| samples.first()).map(|entry| entry.path.clone())
}

fn open_error_notice(error: EngineError) -> Notice {
    Notice {
        title: i18n::t("Could not open document").to_owned(),
        body: i18n::tf("The document could not be opened: {detail}", &[("detail", &error.to_string())]),
    }
}

/// Errors opening another document belong to that open action, not to the current document's core.
fn show_open_error(document: &mut DocumentWindow, error: EngineError) {
    let notice = open_error_notice(error);
    document.status = Some(notice.title.clone());
    document.dialog = Some(notice);
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::time::SystemTime;

    use pho_docs_engine::EngineError;
    use pho_docs_protocol::{KeyEventKind, MouseEventKind, ProtocolError};

    use crate::document::{bool_args, long_args};

    use super::*;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(name: &str) -> Self {
            let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |time| time.as_nanos());
            let path = std::env::temp_dir().join(format!("pho-docs-ui-{name}-{}-{nanos}", std::process::id()));
            fs::create_dir_all(&path).unwrap_or_else(|error| panic!("test dir: {error}"));
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap_or_else(|error| panic!("chmod: {error}"));
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn config(&self) -> EngineConfig {
            let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../engine/tests/fixtures/fake_engine_bridge.py");
            let bridge = self.0.join("fake_bridge.py");
            fs::copy(fixture, &bridge).unwrap_or_else(|error| panic!("copy fixture: {error}"));
            fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap_or_else(|error| panic!("chmod: {error}"));
            let lo = self.0.join("lo");
            fs::create_dir_all(lo.join("program")).unwrap_or_else(|error| panic!("lo program: {error}"));
            fs::create_dir_all(lo.join("share/fonts")).unwrap_or_else(|error| panic!("lo fonts: {error}"));
            fs::write(lo.join("share/fonts/pho-fonts.conf"), b"<fontconfig/>\n").unwrap_or_else(|error| panic!("fontconfig: {error}"));
            let state = self.0.join("state");
            fs::create_dir_all(&state).unwrap_or_else(|error| panic!("state: {error}"));
            EngineConfig::new(state, bridge, lo.join("program"))
        }

        fn user_doc(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, bytes).unwrap_or_else(|error| panic!("write doc: {error}"));
            path
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn source_bytes() -> &'static [u8] {
        b"PK\x03\x04fake-odt-payload"
    }

    #[test]
    fn open_windows_paint_tiles_and_menu_entries() {
        let dir = TestDir::new("windows");
        let state = dir.path().join("state");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let first_path = dir.user_doc("first.odt", source_bytes());
        let second_path = dir.user_doc("second.odt", source_bytes());
        let first = workspace.open_path(&first_path).unwrap_or_else(|error| panic!("open first: {error}"));
        {
            let document = workspace.windows.get_mut(first).unwrap_or_else(|| panic!("first window"));
            assert_eq!(document.name, "first.odt");
            assert_eq!(document.window_title(), "first.odt — PHO Docs");
            assert!(!document.is_dirty());
            assert_eq!(document.tiles.len(), 2, "A4 sample spans two 1024px-high tiles");
            let first_tile = document.tiles.first().unwrap_or_else(|| panic!("tile 0"));
            assert_eq!((first_tile.x_px, first_tile.y_px, first_tile.width, first_tile.height), (0, 0, 854, 1024));
            let second_tile = document.tiles.get(1).unwrap_or_else(|| panic!("tile 1"));
            assert_eq!((second_tile.x_px, second_tile.y_px, second_tile.width, second_tile.height), (0, 1024, 854, 70));
            assert!(document.tiles.iter().all(|tile| tile.pixels.len() == (tile.width as usize) * (tile.height as usize) * 4));
            assert!(document.tiles.iter().all(|tile| tile.pixels.as_chunks::<4>().0.iter().all(|pixel| pixel == &[7, 7, 7, 7])));
            assert_eq!(document.active_tab, RibbonTab::Home);
            assert!(document.backstage.is_none());
            document.open_backstage(BackstagePage::SaveAs);
            assert_eq!(document.backstage, Some(BackstagePage::SaveAs));
            assert!(matches!(
                &document.action_panel,
                Some(panel) if panel.kind == PathPanelKind::SaveAs && panel.text.ends_with("first-copy.odt")
            ));
            document.open_backstage(BackstagePage::ExportPdf);
            assert!(matches!(
                &document.action_panel,
                Some(panel) if panel.kind == PathPanelKind::ExportPdf && panel.text.ends_with("first.pdf")
            ));
            document.open_backstage(BackstagePage::Info);
            assert!(document.action_panel.is_none());
            document.leave_backstage();
            assert!(document.backstage.is_none());
            show_open_error(document, EngineError::Protocol(ProtocolError::ZeroLength));
            assert!(!document.core_crashed);
            assert_eq!(document.dialog.as_ref().map(|notice| notice.title.as_str()), Some("Could not open document"));
            document.insert_text("still editable").unwrap_or_else(|error| panic!("text after open failure: {error}"));
            assert!(document.is_dirty());
        }

        let second = workspace.open_path(&second_path).unwrap_or_else(|error| panic!("open second: {error}"));
        assert_eq!(workspace.windows.len(), 2);
        assert_eq!(workspace.windows.active(), Some(second));
        let menu = workspace.window_menu();
        let titles: Vec<&str> = menu.entries().iter().map(|entry| entry.title.as_str()).collect();
        assert_eq!(titles, vec!["first.odt", "second.odt"]);
        assert!(menu.entries().iter().any(|entry| entry.id == second && entry.active && !entry.dirty));

        drop(workspace);
        let sessions = state.join("pho-docs").join("session");
        let leftovers = fs::read_dir(&sessions).map_or(0, |entries| entries.count());
        assert_eq!(leftovers, 0, "closing windows cleans engine session directories");
    }

    #[test]
    fn typing_input_dirty_title_save_and_source_changed_notice() {
        let dir = TestDir::new("edits");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("report.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        {
            let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
            document.insert_text("xin chào").unwrap_or_else(|error| panic!("text: {error}"));
            document.send_command(".uno:Bold", Some(bool_args("Bold", true))).unwrap_or_else(|error| panic!("bold: {error}"));
            document.send_key(KeyEventKind::KeyInput, 0x0503, true, 0).unwrap_or_else(|error| panic!("backspace: {error}"));
            document.send_mouse(MouseEventKind::Move, 10, 20, 1, 0, 0).unwrap_or_else(|error| panic!("mouse: {error}"));
            assert!(document.is_dirty());
            assert_eq!(document.window_title(), "report.odt * — PHO Docs");
        }
        assert_eq!(workspace.window_menu().get(id).map(|entry| entry.dirty), Some(true));
        {
            let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
            let saved = document.save().unwrap_or_else(|error| panic!("save: {error}"));
            assert_eq!(saved, path);
            assert!(!document.is_dirty());
            assert_eq!(fs::read(&path).unwrap_or_default(), source_bytes());

            // An external edit makes overwrite refuse and raises a clear warning while keeping a draft.
            fs::write(&path, b"changed-externally").unwrap_or_else(|error| panic!("external edit: {error}"));
            document.mark_edited();
            let error = document.save().err().unwrap_or_else(|| panic!("save must refuse SourceChanged"));
            assert!(matches!(error, EngineError::SourceChanged), "{error}");
            let notice = document.handle_error(error);
            assert_eq!(notice.title, "Source file changed");
            assert_eq!(document.dialog.as_ref().map(|notice| notice.title.as_str()), Some("Source file changed"));
            assert_eq!(fs::read(&path).unwrap_or_default(), b"changed-externally");
            assert!(document.recovery_draft_exists());
        }
    }

    #[test]
    fn clipboard_selection_command_and_paste_caps() {
        let dir = TestDir::new("clipboard");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("clip.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        assert_eq!(document.selected_text().unwrap_or_default(), Some("fake".to_owned()));
        document.finish_clipboard_command(false).unwrap_or_else(|error| panic!("copy: {error}"));
        assert!(!document.is_dirty());
        document.finish_clipboard_command(true).unwrap_or_else(|error| panic!("cut: {error}"));
        assert!(document.is_dirty());
        document.send_command(".uno:TestStateTruncated", None).unwrap_or_else(|error| panic!("truncated-state setup: {error}"));
        let truncated = document.selected_text().err().unwrap_or_else(|| panic!("truncated selection must refuse copy"));
        assert!(matches!(truncated, EngineError::InvalidDocument(_)), "{truncated}");
        document.paste_clipboard_text("xin chào").unwrap_or_else(|error| panic!("paste: {error}"));
        let too_large = "x".repeat(crate::document::MAX_CLIPBOARD_TEXT_BYTES + 1);
        let error = document.paste_clipboard_text(&too_large).err().unwrap_or_else(|| panic!("oversized paste must fail"));
        assert!(matches!(error, EngineError::InvalidDocument(_)), "{error}");
        let error = document.paste_clipboard_text("a\0b").err().unwrap_or_else(|| panic!("NUL paste must fail"));
        assert!(matches!(error, EngineError::InvalidDocument(_)), "{error}");
    }

    #[test]
    fn crash_restart_breaker_and_recovery_dialog_restore_discard() {
        let dir = TestDir::new("recovery");
        let config = dir.config();
        let mut workspace = Workspace::new(None, Some(config.clone()));
        let path = dir.user_doc("recover.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        {
            let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
            document.insert_text("draft").unwrap_or_else(|error| panic!("text: {error}"));
            let first = document.handle_error(EngineError::Protocol(ProtocolError::ZeroLength));
            assert_eq!(first.title, "Document core restarted");
            assert!(!document.core_crashed);
            let second = document.handle_error(EngineError::Protocol(ProtocolError::ZeroLength));
            assert_eq!(second.title, "Document core stopped repeatedly");
            assert!(document.core_crashed);
        }

        // Real fake-bridge exit with a dirty autorecovery draft: core restarts and loads draft.
        let mut retry_workspace = Workspace::new(None, Some(config));
        drop(workspace);
        let id = retry_workspace.open_path(&path).unwrap_or_else(|error| panic!("reopen: {error}"));
        {
            let document = retry_workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
            document.insert_text("recover me").unwrap_or_else(|error| panic!("text: {error}"));
            document.last_edit = Some(Instant::now() - AUTOSAVE_DELAY);
            assert!(document.autosave_if_due(Instant::now()).unwrap_or_else(|error| panic!("autosave: {error}")));
            let error = document.send_command(".uno:TestCrash", None).err().unwrap_or_else(|| panic!("fake core crash must fail the command"));
            let notice = document.handle_error(error);
            assert_eq!(notice.title, "Document core restarted");
            assert!(!document.core_crashed);
            assert!(document.is_dirty());
            assert!(document.recovery_draft_exists());
            let command_state = crate::commands::CommandState::for_document(document);
            assert!(command_state.has_recovery_draft);
            assert_eq!(
                crate::commands::command_availability(crate::commands::CommandId::DiscardDraft, command_state),
                crate::commands::Availability::Enabled
            );
            assert!(!document.tiles.is_empty());
            document.save().unwrap_or_else(|error| panic!("save restored draft: {error}"));
            assert!(!document.recovery_draft_exists());
        }
        let reopen_path = path.clone();
        drop(retry_workspace);

        // Reopening with a kept draft exposes restore and discard actions.
        let mut create_draft = Workspace::new(None, Some(dir.config()));
        let id = create_draft.open_path(&reopen_path).unwrap_or_else(|error| panic!("reopen 2: {error}"));
        {
            let document = create_draft.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
            document.insert_text("keep draft").unwrap_or_else(|error| panic!("text: {error}"));
            document.last_edit = Some(Instant::now() - AUTOSAVE_DELAY);
            assert!(document.autosave_if_due(Instant::now()).unwrap_or_else(|error| panic!("autosave: {error}")));
        }
        drop(create_draft);

        let mut reopened = Workspace::new(None, Some(dir.config()));
        let id = reopened.open_path(&reopen_path).unwrap_or_else(|error| panic!("reopen 3: {error}"));
        {
            let document = reopened.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
            assert!(document.recovery_dialog);
            document.restore_recovery_draft().unwrap_or_else(|error| panic!("restore dialog: {error}"));
            assert!(!document.recovery_dialog);
            assert!(document.is_dirty());
            assert!(document.recovery_draft_exists());
            document.save().unwrap_or_else(|error| panic!("save restored: {error}"));
            assert!(!document.recovery_draft_exists());
            document.insert_text("discard me").unwrap_or_else(|error| panic!("text: {error}"));
            document.last_edit = Some(Instant::now() - AUTOSAVE_DELAY);
            assert!(document.autosave_if_due(Instant::now()).unwrap_or_else(|error| panic!("autosave 2: {error}")));
            document.discard_recovery_draft().unwrap_or_else(|error| panic!("discard dialog: {error}"));
            assert!(!document.recovery_draft_exists());
            let command_state = crate::commands::CommandState::for_document(document);
            assert!(!command_state.has_recovery_draft);
            assert!(matches!(
                crate::commands::command_availability(crate::commands::CommandId::DiscardDraft, command_state),
                crate::commands::Availability::Disabled(_)
            ));
        }
    }
    #[test]
    fn format_state_callbacks_toggles_word_count_and_key_tips() {
        let dir = TestDir::new("format");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("format.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        assert_eq!(document.format, crate::document::FormatState::default());
        assert_eq!(document.word_count, None);

        document.toggle_bold().unwrap_or_else(|error| panic!("bold: {error}"));
        assert!(document.format.bold);
        document.toggle_bold().unwrap_or_else(|error| panic!("bold off: {error}"));
        assert!(!document.format.bold);
        // LOK state callbacks drive the same toggle state (two-way sync).
        document.send_command(".uno:Bold", Some(bool_args("Bold", true))).unwrap_or_else(|error| panic!("bold callback: {error}"));
        assert!(document.format.bold);
        document.send_command(".uno:Italic", Some(bool_args("Italic", true))).unwrap_or_else(|error| panic!("italic callback: {error}"));
        assert!(document.format.italic);
        document.toggle_strikeout().unwrap_or_else(|error| panic!("strike: {error}"));
        assert!(document.format.strikeout);
        document.set_font_name("Noto Sans Math").unwrap_or_else(|error| panic!("font: {error}"));
        assert_eq!(document.format.font_name, "Noto Sans Math");
        document.set_font_color("Red", 0xFF0000).unwrap_or_else(|error| panic!("color: {error}"));
        assert_eq!(document.format.text_color, "Red");
        document.set_highlight("Yellow", 0xFFFF00).unwrap_or_else(|error| panic!("highlight: {error}"));
        assert_eq!(document.format.highlight, "Yellow");
        document.grow_font().unwrap_or_else(|error| panic!("grow: {error}"));
        document.shrink_font().unwrap_or_else(|error| panic!("shrink: {error}"));
        document.set_alignment(Alignment::Center).unwrap_or_else(|error| panic!("align: {error}"));
        assert_eq!(document.format.alignment, Alignment::Center);
        document.toggle_bullet().unwrap_or_else(|error| panic!("bullet: {error}"));
        assert!(document.format.bullet);
        document.apply_paragraph_style(ParagraphStyle::Heading1).unwrap_or_else(|error| panic!("style: {error}"));
        assert_eq!(document.format.style, ParagraphStyle::Heading1);
        document.apply_line_spacing(LineSpacing::OneAndHalf).unwrap_or_else(|error| panic!("spacing: {error}"));
        assert_eq!(document.format.line_spacing, LineSpacing::OneAndHalf);
        document.toggle_numbering().unwrap_or_else(|error| panic!("numbering: {error}"));
        assert!(document.format.numbering);
        assert!(!document.format.bullet);
        document.send_command(".uno:FontColor", Some(long_args("FontColor", 0xFF0000))).unwrap_or_else(|error| panic!("color callback: {error}"));
        assert_eq!(document.format.text_color, "Red");
        document
            .send_command(".uno:CharBackColor", Some(long_args("CharBackColor", -1)))
            .unwrap_or_else(|error| panic!("highlight clear callback: {error}"));
        assert_eq!(document.format.highlight, "None");
        document.send_command(".uno:FontColor", Some(long_args("FontColor", 0xFF0000))).unwrap_or_else(|error| panic!("color dirty: {error}"));
        assert!(document.is_dirty());

        document.send_command(".uno:SelectAll", None).unwrap_or_else(|error| panic!("select all: {error}"));
        assert_eq!(document.word_count, Some(17));
        assert_eq!(document.char_count, Some(114));
        assert_eq!(document.page_number, Some(1));

        assert!(!document.key_tips);
        document.toggle_key_tips();
        assert!(document.key_tips);
        assert_eq!(tab_key(RibbonTab::References), 'R');
        assert!(key_tip_action(document, egui::Key::I));
        assert_eq!(document.active_tab, RibbonTab::Insert);
    }
    #[test]
    fn key_modifiers_and_text_fallback_accesskit() {
        use egui::Modifiers;
        assert_eq!(key_modifiers(Modifiers::NONE), 0);
        assert_eq!(key_modifiers(Modifiers { shift: true, ..Modifiers::NONE }), pho_docs_protocol::KEY_MODIFIER_SHIFT);
        assert_eq!(key_modifiers(Modifiers { ctrl: true, ..Modifiers::NONE }), pho_docs_protocol::KEY_MODIFIER_CTRL);
        assert_eq!(key_modifiers(Modifiers { command: true, ..Modifiers::NONE }), pho_docs_protocol::KEY_MODIFIER_CTRL);
        assert_eq!(key_modifiers(Modifiers { alt: true, ..Modifiers::NONE }), pho_docs_protocol::KEY_MODIFIER_ALT);

        let dir = TestDir::new("fallback");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("fallback.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        document.load_text_fallback().unwrap_or_else(|error| panic!("load fallback: {error}"));
        assert!(document.text_fallback);
        assert!(!document.fallback_lines.is_empty());
        document.fallback_lines = vec!["xin chào".into(), "second paragraph".into(), "third".into()];
        document.fallback_index = 0;
        document.move_fallback(false, 1);
        assert_eq!(document.fallback_index, 1);
        assert_eq!(document.fallback_index, 1);
        document.leave_text_fallback();
        assert!(!document.text_fallback);
        assert!(document.fallback_lines.is_empty());

        let ctx = egui::Context::default();
        ctx.set_fonts(egui::FontDefinitions::empty());
        ctx.enable_accesskit();
        let lines = vec!["xin chào".to_owned(), "second paragraph".to_owned()];
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0))), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            render_fallback_lines(ui, &lines, 1, Some(1));
        });
        output.textures_delta.clear();
        let update = output.platform_output.accesskit_update.unwrap_or_else(|| panic!("accesskit tree"));
        let labels: Vec<String> = update.nodes.iter().filter_map(|(_, node)| node.label().or_else(|| node.value()).map(ToOwned::to_owned)).collect();
        assert!(labels.iter().any(|label| label.contains("xin chào")), "labels: {labels:?}");
        assert!(labels.iter().any(|label| label.contains("second paragraph")), "labels: {labels:?}");
    }

    #[test]
    fn workspace_opens_multiple_paths_and_closing_one_keeps_the_other() {
        let dir = TestDir::new("multi");
        let first_path = dir.user_doc("first.odt", source_bytes());
        let second_path = dir.user_doc("second.odt", source_bytes());
        let mut workspace = Workspace::new_with_paths(vec![first_path.clone(), second_path.clone()], Some(dir.config()));
        workspace.startup();
        assert_eq!(workspace.windows.len(), 2);
        let ids: Vec<_> = workspace.windows.ids().collect();
        let ctx = egui::Context::default();
        workspace.close_window(&ctx, ids[0]);
        assert_eq!(workspace.windows.len(), 1);
        let remaining = workspace.windows.get(ids[1]).unwrap_or_else(|| panic!("second window must stay open"));
        assert_eq!(remaining.name, "second.odt");
        assert!(!remaining.tiles.is_empty());
        let remaining = workspace.windows.get_mut(ids[1]).unwrap_or_else(|| panic!("second window"));
        remaining.insert_text("still here").unwrap_or_else(|error| panic!("second window edit: {error}"));
        assert!(remaining.is_dirty());
    }
    #[test]
    fn fallback_accepts_truncated_text_restores_caret_and_invalidates() {
        let dir = TestDir::new("fallback2");
        let path = dir.user_doc("fallback2.odt", source_bytes());
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let state_root = dir.path().join("state");
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        document.send_command(".uno:TestStateTruncated", None).unwrap_or_else(|error| panic!("truncated setup: {error}"));
        document.caret_position = Some((1200, 2400));
        document.load_text_fallback().unwrap_or_else(|error| panic!("fallback truncated: {error}"));
        assert!(document.text_fallback);
        assert!(!document.fallback_lines.is_empty());
        assert!(document.fallback_scroll_to == Some(0) || document.fallback_index == 0);
        let session_file = state_root.join("pho-docs").join("session").join(&document.session_id).join("last_mouse.txt");
        let mouse = fs::read_to_string(&session_file).unwrap_or_default();
        assert!(mouse.contains("1200,2400"), "caret restore mouse not sent: {mouse:?}");
        document.mark_edited();
        assert!(!document.text_fallback, "edits must invalidate and leave stale fallback lines");
        assert!(document.fallback_lines.is_empty());
    }

    #[test]
    fn startup_reports_first_error_and_more_failures() {
        let dir = TestDir::new("multi-error");
        let missing1 = dir.path().join("missing-one.odt");
        let missing2 = dir.path().join("missing-two.odt");
        let mut workspace = Workspace::new_with_paths(vec![missing1, missing2], Some(dir.config()));
        workspace.startup();
        let notice = workspace.root_dialog.clone().unwrap_or_else(|| panic!("error notice"));
        assert_eq!(notice.title, "Could not open document");
        assert!(notice.body.contains("1 more document(s) could not be opened"), "{}", notice.body);
    }
    #[test]
    fn find_replace_state_and_validation() {
        let dir = TestDir::new("find");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("find.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        document.open_find(false);
        assert!(document.find_open && !document.find_replace);
        document.find_query = "Hello".into();
        assert!(document.find_next(false).unwrap_or_else(|error| panic!("find: {error}")));
        assert_eq!(document.find_status.as_deref(), Some("Match found"));
        document.find_query = "missing".into();
        assert!(!document.find_next(false).unwrap_or_else(|error| panic!("find missing: {error}")));
        assert_eq!(document.find_status.as_deref(), Some("No matches"));

        assert!(!document.is_dirty());
        document.open_find(true);
        document.find_query = "xin chào".into();
        document.find_replacement = "tạm biệt".into();
        assert!(document.replace_current().unwrap_or_else(|error| panic!("replace: {error}")));
        assert!(document.is_dirty());
        assert_eq!(document.find_status.as_deref(), Some("Replaced 1 match"));
        document.replace_all().unwrap_or_else(|error| panic!("replace all: {error}"));
        assert_eq!(document.find_status.as_deref(), Some("Replaced all matches"));
        document.find_query = "bad\"quote".into();
        let error = document.find_next(false).err().unwrap_or_else(|| panic!("bad query must fail"));
        assert!(matches!(error, EngineError::InvalidDocument(_)), "{error}");

        // Replacement validation only gates replace; a bad replacement must not block Search.
        document.find_query = "Hello".into();
        document.find_replacement = "bad\"replace".into();
        assert!(document.find_next(false).unwrap_or_else(|error| panic!("search with bad replacement: {error}")));
        assert!(matches!(document.replace_current(), Err(EngineError::InvalidDocument(_))));
        document.find_replacement = "Xin chào".into();

        // A large selection (truncated at the clipboard-copy cap) still matches via direct selection_text.
        document.send_command(".uno:TestStateTruncated", None).unwrap_or_else(|error| panic!("truncated setup: {error}"));
        assert!(document.replace_current().unwrap_or_else(|error| panic!("large selection replace: {error}")));

        // Escape closes the find bar and clears text-focus state.
        document.find_text_focused = true;
        document.close_find();
        assert!(!document.find_open && !document.find_text_focused && !document.find_focus_query);
    }
    #[test]
    fn find_event_gating_keeps_canvas_shortcuts_and_swallows_escape() {
        let dir = TestDir::new("find-events");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("events.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        let text = egui::Event::Text("a".into());
        let key = egui::Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        let escape = egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        let paste = egui::Event::Paste("x".into());
        let pointer = egui::Event::PointerMoved(egui::pos2(1.0, 1.0));
        assert!(!find_owns_canvas_event(document, &text));
        document.open_find(false);
        assert!(!find_owns_canvas_event(document, &text), "unfocused find bar keeps canvas typing alive");
        assert!(!find_owns_canvas_event(document, &key), "canvas shortcuts stay active while find is open");
        assert!(!find_owns_canvas_event(document, &pointer));
        assert!(find_owns_canvas_event(document, &escape), "Escape must never reach the canvas");
        document.find_text_focused = true;
        assert!(find_owns_canvas_event(document, &text));
        assert!(find_owns_canvas_event(document, &key));
        assert!(find_owns_canvas_event(document, &paste));
        assert!(!find_owns_canvas_event(document, &pointer));
        document.close_find();
        assert!(!find_owns_canvas_event(document, &escape));
        assert!(!find_owns_canvas_event(document, &text));
    }
    #[test]
    fn new_blank_document_is_private_untitled_and_requires_save_as() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TestDir::new("new-blank");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let id = workspace.open_blank().unwrap_or_else(|error| panic!("blank: {error}"));
        let second_id = workspace.open_blank().unwrap_or_else(|error| panic!("second blank: {error}"));
        let second_seed = {
            let second = workspace.windows.get(second_id).unwrap_or_else(|| panic!("second window"));
            assert!(second.is_untitled());
            assert_eq!(second.name, "Untitled-2");
            let seed = second.untitled_seed.clone().unwrap_or_else(|| panic!("second seed"));
            assert_eq!(seed.file_name().and_then(|name| name.to_str()), Some("Untitled-2.rtf"));
            assert!(seed.exists());
            seed
        };
        let seed = {
            let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
            assert!(document.is_untitled());
            assert_eq!(document.name, "Untitled-1");
            let seed = document.untitled_seed.clone().unwrap_or_else(|| panic!("untitled seed"));
            assert_eq!(seed.file_name().and_then(|name| name.to_str()), Some("Untitled-1.rtf"));
            assert!(seed.starts_with(dir.path().join("state").join("pho-docs-new")));
            assert!(seed.exists());
            assert_eq!(
                fs::metadata(seed.parent().unwrap_or_else(|| panic!("parent"))).unwrap_or_else(|e| panic!("{e}")).permissions().mode() & 0o777,
                0o700
            );
            assert_eq!(fs::metadata(&seed).unwrap_or_else(|e| panic!("{e}")).permissions().mode() & 0o777, 0o600);
            assert!(fs::read(&seed).unwrap_or_default().starts_with(b"{\\rtf1"));
            assert!(document.suggested_path(crate::document::PathPanelKind::SaveAs).ends_with("Untitled-1.odt"));
            assert!(matches!(document.save(), Err(EngineError::InvalidDocument(_))), "new blank must use Save As");
            seed
        };
        let second_before = fs::read(&second_seed).unwrap_or_default();
        let destination = dir.path().join("saved-new.odt");
        {
            let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
            document.insert_text("hello").unwrap_or_else(|error| panic!("edit: {error}"));
            assert!(document.is_dirty());
            assert!(matches!(document.save_as(&second_seed), Err(EngineError::UnsafePath(_))), "cannot overwrite another window's seed");
            assert!(matches!(document.save_as(&seed), Err(EngineError::UnsafePath(_))), "cannot Save As onto the seed itself");
            assert_eq!(fs::read(&second_seed).unwrap_or_default(), second_before);
            assert!(seed.exists() && second_seed.exists());
            document.save_as(&destination).unwrap_or_else(|error| panic!("save as: {error}"));
            assert!(!document.is_untitled());
            assert_eq!(document.name, "saved-new.odt");
            assert_eq!(document.destination_display(), destination.to_string_lossy());
            assert!(destination.is_file());
            assert!(!seed.exists(), "untitled seed is removed after Save As");
            assert!(!document.is_dirty());
        }
        let second = workspace.windows.get(second_id).unwrap_or_else(|| panic!("second window"));
        assert!(second.is_untitled());
        assert!(second_seed.exists());
        drop(workspace);
    }

    #[test]
    fn blank_new_scan_skips_existing_seeds_and_cleans_up_on_open_error() {
        let dir = TestDir::new("new-scan");
        let config = dir.config();
        let seed_dir = config.state_root.join("pho-docs-new");
        fs::create_dir_all(&seed_dir).unwrap_or_else(|e| panic!("{e}"));
        for serial in 1..=20 {
            fs::write(seed_dir.join(format!("Untitled-{serial}.rtf")), b"stale").unwrap_or_else(|e| panic!("{e}"));
        }
        let mut workspace = Workspace::new(None, Some(config.clone()));
        let id = workspace.open_blank().unwrap_or_else(|error| panic!("blank after 20 seeds: {error}"));
        let document = workspace.windows.get(id).unwrap_or_else(|| panic!("window"));
        assert_eq!(document.name, "Untitled-21");
        assert_eq!(document.untitled_seed.as_deref().and_then(|path| path.file_name()).and_then(|name| name.to_str()), Some("Untitled-21.rtf"));
        drop(workspace);
        for serial in 1..=20 {
            assert!(seed_dir.join(format!("Untitled-{serial}.rtf")).is_file(), "pre-existing seeds are not deleted");
        }
        assert!(!seed_dir.join("Untitled-21.rtf").exists());

        let missing_dir = TestDir::new("new-error");
        let mut broken = missing_dir.config();
        broken.bridge = missing_dir.path().join("missing-bridge");
        let mut workspace = Workspace::new(None, Some(broken));
        assert!(workspace.open_blank().is_err(), "missing bridge must fail");
        let created = missing_dir.path().join("state").join("pho-docs-new");
        let leftovers: Vec<_> = fs::read_dir(&created).map(|entries| entries.filter_map(Result::ok).collect()).unwrap_or_default();
        assert!(leftovers.is_empty(), "failed open must not leave an orphan seed: {leftovers:?}");
    }

    #[test]
    fn relative_config_state_root_is_absolute_for_seed_and_preview() {
        let dir = TestDir::new("relative-root");
        let unique = dir.path().file_name().and_then(|name| name.to_str()).unwrap_or("state").to_owned();
        let relative = Path::new("target").join(unique);
        let cwd = std::env::current_dir().unwrap_or_else(|error| panic!("{error}"));
        let expected = cwd.join(&relative);
        let mut config = dir.config();
        config.state_root = relative;
        let mut workspace = Workspace::new(None, Some(config));
        let id = workspace.open_blank().unwrap_or_else(|error| panic!("relative blank: {error}"));
        let seed = {
            let document = workspace.windows.get(id).unwrap_or_else(|| panic!("window"));
            let seed = document.untitled_seed.clone().unwrap_or_else(|| panic!("seed"));
            assert!(seed.is_absolute());
            assert!(seed.starts_with(expected.join("pho-docs-new")));
            assert_eq!(document.state_area_root(), expected.as_path());
            seed
        };
        let preview = workspace.windows.get(id).unwrap_or_else(|| panic!("window")).state_area_root().join("print-preview-relative.pdf");
        document_check_preview(&mut workspace, id, &preview);
        assert!(preview.is_absolute());
        drop(workspace);
        assert!(!preview.exists());
        assert!(!seed.exists());
        let _ = fs::remove_dir_all(&expected);
    }

    fn document_check_preview(workspace: &mut Workspace, id: WindowId, preview: &Path) {
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        document.generate_print_preview(preview).unwrap_or_else(|error| panic!("preview: {error}"));
        assert!(preview.is_file());
    }

    #[test]
    fn ctrl_n_shortcut_opens_a_new_blank_window_through_workspace_action() {
        let dir = TestDir::new("ctrl-n");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("doc.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        assert_eq!(workspace.windows.len(), 1);
        let ctx = egui::Context::default();
        ctx.set_fonts(egui::FontDefinitions::empty());
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 700.0))),
            events: vec![egui::Event::Key {
                key: egui::Key::N,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
            ..Default::default()
        };
        let mut action = None;
        let mut output = ctx.run_ui(input, |ui| {
            let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
            let rect = ui.max_rect();
            action = process_canvas_input(document, ui, rect, None);
        });
        output.textures_delta.clear();
        assert_eq!(action, Some(DocAction::NewBlank), "Ctrl+N must propagate NewBlank from the canvas shortcut");
        workspace.apply_doc_action(&ctx, id, action.unwrap_or_else(|| panic!("action")));
        assert_eq!(workspace.windows.len(), 2, "Ctrl+N opens a real new blank window");
        let blank = workspace
            .windows
            .iter()
            .find_map(|(window_id, document)| (window_id != id).then_some(document))
            .unwrap_or_else(|| panic!("blank window"));
        assert!(blank.is_untitled());
        assert_eq!(blank.name, "Untitled-1");
        assert!(blank.untitled_seed.as_ref().is_some_and(|seed| seed.is_file()));
        drop(workspace);
    }

    #[test]
    fn navigation_styles_panes_print_preview_and_page_break_are_real_and_bounded() {
        let dir = TestDir::new("p4a");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("p4a.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        assert!(!document.nav_open && !document.styles_open);
        document.toggle_navigation_pane().unwrap_or_else(|error| panic!("nav: {error}"));
        assert!(document.nav_open && document.nav_loaded);
        assert_eq!(document.nav_outline, vec!["fake".to_owned()]);
        assert!(!document.nav_truncated);
        document.send_command(".uno:TestStateTruncated", None).unwrap_or_else(|error| panic!("truncate: {error}"));
        document.refresh_navigation_outline().unwrap_or_else(|error| panic!("refresh nav: {error}"));
        assert!(document.nav_truncated, "truncated text read is surfaced");
        document.toggle_navigation_pane().unwrap_or_else(|error| panic!("nav off: {error}"));
        assert!(!document.nav_open);

        assert!(!document.is_dirty());
        document.insert_page_break().unwrap_or_else(|error| panic!("page break: {error}"));
        assert!(document.is_dirty(), "page break marks the document dirty");
        document.send_command(".uno:InsertPagebreak", None).unwrap_or_else(|error| panic!("fake accepts page break: {error}"));

        document.toggle_styles_pane();
        assert!(document.styles_open);
        document.apply_paragraph_style(crate::document::ParagraphStyle::Heading1).unwrap_or_else(|error| panic!("style: {error}"));
        assert_eq!(document.format.style, crate::document::ParagraphStyle::Heading1);
        document.toggle_styles_pane();
        assert!(!document.styles_open);

        let preview = dir.path().join("print-preview.pdf");
        document.generate_print_preview(&preview).unwrap_or_else(|error| panic!("preview: {error}"));
        assert_eq!(document.print_preview.as_deref(), Some(preview.as_path()));
        assert!(fs::read(&preview).unwrap_or_default().starts_with(b"%PDF-"));
        drop(workspace);
        assert!(!preview.exists(), "owned preview PDF is cleaned on close");
    }

    #[test]
    fn p4b1_insert_layout_home_gaps_and_ruler_geometry() {
        const PNG: &[u8] = &[
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73,
            68, 65, 84, 120, 218, 99, 252, 207, 192, 80, 15, 0, 5, 131, 2, 127, 149, 9, 252, 89, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ];
        let dir = TestDir::new("p4b1");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("p4b1.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let image = dir.user_doc("pic.png", PNG);
        let bad_image = dir.user_doc("pic.svg", b"<svg/>");
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        assert!(!document.format.bold);
        let selected = document.selected_text().unwrap_or_else(|error| panic!("selection: {error}"));
        assert_eq!(selected.as_deref(), Some("fake"));
        assert!(document.format.bold, "selection State reply callbacks must be applied");
        document.open_insert_table();
        assert!(matches!(&document.insert_panel, Some(InsertPanel::Table { rows, columns }) if rows == "2" && columns == "3"));
        document.close_insert_panel();
        document.open_insert_picture();
        assert!(matches!(&document.insert_panel, Some(InsertPanel::Picture { path }) if path.is_empty()));
        document.close_insert_panel();
        assert!(matches!(document.insert_table(0, 2), Err(EngineError::InvalidDocument(_))));
        assert!(matches!(document.insert_table(3, 21), Err(EngineError::InvalidDocument(_))));
        assert!(!document.is_dirty());
        document.insert_table(3, 2).unwrap_or_else(|error| panic!("table: {error}"));
        assert!(document.is_dirty());
        document.insert_picture(&image).unwrap_or_else(|error| panic!("picture: {error}"));
        let session_dir = dir.path().join("state/pho-docs/session").join(&document.session_id);
        let imported = session_dir.join("image-0.png");
        assert_eq!(fs::read(&imported).unwrap_or_default(), PNG);
        assert!(matches!(document.insert_picture(&bad_image), Err(EngineError::InvalidDocument(_))));
        document.send_command(".uno:TestFailInsertGraphic", None).unwrap_or_else(|error| panic!("fail flag: {error}"));
        assert!(matches!(document.insert_picture(&image), Err(EngineError::Bridge { .. })));
        let images: Vec<_> = fs::read_dir(&session_dir)
            .unwrap_or_else(|e| panic!("{e}"))
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.starts_with("image-"))
            .collect();
        assert_eq!(images, vec!["image-0.png".to_owned()], "failed InsertGraphic cleans imported image");
        document.set_page_size(PageSize::A4).unwrap_or_else(|error| panic!("size: {error}"));
        assert_eq!(document.page_size, Some(PageSize::A4));
        assert_eq!(document.status.as_deref(), Some("Page size set to A4"));
        document.set_page_orientation(PageOrientation::Landscape).unwrap_or_else(|error| panic!("orientation: {error}"));
        assert_eq!(document.page_orientation, PageOrientation::Landscape);
        assert_eq!(document.status.as_deref(), Some("Landscape orientation applied"));
        document.set_page_size(PageSize::Letter).unwrap_or_else(|error| panic!("size in landscape: {error}"));
        assert_eq!(document.page_size, Some(PageSize::Letter));
        assert_eq!(document.page_orientation, PageOrientation::Landscape);
        document.set_page_orientation(PageOrientation::Portrait).unwrap_or_else(|error| panic!("portrait: {error}"));
        assert_eq!(document.page_orientation, PageOrientation::Portrait);
        assert_eq!(document.page_size, Some(PageSize::Letter));

        document.set_alignment(Alignment::Right).unwrap_or_else(|error| panic!("align right: {error}"));
        assert_eq!(document.format.alignment, Alignment::Right);
        document.adjust_indent(true).unwrap_or_else(|error| panic!("indent: {error}"));
        document.adjust_indent(false).unwrap_or_else(|error| panic!("outdent: {error}"));
        document.hanging_indent().unwrap_or_else(|error| panic!("hanging: {error}"));
        document.adjust_paragraph_spacing(true).unwrap_or_else(|error| panic!("spacing up: {error}"));
        document.adjust_paragraph_spacing(false).unwrap_or_else(|error| panic!("spacing down: {error}"));
        document.toggle_subscript().unwrap_or_else(|error| panic!("sub: {error}"));
        assert!(document.format.subscript && !document.format.superscript);
        document.toggle_superscript().unwrap_or_else(|error| panic!("super: {error}"));
        assert!(document.format.superscript && !document.format.subscript);
        document.apply_line_spacing(LineSpacing::Double).unwrap_or_else(|error| panic!("double: {error}"));
        assert_eq!(document.format.line_spacing, LineSpacing::Double);
        document.apply_paragraph_style(ParagraphStyle::Heading1).unwrap_or_else(|error| panic!("style: {error}"));
        document.set_font_name("STIXGeneral").unwrap_or_else(|error| panic!("font: {error}"));
        document.toggle_numbering().unwrap_or_else(|error| panic!("numbering: {error}"));
        document.toggle_bullet().unwrap_or_else(|error| panic!("bullet: {error}"));
        document.toggle_formatting_marks().unwrap_or_else(|error| panic!("marks: {error}"));
        assert!(document.format.control_codes && document.format.bullet && !document.format.numbering);
        document.clear_formatting().unwrap_or_else(|error| panic!("clear: {error}"));
        assert!(!document.format.bold && document.format.alignment == Alignment::Left && document.format.line_spacing == LineSpacing::Single);
        assert!(!document.format.subscript && !document.format.superscript);
        assert_eq!(document.format.font_name, "Noto Sans");
        assert!(!document.format.bullet && !document.format.numbering);
        assert_eq!(document.format.style, ParagraphStyle::Heading1, "paragraph style is kept");
        assert!(document.format.control_codes, "view toggle is kept");
        document.toggle_formatting_marks().unwrap_or_else(|error| panic!("marks off: {error}"));
        assert!(!document.format.control_codes);

        assert!(!document.ruler_open);
        document.toggle_ruler();
        assert!(document.ruler_open);
        document.send_command(".uno:TestDocumentSize", None).unwrap_or_else(|error| panic!("size callback: {error}"));
        assert_eq!((document.document_width_px, document.document_height_px), (1094, 854));
        document.repaint_requested = false;
        document.send_command(".uno:TestRulerUpdate", None).unwrap_or_else(|error| panic!("ruler callback: {error}"));
        let metrics = document.ruler_metrics.unwrap_or_else(|| panic!("ruler metrics"));
        assert_eq!((metrics.margin1, metrics.margin2, metrics.page_width), (1440.0, 1440.0, 12240.0));
        assert!(document.repaint_requested);
        document.repaint_requested = false;
        document.send_command(".uno:TestRulerUpdateZero", None).unwrap_or_else(|error| panic!("ruler zero: {error}"));
        assert!(document.ruler_metrics.is_none(), "zero ruler metrics clear stale margins");
        assert!(document.repaint_requested);
        document.toggle_ruler();
        assert!(!document.ruler_open);
        drop(workspace);

        let quoted = TestDir::new("image-path");
        let mut quoted_config = quoted.config();
        quoted_config.state_root = quoted.path().join("state\"quoted");
        let mut quoted_workspace = Workspace::new(None, Some(quoted_config));
        let quoted_doc = quoted.user_doc("quoted.odt", source_bytes());
        let qid = quoted_workspace.open_path(&quoted_doc).unwrap_or_else(|error| panic!("open quoted: {error}"));
        let qdoc = quoted_workspace.windows.get_mut(qid).unwrap_or_else(|| panic!("quoted window"));
        let qpng = quoted.user_doc("pic.png", PNG);
        assert!(matches!(qdoc.insert_picture(&qpng), Err(EngineError::InvalidDocument(_))));
        let qsession = quoted.path().join("state\"quoted/pho-docs/session").join(&qdoc.session_id);
        let images: Vec<_> = fs::read_dir(&qsession)
            .unwrap_or_else(|e| panic!("{e}"))
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.starts_with("image-"))
            .collect();
        assert!(images.is_empty(), "destination path is validated before image import");
        drop(quoted_workspace);
    }

    #[test]
    fn p4b2_local_preferences_lists_search_collapse_zoom_and_samples_are_truthful() {
        let dir = TestDir::new("p4b2-local");
        let state_root = dir.path().join("state");
        let doc = dir.user_doc("p4b2.odt", source_bytes());
        let prefs = UiPreferences {
            language: Some("en".into()),
            ruler_default: true,
            autosave: true,
            hidden_tabs: Vec::new(),
            qat: vec![CommandId::Bold, CommandId::Save],
        };
        state::save_preferences(&state_root, &prefs).unwrap_or_else(|error| panic!("save prefs: {error}"));
        state::save_pinned(&state_root, std::slice::from_ref(&doc)).unwrap_or_else(|error| panic!("save pinned: {error}"));
        state::save_recent(&state_root, std::slice::from_ref(&doc)).unwrap_or_else(|error| panic!("save recent: {error}"));

        let mut workspace = Workspace::new(None, Some(dir.config()));
        assert_eq!(workspace.recent, vec![doc.clone()]);
        assert_eq!(workspace.pinned, vec![doc.clone()]);
        let id = workspace.open_path(&doc).unwrap_or_else(|error| panic!("open: {error}"));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        assert!(document.ruler_open, "ruler default applies on open");
        assert_eq!(document.qat_commands(), vec![CommandId::Bold, CommandId::Save]);

        // QAT changes are saved locally with private permissions and bounded state.
        let mut status = None;
        update_preferences(&workspace.prefs, Some(&state_root), &mut status, |next| {
            next.add_qat(CommandId::Italic);
        });
        assert!(status.is_none());
        assert!(state::load_preferences(&state_root).qat.contains(&CommandId::Italic));
        for file in ["preferences.txt", "recent.txt", "pinned.txt"] {
            let mode = fs::metadata(state_root.join("pho-docs/ui").join(file)).unwrap_or_else(|error| panic!("{file}: {error}")).permissions().mode()
                & 0o777;
            assert_eq!(mode, 0o600, "{file} must stay private");
        }

        // Search/open state is separate from Ctrl+F text find; collapse and zoom presets toggle cleanly.
        document.open_backstage(BackstagePage::Info);
        assert!(document.backstage.is_some());
        document.open_command_search();
        assert!(document.command_search_open && document.backstage.is_none() && document.command_search_focus);
        document.close_command_search();
        assert!(!document.command_search_open);
        document.open_find(false);
        assert!(document.find_open && !document.command_search_open, "Ctrl+F stays text find");
        document.close_find();
        document.toggle_ribbon();
        assert!(document.ribbon_collapsed);
        document.toggle_ribbon();
        assert!(!document.ribbon_collapsed);
        document.zoom = 1.4;
        document.set_zoom_preset(ZoomPreset::PageWidth);
        assert_eq!(document.zoom_preset, Some(ZoomPreset::PageWidth));
        let ctx = egui::Context::default();
        let _ = apply_toolbar_action(document, ToolbarAction::ZoomIn, &ctx);
        assert!((document.zoom - 1.5).abs() < 0.001, "Zoom In must adjust from 140%, not reset to 100%");
        assert_eq!(document.zoom_preset, None);
        document.zoom = 0.6;
        let _ = apply_toolbar_action(document, ToolbarAction::ZoomOut, &ctx);
        assert!((document.zoom - 0.5).abs() < 0.001, "Zoom Out must adjust from 60%, not reset to 90%");
        document.zoom = 0.5;
        let _ = apply_toolbar_action(document, ToolbarAction::ZoomOut, &ctx);
        assert!((document.zoom - 0.5).abs() < 0.001, "Zoom Out clamps at 50% without resetting");
        assert!(preset_zoom(ZoomPreset::PageWidth, 800.0, 1000.0, 600.0, 400.0) < 1.0);
        let _ = apply_toolbar_action(document, ToolbarAction::ZoomReset, &ctx);
        assert_eq!(document.zoom, 1.0);
        assert_eq!(document.zoom_preset, None);
        document.open_backstage(BackstagePage::Info);
        document.leave_backstage();
        assert!(!state_root.join("pho-docs/ui/snapshots").exists(), "Info must not create fake snapshots");

        // Pinned changes persist; local gallery only exposes bundled sample/p0 files.
        workspace.toggle_pinned(&doc);
        assert!(state::load_pinned(&state_root).is_empty());
        workspace.toggle_pinned(&doc);
        assert_eq!(state::load_pinned(&state_root), vec![doc]);
        let samples = local_samples();
        assert!(samples.iter().any(|sample| sample.name == "hello.odt"));
        assert!(samples.iter().all(|sample| sample.path.starts_with(
            Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent).unwrap_or_else(|| panic!("root")).join("sample").join("p0")
        )));
        assert!(samples.iter().all(|sample| sample.bytes > 0 && sample_details(sample).contains(sample.format)));

        // Preference save failure rolls back and surfaces a status instead of silently diverging.
        let failing_prefs = Arc::new(Mutex::new(UiPreferences::default()));
        let mut failure_status = None;
        let failed = update_preferences(&failing_prefs, None, &mut failure_status, |next| next.ruler_default = true);
        assert!(failed.is_none());
        assert!(!failing_prefs.lock().unwrap_or_else(|poison| poison.into_inner()).ruler_default);
        assert!(failure_status.as_deref().is_some_and(|message| message.contains("cannot be saved")));
        drop(workspace);
    }

    #[test]
    fn p4b2_recent_save_error_is_reported_and_actionable_registry_matches_toolbar() {
        for spec in crate::commands::COMMAND_SPECS {
            assert_eq!(toolbar_action_for_command(spec.id).is_some(), command_actionable(spec.id), "actionable predicate diverges for {:?}", spec.id);
        }
        let dir = TestDir::new("p4b2-recent-error");
        let state = dir.path().join("state");
        fs::create_dir_all(state.join("pho-docs")).unwrap_or_else(|error| panic!("{error}"));
        // A non-directory UI path makes the recent-list persistence fail while the document still opens.
        fs::write(state.join("pho-docs/ui"), b"not a directory").unwrap_or_else(|error| panic!("{error}"));
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let doc = dir.user_doc("recent-error.odt", source_bytes());
        let _ = workspace.open_path(&doc).unwrap_or_else(|error| panic!("open: {error}"));
        assert!(workspace.root_status.is_some(), "recent persistence failure must not be overwritten by open success");
        drop(workspace);
    }

    #[test]
    fn p4b2_options_ui_renders_enabled_and_disabled_pages_truthfully() {
        let dir = TestDir::new("p4b2-options");
        let prefs = Arc::new(Mutex::new(UiPreferences::default()));
        let mut status = None;
        let mut ruler = None;
        let ctx = egui::Context::default();
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 700.0))), ..Default::default() };
        let state_root = dir.path().join("state");
        for page_value in [
            OptionsPage::General,
            OptionsPage::Display,
            OptionsPage::Save,
            OptionsPage::Language,
            OptionsPage::Keyboard,
            OptionsPage::Proofing,
            OptionsPage::CustomizeRibbon,
            OptionsPage::TrustCenter,
        ] {
            let mut page = page_value;
            let mut ruler_change = |value: bool| ruler = Some(value);
            let mut output = ctx.run_ui(input.clone(), |ui| {
                let options_ctx = ui.ctx().clone();
                render_options_page(ui, &mut page, &prefs, Some(&state_root), &mut status, &options_ctx, &mut ruler_change);
            });
            output.textures_delta.clear();
            assert_eq!(page, page_value, "enabled page remains selectable");
        }
        for disabled in [OptionsPage::Advanced, OptionsPage::AddIns] {
            assert!(disabled.disabled_reason().is_some_and(|reason| !reason.is_empty()));
        }
        let mut page = OptionsPage::Advanced;
        let mut ruler_change = |value: bool| ruler = Some(value);
        let mut output = ctx.run_ui(input, |ui| {
            let options_ctx = ui.ctx().clone();
            render_options_page(ui, &mut page, &prefs, Some(&state_root), &mut status, &options_ctx, &mut ruler_change);
        });
        output.textures_delta.clear();
        assert_eq!(page, OptionsPage::Advanced);
        assert!(status.is_none());
        assert_eq!(ruler, None);
        assert!(!state_root.join("pho-docs/ui/preferences.txt").exists(), "just rendering Options must not write state");
    }

    #[test]
    fn p4c1_versions_autosave_hidden_tabs_and_read_focus_views_are_local_and_safe() {
        let dir = TestDir::new("p4c1-local");
        let state_root = dir.path().join("state");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let doc = dir.user_doc("p4c1.odt", source_bytes());
        let id = workspace.open_path(&doc).unwrap_or_else(|error| panic!("open: {error}"));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        assert_eq!(visible_ribbon_tabs(&[]).len(), 6);
        let filtered = visible_ribbon_tabs(&["Review".into(), "Home".into()]);
        assert!(filtered.contains(&RibbonTab::Home) && !filtered.contains(&RibbonTab::Review));
        assert_eq!(filtered.len(), 5);

        document.insert_text("saved snapshot body").unwrap_or_else(|error| panic!("edit: {error}"));
        document.save().unwrap_or_else(|error| panic!("save: {error}"));
        let snapshots = versions::list_snapshots(&state_root, &doc);
        assert_eq!(snapshots.len(), 1, "user Save records one local snapshot");
        let restored = versions::restore_copy(&state_root, &doc, &snapshots[0].file_name).unwrap_or_else(|error| panic!("restore copy: {error}"));
        assert_ne!(restored, doc);
        assert!(restored.exists() && doc.exists());
        let restored_again =
            versions::restore_copy(&state_root, &doc, &snapshots[0].file_name).unwrap_or_else(|error| panic!("restore copy 2: {error}"));
        assert_ne!(restored_again, restored);

        // Disabling local autosave stops recovery-draft creation until re-enabled.
        let mut no_status = None;
        update_preferences(&workspace.prefs, Some(&state_root), &mut no_status, |next| next.autosave = false);
        assert!(!document.autosave_enabled());
        document.mark_edited();
        document.last_edit = Some(Instant::now() - AUTOSAVE_DELAY);
        assert!(!document.autosave_if_due(Instant::now()).unwrap_or_else(|error| panic!("autosave off: {error}")));
        assert!(!document.recovery_draft_present);
        update_preferences(&workspace.prefs, Some(&state_root), &mut no_status, |next| next.autosave = true);
        assert!(document.autosave_enabled());
        assert!(document.autosave_if_due(Instant::now()).unwrap_or_else(|error| panic!("autosave on: {error}")));
        assert!(document.recovery_draft_present);

        // Read/Focus are local truthful chrome/read-only modes, mutually exclusive, and exit cleanly.
        let ctx = egui::Context::default();
        let _ = apply_toolbar_action(document, ToolbarAction::ToggleReadMode, &ctx);
        assert!(document.read_only_view && !document.focus_mode);
        let _ = apply_toolbar_action(document, ToolbarAction::ToggleFocusMode, &ctx);
        assert!(document.focus_mode && !document.read_only_view);
        let _ = apply_toolbar_action(document, ToolbarAction::ToggleFocusMode, &ctx);
        assert!(!document.focus_mode && !document.read_only_view);
        assert!(matches!(
            crate::commands::command_availability(CommandId::SideBySideView, crate::commands::CommandState::for_document(document)),
            Availability::Disabled(reason) if reason.contains("P5/P6")
        ));
        let _ = apply_toolbar_action(document, ToolbarAction::ToggleFocusMode, &ctx);
        assert!(document.focus_mode);
        let _ = apply_toolbar_action(document, ToolbarAction::ToggleFocusMode, &ctx);
        assert!(!document.focus_mode);
        drop(workspace);
    }

    #[test]
    fn p4c1_review_dirty_snapshot_guard_autosave_off_source_changed_and_readonly_copy_rules() {
        let dir = TestDir::new("p4c1-review");
        let state_root = dir.path().join("state");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("review.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        assert!(document.can_create_snapshot(), "clean saved document can create a snapshot");
        document.insert_text("dirty edit").unwrap_or_else(|error| panic!("edit: {error}"));
        assert!(!document.can_create_snapshot(), "dirty document must not silently snapshot the stale saved file");
        document.save().unwrap_or_else(|error| panic!("save: {error}"));
        assert!(document.can_create_snapshot());
        assert_eq!(versions::list_snapshots(&state_root, &path).len(), 1);

        assert!(shortcut_allowed_in_view(true, CommandId::Copy));
        assert!(shortcut_allowed_in_view(true, CommandId::SelectAll));
        assert!(!shortcut_allowed_in_view(true, CommandId::Cut));
        assert!(!shortcut_allowed_in_view(true, CommandId::Paste));
        assert!(!shortcut_allowed_in_view(true, CommandId::Bold));
        assert!(shortcut_allowed_in_view(false, CommandId::Cut));

        // AutoSave off also suppresses the SourceChanged safety draft and says so truthfully.
        let mut status = None;
        update_preferences(&workspace.prefs, Some(&state_root), &mut status, |next| next.autosave = false);
        document.mark_edited();
        fs::write(&path, b"changed-externally").unwrap_or_else(|error| panic!("{error}"));
        let error = document.save().err().unwrap_or_else(|| panic!("save must refuse SourceChanged"));
        let notice = document.handle_error(error);
        assert!(!document.recovery_draft_exists(), "AutoSave off must not create a new recovery draft");
        assert!(notice.body.contains("local AutoSave is off"), "{}", notice.body);
        drop(workspace);
    }

    #[test]
    fn p4c2_vertical_ruler_dialogs_and_page_blockers_are_truthful() {
        let dir = TestDir::new("p4c2-local");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let doc = dir.user_doc("p4c2.odt", source_bytes());
        let id = workspace.open_path(&doc).unwrap_or_else(|error| panic!("open: {error}"));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        let ctx = egui::Context::default();
        assert!(!document.vertical_ruler_open);
        let _ = apply_toolbar_action(document, ToolbarAction::ToggleVerticalRuler, &ctx);
        assert!(document.vertical_ruler_open);
        assert!(command_active(document, CommandId::VerticalRuler));
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 700.0))), ..Default::default() };
        let mut output = ctx.run_ui(input.clone(), |ui| {
            let ruler = egui::Rect::from_min_size(egui::pos2(0.0, 22.0), egui::vec2(24.0, 620.0));
            let canvas = egui::Rect::from_min_size(egui::pos2(24.0, -30.0), egui::vec2(800.0, 900.0));
            render_vertical_ruler(document, ui, ruler, canvas);
        });
        output.textures_delta.clear();
        document.ruler_open = true;
        document.zoom = 1.0;
        document.set_zoom_preset(ZoomPreset::PageWidth);
        let small =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(500.0, 400.0))), ..Default::default() };
        let mut output = ctx.run_ui(small, |ui| {
            let _ = render_canvas(document, ui);
        });
        output.textures_delta.clear();
        assert!(document.zoom < 1.0, "Page Width preset accounts for both rulers and scrollbars");
        document.ruler_open = false;
        document.reset_zoom();
        let _ = apply_toolbar_action(document, ToolbarAction::ToggleVerticalRuler, &ctx);
        assert!(!document.vertical_ruler_open);

        let _ = apply_toolbar_action(document, ToolbarAction::OpenWordCount, &ctx);
        assert!(document.word_count_dialog);
        let mut output = ctx.run_ui(input.clone(), |ui| {
            let _ = show_word_count_dialog(document, ui);
        });
        output.textures_delta.clear();
        assert!(document.word_count_dialog, "dialog stays open until user closes it");
        document.word_count_dialog = false;

        let _ = apply_toolbar_action(document, ToolbarAction::OpenFontParagraph, &ctx);
        assert!(document.font_paragraph_dialog);
        let mut output = ctx.run_ui(input, |ui| {
            let _ = show_font_paragraph_dialog(document, ui);
        });
        output.textures_delta.clear();
        assert!(document.font_paragraph_dialog);
        document.font_paragraph_dialog = false;

        let state = CommandState::for_document(document);
        assert!(matches!(command_availability(CommandId::PageGaps, state), Availability::Disabled(reason) if reason.contains("total page count")));
        let scroll = egui::style::ScrollStyle::default();
        let plain = canvas_fit_size(egui::vec2(800.0, 600.0), false, false, scroll);
        let ruled = canvas_fit_size(egui::vec2(800.0, 600.0), true, true, scroll);
        assert!((plain.x - ruled.x - theme::size::RULER).abs() < 0.01);
        assert!((plain.y - ruled.y - theme::size::RULER).abs() < 0.01);
        let mini = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(240.0, 34.0));
        assert!(pointer_in_mini_toolbar(egui::pos2(120.0, 110.0), Some(mini)));
        assert!(!pointer_in_mini_toolbar(egui::pos2(50.0, 50.0), Some(mini)));
        assert!(!pointer_in_mini_toolbar(egui::pos2(120.0, 110.0), None));
        document.word_count_dialog = true;
        assert!(document_shortcuts_blocked(document));
        document.word_count_dialog = false;
        document.font_paragraph_dialog = true;
        assert!(document_shortcuts_blocked(document));
        document.font_paragraph_dialog = false;
        assert!(!document_shortcuts_blocked(document));
        document.read_only_view = true;
        assert!(document_shortcuts_blocked(document));
        document.read_only_view = false;
        assert!(matches!(command_availability(CommandId::GoToPage, state), Availability::Disabled(reason) if reason.contains("GoToPage")));
        assert!(matches!(command_availability(CommandId::WebLayout, state), Availability::Disabled(reason) if reason.contains("Web Layout")));
        assert!(matches!(command_availability(CommandId::SideBySideView, state), Availability::Disabled(reason) if reason.contains("P5/P6")));
        assert!(matches!(command_availability(CommandId::SplitView, state), Availability::Disabled(reason) if reason.contains("P5/P6")));

        // Modal/overlay gating is shared by shortcut blocking and auxiliary Escape exit.
        document.focus_mode = true;
        assert!(!document_shortcuts_blocked(document), "Focus keeps editing shortcuts enabled");
        assert!(!auxiliary_exit_blocked(document));
        document.find_open = true;
        assert!(auxiliary_exit_blocked(document), "Escape while Find is open stays with Find");
        document.find_open = false;
        document.command_search_open = true;
        assert!(auxiliary_exit_blocked(document), "Escape while command search is open stays with palette");
        document.command_search_open = false;
        document.close_dialog = true;
        assert!(document_shortcuts_blocked(document) && auxiliary_exit_blocked(document));
        document.close_dialog = false;
        document.recovery_dialog = true;
        assert!(document_shortcuts_blocked(document) && auxiliary_exit_blocked(document));
        assert!(canvas_input_blocked(document), "recovery dialog must block canvas input");
        document.recovery_dialog = false;
        document.command_search_open = true;
        assert!(canvas_input_blocked(document));
        document.command_search_open = false;
        assert!(!canvas_input_blocked(document));
        document.dialog = Some(Notice { title: "x".into(), body: "y".into() });
        assert!(document_shortcuts_blocked(document) && auxiliary_exit_blocked(document));
        document.dialog = None;
        document.insert_panel = Some(InsertPanel::Table { rows: "1".into(), columns: "1".into() });
        assert!(document_shortcuts_blocked(document) && auxiliary_exit_blocked(document));
        document.insert_panel = None;
        document.word_count_dialog = true;
        assert!(document_shortcuts_blocked(document) && auxiliary_exit_blocked(document));
        document.word_count_dialog = false;
        document.font_paragraph_dialog = true;
        assert!(document_shortcuts_blocked(document) && auxiliary_exit_blocked(document));
        document.font_paragraph_dialog = false;
        assert!(!document_shortcuts_blocked(document) && !auxiliary_exit_blocked(document));
        document.focus_mode = false;
        drop(workspace);
    }

    #[test]
    fn p4c3_outline_and_draft_views_are_bounded_read_only_and_web_split_stay_blocked() {
        let dir = TestDir::new("p4c3-views");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let doc = dir.user_doc("p4c3.odt", source_bytes());
        let id = workspace.open_path(&doc).unwrap_or_else(|error| panic!("open: {error}"));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        let ctx = egui::Context::default();
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 700.0))), ..Default::default() };

        let _ = apply_toolbar_action(document, ToolbarAction::ToggleOutlineView, &ctx);
        assert!(document.outline_view && !document.draft_view && !document.read_only_view);
        assert!(command_active(document, CommandId::OutlineView));
        assert!(document_shortcuts_blocked(document));
        let mut output = ctx.run_ui(input.clone(), |ui| render_outline_view(document, ui));
        output.textures_delta.clear();
        let _ = apply_toolbar_action(document, ToolbarAction::ToggleOutlineView, &ctx);
        assert!(!document.outline_view);
        let _ = apply_toolbar_action(document, ToolbarAction::ToggleOutlineView, &ctx);
        assert!(document.exit_auxiliary_views(), "Escape/exit helper leaves auxiliary view");
        assert!(!document.outline_view && !document.exit_auxiliary_views());

        let _ = apply_toolbar_action(document, ToolbarAction::ToggleDraftView, &ctx);
        assert!(document.draft_view && !document.outline_view);
        assert!(command_active(document, CommandId::DraftView));
        let mut output = ctx.run_ui(input.clone(), |ui| render_draft_view(document, ui));
        output.textures_delta.clear();
        let _ = apply_toolbar_action(document, ToolbarAction::ToggleReadMode, &ctx);
        assert!(document.read_only_view && !document.draft_view, "Read Mode clears Draft view");
        let _ = apply_toolbar_action(document, ToolbarAction::ToggleReadMode, &ctx);
        assert!(!document.read_only_view);
        let _ = apply_toolbar_action(document, ToolbarAction::ToggleDraftView, &ctx);
        assert!(document.draft_view);
        let _ = apply_toolbar_action(document, ToolbarAction::ToggleDraftView, &ctx);
        assert!(!document.draft_view && document.fallback_lines.is_empty() && !document.draft_truncated);

        // Bounded read truncation is surfaced in Draft View rather than looking complete.
        document.send_command(".uno:TestStateTruncated", None).unwrap_or_else(|error| panic!("truncated setup: {error}"));
        let _ = apply_toolbar_action(document, ToolbarAction::ToggleDraftView, &ctx);
        assert!(document.draft_view && document.draft_truncated, "Draft View records 256 KiB truncation");
        let mut output = ctx.run_ui(input.clone(), |ui| render_draft_view(document, ui));
        output.textures_delta.clear();
        let _ = apply_toolbar_action(document, ToolbarAction::ToggleDraftView, &ctx);
        assert!(!document.draft_view && !document.draft_truncated);

        let state = CommandState::for_document(document);
        assert!(matches!(command_availability(CommandId::WebLayout, state), Availability::Disabled(reason) if reason.contains("Web Layout")));
        assert!(matches!(command_availability(CommandId::SideBySideView, state), Availability::Disabled(reason) if reason.contains("P5/P6")));
        assert!(matches!(command_availability(CommandId::SplitView, state), Availability::Disabled(reason) if reason.contains("P5/P6")));
        drop(workspace);
    }

    #[test]
    fn p5a_runtime_paths_prefer_install_then_dev_cache_and_fail_closed_on_font_config() {
        let dir = TestDir::new("p5a-paths");
        let exe = dir.path().join("install");
        fs::create_dir_all(exe.join("lib/libreoffice/program")).unwrap_or_else(|error| panic!("{error}"));
        fs::create_dir_all(exe.join("share/fonts")).unwrap_or_else(|error| panic!("{error}"));
        fs::write(exe.join("share/fonts/pho-fonts.conf"), b"<fontconfig/>\n").unwrap_or_else(|error| panic!("{error}"));
        let (bridge, program, fontconfig) = resolve_runtime_paths(&exe, None, None, None, None).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(bridge, exe.join("pho-docs-core"));
        assert_eq!(program, exe.join("lib/libreoffice/program"));
        assert_eq!(fontconfig, exe.join("share/fonts/pho-fonts.conf"));

        let broken = dir.path().join("broken");
        fs::create_dir_all(broken.join("lib/libreoffice/program")).unwrap_or_else(|error| panic!("{error}"));
        assert!(resolve_runtime_paths(&broken, None, None, None, None).is_err(), "missing fontconfig must fail closed");

        let cache = dir.path().join("cache/opt/libreoffice26.8/program");
        fs::create_dir_all(&cache).unwrap_or_else(|error| panic!("{error}"));
        let cache_fonts = cache.parent().unwrap_or_else(|| panic!("cache prefix")).join("share/fonts");
        fs::create_dir_all(&cache_fonts).unwrap_or_else(|error| panic!("{error}"));
        fs::write(cache_fonts.join("pho-fonts.conf"), b"<fontconfig/>\n").unwrap_or_else(|error| panic!("{error}"));
        let dev_exe = dir.path().join("dev-exe");
        fs::create_dir_all(&dev_exe).unwrap_or_else(|error| panic!("{error}"));
        let (_, program, fontconfig) = resolve_runtime_paths(&dev_exe, Some(&cache), None, None, None).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(program, cache);
        assert_eq!(fontconfig, cache_fonts.join("pho-fonts.conf"));

        let override_root = dir.path().join("custom-root");
        let override_program = override_root.join("lib/libreoffice/program");
        fs::create_dir_all(&override_program).unwrap_or_else(|error| panic!("{error}"));
        let override_fonts = override_root.join("share/fonts");
        fs::create_dir_all(&override_fonts).unwrap_or_else(|error| panic!("{error}"));
        fs::write(override_fonts.join("pho-fonts.conf"), b"<fontconfig/>\n").unwrap_or_else(|error| panic!("{error}"));
        let (_, program, fontconfig) =
            resolve_runtime_paths(&exe, None, None, Some(override_program.clone()), None).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(program, override_program);
        assert_eq!(fontconfig, override_fonts.join("pho-fonts.conf"), "program override derives its own install root config");
        let bare_override = dir.path().join("bare-override/lib/libreoffice/program");
        fs::create_dir_all(&bare_override).unwrap_or_else(|error| panic!("{error}"));
        assert!(
            resolve_runtime_paths(&exe, None, None, Some(bare_override), None).is_err(),
            "program override without its own config must not mix with the exe install config"
        );

        #[cfg(unix)]
        {
            let outside = dir.path().join("outside-share");
            fs::create_dir_all(outside.join("fonts")).unwrap_or_else(|error| panic!("{error}"));
            fs::write(outside.join("fonts/pho-fonts.conf"), b"<fontconfig/>\n").unwrap_or_else(|error| panic!("{error}"));
            let linked_exe = dir.path().join("linked-exe");
            fs::create_dir_all(linked_exe.join("lib/libreoffice/program")).unwrap_or_else(|error| panic!("{error}"));
            std::os::unix::fs::symlink(&outside, linked_exe.join("share")).unwrap_or_else(|error| panic!("{error}"));
            assert!(resolve_runtime_paths(&linked_exe, None, None, None, None).is_err(), "symlinked share parent must be rejected");
            let linked_custom_parent = dir.path().join("linked-custom-parent");
            std::os::unix::fs::symlink(&override_fonts, &linked_custom_parent).unwrap_or_else(|error| panic!("{error}"));
            assert!(
                resolve_runtime_paths(&exe, None, None, None, Some(linked_custom_parent.join("pho-fonts.conf"))).is_err(),
                "symlinked explicit fontconfig parent must be rejected"
            );
        }

        let custom = dir.path().join("custom.conf");
        fs::write(&custom, b"<fontconfig/>\n").unwrap_or_else(|error| panic!("{error}"));
        let explicit_program = dir.path().join("custom-program");
        let (_, program, fontconfig) =
            resolve_runtime_paths(&exe, None, None, Some(explicit_program.clone()), Some(custom.clone())).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(program, explicit_program);
        assert_eq!(fontconfig, custom);
        assert!(resolve_runtime_paths(&exe, None, None, None, Some(dir.path().join("missing.conf"))).is_err());
        #[cfg(unix)]
        {
            let link = dir.path().join("linked.conf");
            std::os::unix::fs::symlink(&custom, &link).unwrap_or_else(|error| panic!("{error}"));
            assert!(resolve_runtime_paths(&exe, None, None, None, Some(link)).is_err(), "symlinked fontconfig must be rejected");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn handoff_opens_document_in_running_workspace() {
        let dir = TestDir::new("handoff-ui");
        let state = dir.path().join("state");
        let config = dir.config();
        let server = pho_docs_engine::HandoffServer::bind(&state).unwrap_or_else(|error| panic!("bind: {error}"));
        let socket = pho_docs_engine::socket_path(&state);
        let mut workspace = Workspace::new_with_paths(Vec::new(), Some(config));
        workspace.attach_handoff(Some(server));
        let doc = dir.user_doc("handed.odt", source_bytes());
        pho_docs_engine::send_handoff(&state, std::slice::from_ref(&doc)).unwrap_or_else(|error| panic!("send: {error}"));
        workspace.poll_handoffs();
        assert_eq!(workspace.windows.len(), 1, "handoff opens the path in the running workspace");
        let (_, document) = workspace.windows.iter().next().unwrap_or_else(|| panic!("window"));
        assert_eq!(document.name, "handed.odt");
        assert_eq!(workspace.root_status.as_deref(), Some("Opened a document from another launch"));
        drop(workspace);
        assert!(!socket.exists(), "workspace drop removes handoff socket");
    }
}
