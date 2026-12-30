//! Desktop workspace: Home/Backstage window, one native window per document, tile canvas and
//! engine dialogs. One document window owns one `Session`/core process (A4).

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use egui::{Align, Layout, RichText, Ui};
use pho_docs_engine::{EngineConfig, EngineError};
use pho_docs_protocol::{KeyEventKind, MouseEventKind};
use pho_theme::ControlSize;
use pho_ui::buttons::{Arrangement, Button, ControlPlace, IconButton, RibbonLook};
use pho_ui::contract::{Bind, Pad, PopupKind, Props as _, Show as _, ShowContainer as _};
use pho_ui::dialog::Dialog;
use pho_ui::display::Icon;
use pho_ui::shell::embed::CloseDecision;
use pho_ui::style::{GlyphRole, Variant};
use pho_window::{Document, WindowId, WindowList, WindowMenu};

use crate::commands::{
    Availability, CommandId, CommandState, backstage_availability, command_actionable, command_availability, command_spec, command_tooltip,
    consume_shortcut, contextual_tabs, ribbon_groups, search_commands,
};
use crate::document::{
    AUTOSAVE_DELAY, Alignment, BackstagePage, DocumentWindow, FONT_FAMILIES, FindPaneTab, HIGHLIGHTS, InsertPanel, LineSpacing, Notice,
    PageOrientation, PageSize, ParagraphStyle, PathPanelKind, RibbonTab, TEXT_COLORS, TWIPS_PER_PIXEL, ZoomPreset, key_edits, lok_key_code,
};
use crate::i18n;
use crate::icons::{self, UiIcon};
use crate::office;
use crate::state::{self, OptionsPage, RibbonDisplay, UiPreferences};
use crate::theme;
use crate::versions;

/// The root window is the Home/Backstage launcher; each document gets its own viewport.
pub(crate) struct Workspace {
    windows: WindowList<DocumentWindow>,
    /// Document hosted in the root Start/editor viewport (single-window Start flow).
    root_document: Option<WindowId>,
    next_session: u64,
    next_untitled: u64,
    config_override: Option<EngineConfig>,
    path_input: String,
    backstage_search: String,
    backstage_favorites: bool,
    capture_state: Option<String>,
    initial_paths: Vec<PathBuf>,
    started: bool,
    exit_requested: bool,
    exit_focus_sent: bool,
    root_dialog: Option<Notice>,
    root_status: Option<String>,
    backstage_page: BackstagePage,
    template_selected: &'static str,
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
            root_document: None,
            next_session: 0,
            next_untitled: 1,
            config_override,
            path_input: String::new(),
            backstage_search: String::new(),
            backstage_favorites: false,
            capture_state: std::env::var("PHO_DOCS_CAPTURE_STATE").ok(),
            initial_paths,
            started: false,
            exit_requested: false,
            exit_focus_sent: false,
            root_dialog: None,
            root_status: None,
            backstage_page: BackstagePage::Home,
            template_selected: "blank",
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
                let opened = if self.root_document.is_none() { self.open_path_from_root(&path) } else { self.open_path(&path) };
                match opened {
                    Ok(id) => {
                        if self.root_document != Some(id) {
                            self.windows.focus(id);
                        }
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
        // A sealed request belongs only to the exact previous completed
        // pass. Even if a custom host never ran our output hook, never replay.
        ctx.data_mut(|data| data.remove::<RootPasteSeal>(root_paste_key()));
        let mut root_paste = None;
        let root_at_entry = self.root_document;
        let mut root_competing = self.root_dialog.is_some();
        if self.capture_state.is_some() && !self.windows.is_empty() {
            let state = self.capture_state.take().unwrap_or_default();
            let target = self.root_document.or_else(|| self.windows.active()).or_else(|| self.windows.ids().next());
            if let Some(document) = target.and_then(|id| self.windows.get_mut(id)) {
                apply_capture_state(document, &state);
                if state == "insert-table-grid" {
                    ctx.data_mut(|data| data.insert_temp(insert_table_menu_id(document).with("capture-open"), true));
                }
                if state == "status-zoom-menu" {
                    // Wait for the native initial viewport and core status
                    // callbacks to settle before opening the capture menu.
                    let due = ctx.input(|input| input.time) + 1.0;
                    ctx.data_mut(|data| data.insert_temp(status_input_id(document).with("capture-menu"), due));
                }
            }
        }
        if let Some(id) = self.root_document {
            let menu = self.window_menu();
            let mut action = None;
            if let Some(document) = self.windows.get_mut(id) {
                if std::mem::take(&mut document.activate_once) {
                    root_competing = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                let title = document.window_title();
                if document.last_title.as_deref() != Some(title.as_str()) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
                    document.last_title = Some(title);
                }
                action = show_document_with_root_paste(document, ui, &menu, Some(&mut root_paste));
            }
            if let Some(action) = action {
                root_competing = true;
                self.apply_doc_action(&ctx, id, action);
            }
        } else {
            self.show_root(ui);
        }
        root_competing |= self.show_documents(&ctx, root_paste.is_some() && !root_competing);
        if let Some(notice) = self.root_dialog.clone() {
            root_competing = true;
            if office::show_notice(ui, &notice.title, &notice.body) {
                self.root_dialog = None;
            }
        }
        if self.root_dialog.is_some() {
            office::modal_titlebar_overlay(ui.ctx(), None, "root");
        }
        if !root_competing
            && !self.exit_requested
            && self.root_dialog.is_none()
            && self.root_document == root_at_entry
            && let (Some(id), Some(candidate)) = (root_at_entry, root_paste)
            && let Some(document) = self.windows.get_mut(id)
        {
            candidate.seal(&ctx, document);
        }
    }

    fn startup(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        let paths = std::mem::take(&mut self.initial_paths);
        let paths_empty = paths.is_empty();
        let mut first_error: Option<Notice> = None;
        let mut failures = 0_usize;
        for path in paths {
            let opened = if self.root_document.is_none() { self.open_path_from_root(&path) } else { self.open_path(&path) };
            if let Err(error) = opened {
                failures += 1;
                if first_error.is_none() {
                    first_error = Some(open_error_notice(error));
                }
            }
        }
        if paths_empty && self.capture_state.as_deref() == Some("start-blank") {
            // Review-only capture hook: start from the Start window and open Blank in the root viewport.
            let _ = self.open_template_from_root(None);
            self.capture_state = None;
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
        self.open_path_with(path, false)
    }

    fn open_path_with(&mut self, path: &Path, root_hosted: bool) -> Result<WindowId, EngineError> {
        let absolute = absolute_path(path)?;
        let config = self.config_for_open()?;
        let session_id = self.next_session_id();
        let mut document = DocumentWindow::open(config, session_id, &absolute, Arc::clone(&self.prefs), self.file_root.clone())?;
        document.apply_default_preferences();
        if root_hosted {
            document.viewport_id = egui::ViewportId::ROOT;
        }
        let recent_status = self.remember_recent(&absolute);
        let id = self.windows.open(document);
        if root_hosted {
            self.root_document = Some(id);
        }
        self.root_status = recent_status.err();
        Ok(id)
    }

    fn open_path_from_root(&mut self, path: &Path) -> Result<WindowId, EngineError> {
        self.open_path_with(path, true)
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
        self.open_template(None)
    }

    fn open_template(&mut self, template: Option<&'static str>) -> Result<WindowId, EngineError> {
        self.open_template_with(template, false)
    }

    fn open_template_from_root(&mut self, template: Option<&'static str>) -> Result<WindowId, EngineError> {
        self.open_template_with(template, true)
    }

    fn open_template_with(&mut self, template: Option<&'static str>, root_hosted: bool) -> Result<WindowId, EngineError> {
        let config = self.config_for_open()?;
        let state = pho_docs_engine::resolve_state_root(&config.state_root)?;
        loop {
            let serial = self.next_untitled;
            self.next_untitled = serial.checked_add(1).ok_or_else(|| EngineError::InvalidDocument("new-document serial overflow".into()))?;
            let template = template.filter(|key| *key != "blank");
            let created = match template {
                Some(key) => pho_docs_engine::create_template_document(&state, serial, key),
                None => pho_docs_engine::create_blank_document(&state, serial),
            };
            match created {
                Ok(seed) => {
                    let session_id = self.next_session_id();
                    match DocumentWindow::open_seed(config.clone(), session_id, &seed, serial, Arc::clone(&self.prefs), self.file_root.clone()) {
                        Ok(mut document) => {
                            document.apply_default_preferences();
                            if root_hosted {
                                document.viewport_id = egui::ViewportId::ROOT;
                            }
                            let id = self.windows.open(document);
                            if root_hosted {
                                self.root_document = Some(id);
                            }
                            self.root_status = Some(match template.and_then(template_label) {
                                Some(name) => i18n::tf("New document: {name}", &[("name", i18n::t(name))]),
                                None => i18n::t("New blank document").to_owned(),
                            });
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
        match self.open_path_from_root(Path::new(&trimmed)) {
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
        if let Err(error) = self.open_path_from_root(&path) {
            self.root_dialog = Some(open_error_notice(error));
        }
    }

    fn show_root(&mut self, ui: &mut Ui) {
        let tokens = theme::tokens(ui);
        office::resize_zones(ui.ctx(), None, "root", office::has_integrated_frame(ui.ctx()));
        ui.painter().rect_filled(ui.max_rect(), 0.0, tokens.frame);
        let mut open_input = false;
        let mut open_sample = false;
        let mut open_template: Option<&'static str> = None;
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
        let mut template_selected = self.template_selected;
        let mut new_page: Option<BackstagePage> = None;

        egui::Panel::top("pho-docs-root-top")
            .exact_size(theme::size::TOP_BAR)
            .show_separator_line(true)
            .frame(egui::Frame::new().fill(tokens.titlebar).inner_margin(egui::Margin::symmetric(theme::spacing::SM as i8, 0)))
            .show(ui, |ui| {
                let title_rect = ui.max_rect();
                ui.style_mut().interaction.selectable_labels = false;
                let title_action = office::titlebar_action(ui, title_rect, "root");
                let captions = office::app_captions(ui.ctx());
                let (left_inset, right_inset) = office::titlebar_insets(ui.ctx());
                let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
                ui.horizontal_centered(|ui| {
                    if let Some((caps, plan)) = &captions
                        && !plan.left().is_empty()
                    {
                        office::caption_buttons_for(ui, caps, plan, office::CaptionSide::Left, None, maximized);
                    }
                    if left_inset > 0.0 {
                        ui.add_space(left_inset);
                    }
                    let _ = Icon::new(icons::spec(UiIcon::AppMark)).show(ui);
                    ui.label(RichText::new("PHO Docs").strong().size(theme::font::TITLE).color(tokens.text_primary));
                    ui.separator();
                    ui.label(RichText::new(page.label()).size(theme::font::LABEL).color(tokens.text_secondary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if right_inset > 0.0 {
                            ui.add_space(right_inset);
                        }
                        if let Some((caps, plan)) = &captions
                            && !plan.right().is_empty()
                        {
                            office::caption_buttons_for(ui, caps, plan, office::CaptionSide::Right, None, maximized);
                        }
                        office::account_placeholder(ui, tokens, "PHO", i18n::t("Local profile placeholder (no account or cloud)"));
                        let output =
                            Button::new(language_label).icon(icons::spec(UiIcon::Language)).variant(Variant::GHOST).size(ControlSize::Sm).show(ui);
                        let clicked = output.clicked();
                        output.response.on_hover_text(i18n::t("Language"));
                        if clicked {
                            language_change = Some(next_language.to_owned());
                        }
                    });
                });
                office::apply_titlebar_action(ui.ctx(), None, title_action, maximized);
                if tokens.ribbon_accent.a() > 0 {
                    let rect = ui.max_rect();
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 3.0), rect.right_bottom()),
                        0.0,
                        tokens.ribbon_accent,
                    );
                }
            });

        egui::Panel::left("pho-docs-root-nav")
            .exact_size(theme::size::START_NAV)
            .resizable(false)
            .show_separator_line(true)
            .frame(egui::Frame::new().fill(tokens.chrome).inner_margin(egui::Margin::symmetric(theme::spacing::SM as i8, theme::spacing::SM as i8)))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for entry in [BackstagePage::Home, BackstagePage::New, BackstagePage::Open] {
                        let availability = backstage_availability(entry, registry_state);
                        let enabled = matches!(availability, Availability::Enabled);
                        let tooltip = match availability {
                            Availability::Disabled(reason) => reason.to_owned(),
                            Availability::Enabled => entry.label().to_owned(),
                        };
                        if office::rail_item_stacked(ui, tokens, entry.label(), icons::for_backstage(entry), entry == page, enabled, tooltip.as_str())
                        {
                            new_page = Some(entry);
                        }
                    }
                    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        if office::rail_item_stacked(
                            ui,
                            tokens,
                            i18n::t("Options"),
                            UiIcon::Options,
                            page == BackstagePage::Options,
                            true,
                            i18n::t("Options"),
                        ) {
                            new_page = Some(BackstagePage::Options);
                        }
                        let _ = office::rail_item_stacked(
                            ui,
                            tokens,
                            i18n::t("Account"),
                            UiIcon::Account,
                            false,
                            false,
                            i18n::t("Local profile placeholder (no account or cloud)"),
                        );
                    });
                });
            });

        egui::CentralPanel::default().frame(egui::Frame::new().fill(tokens.frame)).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("pho-docs-root-scroll").auto_shrink([false, false]).show(ui, |ui| {
                egui::Frame::new().inner_margin(egui::Margin::symmetric(theme::spacing::XXL as i8, 0)).show(ui, |ui| {
                    ui.add_space(theme::spacing::XL);
                    let samples = local_samples();
                    match page {
                        BackstagePage::Home => {
                            page_heading(ui, tokens, i18n::t("New"));
                            if let Some(status) = &self.root_status {
                                ui.label(RichText::new(status).color(tokens.text_secondary));
                            }
                            ui.add_space(theme::spacing::MD);
                            render_local_template_cards(ui, tokens, &mut template_selected, &mut open_template);
                            ui.add_space(theme::spacing::MD);
                            render_backstage_chips(ui, tokens, &mut self.backstage_search, &mut self.backstage_favorites);
                            ui.add_space(theme::spacing::SM);
                            let paths = if self.backstage_favorites { &pinned } else { &recent };
                            if let Some(path) = render_recent_table(
                                ui,
                                tokens,
                                paths,
                                &self.backstage_search,
                                Some((&pinned, &mut toggle_pin)),
                            ) {
                                open_path = Some(path);
                            }
                            if self.exit_requested {
                                ui.add_space(theme::spacing::MD);
                                ui.label(RichText::new(i18n::t("Close all document windows to exit PHO Docs.")).color(tokens.text_secondary));
                            }
                        }
                        BackstagePage::New => {
                            page_heading(ui, tokens, i18n::t("New"));
                            ui.label(
                                RichText::new(i18n::t(
                                    "Create a blank local document; Save As chooses where it is written. Online templates require network access and are not used.",
                                ))
                                .color(tokens.text_secondary),
                            );
                            ui.add_space(theme::spacing::MD);
                            render_local_template_cards(ui, tokens, &mut template_selected, &mut open_template);
                            ui.add_space(theme::spacing::SM);
                            ui.label(RichText::new(i18n::t("Local sample gallery (bundled sample/p0 files only)")).strong().color(tokens.text_primary));
                            if samples.is_empty() {
                                ui.label(RichText::new(i18n::t("No local sample documents are available.")).color(tokens.text_secondary));
                            }
                            for entry in samples {
                                ui.horizontal(|ui| {
                                    ui.label(&entry.name);
                                    ui.label(RichText::new(entry.format).color(tokens.text_secondary));
                                    if icon_text_button(ui, i18n::t("Preview"), UiIcon::Picture, Variant::GHOST) {
                                        sample_preview = Some(entry.path.clone());
                                    }
                                    if icon_text_button(ui, i18n::t("Open"), UiIcon::Open, Variant::GHOST) {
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
                            page_heading(ui, tokens, i18n::t("Open"));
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
                                if icon_text_button(ui, i18n::t("Open"), UiIcon::Open, Variant::PRIMARY) {
                                    open_input = true;
                                }
                                if button(ui, i18n::t("Open sample"), Variant::GHOST) {
                                    open_sample = true;
                                }
                            });
                            ui.add_space(theme::spacing::MD);
                            ui.separator();
                            ui.add_space(theme::spacing::SM);
                            render_backstage_chips(ui, tokens, &mut self.backstage_search, &mut self.backstage_favorites);
                            ui.add_space(theme::spacing::SM);
                            let paths = if self.backstage_favorites { &pinned } else { &recent };
                            if let Some(path) = render_recent_table(
                                ui,
                                tokens,
                                paths,
                                &self.backstage_search,
                                Some((&pinned, &mut toggle_pin)),
                            ) {
                                open_path = Some(path);
                            }
                        }
                        BackstagePage::Recent => {
                            page_heading(ui, tokens, i18n::t("Recent"));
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
                            ui.add_space(theme::spacing::SM);
                            render_backstage_chips(ui, tokens, &mut self.backstage_search, &mut self.backstage_favorites);
                            ui.add_space(theme::spacing::SM);
                            let paths = if self.backstage_favorites { &pinned } else { &recent };
                            if let Some(path) = render_recent_table(
                                ui,
                                tokens,
                                paths,
                                &self.backstage_search,
                                Some((&pinned, &mut toggle_pin)),
                            ) {
                                open_path = Some(path);
                            }
                        }
                        BackstagePage::Info => {
                            page_heading(ui, tokens, i18n::t("Info"));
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
                            render_office_theme_summary(ui, tokens, &prefs);
                        }
                        BackstagePage::Save | BackstagePage::SaveAs | BackstagePage::Print | BackstagePage::ExportPdf => {
                            page_heading(ui, tokens, page.label());
                            ui.label(RichText::new(i18n::t("Saving and export need an open document.")).color(tokens.text_secondary));
                            if icon_text_button(ui, i18n::t("Open"), UiIcon::Open, Variant::PRIMARY) {
                                new_page = Some(BackstagePage::Open);
                            }
                        }
                        BackstagePage::Options => {
                            page_heading(ui, tokens, i18n::t("Options"));
                            let mut no_ruler = |_value: bool| {};
                            render_options_page(ui, &mut options_page, &prefs, file_root.as_deref(), &mut options_status, &options_ctx, &mut no_ruler, true);
                        }
                    }
                    ui.add_space(theme::spacing::XXL);
                });
            });
        });

        self.options_page = options_page;
        self.sample_preview = sample_preview;
        if let Some(language) = language_change {
            update_preferences(&prefs, file_root.as_deref(), &mut options_status, |next| next.language = Some(language.clone()));
            apply_language_preference(Some(&language), ui.ctx());
        }
        self.template_selected = template_selected;
        if options_status != initial_root_status {
            self.root_status = options_status;
        }
        if let Some(path) = toggle_pin {
            self.toggle_pinned(&path);
        }
        if let Some(path) = open_path {
            if let Err(error) = self.open_path_from_root(&path) {
                self.root_dialog = Some(open_error_notice(error));
            }
            ui.ctx().request_repaint();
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
        if let Some(template) = open_template {
            if let Err(error) = self.open_template_from_root((template != "blank").then_some(template)) {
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
    }

    fn show_documents(&mut self, ctx: &egui::Context, inspect_root_paste: bool) -> bool {
        let menu = self.window_menu();
        let mut actions: Vec<(WindowId, DocAction)> = Vec::new();
        let mut competing = false;
        for (id, document) in self.windows.iter_mut() {
            if self.root_document == Some(id) {
                continue;
            }
            let title = document.window_title();
            if document.last_title.as_deref() != Some(title.as_str()) {
                ctx.send_viewport_cmd_to(document.viewport_id, egui::ViewportCommand::Title(title.clone()));
                document.last_title = Some(title.clone());
            }
            let viewport_id = document.viewport_id;
            let builder = egui::ViewportBuilder::default()
                .with_app_id(crate::APP_ID)
                .with_title(title)
                .with_inner_size(crate::window_size([1100.0, 800.0], [640.0, 480.0]))
                .with_min_inner_size([640.0, 480.0])
                .with_clamp_size_to_monitor_size(crate::clamp_window_to_monitor([640.0, 480.0]));
            let mut builder = crate::apply_window_frame(crate::apply_app_icon(builder));
            if document.activate_once {
                competing = true;
                builder = builder.with_active(true);
                document.activate_once = false;
            }
            ctx.show_viewport_immediate(viewport_id, builder, |ui, _class| {
                // Immediate child outputs return independently. Observe only
                // actual competing child input for an eligible root candidate,
                // even if that child was unfocused. Never consume or alter it.
                if inspect_root_paste {
                    competing |= root_paste_competing_child_input(ui);
                }
                if let Some(action) = show_document(document, ui, &menu) {
                    actions.push((id, action));
                }
            });
        }
        competing |= !actions.is_empty();
        for (id, action) in actions {
            self.apply_doc_action(ctx, id, action);
        }
        if self.exit_requested && self.windows.is_empty() {
            competing = true;
            self.exit_requested = false;
            self.exit_focus_sent = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        competing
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
            DocAction::NewTemplate(template) => {
                if let Err(error) = self.open_template(Some(template)) {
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
        let root_hosted = self.root_document == Some(id);
        let Some(closed) = self.windows.close(id) else { return };
        let mut document = closed.data;
        if !root_hosted {
            ctx.send_viewport_cmd_to(document.viewport_id, egui::ViewportCommand::Close);
        }
        document.close();
        if root_hosted {
            self.root_document = None;
            self.exit_requested = false;
            self.exit_focus_sent = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Title("PHO Docs".to_owned()));
        }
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
    NewTemplate(&'static str),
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
    InsertTableSize { columns: u32, rows: u32 },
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
    OpenFontDialog,
    OpenParagraphDialog,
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
        || document.options_dialog
        || document.replace_dialog
        || document.font_dialog
        || document.paragraph_dialog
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

const LOCAL_TEMPLATES: [(&str, &str, office::TemplatePreview); 8] = [
    ("blank", "Blank document", office::TemplatePreview::Blank),
    ("welcome", "Welcome guide", office::TemplatePreview::Welcome),
    ("spaced", "Single spaced (blank)", office::TemplatePreview::Spaced),
    ("calendar", "Calendar snapshot", office::TemplatePreview::Calendar),
    ("contents", "Table of contents", office::TemplatePreview::Contents),
    ("resume", "Chronicle resume", office::TemplatePreview::Resume),
    ("cover", "Chronicle cover letter", office::TemplatePreview::CoverLetter),
    ("report", "Project report", office::TemplatePreview::Report),
];

fn template_label(key: &str) -> Option<&'static str> {
    LOCAL_TEMPLATES.iter().find(|(candidate, _, _)| *candidate == key).map(|(_, label, _)| *label)
}

/// Distribute original templates across a full desktop row and wrap
/// narrower File/Start panes instead of hiding later cards horizontally.
fn template_gallery_layout(available: f32) -> (usize, f32) {
    let min_gap = 8.0;
    let width = theme::size::TEMPLATE_CARD_WIDTH;
    let fit = (((available + min_gap) / (width + min_gap)).floor() as usize).clamp(1, LOCAL_TEMPLATES.len());
    // Prefer two balanced rows to a wide row plus an isolated last card.
    let columns = if (5..=7).contains(&fit) { 4 } else { fit };
    let slot = (available / columns as f32).clamp(width, theme::size::TEMPLATE_SLOT_MAX);
    (columns, slot)
}

fn render_local_template_cards(ui: &mut Ui, tokens: theme::Tokens, selected: &mut &'static str, open_template: &mut Option<&'static str>) {
    let tooltip = i18n::t("Original local template (no network templates)");
    let (columns, slot) = template_gallery_layout(ui.available_width());
    let width = theme::size::TEMPLATE_CARD_WIDTH;
    let gap = slot - width;
    let gallery_id = ui.make_persistent_id("pho-docs-template-cards");
    let reflow = ui.ctx().data_mut(|d| {
        let old = d.get_temp::<usize>(gallery_id.with("columns"));
        d.insert_temp(gallery_id.with("columns"), columns);
        old.is_some_and(|old| old != columns)
    });
    if columns == LOCAL_TEMPLATES.len() {
        ui.add_space(16.0);
    }
    for (row, templates) in LOCAL_TEMPLATES.chunks(columns).enumerate() {
        if row != 0 {
            ui.add_space(theme::spacing::SM);
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(gap * 0.5);
            for (index, &(key, label, preview)) in templates.iter().enumerate() {
                if index != 0 {
                    ui.add_space(gap);
                }
                let response = office::template_card_preview(ui, tokens, i18n::t(label), tooltip, preview, gallery_id.with(key), *selected == key);
                if (response.gained_focus() || (reflow && response.has_focus()))
                    && (response.rect.top() < ui.clip_rect().top() + 2.0 || response.rect.bottom() > ui.clip_rect().bottom() - 2.0)
                {
                    response.scroll_to_me_animation(Some(Align::Center), egui::style::ScrollAnimation::none());
                }
                if response.clicked() {
                    *selected = key;
                    *open_template = Some(key);
                }
            }
        });
    }
}

fn filtered_paths(paths: &[PathBuf], search: &str) -> Vec<PathBuf> {
    let needle = search.trim().to_lowercase();
    paths
        .iter()
        .filter(|path| {
            if needle.is_empty() {
                return true;
            }
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_lowercase();
            let text = path.to_string_lossy().to_lowercase();
            name.contains(&needle) || text.contains(&needle)
        })
        .cloned()
        .collect()
}

type ModifiedCache = std::collections::HashMap<PathBuf, (std::time::SystemTime, Option<std::time::SystemTime>)>;
static MODIFIED_CACHE: OnceLock<Mutex<ModifiedCache>> = OnceLock::new();

fn prune_modified_cache(paths: &[PathBuf]) {
    if let Some(cache) = MODIFIED_CACHE.get() {
        let mut guard = cache.lock().unwrap_or_else(|poison| poison.into_inner());
        guard.retain(|path, _| paths.iter().any(|entry| entry == path));
    }
}

fn modified_label(path: &Path) -> String {
    let now = std::time::SystemTime::now();
    let modified = {
        let cache = MODIFIED_CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
        let mut guard = cache.lock().unwrap_or_else(|poison| poison.into_inner());
        let fresh =
            guard.get(path).is_some_and(|(checked, modified)| modified.is_some() && now.duration_since(*checked).is_ok_and(|age| age.as_secs() < 30));
        if fresh {
            guard.get(path).and_then(|(_, modified)| *modified)
        } else {
            let modified = std::fs::metadata(path).and_then(|meta| meta.modified()).ok();
            if modified.is_some() {
                guard.insert(path.to_path_buf(), (now, modified));
            } else {
                guard.remove(path);
            }
            modified
        }
    };
    let Some(modified) = modified else {
        return "—".to_owned();
    };
    let Ok(elapsed) = now.duration_since(modified) else {
        return i18n::t("just now").to_owned();
    };
    let seconds = elapsed.as_secs();
    if seconds < 60 {
        i18n::t("just now").to_owned()
    } else if seconds < 3600 {
        let count = (seconds / 60).to_string();
        i18n::tf("{count}m ago", &[("count", &count)])
    } else if seconds < 86_400 {
        let count = (seconds / 3600).to_string();
        i18n::tf("{count}h ago", &[("count", &count)])
    } else {
        let count = (seconds / 86_400).to_string();
        i18n::tf("{count}d ago", &[("count", &count)])
    }
}

/// Recent file table matching the Word Backstage "Name" table; returns the chosen path.
fn render_recent_table(
    ui: &mut Ui,
    tokens: theme::Tokens,
    paths: &[PathBuf],
    search: &str,
    pin: Option<(&[PathBuf], &mut Option<PathBuf>)>,
) -> Option<PathBuf> {
    prune_modified_cache(paths);
    let filtered = filtered_paths(paths, search);
    let pinned_list = pin.as_ref().map(|(pinned, _)| *pinned);
    let mut toggle_pin = pin.map(|(_, toggle)| toggle);
    let mut chosen = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new(i18n::t("Name")).size(theme::font::CAPTION).strong().color(tokens.text_secondary));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_sized(
                [110.0, 20.0],
                egui::Label::new(RichText::new(i18n::t("Date modified")).size(theme::font::CAPTION).strong().color(tokens.text_secondary)),
            );
        });
    });
    ui.separator();
    if filtered.is_empty() {
        ui.label(RichText::new(i18n::t("No matching local documents.")).size(theme::font::CAPTION).color(tokens.text_secondary));
    }
    for path in filtered {
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("?").to_owned();
        let detail = path.to_string_lossy();
        let date = modified_label(&path);
        let pin_label = pinned_list.map(|pinned| if pinned.contains(&path) { i18n::t("Unpin") } else { i18n::t("Pin") });
        let (open, pinned_clicked) = office::table_row(ui, &name, &detail, &date, i18n::t("Open"), true, pin_label);
        if open {
            chosen = Some(path.clone());
        }
        if pinned_clicked && let Some(toggle) = toggle_pin.as_deref_mut() {
            *toggle = Some(path);
        }
        ui.separator();
    }
    chosen
}

fn render_backstage_chips(ui: &mut Ui, tokens: theme::Tokens, search: &mut String, favorites: &mut bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::spacing::SM;
        if office::chip(ui, tokens, i18n::t("Recent"), !*favorites, true, i18n::t("Recent local documents")) {
            *favorites = false;
        }
        if office::chip(ui, tokens, i18n::t("Favorites"), *favorites, true, i18n::t("Pinned local documents")) {
            *favorites = true;
        }
        let shared_reason = i18n::t("Shared files require cloud/account services, which are out of scope for this local-first v1.");
        let _ = office::chip(ui, tokens, i18n::t("Shared with Me"), false, false, shared_reason);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let _ = office::search_field(ui, tokens, search, i18n::t("Search for a file"), 300.0);
        });
    });
}

/// Review-only fixed-state hook (`PHO_DOCS_CAPTURE_STATE`) for live reference captures.
fn apply_capture_state(document: &mut DocumentWindow, state: &str) {
    match state {
        "backstage" | "home" => document.open_backstage(BackstagePage::Home),
        "new" => document.open_backstage(BackstagePage::New),
        "open" => document.open_backstage(BackstagePage::Open),
        "recent" => document.open_backstage(BackstagePage::Recent),
        "info" => document.open_backstage(BackstagePage::Info),
        "save-as" => document.open_backstage(BackstagePage::SaveAs),
        "export-pdf" => document.open_backstage(BackstagePage::ExportPdf),
        "options" => document.open_options_dialog(),
        "find" => document.open_find(false),
        "replace" => document.open_find(true),
        "font" => document.font_dialog = true,
        "paragraph" => document.paragraph_dialog = true,
        "layout" => document.active_tab = RibbonTab::Layout,
        "view" => document.active_tab = RibbonTab::View,
        "insert" | "insert-table-grid" => document.active_tab = RibbonTab::Insert,
        "insert-table-dialog" => {
            document.active_tab = RibbonTab::Insert;
            document.open_insert_table();
        }
        "unsaved" => document.close_dialog = true,
        "recovery" => document.recovery_dialog = true,
        "notice" => {
            document.handle_error(EngineError::InvalidDocument("table columns and rows must be whole numbers 1..=20".into()));
        }
        "review" => document.active_tab = RibbonTab::Review,
        "word-count" => {
            document.active_tab = RibbonTab::Review;
            document.word_count_dialog = true;
        }
        _ => {}
    }
}

struct TitlebarRegions {
    show_search: bool,
    search: egui::Rect,
    left: egui::Rect,
    right: egui::Rect,
}

/// Titlebar split: hidden/shrunk centered search, a non-clipped left region and a right region wide enough for
/// profile/caption buttons and any macOS lights inset.
fn titlebar_regions(rect: egui::Rect, has_captions: bool, right_inset: f32, has_colorful_accent: bool) -> TitlebarRegions {
    let show_search = rect.width() >= 1600.0;
    // Preserve the legacy centered budget for neighbouring QAT, title and dirty state.
    let reserved_search_width = (rect.width() * 0.195).clamp(190.0, 370.0);
    let mut search = if show_search {
        let height = 31.0;
        let bottom = rect.bottom() - if has_colorful_accent { 3.0 } else { 0.0 };
        let center_y = (rect.center().y + 3.5).min(bottom - height / 2.0);
        egui::Rect::from_center_size(egui::pos2(rect.center().x + 8.0, center_y), egui::vec2(reserved_search_width - 2.0, height))
    } else {
        egui::Rect::NOTHING
    };
    let gap = theme::spacing::SM;
    let right_width = (if has_captions { 290.0 } else { 220.0 } + right_inset).min(rect.width() * 0.42);
    let right = egui::Rect::from_min_max(egui::pos2((rect.right() - right_width).max(rect.left()), rect.top()), rect.max);
    if show_search {
        search.max.x = search.right().min(right.left() - gap);
    }
    let left_end = if show_search { rect.center().x - reserved_search_width / 2.0 - gap } else { right.left() - gap };
    let left = egui::Rect::from_min_max(rect.min, egui::pos2(left_end.max(rect.left()), rect.bottom()));
    TitlebarRegions { show_search, search, left, right }
}

/// Fit the narrow affordance only into space left by the controls actually laid out this frame.
/// Neither a longer localized title nor a custom QAT may be overpainted; Alt+Q remains available.
fn compact_search_slot(bar: egui::Rect, left_end: f32, right_start: f32) -> Option<egui::Rect> {
    fit_search_slot(bar, left_end, right_start, 28.0, theme::spacing::XS)
}

fn fit_search_slot(bar: egui::Rect, left_end: f32, right_start: f32, side: f32, gap: f32) -> Option<egui::Rect> {
    let low = left_end.max(bar.left()) + gap;
    let high = right_start.min(bar.right()) - gap - side;
    if low > high || bar.height() < side {
        return None;
    }
    let left = (bar.center().x - side / 2.0).clamp(low, high);
    Some(egui::Rect::from_min_size(egui::pos2(left, bar.center().y - side / 2.0), egui::vec2(side, side)))
}

fn document_modal_open(document: &DocumentWindow) -> bool {
    document.recovery_dialog
        || document.close_dialog
        || document.insert_panel.is_some()
        || document.word_count_dialog
        || document.options_dialog
        || document.replace_dialog
        || document.font_dialog
        || document.paragraph_dialog
        || document.dialog.is_some()
}

// Status controls and their menu share the viewport with a raw-input document surface. The
// page can extend behind the status panel (including while zoom changes), so a gesture must
// belong to the surface where it began, not to the page rectangle at release.
#[derive(Clone)]
struct StatusSurface {
    rect: egui::Rect,
    scope: egui::Id,
    popup_id: egui::Id,
    popup_rect: Option<egui::Rect>,
    popup_scope: Option<egui::Id>,
    focus: Option<egui::Id>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatusModalRoute {
    Options,
    Replace,
    Font,
    Paragraph,
    Find,
}

impl StatusModalRoute {
    fn active(document: &DocumentWindow) -> Option<Self> {
        if document.options_dialog {
            Some(Self::Options)
        } else if document.replace_dialog {
            Some(Self::Replace)
        } else if document.font_dialog {
            Some(Self::Font)
        } else if document.paragraph_dialog {
            Some(Self::Paragraph)
        } else if document.find_open {
            Some(Self::Find)
        } else {
            None
        }
    }
}

#[derive(Clone, Default)]
struct StatusInputRoute {
    surface: Option<StatusSurface>,
    buttons: [bool; egui::NUM_POINTER_BUTTONS],
    keys: Vec<egui::Key>,
    find_open: bool,
    modal: Option<StatusModalRoute>,
    modal_from_status: Option<StatusModalRoute>,
}

fn status_input_id(document: &DocumentWindow) -> egui::Id {
    egui::Id::unique(("pho-docs-status-input", &document.session_id))
}

fn status_scope_contains(ctx: &egui::Context, scope: egui::Id, mut id: egui::Id) -> bool {
    // WidgetRect ancestry is available independently of AccessKit, unlike the accessibility tree.
    for _ in 0..64 {
        if id == scope {
            return true;
        }
        let Some(widget) = ctx.widget_rect_last_pass(id) else { return false };
        if widget.parent_id == id {
            return false;
        }
        id = widget.parent_id;
    }
    false
}

impl StatusSurface {
    fn contains_focus(&self, ctx: &egui::Context, id: egui::Id) -> bool {
        status_scope_contains(ctx, self.scope, id) || self.popup_scope.is_some_and(|scope| status_scope_contains(ctx, scope, id))
    }
}

struct StatusInputFrame {
    id: egui::Id,
    route: StatusInputRoute,
    events: Vec<egui::Event>,
    popup_was_open: bool,
    dismiss_popup: bool,
    keyboard_before: bool,
    escape_from_status_modal: bool,
    local_confirmation_modal: bool,
}

/// Receipt from the actual previously rendered Font dialog; not merely an open flag
/// or the egui area id. A different topmost layer may have superseded this modal.
#[derive(Clone, Copy)]
struct FontModalLive {
    id: egui::Id,
    frame: u64,
    pass: u64,
}

#[derive(Clone, Copy)]
struct FontModalDismissal {
    id: egui::Id,
    frame: u64,
}

#[derive(Clone, Default)]
struct FontModalPointerRoute {
    live: Option<FontModalLive>,
    primary_owned: bool,
    escape_owned: bool,
    escape_held: bool,
    dismissal: Option<FontModalDismissal>,
}

struct FontModalPointerOwnership {
    events: Vec<bool>,
    primary_owned: bool,
}

fn font_modal_pointer_id(document: &DocumentWindow) -> egui::Id {
    egui::Id::unique(("pho-docs-font-modal-pointer", document.viewport_id, &document.session_id))
}

impl FontModalPointerRoute {
    fn note_shown(document: &DocumentWindow, ctx: &egui::Context, live: Option<egui::Id>) {
        let id = font_modal_pointer_id(document);
        let mut route = ctx.data(|data| data.get_temp::<Self>(id)).unwrap_or_default();
        route.live = live.map(|modal_id| FontModalLive { id: modal_id, frame: ctx.cumulative_frame_nr(), pass: ctx.cumulative_pass_nr() });
        ctx.data_mut(|data| data.insert_temp(id, route));
    }

    fn exclusive(document: &DocumentWindow, ctx: &egui::Context) -> bool {
        // Craft's top-modal predicate searches all live viewports. Limit the
        // prior real layer's authority to this document and reject competitors.
        document.font_dialog
            && ctx.viewport_id() == document.viewport_id
            && !document.close_dialog
            && !document.recovery_dialog
            && document.dialog.is_none()
            && document.action_panel.is_none()
            && document.insert_panel.is_none()
            && !document.options_dialog
            && !document.replace_dialog
            && !document.paragraph_dialog
            && !document.word_count_dialog
            && !document.command_search_open
    }

    fn dismissal_id(document: &DocumentWindow, ctx: &egui::Context) -> Option<egui::Id> {
        if !Self::exclusive(document, ctx) {
            return None;
        }
        ctx.data(|data| data.get_temp::<Self>(font_modal_pointer_id(document)))
            .and_then(|route| route.dismissal)
            .filter(|dismissal| dismissal.frame == ctx.cumulative_frame_nr())
            .map(|dismissal| dismissal.id)
    }

    fn begin(document: &DocumentWindow, ctx: &egui::Context, events: &[egui::Event]) -> FontModalPointerOwnership {
        let id = font_modal_pointer_id(document);
        let mut route = ctx.data(|data| data.get_temp::<Self>(id)).unwrap_or_default();
        // Freshness checks both the previous real frame and last completed pass.
        // An unshown flag, measure-only layer or discarded old layout is not authority.
        let exclusive_font = Self::exclusive(document, ctx);
        let live_before = route.live.filter(|live| {
            exclusive_font
                && live.frame.checked_add(1) == Some(ctx.cumulative_frame_nr())
                && live.pass.checked_add(1) == Some(ctx.cumulative_pass_nr())
                && pho_ui::runtime::overlay::is_top_modal(ctx, live.id)
        });
        if !exclusive_font || route.dismissal.is_some_and(|dismissal| dismissal.frame != ctx.cumulative_frame_nr()) {
            route.dismissal = None;
        }
        let craft_held = pho_ui::runtime::keys::held(ctx).iter().any(|key| key.to_egui() == egui::Key::Escape);
        let egui_held = ctx.input(|input| input.key_down(egui::Key::Escape));
        // A Craft Cancel is not merely keyed() plus a held Escape: the latter
        // can also be a genuine Canvas-held key and an unrelated key/AT click.
        // The observed stripped, fresh, plain Escape has Craft's actual Cancel
        // receipt and public held state, but no egui press. The held provenance
        // also excludes a carried window Cancel without a fresh physical hold.
        let stripped_escape = !route.escape_held
            && craft_held
            && !egui_held
            && pho_ui::runtime::keys::keyed(ctx)
            && pho_ui::runtime::keys::escape_mods(ctx).is_some_and(|mods| mods.is_none())
            && !events.iter().any(|event| matches!(event, egui::Event::Key { key: egui::Key::Escape, pressed: true, .. }));
        let ownership = route.classify(events, live_before.is_some());
        if stripped_escape {
            // With a new held key, any raw up before this stripped press belongs
            // to the previous generation; classify the ordered raw edges first.
            route.escape_owned = live_before.is_some();
            if let Some(live) = live_before {
                route.dismissal = Some(FontModalDismissal { id: live.id, frame: ctx.cumulative_frame_nr() });
            }
        }
        route.escape_held = craft_held || egui_held;
        // Persist on early returns/empty passes. Neither focus loss nor an absent
        // held key proves that its delayed raw matching up has been delivered.
        ctx.data_mut(|data| data.insert_temp(id, route));
        ownership
    }

    fn classify(&mut self, events: &[egui::Event], live_before: bool) -> FontModalPointerOwnership {
        let events = events
            .iter()
            .map(|event| match event {
                egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed, .. } => {
                    if *pressed {
                        // A fresh actual press replaces the prior origin. Do not adopt a
                        // genuinely Canvas-origin hold just because a modal is now open.
                        self.primary_owned = live_before;
                        self.primary_owned
                    } else {
                        std::mem::take(&mut self.primary_owned)
                    }
                }
                egui::Event::Key { key: egui::Key::Escape, pressed, repeat, modifiers, .. } => {
                    if *pressed {
                        // A fresh raw generation supersedes an abandoned one.
                        // Do not adopt a repeat/continuing Canvas-origin hold
                        // just because Font is now visible.
                        if !*repeat && !self.escape_held {
                            self.escape_owned = live_before && *modifiers == egui::Modifiers::NONE;
                        }
                        self.escape_held = true;
                        self.escape_owned
                    } else {
                        self.escape_held = false;
                        std::mem::take(&mut self.escape_owned)
                    }
                }
                egui::Event::WindowFocused(false) => {
                    // Explicit platform loss ends physical continuity but retains
                    // the old owned release until its up or a new fresh press.
                    self.escape_held = false;
                    false
                }
                _ => false,
            })
            .collect();
        FontModalPointerOwnership { events, primary_owned: self.primary_owned }
    }
}

#[derive(Default)]
struct StatusCanvasInput {
    events: std::collections::VecDeque<(egui::Event, bool)>,
    keyboard: bool,
    clipboard_keyboard: bool,
    primary_owned: bool,
    shortcut_blocked: bool,
    restore_paragraph_canvas_focus: bool,
    actual_canvas: Option<egui::Id>,
    root_paste_capture: bool,
    root_paste_canvas: Option<RootPasteCanvas>,
}

impl StatusCanvasInput {
    fn owns(&mut self, event: &egui::Event) -> bool {
        // Other egui controls may already have consumed events. Keep the original ordering so two
        // button transitions in one pass cannot both be classified using the final held state.
        if let Some(index) = self.events.iter().position(|(original, _)| original == event) {
            self.events.drain(..index);
            return self.events.pop_front().is_some_and(|(_, owned)| owned);
        }
        (self.keyboard
            && matches!(event, egui::Event::Key { pressed: true, .. } | egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Paste(_)))
            || (self.clipboard_keyboard && matches!(event, egui::Event::Key { pressed: true, .. } | egui::Event::Text(_) | egui::Event::Ime(_)))
    }

    fn has_canvas_press(&self, rect: egui::Rect) -> bool {
        self.events
            .iter()
            .any(|(event, owned)| !owned && matches!(event, egui::Event::PointerButton { pos, pressed: true, .. } if rect.contains(*pos)))
    }

    fn blocks_shortcuts(&self) -> bool {
        self.shortcut_blocked
    }

    fn include_font_modal_pointer(&mut self, modal: FontModalPointerOwnership) {
        debug_assert_eq!(self.events.len(), modal.events.len());
        for ((_, owned), modal_owned) in self.events.iter_mut().zip(modal.events) {
            *owned |= modal_owned;
        }
        // process_canvas_input also relays an implicit Move on empty frames while
        // primary is held. A per-event mask alone cannot protect that route.
        self.primary_owned |= modal.primary_owned;
    }

    fn include_wide_font(&mut self, font: WideFontOwnership) {
        debug_assert_eq!(self.events.len(), font.events.len());
        for ((_, owned), font_owned) in self.events.iter_mut().zip(font.events) {
            *owned |= font_owned;
        }
        self.keyboard |= font.keyboard;
        self.primary_owned |= font.primary_owned;
        self.shortcut_blocked |= font.popup_shortcuts;
        self.restore_paragraph_canvas_focus |= font.restore_canvas_focus;
    }

    fn include_wide_clipboard(&mut self, clipboard: WideClipboardOwnership) {
        debug_assert_eq!(self.events.len(), clipboard.events.len());
        for ((_, owned), clipboard_owned) in self.events.iter_mut().zip(clipboard.events) {
            *owned |= clipboard_owned;
        }
        // Preserve the original group's Paste fallback and shortcut policy.
        self.clipboard_keyboard |= clipboard.keyboard;
        self.primary_owned |= clipboard.primary_owned;
        self.restore_paragraph_canvas_focus |= clipboard.restore_canvas_focus;
    }

    fn include_wide_paragraph(&mut self, paragraph: WideParagraphOwnership) {
        // Both receipts classify the same ordered raw snapshot. Merge by position,
        // not two mutable owns() lookups that could skip one deque on a short circuit.
        debug_assert_eq!(self.events.len(), paragraph.events.len());
        for ((_, status_owned), paragraph_owned) in self.events.iter_mut().zip(paragraph.events) {
            *status_owned |= paragraph_owned;
        }
        self.keyboard |= paragraph.keyboard;
        self.primary_owned |= paragraph.primary_owned;
        self.shortcut_blocked |= paragraph.popup_shortcuts;
        self.restore_paragraph_canvas_focus = paragraph.restore_canvas_focus;
    }
}

impl StatusInputFrame {
    fn begin(document: &DocumentWindow, ui: &Ui) -> Self {
        let ctx = ui.ctx();
        let id = status_input_id(document);
        let mut route = ctx.data(|data| data.get_temp::<StatusInputRoute>(id)).unwrap_or_default();
        let events = ui.input(|input| input.events.clone());
        let popup_was_open = route.surface.as_ref().is_some_and(|surface| egui::Popup::is_id_open(ctx, surface.popup_id));
        let status_had_keyboard = popup_was_open
            || route.surface.as_ref().is_some_and(|surface| {
                ctx.memory(|m| m.focused()).is_some_and(|id| surface.contains_focus(ctx, id))
                    || surface.focus.is_some_and(|id| ctx.memory(|m| m.had_focus_last_frame(id)))
            });
        // A real dialog (or newly opened/focused Find pane) takes precedence over stale
        // status focus. Retire only this status popup, never an unrelated menu or dialog.
        let superseded = canvas_input_blocked(document) || (document.find_open && (!route.find_open || document.find_text_focused));
        route.find_open = document.find_open;
        let modal = StatusModalRoute::active(document);
        if route.modal != modal {
            route.modal = modal;
            route.modal_from_status = if superseded && status_had_keyboard { modal } else { None };
        } else if !superseded {
            route.modal_from_status = None;
        }
        if superseded && let Some(surface) = &route.surface {
            egui::Popup::close_id(ctx, surface.popup_id);
            if let Some(focus) = ctx.memory(|m| m.focused()).filter(|id| surface.contains_focus(ctx, *id)) {
                ctx.memory_mut(|m| m.surrender_focus(focus));
            }
        }
        let dismiss_popup = popup_was_open
            && (superseded
                || events.iter().any(|event| match event {
                    egui::Event::Key { key: egui::Key::Escape, pressed: true, .. } => true,
                    egui::Event::PointerButton { pos, pressed: true, .. } => {
                        route.surface.as_ref().and_then(|surface| surface.popup_rect).is_some_and(|rect| !rect.contains(*pos))
                    }
                    _ => false,
                }));
        let keyboard_before = !superseded
            && (status_had_keyboard
                || events.iter().any(|event| matches!(event, egui::Event::Key { key, pressed: true, repeat: true, .. } if route.keys.contains(key)))
                || route.surface.as_ref().is_some_and(|surface| {
                    // Early global keyboard shortcuts run before the bottom panel is laid out.
                    // Egui's prior hit-test and the same visible strip relocated after a resize
                    // cover a status press that accompanies keyboard input in this pass.
                    events.iter().any(|event| {
                        matches!(event, egui::Event::PointerButton { pos, pressed: true, .. }
                        if surface.rect.contains(*pos)
                            || surface.rect.translate(egui::vec2(0.0, ui.clip_rect().bottom() - surface.rect.bottom())).contains(*pos))
                    })
                }));
        Self {
            id,
            route,
            events,
            popup_was_open,
            dismiss_popup,
            keyboard_before,
            escape_from_status_modal: false,
            local_confirmation_modal: document.close_dialog
                || document.recovery_dialog
                || document.dialog.is_some()
                || matches!(document.insert_panel, Some(InsertPanel::Table { .. })),
        }
    }

    /// This is called only after the existing visible modal Escape handler consumed a
    /// real press. Let that handler close its modal; keep only the matching key-up out
    /// of the canvas when this modal took input ownership from the status controls.
    fn note_modal_escape(&mut self) {
        self.escape_from_status_modal = self.route.modal_from_status.take().is_some();
    }

    fn finish(mut self, ctx: &egui::Context, mut surface: Option<StatusSurface>) -> StatusCanvasInput {
        if surface.is_none()
            && let Some(old) = &self.route.surface
        {
            egui::Popup::close_id(ctx, old.popup_id);
            if let Some(id) = ctx.memory(|m| m.focused()).filter(|id| old.contains_focus(ctx, *id)) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
        }
        let popup_is_open = surface.as_ref().is_some_and(|surface| egui::Popup::is_id_open(ctx, surface.popup_id));
        if let Some(surface) = &mut surface {
            surface.focus = ctx.memory(|m| m.focused()).filter(|id| surface.contains_focus(ctx, *id));
        }
        // Egui resolves interaction against the old widgets on the first resized pass.
        // Capture both actual visible strips on that transition; following passes use
        // only the current strip, and a canvas-origin held gesture keeps its ownership.
        let in_status = |pos| {
            surface
                .as_ref()
                .is_some_and(|current| current.rect.contains(pos) || self.route.surface.as_ref().is_some_and(|old| old.rect.contains(pos)))
        };
        let status_press = self.events.iter().any(|event| {
            matches!(event,
            egui::Event::PointerButton { pos, pressed: true, .. } if in_status(*pos))
        });
        let keyboard = self.keyboard_before
            || self.popup_was_open
            || popup_is_open
            || status_press
            || surface.as_ref().is_some_and(|surface| surface.focus.is_some());
        let mut guard = StatusCanvasInput { keyboard, ..Default::default() };
        let mut opened_by_press = false;
        for event in self.events {
            let owned = match &event {
                egui::Event::PointerButton { pos, button, pressed, .. } => {
                    let capture = &mut self.route.buttons[*button as usize];
                    if *pressed {
                        let on_status = in_status(*pos);
                        *capture = self.local_confirmation_modal || on_status || self.popup_was_open || opened_by_press;
                        opened_by_press |= popup_is_open && on_status;
                        *capture
                    } else {
                        std::mem::take(capture)
                    }
                }
                egui::Event::Key { key, pressed, repeat, .. } => {
                    let was_owned = self.route.keys.contains(key);
                    if *pressed {
                        if !*repeat {
                            self.route.keys.retain(|held| held != key);
                        }
                        // A Table or confirmation field/button can close this pass.
                        // Own that modal-origin generation until its matching up. Do not
                        // adopt an existing canvas-origin physical hold on repeat.
                        let owned = keyboard
                            || (!*repeat && self.local_confirmation_modal)
                            || (*repeat && was_owned)
                            || (self.escape_from_status_modal && *key == egui::Key::Escape);
                        if owned && !self.route.keys.contains(key) {
                            self.route.keys.push(*key);
                        }
                        owned
                    } else {
                        self.route.keys.retain(|held| held != key);
                        was_owned
                    }
                }
                egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Paste(_) => keyboard,
                _ => false,
            };
            guard.events.push_back((event, owned));
        }
        // Retain the bounded ownership tombstones across a focus loss or PointerGone:
        // egui may clear its held state before the integration delivers the matching up.
        // Only that release or a fresh press reclassifies the gesture.
        guard.primary_owned = self.route.buttons[egui::PointerButton::Primary as usize];
        // Record the original status-specific predicate before a separate narrow
        // ribbon receipt joins the same event snapshot.
        guard.shortcut_blocked =
            guard.keyboard || guard.events.iter().any(|(event, owned)| *owned && matches!(event, egui::Event::Key { pressed: true, .. }));
        self.route.surface = surface;
        ctx.data_mut(|data| data.insert_temp(self.id, self.route));
        guard
    }

    fn retire(self, ctx: &egui::Context) {
        StatusResponsiveState::retire(ctx, self.id);
        let _ = self.finish(ctx, None);
    }
}

// The all-fit Home Paragraph group is an existing control surface over the
// scrollable document. Keep its actual input ownership separate from the
// adaptive Ribbon and status routes; other wide groups are unchanged.
#[derive(Clone)]
struct WideParagraphSurface {
    rect: egui::Rect,
    scope: egui::Id,
    balanced_scope: Option<egui::Id>,
    balanced_caption: Option<egui::Id>,
    combo: egui::Id,
    leaves: Vec<egui::Id>,
    popup_leaves: Vec<egui::Id>,
    activated_leaf: Option<ParagraphLeafReceipt>,
    popup_rect: Option<egui::Rect>,
    popup_scope: Option<egui::Id>,
    focus: Option<egui::Id>,
}

impl WideParagraphSurface {
    fn contains_focus(&self, ctx: &egui::Context, id: egui::Id) -> bool {
        status_scope_contains(ctx, self.scope, id) || self.popup_scope.is_some_and(|scope| status_scope_contains(ctx, scope, id))
    }

    fn popup_id(&self) -> egui::Id {
        self.combo.with("popup")
    }

    fn close(&self, ctx: &egui::Context) {
        egui::Popup::close_id(ctx, self.popup_id());
    }

    fn surrender_focus(&self, ctx: &egui::Context) {
        if let Some(focus) = ctx.memory(|m| m.focused()).filter(|id| self.contains_focus(ctx, *id)) {
            ctx.memory_mut(|m| m.surrender_focus(focus));
        }
    }
}

#[derive(Clone, Copy)]
struct ParagraphPriorFocus {
    id: egui::Id,
    rect: egui::Rect,
    layer: egui::LayerId,
    canvas: bool,
}

#[derive(Clone, Default)]
struct WideParagraphRoute {
    surface: Option<WideParagraphSurface>,
    buttons: [bool; egui::NUM_POINTER_BUTTONS],
    keys: Vec<egui::Key>,
    fenced_frame: Option<u64>,
    fence_buttons: [bool; egui::NUM_POINTER_BUTTONS],
    fence_keys: Vec<egui::Key>,
    abandoned_buttons: [bool; egui::NUM_POINTER_BUTTONS],
    abandoned_keys: Vec<egui::Key>,
    // Craft strips certain focused activation presses/releases before egui.
    // These UI-only receipts are not raw-input tombstones.
    craft_seen: Vec<egui::Key>,
    craft_activation: Vec<egui::Key>,
    craft_fence: Vec<egui::Key>,
    popup_open_frame: Option<u64>,
    find_open: bool,
    modal_from_paragraph: bool,
    prior_focus: Option<ParagraphPriorFocus>,
    pending_other_focus: Option<(ParagraphPriorFocus, u64, egui::Rect)>,
}

fn wide_paragraph_input_id(document: &DocumentWindow) -> egui::Id {
    egui::Id::unique(("pho-docs-wide-paragraph-input", &document.session_id))
}

struct WideParagraphInputFrame {
    id: egui::Id,
    route: WideParagraphRoute,
    events: Vec<egui::Event>,
    craft_held: Vec<egui::Key>,
    entry_focus: Option<egui::Id>,
    fence_processed: bool,
    fence_transition: bool,
    popup_was_open: bool,
    popup_dismissal: bool,
    keyboard_before: bool,
    popup_shortcuts_before: bool,
    key_tips_before: bool,
    escape_from_modal: bool,
    surface: Option<WideParagraphSurface>,
    retiring: bool,
    popup_opened: bool,
    accepted_launcher: bool,
    pending_craft_activation: Option<(egui::Key, ToolbarAction)>,
    stale_focus_rejected: bool,
    restore_canvas_focus: bool,
}

struct WideParagraphOwnership {
    events: Vec<bool>,
    keyboard: bool,
    primary_owned: bool,
    popup_shortcuts: bool,
    restore_canvas_focus: bool,
}

impl WideParagraphInputFrame {
    fn begin(document: &DocumentWindow, ui: &Ui, events: &[egui::Event]) -> Self {
        let ctx = ui.ctx();
        let id = wide_paragraph_input_id(document);
        let mut route = ctx.data(|d| d.get_temp::<WideParagraphRoute>(id)).unwrap_or_default();
        // For an unrelated prior control we can validate actual registration
        // only after the transition pass has finished. Do not request an old
        // guessed ID, or compete with actual fresh input/focus/a modal.
        if let Some((prior, frame, screen)) = route.pending_other_focus.take() {
            if frame == ctx.cumulative_frame_nr() {
                route.pending_other_focus = Some((prior, frame, screen));
            } else if !canvas_input_blocked(document)
                && ctx.memory(|m| m.focused()).is_none()
                && !events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::PointerButton { pressed: true, .. }
                            | egui::Event::AccessKitActionRequest(_)
                            | egui::Event::Key { pressed: true, .. }
                    )
                })
                && screen == ui.clip_rect()
                && ctx
                    .widget_rect_last_pass(prior.id)
                    .is_some_and(|r| r.enabled && r.sense.interactive() && r.rect == prior.rect && r.layer_id == prior.layer)
            {
                ctx.memory_mut(|m| m.request_focus(prior.id));
            }
        }
        let old = route.surface.as_ref();
        let popup_was_open = old.is_some_and(|s| egui::ComboBox::is_open(ctx, s.combo));
        let entry_focus = ctx.memory(|m| m.focused()).filter(|id| old.is_some_and(|s| s.contains_focus(ctx, *id)));
        let prior_focus = entry_focus.is_some() || old.is_some_and(|s| s.focus.is_some_and(|id| ctx.memory(|m| m.had_focus_last_frame(id))));
        let new_find = document.find_open && !route.find_open;
        let focused_find = document.find_open && document.find_text_focused;
        let superseded = canvas_input_blocked(document)
            || new_find
            || document.text_fallback
            || document.backstage.is_some()
            || document.active_tab != RibbonTab::Home
            || document.ribbon_collapsed
            || document.read_only_view
            || document.focus_mode
            || document.outline_view
            || document.draft_view;
        let escape = events.iter().any(|event| matches!(event, egui::Event::Key { key: egui::Key::Escape, pressed: true, .. }));
        let outside = old.is_some_and(|s| {
            events
                .iter()
                .any(|event| matches!(event, egui::Event::PointerButton {pos, pressed:true, ..} if s.popup_rect.is_none_or(|r| !r.contains(*pos))))
        });
        let popup_dismissal =
            popup_was_open && (superseded || focused_find || escape || outside || key_tip_transition_pending(document.key_tips, events));
        if let Some(s) = old {
            if popup_dismissal || superseded {
                s.close(ctx);
            }
            if superseded {
                s.surrender_focus(ctx);
            } else if popup_dismissal && escape && prior_focus && !outside {
                ctx.memory_mut(|m| m.request_focus(s.combo));
            }
        }
        if popup_dismissal || (superseded && old.is_some()) {
            route.fenced_frame = Some(ctx.cumulative_frame_nr());
        }
        route.find_open = document.find_open;
        route.modal_from_paragraph &= document.paragraph_dialog;
        let keyboard_before = !superseded && !focused_find && (prior_focus || popup_was_open);
        Self {
            id,
            route,
            events: events.to_vec(),
            craft_held: pho_ui::runtime::keys::held(ctx).into_iter().map(|key| key.to_egui()).collect(),
            entry_focus,
            fence_processed: false,
            fence_transition: false,
            popup_was_open,
            popup_dismissal,
            keyboard_before,
            popup_shortcuts_before: popup_was_open && !superseded,
            key_tips_before: document.key_tips,
            escape_from_modal: false,
            surface: None,
            retiring: superseded,
            popup_opened: false,
            accepted_launcher: false,
            pending_craft_activation: None,
            stale_focus_rejected: false,
            restore_canvas_focus: false,
        }
    }

    fn note_modal_escape(&mut self) {
        // Only a real Paragraph dialog opened by the actual accepted launcher may
        // inherit this matching Escape release. A different modal keeps its route.
        self.escape_from_modal = std::mem::take(&mut self.route.modal_from_paragraph);
    }

    fn note_actual_launcher(ctx: &egui::Context, id: egui::Id) {
        if let Some(mut route) = ctx.data(|d| d.get_temp::<WideParagraphRoute>(id)) {
            route.modal_from_paragraph = true;
            ctx.data_mut(|d| d.insert_temp(id, route));
        }
    }

    fn surrender_entry_focus(&self, ctx: &egui::Context) {
        if let Some(id) = self.entry_focus {
            // Don't re-interpret an old auto-ID scope after a different tab
            // rendered; only the actual captured entry focus may be retired.
            if ctx.memory(|m| m.has_focus(id)) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
        }
    }

    fn update_action_fence(&mut self, ctx: &egui::Context, current: Option<egui::Rect>, changed: bool) {
        const BUTTONS: [egui::PointerButton; egui::NUM_POINTER_BUTTONS] = [
            egui::PointerButton::Primary,
            egui::PointerButton::Secondary,
            egui::PointerButton::Middle,
            egui::PointerButton::Extra1,
            egui::PointerButton::Extra2,
        ];
        self.fence_processed = true;
        self.fence_transition |= changed;
        let old = self.route.surface.as_ref().map(|s| s.rect);
        let in_group = |p| current.is_some_and(|r| r.contains(p)) || old.is_some_and(|r| r.contains(p));
        let mut blocked = changed;
        if changed {
            for key in &self.route.craft_activation {
                if !self.route.craft_fence.contains(key) {
                    self.route.craft_fence.push(*key);
                }
            }
            for ((held, owned), abandoned) in self.route.fence_buttons.iter_mut().zip(self.route.buttons).zip(self.route.abandoned_buttons) {
                *held |= owned && !abandoned;
            }
            for key in &self.route.keys {
                if !self.route.abandoned_keys.contains(key) && !self.route.fence_keys.contains(key) {
                    self.route.fence_keys.push(*key);
                }
            }
            if self.keyboard_before {
                // Some activation keys were consumed by their widget. Keep its
                // real held key fenced, without adopting a canvas-origin key.
                for key in [egui::Key::Enter, egui::Key::Space, egui::Key::Tab, egui::Key::Escape] {
                    if ctx.input(|i| i.key_down(key)) && !self.route.abandoned_keys.contains(&key) && !self.route.fence_keys.contains(&key) {
                        self.route.fence_keys.push(key);
                    }
                }
            }
        }
        let mut transition_press = false;
        for event in &self.events {
            match event {
                egui::Event::PointerButton { pos, button, pressed, .. } => {
                    let held = &mut self.route.fence_buttons[*button as usize];
                    self.route.abandoned_buttons[*button as usize] = false;
                    if *pressed {
                        if changed {
                            *held = in_group(*pos) || self.popup_was_open;
                            transition_press |= *held;
                        } else {
                            // Fresh presses supersede abandoned UI holds; the
                            // raw-input tombstones are separately retained.
                            *held = false;
                        }
                    } else if std::mem::take(held) {
                        blocked = true;
                    }
                }
                egui::Event::Key { key, pressed, repeat, .. } => {
                    let held = self.route.fence_keys.contains(key);
                    if !*pressed || !*repeat {
                        self.route.abandoned_keys.retain(|old| old != key);
                    }
                    if *pressed {
                        if changed && (self.keyboard_before || self.popup_was_open || transition_press) {
                            if !held {
                                self.route.fence_keys.push(*key);
                            }
                        } else if !*repeat {
                            self.route.fence_keys.retain(|old| old != key);
                        }
                    } else if held {
                        self.route.fence_keys.retain(|old| old != key);
                        blocked = true;
                    }
                }
                egui::Event::WindowFocused(false) => {
                    blocked |= self.route.fence_buttons.iter().any(|held| *held) || !self.route.fence_keys.is_empty();
                    // Remember that this physical ownership generation was
                    // abandoned. A later reentry must not re-seed the UI fence
                    // from the long-lived raw tombstone if egui still holds a button.
                    for ((abandoned, owned), fenced) in self.route.abandoned_buttons.iter_mut().zip(self.route.buttons).zip(self.route.fence_buttons)
                    {
                        *abandoned |= owned || fenced;
                    }
                    for key in self.route.keys.iter().chain(&self.route.fence_keys) {
                        if !self.route.abandoned_keys.contains(key) {
                            self.route.abandoned_keys.push(*key);
                        }
                    }
                    self.route.fence_buttons.fill(false);
                    self.route.fence_keys.clear();
                }
                _ => {}
            }
        }
        // Reconcile physical state only for the UI fence; raw tombstones remain
        // until matching up or a new press even if egui loses focus/PointerGone.
        ctx.input(|input| {
            for ((held, abandoned), button) in self.route.fence_buttons.iter_mut().zip(&mut self.route.abandoned_buttons).zip(BUTTONS) {
                if *held && (!input.focused || !input.pointer.button_down(button)) {
                    *held = false;
                    *abandoned = true;
                    blocked = true;
                }
            }
            let before = self.route.fence_keys.len();
            let abandoned = &mut self.route.abandoned_keys;
            self.route.fence_keys.retain(|key| {
                let active = input.focused && input.key_down(*key);
                if !active && !abandoned.contains(key) {
                    abandoned.push(*key);
                }
                active
            });
            blocked |= self.route.fence_keys.len() != before;
        });
        // Unlike egui key_down, Craft's public held set includes its withheld
        // activation presses. Fence only the previously accepted UI-origin
        // receipt through an actual route change and its disappearance frame.
        let craft_before = self.route.craft_fence.len();
        let focused = ctx.input(|i| i.focused);
        self.route.craft_fence.retain(|key| focused && self.craft_held.contains(key));
        blocked |= self.route.craft_fence.len() != craft_before;
        let held = self.route.fence_buttons.iter().any(|held| *held) || !self.route.fence_keys.is_empty() || !self.route.craft_fence.is_empty();
        if blocked || held {
            self.route.fenced_frame = Some(ctx.cumulative_frame_nr());
            if !held {
                ctx.request_repaint();
            }
        }
    }

    fn record_craft_activation(&mut self, ctx: &egui::Context, surface: &WideParagraphSurface, action: ToolbarAction) {
        // An accepted existing leaf is the proof of activation, not merely a
        // key found held while focus happens to move. Exclude a previously
        // held canvas key, raw presses, pointer and AT clicks.
        let Some(leaf) = surface.activated_leaf.filter(|leaf| {
            leaf.accepted == Some(action) && leaf.focused_nonpointer && self.entry_focus == Some(leaf.id) && ctx.memory(|m| m.has_focus(leaf.id))
        }) else {
            return;
        };
        if self.events.iter().any(|event| match event {
            egui::Event::PointerButton { .. } => true,
            egui::Event::AccessKitActionRequest(req) => req.action == egui::accesskit::Action::Click && req.target_node == leaf.id.accesskit_id(),
            _ => false,
        }) {
            return;
        }
        let mut newly = self.craft_held.iter().copied().filter(|key| {
            matches!(key, egui::Key::Enter | egui::Key::Space)
                && !self.route.craft_seen.contains(key)
                && !self.events.iter().any(|event| matches!(event, egui::Event::Key {key: raw, pressed: true, ..} if raw == key))
        });
        let first = newly.next();
        if let Some(key) = first.filter(|_| newly.next().is_none())
            && !self.route.craft_activation.contains(&key)
        {
            self.pending_craft_activation = Some((key, action));
        }
    }

    fn reject_fenced_focus(&mut self, ctx: &egui::Context, surface: &WideParagraphSurface) {
        let Some(focus) = ctx.memory(|m| m.focused()).filter(|id| {
            surface.leaves.contains(id)
                || (surface.balanced_scope.is_some() && (surface.popup_leaves.contains(id) || surface.balanced_caption == Some(*id)))
        }) else {
            return;
        };
        // Only this actually registered current leaf (including launcher and
        // ComboBox), and only a matching delivered stale Focus request. A
        // stable genuine focus on another control or a pointer is never cleared.
        if !self.events.iter().any(|event| {
            matches!(event, egui::Event::AccessKitActionRequest(req)
            if req.action == egui::accesskit::Action::Focus && req.target_node == focus.accesskit_id())
        }) {
            return;
        }
        ctx.memory_mut(|m| m.surrender_focus(focus));
        self.stale_focus_rejected = true;
        let competing = self.events.iter().any(|event| match event {
            egui::Event::PointerButton { pressed: true, .. } => true,
            egui::Event::AccessKitActionRequest(req) => req.action == egui::accesskit::Action::Focus && req.target_node != focus.accesskit_id(),
            _ => false,
        });
        if !competing
            && !self.retiring
            && !self.popup_was_open
            && let Some(prior) = self.route.prior_focus.filter(|prior| prior.id != focus && ctx.memory(|m| m.had_focus_last_frame(prior.id)))
        {
            if prior.canvas {
                // The current real canvas (not a historical ID) will restore
                // its own focus after its existing response is registered.
                self.restore_canvas_focus = true;
            } else {
                // Confirm the prior unrelated widget was actually registered
                // on the completed transition frame before attempting restore.
                self.route.pending_other_focus = Some((prior, ctx.cumulative_frame_nr(), ctx.content_rect()));
                ctx.request_repaint();
            }
        }
    }

    fn retire_balanced_focus(&mut self, ctx: &egui::Context, surface: &WideParagraphSurface) {
        if surface.balanced_scope.is_none() {
            return;
        }
        // These are actual rendered widget IDs belonging to an epoch that
        // will never be reused. Egui may resolve an AT Focus from its old
        // focus cache before this pass starts, even after the widget vanished.
        // Reject only that delivered matching request and remove this exact
        // retired cache, not any other group's focus or a live legacy ID.
        self.reject_fenced_focus(ctx, surface);
        ctx.memory_mut(|m| {
            for id in surface.leaves.iter().chain(&surface.popup_leaves) {
                m.ignore_focus(*id);
            }
            if let Some(caption) = surface.balanced_caption {
                // Labels also become genuine focus stops in screen-reader mode.
                m.ignore_focus(caption);
            }
        });
    }

    fn note_actual_focus(ctx: &egui::Context, id: egui::Id, canvas: Option<egui::Id>, blocked: bool) {
        if let Some(mut route) = ctx.data(|d| d.get_temp::<WideParagraphRoute>(id)) {
            // Record the genuine focus *after* the central canvas gets its
            // response and any existing pointer request for focus.
            route.prior_focus = if blocked {
                route.pending_other_focus = None;
                None
            } else {
                ctx.memory(|m| m.focused())
                    .filter(|focus| !route.surface.as_ref().is_some_and(|s| s.leaves.contains(focus) || s.contains_focus(ctx, *focus)))
                    .and_then(|focus| {
                        ctx.read_response(focus).filter(|r| r.enabled() && r.rect.is_positive()).map(|r| ParagraphPriorFocus {
                            id: focus,
                            rect: r.rect,
                            layer: r.layer_id,
                            canvas: canvas == Some(focus),
                        })
                    })
            };
            ctx.data_mut(|d| d.insert_temp(id, route));
        }
    }

    fn observe(
        &mut self,
        ctx: &egui::Context,
        mut surface: WideParagraphSurface,
        changed: bool,
        retiring: bool,
        action: Option<ToolbarAction>,
    ) -> bool {
        // All-fit layouts keep their original IDs. If actual geometry moves, the
        // transition frame (including discarded passes) cannot dispatch an old hit.
        let moved = self.route.surface.as_ref().is_some_and(|s| s.scope != surface.scope || s.combo != surface.combo || s.rect != surface.rect);
        let retiring = retiring || self.retiring;
        self.retiring = retiring;
        let transition = changed || moved || retiring || self.popup_dismissal;
        self.update_action_fence(ctx, Some(surface.rect), transition);
        let retired = self.route.surface.as_ref().filter(|old| old.balanced_scope.is_some() && old.balanced_scope != surface.balanced_scope).cloned();
        if let Some(old) = retired.as_ref() {
            self.retire_balanced_focus(ctx, old);
        }
        let old = self.route.surface.as_ref();
        // A closed popup's previously observed actual choice IDs belong to the
        // same balanced epoch until the whole group is retired.
        if let Some(old) =
            old.filter(|old| old.balanced_scope.is_some() && old.balanced_scope == surface.balanced_scope && old.combo == surface.combo)
        {
            for id in &old.popup_leaves {
                if !surface.popup_leaves.contains(id) {
                    surface.popup_leaves.push(*id);
                }
            }
        }
        let open_on_render = egui::ComboBox::is_open(ctx, surface.combo);
        self.popup_opened |= open_on_render;
        if open_on_render && !self.popup_was_open {
            self.route.popup_open_frame = Some(ctx.cumulative_frame_nr());
        }
        if transition {
            if let Some(old) = old {
                old.close(ctx);
            }
            if moved || retiring {
                self.surrender_entry_focus(ctx);
            }
            surface.close(ctx);
        }
        let prior_same_combo = old.is_some_and(|s| s.combo == surface.combo);
        let fenced = self.route.fenced_frame == Some(ctx.cumulative_frame_nr());
        if fenced {
            surface.close(ctx);
            self.reject_fenced_focus(ctx, &surface);
        }
        // A pointer/keyboard/AT choice must come from the actually open previous
        // picker. Reopening plus a stale old option ID in one batch cannot select.
        // No indefinite promise about arbitrary delayed reused legacy IDs.
        let spacing_choice = matches!(action, Some(ToolbarAction::LineSpacing(_)));
        let prior_picker =
            self.popup_was_open && prior_same_combo && self.route.popup_open_frame.is_some_and(|frame| frame != ctx.cumulative_frame_nr());
        let accept = !fenced && !retiring && (!spacing_choice || prior_picker) && (!self.popup_was_open || spacing_choice || action.is_none());
        if accept && let Some(accepted) = action {
            self.record_craft_activation(ctx, &surface, accepted);
            // At most one accepted local action in the same real frame, even
            // if the UI asks egui to discard/re-run a pass.
            self.route.fenced_frame = Some(ctx.cumulative_frame_nr());
            if spacing_choice {
                let focus_in_popup =
                    surface.popup_scope.is_some_and(|scope| ctx.memory(|m| m.focused()).is_some_and(|id| status_scope_contains(ctx, scope, id)));
                surface.close(ctx);
                if focus_in_popup {
                    ctx.memory_mut(|m| m.request_focus(surface.combo));
                }
            }
            self.accepted_launcher = action == Some(ToolbarAction::OpenParagraphDialog);
        }
        self.surface = Some(surface);
        accept
    }

    fn finish(mut self, ctx: &egui::Context, events: &[egui::Event]) -> WideParagraphOwnership {
        let mut current = self.surface.take();
        let retiring_surface = (self.retiring || current.is_none()) && self.route.surface.is_some();
        if !self.fence_processed || (retiring_surface && !self.fence_transition) {
            self.update_action_fence(ctx, current.as_ref().map(|s| s.rect), retiring_surface);
        }
        if self.retiring || current.is_none() {
            if let Some(s) = self.route.surface.clone() {
                self.retire_balanced_focus(ctx, &s);
                s.close(ctx);
                self.surrender_entry_focus(ctx);
            }
            if let Some(s) = &current {
                self.retire_balanced_focus(ctx, s);
                s.close(ctx);
            }
        }
        let old = self.route.surface.as_ref();
        let in_group = |p| current.as_ref().is_some_and(|s| s.rect.contains(p)) || old.is_some_and(|s| s.rect.contains(p));
        let popup_is_open = !self.retiring && current.as_ref().is_some_and(|s| egui::ComboBox::is_open(ctx, s.combo));
        let focus =
            if self.retiring { None } else { ctx.memory(|m| m.focused()).filter(|id| current.as_ref().is_some_and(|s| s.contains_focus(ctx, *id))) };
        // Determine ordered ownership, not the physical page under a clipped
        // Ribbon. A real canvas-origin hold keeps its release and moves even
        // when it crosses the group. Missing release retains a bounded tombstone.
        let mut keyboard =
            self.keyboard_before || self.popup_was_open || self.popup_opened || popup_is_open || focus.is_some() || self.stale_focus_rejected;
        let mut key_tips = self.key_tips_before;
        let mut popup_opened_by_press = false;
        let mut flags = Vec::with_capacity(events.len());
        for event in events {
            let owned = match event {
                egui::Event::PointerButton { pos, button, pressed, .. } => {
                    let capture = &mut self.route.buttons[*button as usize];
                    if *pressed {
                        let on_group = in_group(*pos);
                        *capture = on_group || self.popup_was_open || popup_opened_by_press;
                        popup_opened_by_press |= (self.popup_opened || popup_is_open) && on_group;
                        // A fresh non-popup press outside the group is normal
                        // existing interaction, not continuing old ribbon focus.
                        keyboard = *capture || popup_opened_by_press;
                        *capture
                    } else {
                        std::mem::take(capture)
                    }
                }
                egui::Event::Key { key, pressed, repeat, modifiers, .. } => {
                    let was_owned = self.route.keys.contains(key);
                    if *pressed {
                        if !*repeat {
                            self.route.keys.retain(|held| held != key);
                        }
                        let capture = keyboard || (*repeat && was_owned) || (self.escape_from_modal && *key == egui::Key::Escape);
                        if capture && !self.route.keys.contains(key) {
                            self.route.keys.push(*key);
                        }
                        // Leave only the existing key-tip routes to their actual
                        // dispatcher, including a same-batch Alt press + valid tab
                        // letter. Arbitrary Alt/Ctrl text is never exempted.
                        let intentional_tip = if matches!(key, egui::Key::AltLeft | egui::Key::AltRight) {
                            key_tips = !key_tips;
                            true
                        } else if key_tips
                            && ((modifiers.alt && key_tip_route(*key).is_some()) || (*key == egui::Key::Escape && !self.popup_was_open))
                        {
                            key_tips = false;
                            true
                        } else {
                            false
                        };
                        capture && !intentional_tip
                    } else {
                        self.route.keys.retain(|held| held != key);
                        was_owned
                    }
                }
                egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Paste(_) => keyboard,
                _ => false,
            };
            flags.push(owned);
        }
        let primary_owned = self.route.buttons[egui::PointerButton::Primary as usize];
        if let Some(s) = &mut current {
            s.focus = focus;
        }
        self.route.surface = if self.retiring { None } else { current };
        let focused = ctx.input(|i| i.focused);
        self.route.craft_activation.retain(|key| focused && self.craft_held.contains(key));
        self.route.craft_seen = self.craft_held;
        if !popup_is_open {
            self.route.popup_open_frame = None;
        }
        ctx.data_mut(|d| d.insert_temp(self.id, self.route));
        WideParagraphOwnership {
            events: flags,
            // Fallback for a consumed/replayed raw key not in the snapshot;
            // explicit ordered snapshot entries preserve real canvas gestures.
            keyboard,
            primary_owned,
            popup_shortcuts: self.popup_was_open || self.popup_opened || popup_is_open,
            restore_canvas_focus: self.restore_canvas_focus,
        }
    }

    fn retire(mut self, ctx: &egui::Context, events: &[egui::Event]) {
        self.retiring = true;
        if self.route.surface.as_ref().is_some_and(|s| s.balanced_scope.is_some()) {
            self.route.prior_focus = None;
            self.route.pending_other_focus = None;
        }
        let _ = self.finish(ctx, events);
    }
}

include!("wide_font_input.rs");
include!("wide_clipboard_input.rs");
include!("root_ribbon_paste.rs");

// The status zoom control is a real number field and short slider, with
// the two step buttons on opposite sides of the track. The right width
// reserves the direct view/zoom controls; the local menu keeps all presets.
const STATUS_CONTROL_WIDTH: f32 = 20.0;
const STATUS_FOCUS_WIDTH: f32 = 72.0;
const STATUS_NUMBER_WIDTH: f32 = 60.0;
const STATUS_TRACK_WIDTH: f32 = 96.0;
const STATUS_RIGHT_ITEM_GAP: f32 = 3.0;
const STATUS_ITEM_GAP: f32 = theme::spacing::XS + 1.0;
const STATUS_SEPARATOR_WIDTH: f32 = 6.0;
const STATUS_RIGHT_WIDTH: f32 = STATUS_NUMBER_WIDTH
    + STATUS_TRACK_WIDTH
    + 6.0 * STATUS_CONTROL_WIDTH
    + STATUS_FOCUS_WIDTH
    + 10.0 * STATUS_RIGHT_ITEM_GAP
    + 2.0 * STATUS_SEPARATOR_WIDTH;
const STATUS_GROUP_GAP: f32 = STATUS_ITEM_GAP;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum StatusMetaKind {
    Notice,
    Page,
    Words,
    Proofing,
    Predictions,
    Accessibility,
    TileLimit,
    Alert,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct StatusMeta {
    kind: StatusMetaKind,
    label: String,
    tip: Option<String>,
}

impl StatusMeta {
    fn new(kind: StatusMetaKind, label: impl Into<String>, tip: Option<String>) -> Self {
        Self { kind, label: label.into(), tip }
    }

    fn natural(&self, ui: &Ui, tokens: theme::Tokens) -> egui::Vec2 {
        if self.kind == StatusMetaKind::Proofing {
            return egui::vec2(STATUS_CONTROL_WIDTH, STATUS_CONTROL_WIDTH);
        }
        let text = egui::WidgetText::from(RichText::new(&self.label).size(theme::font::CAPTION).color(tokens.text_secondary));
        text.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::FontSelection::Default).size()
    }

    fn separated(&self) -> bool {
        matches!(
            self.kind,
            StatusMetaKind::Page | StatusMetaKind::Words | StatusMetaKind::Proofing | StatusMetaKind::TileLimit | StatusMetaKind::Alert
        )
    }
}

/// Status buttons preserve their existing actions and labels. The painted
/// step glyphs are the literal +/- controls (not the ribbon magnifier art).
fn status_zoom_step(ui: &mut Ui, tokens: theme::Tokens, plus: bool) -> egui::Response {
    let label = i18n::t(if plus { "Zoom in" } else { "Zoom out" });
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(STATUS_CONTROL_WIDTH, STATUS_CONTROL_WIDTH),
        if ui.is_enabled() { egui::Sense::click() } else { egui::Sense::hover() },
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    status_button_chrome(ui, tokens, &response, false);
    let center = rect.center();
    let ink = if ui.is_enabled() { tokens.text_primary } else { tokens.text_secondary };
    let stroke = egui::Stroke::new(1.2, ink);
    ui.painter().line_segment([center - egui::vec2(4.0, 0.0), center + egui::vec2(4.0, 0.0)], stroke);
    if plus {
        ui.painter().line_segment([center - egui::vec2(0.0, 4.0), center + egui::vec2(0.0, 4.0)], stroke);
    }
    response.on_hover_text(label)
}

fn status_button_chrome(ui: &Ui, tokens: theme::Tokens, response: &egui::Response, selected: bool) {
    if selected || response.hovered() || response.is_pointer_button_down_on() {
        let fill = if response.is_pointer_button_down_on() { tokens.pressed } else { tokens.hover };
        ui.painter().rect_filled(response.rect, 0.0, fill);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(response.rect, 0.0, egui::Stroke::new(1.0, tokens.focus_ring), egui::StrokeKind::Inside);
    }
}

fn status_view_button(ui: &mut Ui, tokens: theme::Tokens, label: &'static str, icon: UiIcon, selected: bool, show_text: bool) -> egui::Response {
    let width = if show_text { STATUS_FOCUS_WIDTH } else { STATUS_CONTROL_WIDTH };
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, STATUS_CONTROL_WIDTH), if ui.is_enabled() { egui::Sense::click() } else { egui::Sense::hover() });
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, label));
    status_button_chrome(ui, tokens, &response, selected);
    let center = if show_text { egui::pos2(rect.left() + 10.0, rect.center().y) } else { rect.center() };
    let icon_rect = egui::Rect::from_center_size(center, egui::vec2(16.0, 16.0));
    let mut icon_ui = ui.new_child(egui::UiBuilder::new().max_rect(icon_rect).layout(Layout::centered_and_justified(egui::Direction::LeftToRight)));
    icon_ui.set_clip_rect(icon_rect.intersect(ui.clip_rect()));
    let _ = Icon::new(icons::spec(icon)).size(ControlSize::Md).show(&mut icon_ui);
    if show_text {
        let text_rect = egui::Rect::from_min_max(egui::pos2(rect.left() + 20.0, rect.top()), rect.max);
        ui.painter().with_clip_rect(text_rect.intersect(ui.clip_rect())).text(
            egui::pos2(text_rect.left(), text_rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(theme::font::CAPTION),
            tokens.text_primary,
        );
    }
    response
}

fn status_metadata(document: &DocumentWindow, proofing_reason: &str, predictions_reason: &str, accessibility_reason: &str) -> Vec<StatusMeta> {
    let mut items = Vec::new();
    if let Some(status) = &document.status {
        items.push(StatusMeta::new(StatusMetaKind::Notice, status, None));
    }
    let page = document.page_number.map_or_else(|| "—".to_owned(), |page| page.to_string());
    items.push(StatusMeta::new(
        StatusMetaKind::Page,
        i18n::tf("Page {page}", &[("page", &page)]),
        Some(i18n::t("Current page reported by the local document core").to_owned()),
    ));
    let words = document.word_count.map_or_else(|| i18n::t("Words: —").to_owned(), |n| i18n::tf("{count} words", &[("count", &n.to_string())]));
    let chars = document.char_count.map(|n| i18n::tf("Characters: {count}", &[("count", &n.to_string())]));
    items.push(StatusMeta::new(StatusMetaKind::Words, words, chars));
    items.push(StatusMeta::new(StatusMetaKind::Proofing, i18n::t("Proofing"), Some(proofing_reason.to_owned())));
    items.push(StatusMeta::new(StatusMetaKind::Predictions, i18n::t("Text Predictions: Off"), Some(predictions_reason.to_owned())));
    items.push(StatusMeta::new(StatusMetaKind::Accessibility, i18n::t("Accessibility: Unavailable"), Some(accessibility_reason.to_owned())));
    if document.tile_truncated {
        items.push(StatusMeta::new(StatusMetaKind::TileLimit, i18n::t("Only part of the document is rendered (tile limit)."), None));
    }
    items
}

#[derive(Clone)]
struct StatusMetaSlot {
    item: StatusMeta,
    width: f32,
    separated: bool,
}

struct StatusLayoutPlan {
    compact: bool,
    left: egui::Rect,
    right: egui::Rect,
    slots: Vec<StatusMetaSlot>,
    details: Vec<StatusMeta>,
}

fn status_gap(separated: bool) -> f32 {
    STATUS_ITEM_GAP + if separated { STATUS_ITEM_GAP + STATUS_SEPARATOR_WIDTH } else { 0.0 }
}

fn status_layout_plan(ui: &Ui, tokens: theme::Tokens, items: &[StatusMeta]) -> StatusLayoutPlan {
    let row = ui.available_rect_before_wrap();
    let right = egui::Rect::from_min_max(egui::pos2((row.right() - STATUS_RIGHT_WIDTH).max(row.left()), row.top()), row.max);
    let left = egui::Rect::from_min_max(row.min, egui::pos2((right.left() - STATUS_GROUP_GAP).max(row.left()), row.bottom()));
    let natural = items.iter().map(|item| item.natural(ui, tokens)).collect::<Vec<_>>();
    let full_width =
        items.iter().zip(&natural).enumerate().map(|(i, (item, size))| size.x + if i == 0 { 0.0 } else { status_gap(item.separated()) }).sum::<f32>();
    let compact = full_width > left.width() + 0.01
        || natural.iter().any(|size| size.y > row.height() + 0.01)
        || items.iter().any(|item| item.label.contains(['\n', '\r']));
    if !compact {
        return StatusLayoutPlan { compact, left, right, slots: Vec::new(), details: Vec::new() };
    }

    let lookup = |kind| items.iter().find(|item| item.kind == kind).cloned();
    let mut primary = [StatusMetaKind::Page, StatusMetaKind::Words].into_iter().filter_map(lookup).collect::<Vec<_>>();
    // A single bounded alert keeps the render-limit warning visible even when an
    // arbitrary status message is also present. More retains the original strings.
    let alerts = [StatusMetaKind::TileLimit, StatusMetaKind::Notice].into_iter().filter_map(lookup).collect::<Vec<_>>();
    if let Some(alert) = alerts.first() {
        primary.push(if alerts.len() > 1 {
            StatusMeta::new(StatusMetaKind::Alert, alerts.iter().map(|item| item.label.as_str()).collect::<Vec<_>>().join(" · "), None)
        } else {
            alert.clone()
        });
    }
    // Prioritize both counts and a visible notice instead of letting a long
    // message consume the entire row. Every elided value remains in More.
    let wanted = primary.iter().map(|item| item.natural(ui, tokens).x).collect::<Vec<_>>();
    let gaps = status_gap(true) * primary.len().saturating_sub(1) as f32;
    let available = (left.width() - gaps).max(0.0);
    let mut widths = wanted.iter().enumerate().map(|(i, width)| width.min([32.0, 40.0, 36.0][i])).collect::<Vec<_>>();
    let minima = widths.iter().sum::<f32>();
    if minima > available && minima > 0.0 {
        for width in &mut widths {
            *width *= available / minima;
        }
    }
    let mut remaining = (available - widths.iter().sum::<f32>()).max(0.0);
    for (width, want) in widths.iter_mut().zip(&wanted) {
        let extra = (want - *width).min(remaining).max(0.0);
        *width += extra;
        remaining -= extra;
    }
    let mut slots = Vec::new();
    let mut details = Vec::new();
    for (i, ((item, width), want)) in primary.into_iter().zip(widths).zip(wanted).enumerate() {
        if item.kind == StatusMetaKind::Alert {
            details.extend(alerts.iter().cloned());
        } else if width + 0.01 < want || item.label.contains(['\n', '\r']) {
            details.push(item.clone());
        }
        if width >= 16.0 {
            slots.push(StatusMetaSlot { item, width, separated: i != 0 });
        } else if item.kind != StatusMetaKind::Alert && !details.contains(&item) {
            details.push(item);
        }
    }
    for kind in [StatusMetaKind::Proofing, StatusMetaKind::Predictions, StatusMetaKind::Accessibility] {
        let Some(item) = lookup(kind) else { continue };
        let width = item.natural(ui, tokens).x;
        let separated = item.separated();
        let gap = if slots.is_empty() { 0.0 } else { status_gap(separated) };
        if width + gap <= remaining + 0.01 {
            remaining = (remaining - width - gap).max(0.0);
            slots.push(StatusMetaSlot { item, width, separated });
        } else {
            details.push(item);
        }
    }
    StatusLayoutPlan { compact, left, right, slots, details }
}

fn show_compact_status_left(ui: &mut Ui, tokens: theme::Tokens, plan: &StatusLayoutPlan) {
    for (i, slot) in plan.slots.iter().enumerate() {
        if i != 0 && slot.separated {
            ui.add(egui::Separator::default().spacing(STATUS_SEPARATOR_WIDTH));
        }
        let slot_rect = egui::Rect::from_min_size(ui.available_rect_before_wrap().min, egui::vec2(slot.width, plan.left.height()));
        // Metadata can disappear/reorder independently of the right controls.
        // Explicit per-kind scopes prevent a former label/focus identity from
        // becoming a different label merely because its predecessor was hidden.
        ui.scope_builder(
            egui::UiBuilder::new().scope_id(ui.scope_id().with(slot.item.kind)).max_rect(slot_rect).layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.set_clip_rect(slot_rect.intersect(ui.clip_rect()));
                ui.set_min_width(slot.width);
                if slot.item.kind == StatusMetaKind::Proofing {
                    let proofing = ui.add_enabled_ui(false, |ui| {
                        IconButton::new(icons::spec(UiIcon::Spelling)).label(i18n::t("Proofing")).size(ControlSize::Sm).show(ui)
                    });
                    let _ = office::disabled_tip(proofing.response, slot.item.tip.as_deref().unwrap_or_default());
                } else {
                    let label = egui::Label::new(RichText::new(&slot.item.label).size(theme::font::CAPTION).color(tokens.text_secondary)).truncate();
                    let response = ui.add(label);
                    if let Some(tip) = &slot.item.tip {
                        response.on_hover_text(format!("{}\n{tip}", slot.item.label));
                    }
                }
            },
        );
    }
}

fn show_status_details(ui: &mut Ui, tokens: theme::Tokens, details: &[StatusMeta], height: f32) {
    if details.is_empty() {
        return;
    }
    ui.separator();
    // Original actions above are not renumbered when a read-only detail changes.
    // The bounded details area can scroll without expanding the status strip or
    // placing a long error message outside the menu's viewport.
    egui::ScrollArea::vertical().id_salt("status-omitted-details").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
        for item in details {
            if item.kind == StatusMetaKind::Proofing {
                let proofing = ui.add_enabled_ui(false, |ui| {
                    IconButton::new(icons::spec(UiIcon::Spelling)).label(i18n::t("Proofing")).size(ControlSize::Sm).show(ui)
                });
                let _ = office::disabled_tip(proofing.response, item.tip.as_deref().unwrap_or_default());
            } else {
                ui.add(egui::Label::new(RichText::new(&item.label).size(theme::font::CAPTION).color(tokens.text_secondary)).wrap());
            }
            if let Some(tip) = &item.tip {
                ui.add(egui::Label::new(RichText::new(tip).size(theme::font::CAPTION).color(tokens.text_secondary)).wrap());
            }
        }
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StatusFocus {
    More,
    ZoomIn,
    ZoomOut,
    Print,
    Read,
    Focus,
}

#[derive(Clone, Default)]
struct StatusResponsiveState {
    compact: Option<bool>,
    visible: bool,
    epoch: u64,
    details: Option<u64>,
    fence_buttons: [bool; egui::NUM_POINTER_BUTTONS],
    fence_keys: Vec<egui::Key>,
    fenced_frame: Option<u64>,
    restore: Option<StatusFocus>,
    controls: Vec<(StatusFocus, egui::Id)>,
}

fn status_responsive_id(input_id: egui::Id) -> egui::Id {
    input_id.with("responsive")
}

impl StatusResponsiveState {
    fn begin(ctx: &egui::Context, input: &StatusInputFrame, plan: &StatusLayoutPlan) -> (Self, bool) {
        let id = status_responsive_id(input.id);
        let mut state = ctx.data(|data| data.get_temp::<Self>(id)).unwrap_or_default();
        let details =
            std::hash::BuildHasher::hash_one(&std::hash::BuildHasherDefault::<std::collections::hash_map::DefaultHasher>::default(), &plan.details);
        let route_changed = state.compact.is_some() && (!state.visible || state.compact != Some(plan.compact));
        let details_changed = state.visible && plan.compact && state.details != Some(details) && input.popup_was_open;
        let changed = route_changed || details_changed;
        if plan.compact && (!state.visible || state.compact != Some(true) || details_changed) {
            state.epoch = state.epoch.wrapping_add(1);
        }
        if changed {
            if let Some(surface) = &input.route.surface {
                egui::Popup::close_id(ctx, surface.popup_id);
                if let Some(focus) = ctx.memory(|m| m.focused()).filter(|focus| surface.contains_focus(ctx, *focus)) {
                    state.restore = Some(
                        state
                            .controls
                            .iter()
                            .find_map(|(kind, id)| (*id == focus || status_scope_contains(ctx, *id, focus)).then_some(*kind))
                            .unwrap_or(StatusFocus::More),
                    );
                    ctx.memory_mut(|m| m.surrender_focus(focus));
                }
            }
            ctx.request_repaint();
        }
        let frame = ctx.cumulative_frame_nr();
        if state.update_fence(ctx, input, plan, changed) {
            state.fenced_frame = Some(frame);
            if !state.fence_buttons.iter().any(|held| *held) && state.fence_keys.is_empty() {
                ctx.request_repaint();
            }
        }
        // A discard pass is still the same user-input frame, not a fresh
        // gesture. Keep both transition and matching-up fences for the entire
        // frame, even if a later pass has no remaining RawInput events.
        let fenced = state.fenced_frame == Some(frame);
        state.compact = Some(plan.compact);
        state.visible = true;
        state.details = Some(details);
        state.controls.clear();
        (state, fenced)
    }

    /// This is only a UI action fence, not the raw-input ownership router. The
    /// latter deliberately keeps tombstones after focus loss until a matching
    /// up/fresh press, which must never disable every status control indefinitely.
    fn update_fence(&mut self, ctx: &egui::Context, input: &StatusInputFrame, plan: &StatusLayoutPlan, changed: bool) -> bool {
        const BUTTONS: [egui::PointerButton; egui::NUM_POINTER_BUTTONS] = [
            egui::PointerButton::Primary,
            egui::PointerButton::Secondary,
            egui::PointerButton::Middle,
            egui::PointerButton::Extra1,
            egui::PointerButton::Extra2,
        ];
        let old_status = input.route.surface.as_ref();
        let strip = plan.left.union(plan.right).expand2(egui::vec2(theme::spacing::SM, 1.0));
        let in_status = |pos| strip.contains(pos) || old_status.is_some_and(|surface| surface.rect.contains(pos));
        let mut blocked_frame = changed;
        if changed {
            for (fenced, owned) in self.fence_buttons.iter_mut().zip(input.route.buttons) {
                *fenced |= owned;
            }
            for key in &input.route.keys {
                if !self.fence_keys.contains(key) {
                    self.fence_keys.push(*key);
                }
            }
        }
        let mut transition_status_press = false;
        for event in &input.events {
            match event {
                egui::Event::PointerButton { pos, button, pressed, .. } => {
                    let held = &mut self.fence_buttons[*button as usize];
                    if *pressed {
                        if changed {
                            *held = in_status(*pos) || input.popup_was_open;
                            transition_status_press |= *held;
                        } else if *held {
                            // An actual fresh press supersedes its abandoned UI
                            // hold; #42 still independently protects raw input.
                            *held = false;
                        }
                    } else if std::mem::take(held) {
                        blocked_frame = true;
                    }
                }
                egui::Event::Key { key, pressed, repeat, .. } => {
                    let held = self.fence_keys.contains(key);
                    if *pressed {
                        if changed && (input.keyboard_before || input.popup_was_open || transition_status_press) {
                            if !held {
                                self.fence_keys.push(*key);
                            }
                        } else if !*repeat {
                            self.fence_keys.retain(|old| old != key);
                        }
                    } else if held {
                        self.fence_keys.retain(|old| old != key);
                        blocked_frame = true;
                    }
                }
                egui::Event::WindowFocused(false) => {
                    blocked_frame |= self.fence_buttons.iter().any(|held| *held) || !self.fence_keys.is_empty();
                    self.fence_buttons.fill(false);
                    self.fence_keys.clear();
                    self.restore = None;
                }
                _ => {}
            }
        }
        // A focus loss can clear egui's held state without a corresponding up.
        // PointerGone alone does not imply release for a real held drag. End only
        // this UI fence when the input is no longer held (or fresh reclassified).
        ctx.input(|input| {
            for (held, button) in self.fence_buttons.iter_mut().zip(BUTTONS) {
                if *held && (!input.focused || !input.pointer.button_down(button)) {
                    *held = false;
                    blocked_frame = true;
                }
            }
            let before = self.fence_keys.len();
            self.fence_keys.retain(|key| input.focused && input.key_down(*key));
            blocked_frame |= self.fence_keys.len() != before;
        });
        blocked_frame || self.fence_buttons.iter().any(|held| *held) || !self.fence_keys.is_empty()
    }

    fn remember(&mut self, target: StatusFocus, id: egui::Id) {
        self.controls.push((target, id));
    }

    fn finish(mut self, ctx: &egui::Context, input: &StatusInputFrame, document: &DocumentWindow, fenced: bool) {
        let other_focus = ctx.memory(|memory| memory.focused()).is_some();
        let external_press = input.events.iter().any(|event| match event {
            egui::Event::PointerButton { pos, pressed: true, .. } => !input
                .route
                .surface
                .as_ref()
                .is_some_and(|surface| surface.rect.contains(*pos) || surface.popup_rect.is_some_and(|rect| rect.contains(*pos))),
            egui::Event::AccessKitActionRequest(request) => request.action == egui::accesskit::Action::Focus,
            _ => false,
        });
        if other_focus || external_press || canvas_input_blocked(document) || (document.find_open && document.find_text_focused) {
            self.restore = None;
        }
        if !fenced
            && let Some(target) = self.restore.take()
            && !other_focus
            && !external_press
            && let Some(id) = self
                .controls
                .iter()
                .find(|(kind, _)| *kind == target)
                .or_else(|| self.controls.iter().find(|(kind, _)| *kind == StatusFocus::More))
                .map(|(_, id)| *id)
        {
            ctx.memory_mut(|memory| memory.request_focus(id));
            ctx.request_repaint();
        }
        ctx.data_mut(|data| data.insert_temp(status_responsive_id(input.id), self));
    }

    fn retire(ctx: &egui::Context, input_id: egui::Id) {
        let id = status_responsive_id(input_id);
        if let Some(mut state) = ctx.data(|data| data.get_temp::<Self>(id)) {
            state.visible = false;
            state.restore = None;
            state.controls.clear();
            ctx.data_mut(|data| data.insert_temp(id, state));
        }
    }
}

const COMPACT_TAB_GAP: f32 = 4.0;
const COMPACT_TAB_HEIGHT: f32 = 26.0;

fn ribbon_tab_text(tab: RibbonTab, key_tips: bool) -> String {
    if key_tips { format!("{} [{}]", tab.label(), tab_key(tab)) } else { tab.label().to_owned() }
}

fn ribbon_file_text(key_tips: bool) -> String {
    if key_tips { format!("{} [F]", i18n::t("File")) } else { i18n::t("File").to_owned() }
}

fn tab_text_width(ui: &Ui, text: &str) -> f32 {
    ui.painter().layout_no_wrap(text.to_owned(), egui::FontId::proportional(theme::font::LABEL), theme::tokens(ui).text_primary).size().x
}

fn compact_tab_width(ui: &Ui, text: &str) -> f32 {
    (tab_text_width(ui, text) + 12.0).max(32.0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CompactTabPlan {
    shown: Vec<RibbonTab>,
    omitted: Vec<RibbonTab>,
    contextual: Vec<&'static str>,
    language: String,
    key_tips: bool,
    active: RibbonTab,
    more_text: bool,
}

fn compact_tab_plan(
    ui: &Ui,
    budget: f32,
    visible: &[RibbonTab],
    contextual: &[crate::commands::ContextualTab],
    active: RibbonTab,
    key_tips: bool,
) -> Option<CompactTabPlan> {
    let file = ribbon_file_text(key_tips);
    // The legacy tab button is frame(false): egui removes frame padding.
    // Allow 2pt per label for glyph rounding/minimum width, then its actual gap.
    let normal_width = tab_text_width(ui, &file).max(24.0)
        + visible.iter().map(|tab| tab_text_width(ui, &ribbon_tab_text(*tab, key_tips)).max(24.0)).sum::<f32>()
        + contextual.iter().map(|tab| tab_text_width(ui, i18n::t(tab.label)).max(24.0)).sum::<f32>()
        + (visible.len() + contextual.len()) as f32 * (theme::spacing::SM + 2.0)
        + (1 + visible.len() + contextual.len()) as f32 * 2.0;
    // The full-size strip retains its existing physical layout and IDs.
    if normal_width <= budget {
        return None;
    }
    let file_width = compact_tab_width(ui, &file);
    let active_width = compact_tab_width(ui, &ribbon_tab_text(active, key_tips));
    let more_width = compact_tab_width(ui, i18n::t("More tabs")) + 16.0;
    let more_text = file_width + active_width + more_width + 2.0 * COMPACT_TAB_GAP <= budget;
    let mut occupied = file_width + active_width + if more_text { more_width } else { 32.0 } + 2.0 * COMPACT_TAB_GAP;
    let mut shown = vec![active];
    // Reserve the selected tab first; then take as many early tabs as fit,
    // keeping the actual registry order and never rendering clipped leaves.
    for tab in visible.iter().copied().filter(|tab| *tab != active) {
        let width = compact_tab_width(ui, &ribbon_tab_text(tab, key_tips)) + COMPACT_TAB_GAP;
        if occupied + width > budget {
            break;
        }
        occupied += width;
        shown.push(tab);
    }
    shown.sort_by_key(|tab| *tab as u8);
    let omitted = visible.iter().copied().filter(|tab| !shown.contains(tab)).collect::<Vec<_>>();
    if omitted.is_empty() && contextual.is_empty() {
        return None;
    }
    Some(CompactTabPlan {
        shown,
        omitted,
        contextual: contextual.iter().map(|tab| tab.id).collect(),
        language: i18n::language().to_owned(),
        key_tips,
        active,
        more_text,
    })
}

#[derive(Clone)]
struct CompactTabState {
    plan: CompactTabPlan,
    epoch: u64,
    trigger: egui::Id,
    leaves: Vec<egui::Id>,
    menu_leaves: Vec<egui::Id>,
    pending_focus: Option<RibbonTab>,
    retiring: bool,
}

fn compact_tab_state_id(document: &DocumentWindow) -> egui::Id {
    egui::Id::unique(("pho-docs-compact-tab-state", &document.session_id))
}

fn compact_tab_input_id(document: &DocumentWindow) -> egui::Id {
    compact_tab_state_id(document).with("popup-owned-input")
}

fn compact_tab_epoch_id(document: &DocumentWindow) -> egui::Id {
    compact_tab_state_id(document).with("epoch")
}

fn compact_tab_popup_open(document: &DocumentWindow, ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<CompactTabState>(compact_tab_state_id(document))).is_some_and(|s| egui::ComboBox::is_open(ctx, s.trigger))
}

fn compact_tab_had_focus(document: &DocumentWindow, ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<CompactTabState>(compact_tab_state_id(document)))
        .is_some_and(|s| s.leaves.into_iter().any(|id| ctx.memory(|m| m.has_focus(id) || m.had_focus_last_frame(id))))
}

fn retire_compact_tabs(document: &mut DocumentWindow, ctx: &egui::Context) {
    if let Some(state) = ctx.data(|d| d.get_temp::<CompactTabState>(compact_tab_state_id(document))) {
        if egui::ComboBox::is_open(ctx, state.trigger) {
            egui::Popup::close_id(ctx, state.trigger.with("popup"));
            document.ribbon_navigation_input = true;
            document.ribbon_pointer_input = true;
        }
        for id in state.leaves {
            if ctx.memory(|m| m.has_focus(id)) {
                document.ribbon_navigation_input = true;
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
        }
        ctx.data_mut(|d| d.remove::<CompactTabState>(compact_tab_state_id(document)));
    }
}

/// The compact strip's exact measured text and hit boxes share one allocation.
fn compact_tab_button(ui: &mut Ui, label: &str, text: &str, width: f32, selected: Option<bool>, arrow: bool) -> egui::Response {
    let tokens = theme::tokens(ui);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, COMPACT_TAB_HEIGHT), egui::Sense::click());
    response.widget_info(|| {
        if let Some(selected) = selected {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, label)
        } else {
            egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label)
        }
    });
    if ui.is_enabled() && (response.hovered() || response.has_focus()) {
        ui.painter().rect_filled(rect, theme::radius::SM, if response.is_pointer_button_down_on() { tokens.pressed } else { tokens.hover });
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect, theme::radius::SM, egui::Stroke::new(1.0, tokens.focus_ring), egui::StrokeKind::Inside);
    }
    let reserved = if arrow { 16.0 } else { 0.0 };
    let text_rect = egui::Rect::from_min_max(rect.min, egui::pos2(rect.right() - reserved, rect.bottom()));
    ui.painter().with_clip_rect(text_rect).text(
        text_rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(theme::font::LABEL),
        tokens.text_primary,
    );
    if arrow {
        let center = if text.is_empty() { rect.center() } else { egui::pos2(rect.right() - 10.0, rect.center().y) };
        let icon_rect = egui::Rect::from_center_size(center, egui::vec2(16.0, 16.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(icon_rect).layout(Layout::centered_and_justified(egui::Direction::LeftToRight)));
        child.set_clip_rect(icon_rect.intersect(ui.clip_rect()));
        let _ = Icon::new(icons::spec(UiIcon::ChevronDown)).size(ControlSize::Sm).show(&mut child);
    }
    if selected == Some(true) {
        let y = rect.bottom() - 1.0;
        ui.painter().line_segment([egui::pos2(rect.left() + 4.0, y), egui::pos2(rect.right() - 4.0, y)], egui::Stroke::new(2.0, tokens.accent));
    }
    response
}

fn render_compact_tabs(
    document: &mut DocumentWindow,
    ui: &mut Ui,
    budget: f32,
    plan: CompactTabPlan,
    contextual: &[crate::commands::ContextualTab],
    retiring: bool,
) -> (bool, Option<RibbonTab>) {
    let id = compact_tab_state_id(document);
    let old = ui.ctx().data(|d| d.get_temp::<CompactTabState>(id));
    let changed = old.as_ref().is_some_and(|s| s.plan != plan || s.retiring != retiring);
    // Keep generations across compact -> wide -> compact, and across modal
    // retirement, so delayed accessibility clicks never hit a recycled ID.
    let epoch = if let Some(s) = old.as_ref().filter(|_| !changed) {
        s.epoch
    } else {
        ui.ctx().data_mut(|d| {
            let key = compact_tab_epoch_id(document);
            let epoch = d.get_temp::<u64>(key).unwrap_or(0).wrapping_add(1);
            d.insert_temp(key, epoch);
            epoch
        })
    };
    let pending_focus = old.as_ref().and_then(|s| s.pending_focus).filter(|tab| *tab == plan.active && !retiring);
    if changed {
        retire_compact_tabs(document, ui.ctx());
    }
    let mut file_picked = false;
    let mut tab_picked = None;
    let mut leaves = Vec::new();
    let mut menu_leaves = Vec::new();
    let mut trigger = egui::Id::NULL;
    ui.allocate_ui_with_layout(egui::vec2(budget, COMPACT_TAB_HEIGHT), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_width(budget);
        ui.spacing_mut().item_spacing.x = COMPACT_TAB_GAP;
        ui.push_id(("compact-tabs", epoch), |ui| {
            if retiring {
                ui.disable();
            }
            let file = ribbon_file_text(plan.key_tips);
            let response = compact_tab_button(ui, &file, &file, compact_tab_width(ui, &file), None, false);
            leaves.push(response.id);
            file_picked = response.clicked() && !retiring;
            for tab in &plan.shown {
                let label = ribbon_tab_text(*tab, plan.key_tips);
                let r = compact_tab_button(ui, &label, &label, compact_tab_width(ui, &label), Some(*tab == plan.active), false);
                leaves.push(r.id);
                if pending_focus == Some(*tab) {
                    r.request_focus();
                }
                if r.clicked() && !retiring {
                    tab_picked = Some(*tab);
                }
            }
            let label = i18n::t("More tabs");
            let text = if plan.more_text { label } else { "" };
            let width = if plan.more_text { compact_tab_width(ui, label) + 16.0 } else { 32.0 };
            let response = compact_tab_button(ui, label, text, width, None, true);
            trigger = response.id;
            leaves.push(trigger);
            let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
            let dismiss = retiring || file_picked || tab_picked.is_some() || escape;
            let was_open = egui::ComboBox::is_open(ui.ctx(), trigger);
            if dismiss {
                egui::Popup::close_id(ui.ctx(), trigger.with("popup"));
                if escape && was_open {
                    response.request_focus();
                }
            }
            let clicked = response.clicked() && !dismiss;
            let keyboard_open = clicked && !was_open && !response.clicked_by(egui::PointerButton::Primary);
            if !dismiss {
                egui::Popup::menu(&response).open_memory(clicked.then_some(egui::SetOpenCommand::Toggle)).width(160.0).show(|ui| {
                    let direction = ui.input_mut(|input| {
                        if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                            1
                        } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                            -1
                        } else {
                            0
                        }
                    });
                    // Egui also records cardinal navigation in begin_pass;
                    // this menu owns the arrow and must not move focus twice.
                    if direction != 0 {
                        ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
                    }
                    let previous_focus = old.as_ref().and_then(|s| s.menu_leaves.iter().position(|id| ui.memory(|m| m.has_focus(*id))));
                    let count = plan.omitted.len();
                    let focus_index = if count == 0 {
                        None
                    } else if direction != 0 {
                        Some(previous_focus.map_or(if direction > 0 { 0 } else { count - 1 }, |index| {
                            if direction > 0 { (index + 1) % count } else { (index + count - 1) % count }
                        }))
                    } else if keyboard_open {
                        Some(0)
                    } else {
                        None
                    };
                    for (index, tab) in plan.omitted.iter().enumerate() {
                        let r = ui.selectable_label(false, ribbon_tab_text(*tab, plan.key_tips));
                        leaves.push(r.id);
                        menu_leaves.push(r.id);
                        if focus_index == Some(index) {
                            r.request_focus();
                        }
                        if r.clicked() {
                            tab_picked = Some(*tab);
                            ui.close();
                        }
                    }
                    let state = CommandState::for_document(document);
                    for tab in contextual {
                        let r = ui.add_enabled(false, egui::Button::new(i18n::t(tab.label)).frame(false));
                        let _ = office::disabled_tip(r, &command_tooltip(tab.commands[0], state));
                    }
                });
            }
            if tab_picked.is_some() {
                egui::Popup::close_id(ui.ctx(), trigger.with("popup"));
            }
            let expanded = egui::ComboBox::is_open(ui.ctx(), trigger);
            ui.ctx().accesskit_node_builder(trigger, |node| {
                node.set_has_popup(egui::accesskit::HasPopup::Menu);
                node.set_expanded(expanded);
            });
            response.on_hover_text(label);
            if expanded || was_open || clicked {
                ui.ctx().data_mut(|d| d.insert_temp(compact_tab_input_id(document), true));
                document.ribbon_navigation_input = true;
                document.ribbon_pointer_input = true;
                document.ribbon_pointer_capture |= ui.input(|i| i.pointer.any_down());
            }
            if leaves.iter().any(|id| ui.memory(|m| m.has_focus(*id))) || file_picked || tab_picked.is_some() {
                document.ribbon_navigation_input = true;
                document.ribbon_keyboard_capture |=
                    ui.input(|i| [egui::Key::Enter, egui::Key::Space, egui::Key::Tab, egui::Key::Escape].into_iter().any(|key| i.key_down(key)));
            }
        });
    });
    // Keep the new active tab focused on the next frame after an overflow choice.
    ui.ctx().data_mut(|d| d.insert_temp(id, CompactTabState { plan, epoch, trigger, leaves, menu_leaves, pending_focus: tab_picked, retiring }));
    (file_picked, tab_picked)
}

fn show_document(document: &mut DocumentWindow, ui: &mut Ui, menu: &WindowMenu) -> Option<DocAction> {
    show_document_with_root_paste(document, ui, menu, None)
}

fn show_document_with_root_paste(
    document: &mut DocumentWindow,
    ui: &mut Ui,
    menu: &WindowMenu,
    root_paste_out: Option<&mut Option<RootPasteCandidate>>,
) -> Option<DocAction> {
    let mut status_input = StatusInputFrame::begin(document, ui);
    let font_modal_pointer = FontModalPointerRoute::begin(document, ui.ctx(), &status_input.events);
    let mut wide_paragraph = WideParagraphInputFrame::begin(document, ui, &status_input.events);
    let mut wide_font = WideFontInputFrame::begin(document, ui, &status_input.events);
    let mut wide_clipboard = WideClipboardInputFrame::begin(document, ui, &status_input.events);
    let tab_popup_open = compact_tab_popup_open(document, ui.ctx());
    let insert_popup_open = insert_table_popup_open(document, ui.ctx());
    let insert_owned = insert_popup_open || document.ribbon_pointer_capture && document.active_tab == RibbonTab::Insert;
    ui.ctx().data_mut(|d| {
        d.insert_temp(compact_tab_input_id(document), tab_popup_open);
        d.insert_temp(insert_table_menu_id(document).with("owned-input"), insert_owned);
    });
    let tab_had_focus = compact_tab_had_focus(document, ui.ctx());
    let word_count_open_before = document.word_count_dialog;
    let backstage_open_before = document.backstage.is_some();
    let owned_popup = adaptive_ribbon_popup_open(document, ui.ctx()) || tab_popup_open;
    let pager_had_focus = ui.ctx().data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document))).is_some_and(|page| {
        page.nav
            .into_iter()
            .flatten()
            .chain(page.group_focus)
            .chain(page.combos.into_iter().filter(|_| matches!(page.tab, RibbonTab::Layout | RibbonTab::Insert)))
            .any(|id| ui.memory(|memory| memory.has_focus(id) || memory.had_focus_last_frame(id)))
    });
    let navigation_key = |key: egui::Key| matches!(key, egui::Key::Enter | egui::Key::Space | egui::Key::Tab | egui::Key::Escape);
    let navigation_key_event =
        ui.input(|input| input.events.iter().any(|event| matches!(event, egui::Event::Key { key, .. } if navigation_key(*key))));
    document.ribbon_navigation_input = owned_popup
        || pager_had_focus
        || tab_had_focus
        || word_count_open_before
        || backstage_open_before
        || (document.ribbon_keyboard_capture && navigation_key_event);
    document.ribbon_keyboard_capture = document.ribbon_navigation_input
        && ui.input(|input| [egui::Key::Enter, egui::Key::Space, egui::Key::Tab, egui::Key::Escape].into_iter().any(|key| input.key_down(key)));
    document.ribbon_pointer_input = owned_popup || word_count_open_before || backstage_open_before || document.ribbon_pointer_capture;
    document.ribbon_pointer_capture = document.ribbon_pointer_input && ui.input(|input| input.pointer.any_down());
    let tokens = theme::tokens(ui);
    office::resize_zones(ui.ctx(), Some(document.viewport_id), "doc", office::has_integrated_frame(ui.ctx()));
    ui.painter().rect_filled(ui.max_rect(), 0.0, tokens.workspace);

    if ui.input(|input| input.viewport().close_requested()) {
        if document.is_dirty() {
            if !document.close_dialog {
                document.close_dialog = true;
            }
            ui.ctx().send_viewport_cmd_to(document.viewport_id, egui::ViewportCommand::CancelClose);
        } else {
            retire_ribbon_page(document, ui.ctx());
            retire_compact_tabs(document, ui.ctx());
            wide_paragraph.retire(ui.ctx(), &status_input.events);
            wide_font.retire(ui.ctx(), &status_input.events);
            wide_clipboard.retire(ui.ctx(), &status_input.events);
            status_input.retire(ui.ctx());
            return Some(DocAction::Close);
        }
    }

    if document.text_fallback {
        retire_ribbon_page(document, ui.ctx());
        retire_compact_tabs(document, ui.ctx());
        wide_paragraph.retire(ui.ctx(), &status_input.events);
        wide_font.retire(ui.ctx(), &status_input.events);
        wide_clipboard.retire(ui.ctx(), &status_input.events);
        status_input.retire(ui.ctx());
        return show_text_fallback(document, ui, menu);
    }

    if let Some(page) = document.backstage {
        retire_ribbon_page(document, ui.ctx());
        retire_compact_tabs(document, ui.ctx());
        wide_paragraph.retire(ui.ctx(), &status_input.events);
        wide_font.retire(ui.ctx(), &status_input.events);
        wide_clipboard.retire(ui.ctx(), &status_input.events);
        status_input.retire(ui.ctx());
        let action = show_backstage(document, page, ui, menu);
        run_autosave_if_due(document, ui);
        let close = show_overlays(document, ui);
        if document_modal_open(document) {
            office::modal_titlebar_overlay(ui.ctx(), Some(document.viewport_id), "doc");
        }
        return close.or(action);
    }

    if !tab_popup_open
        && !insert_popup_open
        && !status_input.keyboard_before
        && !wide_paragraph.keyboard_before
        && !wide_font.keyboard_before
        && (document.options_dialog || document.replace_dialog || document.font_dialog || document.paragraph_dialog || document.find_open)
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        status_input.note_modal_escape();
        if document.options_dialog {
            document.cancel_options_dialog();
        } else if document.replace_dialog {
            document.close_find();
        } else if document.font_dialog {
            wide_font.note_modal_escape();
            document.font_dialog = false;
        } else if document.paragraph_dialog {
            wide_paragraph.note_modal_escape();
            document.paragraph_dialog = false;
        } else if document.find_open {
            document.close_find();
        }
        ui.ctx().request_repaint();
    }

    if !tab_popup_open
        && !insert_popup_open
        && !status_input.keyboard_before
        && !wide_paragraph.keyboard_before
        && !wide_font.keyboard_before
        && (document.read_only_view || document.focus_mode || document.outline_view || document.draft_view)
        && !auxiliary_exit_blocked(document)
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        document.exit_auxiliary_views();
        ui.ctx().request_repaint();
    }

    if !tab_popup_open
        && !insert_popup_open
        && !status_input.keyboard_before
        && !wide_paragraph.popup_shortcuts_before
        && !wide_font.popup_shortcuts_before
        && !document_shortcuts_blocked(document)
    {
        let open_find = ui.input_mut(|input| consume_shortcut(input, CommandId::Find));
        let open_replace = ui.input_mut(|input| consume_shortcut(input, CommandId::Replace));
        if open_find || open_replace {
            if document.focus_mode {
                document.status = Some(i18n::t("Find and Replace are unavailable in Focus mode.").to_owned());
            } else {
                document.open_find(open_replace);
            }
            ui.ctx().request_repaint();
        }
        let open_search = ui.input_mut(|input| input.consume_key(egui::Modifiers::ALT, egui::Key::Q));
        if open_search {
            document.open_command_search();
            ui.ctx().request_repaint();
        }
    }

    let mut toolbar: Option<ToolbarAction> = None;
    let mut root_paste_origin = None;
    let mut find_action: Option<FindAction> = None;
    let mut window_focus: Option<WindowId> = None;
    let mut tab_request: Option<RibbonTab> = None;
    let mut backstage_request: Option<BackstagePage> = None;
    let compact_chrome = document.read_only_view || document.focus_mode || document.outline_view || document.draft_view;
    if compact_chrome && document.find_open {
        document.close_find();
    }
    let ribbon_display = document.prefs.lock().unwrap_or_else(|poison| poison.into_inner()).ribbon_display;
    let mut ribbon_display_change: Option<RibbonDisplay> = None;
    let mut top_autosave_toggle = false;
    let hidden_tabs = document.prefs.lock().unwrap_or_else(|poison| poison.into_inner()).hidden_tabs.clone();
    let visible_tabs = visible_ribbon_tabs(&hidden_tabs);
    if !visible_tabs.contains(&document.active_tab) {
        document.active_tab = visible_tabs.first().copied().unwrap_or(RibbonTab::Home);
    }
    let active_tab = document.active_tab;

    // New Office-style title/QAT row: AutoSave pill, QAT, document title/status, centered search,
    // local profile/caption buttons. No account/cloud identity is simulated.
    let command_search_blocked = document_shortcuts_blocked(document);
    let search_tooltip =
        if command_search_blocked { i18n::t("Command Search is unavailable in this view.") } else { i18n::t("Search commands (Alt+Q)") };
    let mut search_trigger = None;
    let header_panel = egui::Panel::top(("pho-docs-doc-qat", &document.session_id))
        .exact_size(theme::size::TOP_BAR)
        .show_separator_line(true)
        .frame(egui::Frame::new().fill(tokens.titlebar).inner_margin(egui::Margin::symmetric(theme::spacing::SM as i8, 0)))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            ui.style_mut().interaction.selectable_labels = false;
            let title_action = office::titlebar_action(ui, rect, "doc-qat");
            let captions = office::app_captions(ui.ctx());
            let (left_inset, right_inset) = office::titlebar_insets(ui.ctx());
            let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
            let TitlebarRegions { show_search, search: search_rect, left: left_rect, right: right_rect } =
                titlebar_regions(rect, captions.is_some(), right_inset, tokens.ribbon_accent.a() > 0);
            let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_rect).layout(Layout::left_to_right(Align::Center)));
            left_ui.spacing_mut().item_spacing.x = 6.0;
            if let Some((caps, plan)) = &captions
                && !plan.left().is_empty()
            {
                office::caption_buttons_for(&mut left_ui, caps, plan, office::CaptionSide::Left, Some(document.viewport_id), maximized);
            }
            if left_inset > 0.0 {
                left_ui.add_space(left_inset);
            }
            let _ = Icon::new(icons::spec(UiIcon::AppMark)).show(&mut left_ui);
            if office::auto_save_pill(&mut left_ui, tokens, document.autosave_enabled()) {
                top_autosave_toggle = true;
            }
            if compact_chrome {
                if document.read_only_view {
                    if button(&mut left_ui, i18n::t("Exit Read Mode"), Variant::PRIMARY) {
                        document.read_only_view = false;
                        ui.ctx().request_repaint();
                    }
                    left_ui.label(RichText::new(i18n::t("Read-only view")).size(theme::font::CAPTION).color(tokens.text_secondary));
                }
                if document.focus_mode {
                    if button(&mut left_ui, i18n::t("Exit Focus"), Variant::PRIMARY) {
                        document.focus_mode = false;
                        ui.ctx().request_repaint();
                    }
                    left_ui.label(RichText::new(i18n::t("Focus mode")).size(theme::font::CAPTION).color(tokens.text_secondary));
                }
                if document.outline_view {
                    if button(&mut left_ui, i18n::t("Exit Outline View"), Variant::PRIMARY) {
                        document.outline_view = false;
                        ui.ctx().request_repaint();
                    }
                    left_ui.label(RichText::new(i18n::t("Outline view (read-only)")).size(theme::font::CAPTION).color(tokens.text_secondary));
                }
                if document.draft_view {
                    if button(&mut left_ui, i18n::t("Exit Draft View"), Variant::PRIMARY) {
                        document.draft_view = false;
                        document.fallback_lines.clear();
                        document.fallback_index = 0;
                        document.fallback_scroll_to = None;
                        ui.ctx().request_repaint();
                    }
                    left_ui.label(RichText::new(i18n::t("Draft view (read-only)")).size(theme::font::CAPTION).color(tokens.text_secondary));
                }
            } else {
                for command in document.qat_commands() {
                    let tooltip = command_tooltip(command, CommandState::for_document(document));
                    let enabled = matches!(command_availability(command, CommandState::for_document(document)), Availability::Enabled);
                    let active = command_active(document, command);
                    let label = i18n::t(command_spec(command).label);
                    let shown = left_ui.add_enabled_ui(enabled, |ui| {
                        IconButton::new(icons::spec(icons::for_command_active(command, active)))
                            .label(label)
                            .size(ControlSize::Md)
                            .selected(active)
                            .show(ui)
                    });
                    let response_rect = shown.response.rect;
                    if enabled {
                        let _ = office::tip(shown.response, true, &tooltip);
                    } else {
                        let shield = left_ui.interact(
                            response_rect,
                            left_ui.make_persistent_id(("pho-docs-qat-disabled", label)),
                            egui::Sense::click_and_drag(),
                        );
                        let _ = office::disabled_tip(shield, &tooltip);
                    }
                    if shown.inner.clicked()
                        && enabled
                        && let Some(action) = toolbar_action_for_command(command)
                    {
                        toolbar = Some(action);
                    }
                }
            }
            let (state_label, state_detail) =
                if document.is_dirty() { (i18n::t("Modified"), i18n::t("Unsaved changes")) } else { (i18n::t("Saved"), i18n::t("Saved")) };
            let state_width = left_ui
                .painter()
                .layout_no_wrap(state_label.to_owned(), egui::FontId::proportional(theme::font::LABEL), tokens.text_secondary)
                .size()
                .x;
            let title_gap = if left_ui.available_width() < 130.0 { 8.0 } else { theme::spacing::XXL };
            let reserved = title_gap + 9.0 + 18.0 + state_width + 18.0;
            let name_width = (left_ui.available_width() - reserved).max(0.0);
            let after_qat = left_ui.min_rect().right();
            left_ui.add_space(title_gap);
            let separator = left_ui.separator().rect;
            let name_left = if name_width >= 24.0 {
                Some(
                    left_ui
                        .add_sized(
                            [name_width, 20.0],
                            egui::Label::new(RichText::new(&document.name).strong().size(theme::font::TITLE).color(tokens.text_primary)).truncate(),
                        )
                        .rect
                        .left(),
                )
            } else {
                None
            };
            let bullet = left_ui.label(RichText::new("•").size(theme::font::LABEL).color(tokens.text_secondary));
            let before_title = name_left.unwrap_or(bullet.rect.left());
            let state_response = left_ui.label(RichText::new(state_label).size(theme::font::LABEL).color(if document.is_dirty() {
                tokens.accent_text
            } else {
                tokens.text_secondary
            }));
            state_response.on_hover_text(state_detail);
            // Keep the existing wide Search before right-side controls in the tab order.
            let wide_trigger = if show_search {
                let mut search_ui = ui.new_child(egui::UiBuilder::new().max_rect(search_rect).layout(Layout::left_to_right(Align::Center)));
                search_ui.set_clip_rect(search_rect.intersect(ui.clip_rect()));
                if command_search_blocked {
                    search_ui.disable();
                }
                let response = office::search_box(&mut search_ui, tokens, i18n::t("Search"), search_tooltip, !command_search_blocked);
                Some((response.clicked(), response))
            } else {
                None
            };
            let mut right_ui = ui.new_child(egui::UiBuilder::new().max_rect(right_rect).layout(Layout::right_to_left(Align::Center)));
            right_ui.spacing_mut().item_spacing.x = theme::spacing::SM;
            if right_inset > 0.0 {
                right_ui.add_space(right_inset);
            }
            if let Some((caps, plan)) = &captions
                && !plan.right().is_empty()
            {
                office::caption_buttons_for(&mut right_ui, caps, plan, office::CaptionSide::Right, Some(document.viewport_id), maximized);
            }
            let help = IconButton::new(icons::spec(UiIcon::Help)).label(i18n::t("Help")).size(ControlSize::Sm).show(&mut right_ui);
            let help_clicked = help.clicked();
            help.response.on_hover_text(i18n::t("Help"));
            if help_clicked && !compact_chrome {
                tab_request = Some(RibbonTab::Help);
            }
            office::account_placeholder(&mut right_ui, tokens, "PHO", i18n::t("Local profile placeholder (no account or cloud)"));
            let (window_menu, _) = egui::containers::menu::MenuButton::from_button(
                egui::Button::new(RichText::new(i18n::t("Window")).size(theme::font::LABEL).color(tokens.text_primary)).frame(false),
            )
            .ui(&mut right_ui, |ui| {
                for entry in menu.entries() {
                    let label = if entry.dirty { format!("{} *", entry.title) } else { entry.title.clone() };
                    if ui.selectable_label(entry.active, label).clicked() {
                        window_focus = Some(entry.id);
                    }
                }
            });
            window_menu.on_hover_text(i18n::t("Window menu"));
            let trigger = if show_search {
                wide_trigger
            } else if let Some((slot, covered_separator)) = compact_search_slot(rect, left_ui.min_rect().right(), right_ui.min_rect().left())
                .map(|r| (r, false))
                .or_else(|| fit_search_slot(rect, after_qat, before_title.min(right_ui.min_rect().left()), 24.0, 1.0).map(|r| (r, true)))
            {
                // Last resort: replace the decorative separator in its existing measured gap. Do not
                // reallocate the title, dirty state, QAT or window buttons to manufacture a slot.
                if covered_separator {
                    ui.painter().rect_filled(separator, 0.0, tokens.titlebar);
                }

                let mut small = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("compact-command-search")
                        .max_rect(slot)
                        .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
                );
                small.set_clip_rect(slot.intersect(ui.clip_rect()));
                if command_search_blocked {
                    small.disable();
                }
                let icon = IconButton::new(icons::spec(UiIcon::Search)).label(i18n::t("Search")).size(ControlSize::Md).show(&mut small);
                Some((icon.clicked(), office::tip(icon.response, !command_search_blocked, search_tooltip)))
            } else {
                None
            };
            let on_current_search = trigger
                .as_ref()
                .is_some_and(|(_, r)| ui.input(|i| i.pointer.press_origin().or(i.pointer.interact_pos()).is_some_and(|p| r.rect.contains(p))));
            if let Some((picked, trigger)) = trigger
                && !command_search_blocked
            {
                search_trigger = Some(trigger.id);
                if picked {
                    document.open_command_search();
                    ui.ctx().request_repaint();
                }
            }
            // The titlebar helper also uses last-pass control bounds. A first frame after a resize can
            // put either Search control where the previous frame had empty draggable background.
            if !on_current_search {
                office::apply_titlebar_action(ui.ctx(), Some(document.viewport_id), title_action, maximized);
            }
            if tokens.ribbon_accent.a() > 0 {
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 3.0), rect.right_bottom()),
                    0.0,
                    tokens.ribbon_accent,
                );
            }
        });
    let _ = header_panel;
    if top_autosave_toggle {
        let prefs = Arc::clone(&document.prefs);
        let root = document.file_root.clone();
        let mut status = document.status.clone();
        update_preferences(&prefs, root.as_deref(), &mut status, |next| next.autosave = !next.autosave);
        document.status = status;
        ui.ctx().request_repaint();
    }

    // Ribbon tab row: reference tab order plus local-equivalent truthful chips and display-options menu.
    let pointer_over_top =
        ui.ctx().pointer_hover_pos().is_some_and(|p| p.y <= theme::size::TOP_BAR + theme::size::TAB_BAR + theme::size::RIBBON + 8.0);
    let show_ribbon = !compact_chrome
        && ribbon_visible(
            ribbon_display,
            document.ribbon_collapsed,
            pointer_over_top
                || owned_popup
                || (wide_paragraph.popup_was_open && !wide_paragraph.retiring)
                || (wide_font.popup_was_open && !wide_font.retiring),
            document.ribbon_reveal,
        );
    if !compact_chrome && ribbon_display == RibbonDisplay::AutoHide && !show_ribbon {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
    }
    if !compact_chrome {
        egui::Panel::top(("pho-docs-doc-tabs", &document.session_id))
            .exact_size(theme::size::TAB_BAR)
            .show_separator_line(true)
            .frame(egui::Frame::new().fill(tokens.titlebar).inner_margin(egui::Margin::symmetric(theme::spacing::MD as i8, 0)))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let tabs_width = (ui.available_width() - 390.0).max(220.0);
                    let contextual = contextual_tabs(document.selection_context);
                    if let Some(plan) = compact_tab_plan(ui, tabs_width, &visible_tabs, &contextual, active_tab, document.key_tips) {
                        let retiring = tab_request.is_some()
                            || modal_overlay_open(document)
                            || document.command_search_open
                            || ui.input(|i| key_tip_transition_pending(document.key_tips, &i.events));
                        let (file, tab) = render_compact_tabs(document, ui, tabs_width, plan, &contextual, retiring);
                        if file {
                            backstage_request = Some(BackstagePage::Home);
                        }
                        if tab.is_some() {
                            tab_request = tab;
                        }
                    } else {
                        retire_compact_tabs(document, ui.ctx());
                        egui::ScrollArea::horizontal()
                            .id_salt(("pho-docs-doc-tabs-scroll", &document.session_id))
                            .max_width(tabs_width)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.horizontal_centered(|ui| {
                                    ui.spacing_mut().item_spacing.x = theme::spacing::SM + 2.0;
                                    ui.spacing_mut().button_padding = egui::vec2(9.0, 4.0);
                                    let file_label = if document.key_tips { format!("{} [F]", i18n::t("File")) } else { i18n::t("File").to_owned() };
                                    if office::ribbon_tab(ui, tokens, &file_label, false) {
                                        backstage_request = Some(BackstagePage::Home);
                                    }
                                    for tab in &visible_tabs {
                                        let tab = *tab;
                                        let label =
                                            if document.key_tips { format!("{} [{}]", tab.label(), tab_key(tab)) } else { tab.label().to_owned() };
                                        if office::ribbon_tab(ui, tokens, &label, tab == active_tab) {
                                            tab_request = Some(tab);
                                        }
                                    }
                                    let contextual = contextual_tabs(document.selection_context);
                                    let state = CommandState::for_document(document);
                                    for tab in &contextual {
                                        let reason = command_tooltip(tab.commands[0], state);
                                        let label = i18n::t(tab.label);
                                        let response = ui.add_enabled(
                                            false,
                                            egui::Button::new(RichText::new(label).size(theme::font::LABEL).color(tokens.text_secondary))
                                                .frame(false),
                                        );
                                        let _ = office::disabled_tip(response, &reason);
                                    }
                                });
                            });
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !show_ribbon && let Some(mode) = ribbon_display_menu(ui, tokens, ribbon_display) {
                            ribbon_display_change = Some(mode);
                        }
                        let state = CommandState::for_document(document);
                        let share_reason = i18n::t("Sharing uses cloud/account services, which are out of scope for this local-first v1.");
                        let share = ui.add_enabled_ui(false, |ui| {
                            Button::new(i18n::t("Share")).icon(icons::spec(UiIcon::Share)).variant(Variant::PRIMARY).size(ControlSize::Sm).show(ui)
                        });
                        let _ = office::disabled_tip(share.response, share_reason);
                        let catch_reason = i18n::t("Catch up requires cloud/account services, which are out of scope for this local-first v1.");
                        let catch_up = ui.add_enabled_ui(false, |ui| {
                            Button::new(i18n::t("Catch up")).icon(icons::spec(UiIcon::Refresh)).variant(Variant::GHOST).size(ControlSize::Sm).show(ui)
                        });
                        let _ = office::disabled_tip(catch_up.response, catch_reason);
                        let editing =
                            Button::new(i18n::t("Editing")).icon(icons::spec(UiIcon::Edit)).variant(Variant::GHOST).size(ControlSize::Sm).show(ui);
                        let editing_clicked = editing.clicked();
                        editing.response.on_hover_text(i18n::t("Switch between editing and Read Mode (local)"));
                        if editing_clicked {
                            toolbar = Some(ToolbarAction::ToggleReadMode);
                        }
                        let comments = ui.add_enabled_ui(false, |ui| {
                            Button::new(i18n::t("Comments"))
                                .icon(icons::spec(UiIcon::Comments))
                                .variant(Variant::GHOST)
                                .size(ControlSize::Sm)
                                .show(ui)
                        });
                        let _ = office::disabled_tip(comments.response, &command_tooltip(CommandId::ReviewComments, state));
                    });
                });
            });
    }

    if compact_chrome {
        retire_compact_tabs(document, ui.ctx());
    }

    // Ribbon body: inset Word-style card within the fixed band, from the registry + truthful placeholder groups.
    if show_ribbon {
        let saved_spacing = ui.spacing().item_spacing;
        ui.spacing_mut().item_spacing.y = 0.0;
        let switching_key_tip = ui.input(|input| key_tip_transition_pending(document.key_tips, &input.events));
        // An open top-tab menu owns the dismissal gesture. Do not let
        // a click outside the popup activate a command underneath it.
        let retiring = switching_key_tip
            || tab_popup_open
            || compact_tab_popup_open(document, ui.ctx())
            || tab_request.is_some_and(|tab| tab != active_tab)
            || modal_overlay_open(document)
            || document.command_search_open
            || backstage_request.is_some()
            || ribbon_display_change.is_some();
        if let Some(mode) = render_ribbon(
            document,
            ui,
            active_tab,
            &mut toolbar,
            ribbon_display,
            retiring,
            (&mut wide_paragraph, &mut wide_font, &mut wide_clipboard, &mut root_paste_origin),
        ) {
            ribbon_display_change = Some(mode);
        }
        ui.spacing_mut().item_spacing = saved_spacing;
    } else {
        retire_ribbon_page(document, ui.ctx());
    }
    if let Some(mode) = ribbon_display_change {
        let prefs = Arc::clone(&document.prefs);
        let root = document.file_root.clone();
        let mut status = document.status.clone();
        if update_preferences(&prefs, root.as_deref(), &mut status, |next| next.ribbon_display = mode).is_some() {
            document.ribbon_collapsed = false;
            document.ribbon_reveal = false;
        }
        document.status = status;
        ui.ctx().request_repaint();
    }

    if document.command_search_open {
        let mut palette_action: Option<ToolbarAction> = None;
        egui::Panel::top(("pho-docs-command-search", &document.session_id))
            .show_separator_line(true)
            .frame(egui::Frame::new().fill(tokens.raised).inner_margin(egui::Margin::symmetric(theme::spacing::MD as i8, theme::spacing::SM as i8)))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let _ = Icon::new(icons::spec(UiIcon::Search)).show(ui);
                    ui.label(RichText::new(i18n::t("Command Search")).strong().size(theme::font::TITLE).color(tokens.text_primary));
                    let query = ui.add(
                        egui::TextEdit::singleline(&mut document.command_search_query)
                            .desired_width(260.0)
                            .hint_text(i18n::t("Search commands and shortcuts")),
                    );
                    if document.command_search_focus {
                        query.request_focus();
                        document.command_search_focus = false;
                    }
                    if icon_text_button(ui, i18n::t("Close"), UiIcon::Close, Variant::GHOST) {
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
                        let availability = if document.focus_mode && matches!(id, CommandId::Find | CommandId::Replace) {
                            Availability::Disabled(i18n::t("Find and Replace are unavailable in Focus mode."))
                        } else {
                            command_availability(id, state)
                        };
                        let shortcut = spec.shortcuts.first().map(|shortcut| format!(" ({})", shortcut.label())).unwrap_or_default();
                        let label = format!("{}{shortcut}", i18n::t(spec.label));
                        let actionable = toolbar_action_for_command(id).is_some();
                        match availability {
                            Availability::Disabled(reason) => {
                                let label = format!("{label} — {}", i18n::t("Unavailable"));
                                let response = ui.add_enabled_ui(false, |ui| {
                                    Button::new(label)
                                        .icon(icons::spec(icons::for_command(id)))
                                        .variant(Variant::GHOST)
                                        .size(ControlSize::Sm)
                                        .show(ui)
                                });
                                let _ = office::disabled_tip(response.response, reason);
                            }
                            Availability::Enabled if actionable => {
                                if Button::new(label.clone())
                                    .icon(icons::spec(icons::for_command(id)))
                                    .variant(Variant::GHOST)
                                    .size(ControlSize::Sm)
                                    .show(ui)
                                    .clicked()
                                {
                                    palette_action = toolbar_action_for_command(id);
                                }
                            }
                            Availability::Enabled => {
                                let response = ui.add_enabled_ui(false, |ui| {
                                    Button::new(label.clone())
                                        .icon(icons::spec(icons::for_command(id)))
                                        .variant(Variant::GHOST)
                                        .size(ControlSize::Sm)
                                        .show(ui)
                                });
                                let _ = office::disabled_tip(response.response, i18n::t("Choose this list command from the ribbon."));
                            }
                        }
                    }
                });
                if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                    document.close_command_search();
                }
            });
        // Dismissal wins if an accessibility action or a pointer event selected a result in the same frame.
        if !document.command_search_open {
            if let Some(trigger) = search_trigger {
                ui.memory_mut(|m| m.request_focus(trigger));
            }
        } else if let Some(action) = palette_action {
            document.close_command_search();
            if document_shortcuts_blocked(document) {
                ui.ctx().request_repaint();
            } else {
                if let Some(close) = apply_toolbar_action(document, action, ui.ctx()) {
                    wide_paragraph.retire(ui.ctx(), &status_input.events);
                    wide_font.retire(ui.ctx(), &status_input.events);
                    wide_clipboard.retire(ui.ctx(), &status_input.events);
                    status_input.retire(ui.ctx());
                    return Some(close);
                }
                ui.ctx().request_repaint();
            }
        }
    }

    if let Some(tab) = tab_request {
        document.active_tab = tab;
        document.ribbon_reveal = true;
        ui.ctx().request_repaint();
    }
    if let Some(page) = backstage_request {
        retire_ribbon_page(document, ui.ctx());
        retire_compact_tabs(document, ui.ctx());
        document.open_backstage(page);
        ui.ctx().request_repaint();
        wide_paragraph.retire(ui.ctx(), &status_input.events);
        wide_font.retire(ui.ctx(), &status_input.events);
        wide_clipboard.retire(ui.ctx(), &status_input.events);
        status_input.retire(ui.ctx());
        return None;
    }
    if document.backstage.is_some() {
        retire_ribbon_page(document, ui.ctx());
        ui.ctx().request_repaint();
        wide_paragraph.retire(ui.ctx(), &status_input.events);
        wide_font.retire(ui.ctx(), &status_input.events);
        wide_clipboard.retire(ui.ctx(), &status_input.events);
        status_input.retire(ui.ctx());
        return None;
    }

    // Status bar: Word-style left metadata, local controls and right-aligned view/zoom controls.
    let mut language_change: Option<String> = None;
    let mut autosave_toggle = false;
    let autosave_on = document.autosave_enabled();
    let status_state = CommandState::for_document(document);
    let proofing_reason = i18n::t("Proofing is unavailable: no offline dictionary engine is wired and network proofing is never used.");
    let predictions_reason = i18n::t("Text Predictions are off: local predictions are not implemented in this prototype.");
    let accessibility_reason = i18n::t("Accessibility checker is unavailable in this prototype.");
    let web_layout_reason = command_tooltip(CommandId::WebLayout, status_state);
    let status_clip = ui.clip_rect();
    let mut status_scope = None;
    let mut status_popup = None;
    let mut status_popup_scope = None;
    let dismiss_status_popup = status_input.dismiss_popup;
    // The panel reserves the existing one-point separator and paints it from the
    // parent's style after its content is laid out. Scope the colour to that edge;
    // inner separators, controls and every subsequent panel keep the original style.
    let status_parent_style = Arc::clone(ui.style());
    #[cfg(test)]
    let status_style_receipt = (Arc::clone(&status_parent_style), ui.ctx().style_of(egui::Theme::Light), ui.ctx().style_of(egui::Theme::Dark));
    ui.style_mut().visuals.widgets.noninteractive.bg_stroke.color = tokens.status_separator;
    let status_panel = egui::Panel::bottom(("pho-docs-doc-status", &document.session_id))
        .exact_size(theme::size::STATUS_BAR)
        .show_separator_line(true)
        .frame(egui::Frame::new().fill(tokens.status).inner_margin(egui::Margin::symmetric(theme::spacing::SM as i8, 0)))
        .show(ui, |ui| {
            ui.set_style(Arc::clone(&status_parent_style));
            #[cfg(test)]
            assert!(Arc::ptr_eq(ui.style(), &status_style_receipt.0), "actual status child restored original style Arc");
            status_scope = Some(ui.unique_id());
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = theme::spacing::XS + 1.0;
                let items = status_metadata(document, proofing_reason, predictions_reason, accessibility_reason);
                let plan = status_layout_plan(ui, tokens, &items);
                let (mut responsive, status_fenced) = StatusResponsiveState::begin(ui.ctx(), &status_input, &plan);
                let dismiss_status_popup = dismiss_status_popup || status_fenced;
                let compact_scope = status_responsive_id(status_input.id).with(responsive.epoch);
                if plan.compact {
                    let mut left = ui.new_child(
                        egui::UiBuilder::new().scope_id(compact_scope.with("left")).max_rect(plan.left).layout(Layout::left_to_right(Align::Center)),
                    );
                    left.set_clip_rect(plan.left.intersect(ui.clip_rect()));
                    if status_fenced {
                        left.disable();
                    }
                    show_compact_status_left(&mut left, tokens, &plan);
                } else {
                    if let Some(status) = &document.status {
                        let _ = office::status_label(ui, tokens, status, None);
                        ui.separator();
                    }
                    let page = document.page_number.map_or_else(|| "—".to_owned(), |page| page.to_string());
                    let _ = office::status_label(
                        ui,
                        tokens,
                        &i18n::tf("Page {page}", &[("page", &page)]),
                        Some(i18n::t("Current page reported by the local document core")),
                    );
                    ui.separator();
                    let words_label = match document.word_count {
                        Some(words) => {
                            let count = words.to_string();
                            i18n::tf("{count} words", &[("count", &count)])
                        }
                        None => i18n::t("Words: —").to_owned(),
                    };
                    let words_response = ui.label(RichText::new(words_label).size(theme::font::CAPTION).color(tokens.text_secondary));
                    if let Some(chars) = document.char_count {
                        let text = chars.to_string();
                        words_response.on_hover_text(i18n::tf("Characters: {count}", &[("count", &text)]));
                    }
                    ui.separator();
                    let proofing = ui.add_enabled_ui(false, |ui| {
                        IconButton::new(icons::spec(UiIcon::Spelling)).label(i18n::t("Proofing")).size(ControlSize::Sm).show(ui)
                    });
                    let _ = office::disabled_tip(proofing.response, proofing_reason);
                    let _ = office::status_label(ui, tokens, i18n::t("Text Predictions: Off"), Some(predictions_reason));
                    let _ = office::status_label(ui, tokens, i18n::t("Accessibility: Unavailable"), Some(accessibility_reason));
                    if document.tile_truncated {
                        ui.separator();
                        let _ = office::status_label(ui, tokens, i18n::t("Only part of the document is rendered (tile limit)."), None);
                    }
                }
                let (state_label, state_detail) = if document.is_dirty() {
                    let detail = if document.recovery_draft_present {
                        i18n::t("Modified — recovery draft saved")
                    } else if autosave_on {
                        i18n::t("Modified — AutoSave on")
                    } else {
                        i18n::t("Modified — AutoSave off")
                    };
                    (i18n::t("Modified"), detail)
                } else {
                    (i18n::t("Saved"), i18n::t("Saved"))
                };
                let mut draw_right = |ui: &mut Ui| {
                    ui.spacing_mut().item_spacing.x = STATUS_RIGHT_ITEM_GAP;
                    // RTL allocation draws the numeric field at the far right,
                    // then +, the unchanged short track, and −. Unlike the old
                    // composite, the physical order now matches Word's zoom row.
                    let number = pho_ui::text::NumberField::new(i18n::t("Zoom"), Bind::given(Some(f64::from(document.zoom) * 100.0)))
                        .size(ControlSize::Sm)
                        .range(50.0..=300.0)
                        .step(1.0)
                        .snap_typed(true)
                        .commit_decimals(0)
                        .scrub_by_label()
                        .unit_kind(pho_ui::runtime::env::UnitKind::Percent)
                        .id_salt(("pho-docs-zoom-number", &document.session_id))
                        .show(ui);
                    if !status_fenced && let Some(Some(next)) = number.value().copied() {
                        let next = (next / 100.0).clamp(0.5, 3.0) as f32;
                        if (next - document.zoom).abs() > 0.0005 {
                            document.zoom = next;
                            document.clear_zoom_preset();
                            ui.ctx().request_repaint();
                        }
                    }
                    let zoom_in = status_zoom_step(ui, tokens, true);
                    responsive.remember(StatusFocus::ZoomIn, zoom_in.id);
                    if !status_fenced && zoom_in.clicked() {
                        toolbar = Some(ToolbarAction::ZoomIn);
                    }
                    let slider = pho_ui::value_drag::Slider::new(Bind::given(f64::from(document.zoom) * 100.0), 50.0..=300.0)
                        .label(i18n::t("Zoom"))
                        .size(ControlSize::Sm)
                        .step(1.0)
                        .short(true)
                        .fill(false)
                        .id_salt(("pho-docs-zoom-slider", &document.session_id))
                        .show(ui);
                    if !status_fenced && let Some(next) = slider.value().copied() {
                        let next = (next / 100.0).clamp(0.5, 3.0) as f32;
                        if (next - document.zoom).abs() > 0.0005 {
                            document.zoom = next;
                            document.clear_zoom_preset();
                            ui.ctx().request_repaint();
                        }
                    }
                    let zoom_out = status_zoom_step(ui, tokens, false);
                    responsive.remember(StatusFocus::ZoomOut, zoom_out.id);
                    if !status_fenced && zoom_out.clicked() {
                        toolbar = Some(ToolbarAction::ZoomOut);
                    }
                    ui.separator();
                    let web_layout =
                        ui.add_enabled_ui(false, |ui| status_view_button(ui, tokens, i18n::t("Web Layout"), UiIcon::WebLayout, false, false));
                    let _ = office::disabled_tip(web_layout.inner, &web_layout_reason);
                    let print_layout_active = !document.read_only_view && !document.outline_view && !document.draft_view;
                    let print_layout = status_view_button(ui, tokens, i18n::t("Print Layout"), UiIcon::PrintPreview, print_layout_active, false);
                    responsive.remember(StatusFocus::Print, print_layout.id);
                    let print_clicked = !status_fenced && print_layout.clicked();
                    print_layout.on_hover_text(i18n::t("Print Layout"));
                    if print_clicked {
                        let _ = document.exit_auxiliary_views();
                        document.close_find();
                        document.close_command_search();
                        ui.ctx().request_repaint();
                    }
                    let read_mode = status_view_button(ui, tokens, i18n::t("Read Mode"), UiIcon::ReadMode, document.read_only_view, false);
                    responsive.remember(StatusFocus::Read, read_mode.id);
                    let read_clicked = !status_fenced && read_mode.clicked();
                    read_mode.on_hover_text(i18n::t("Read Mode"));
                    if read_clicked {
                        toolbar = Some(ToolbarAction::ToggleReadMode);
                    }
                    let focus = status_view_button(ui, tokens, i18n::t("Focus"), UiIcon::FocusMode, document.focus_mode, true);
                    responsive.remember(StatusFocus::Focus, focus.id);
                    let focus_clicked = !status_fenced && focus.clicked();
                    focus.on_hover_text(i18n::t("Focus"));
                    if focus_clicked {
                        toolbar = Some(ToolbarAction::ToggleFocusMode);
                    }
                    ui.separator();
                    let (more, popup) =
                        egui::containers::menu::MenuButton::from_button(egui::Button::new("").small().min_size(egui::vec2(20.0, 20.0)).frame(false))
                            .ui(ui, |ui| {
                                status_popup_scope = Some(ui.unique_id());
                                if plan.compact {
                                    ui.set_width(260.0_f32.min((status_clip.width() - 16.0).max(0.0)));
                                }
                                let state_response = ui.label(RichText::new(state_label).size(theme::font::CAPTION).color(if document.is_dirty() {
                                    tokens.accent_text
                                } else {
                                    tokens.text_secondary
                                }));
                                state_response.on_hover_text(state_detail);
                                ui.separator();
                                ui.label(RichText::new(i18n::t("Zoom presets")).strong().size(theme::font::CAPTION).color(tokens.text_secondary));
                                // Keep every existing local preset as a real menu
                                // action, in addition to its direct View ribbon tool.
                                for (label, preset, active) in [
                                    ("100%", None, document.zoom_preset.is_none() && (document.zoom - 1.0).abs() < 0.001),
                                    (i18n::t("Fit Page"), Some(ZoomPreset::WholePage), document.zoom_preset == Some(ZoomPreset::WholePage)),
                                    (i18n::t("Page Width"), Some(ZoomPreset::PageWidth), document.zoom_preset == Some(ZoomPreset::PageWidth)),
                                ] {
                                    if ui.selectable_label(active, label).clicked() && !dismiss_status_popup {
                                        match preset {
                                            Some(preset) => document.set_zoom_preset(preset),
                                            None => document.reset_zoom(),
                                        }
                                        ui.close();
                                        ui.ctx().request_repaint();
                                    }
                                }
                                ui.separator();
                                if ui.button(text_mode_menu_label(document.text_fallback)).clicked() && !dismiss_status_popup {
                                    if document.text_fallback {
                                        document.leave_text_fallback();
                                    } else if let Err(error) = document.load_text_fallback() {
                                        document.handle_error(error);
                                    }
                                    ui.ctx().request_repaint();
                                }
                                let language = i18n::language();
                                let next_language = if language == "vi" { "en" } else { "vi" };
                                let language_label = if language == "vi" { i18n::t("Tiếng Việt") } else { i18n::t("English") };
                                if ui.button(format!("{}: {language_label}", i18n::t("Language"))).clicked() && !dismiss_status_popup {
                                    language_change = Some(next_language.to_owned());
                                }
                                let autosave_label = if autosave_on { i18n::t("AutoSave: On") } else { i18n::t("AutoSave: Off") };
                                if ui.button(autosave_label).clicked() && !dismiss_status_popup {
                                    autosave_toggle = true;
                                }
                                if plan.compact {
                                    show_status_details(ui, tokens, &plan.details, (status_clip.height() * 0.45).clamp(60.0, 180.0));
                                }
                            });
                    responsive.remember(StatusFocus::More, more.id);
                    let popup_id = egui::Popup::default_response_id(&more);
                    if dismiss_status_popup {
                        egui::Popup::close_id(ui.ctx(), popup_id);
                    }
                    let capture_key = status_input_id(document).with("capture-menu");
                    if let Some(due) = ui.ctx().data(|d| d.get_temp::<f64>(capture_key)) {
                        if !dismiss_status_popup && ui.input(|input| input.time) >= due {
                            ui.ctx().data_mut(|d| d.remove::<f64>(capture_key));
                            egui::Popup::open_id(ui.ctx(), popup_id);
                            ui.ctx().request_repaint();
                        } else {
                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
                        }
                    }
                    status_popup = Some((popup_id, popup.map(|inner| inner.response.rect.intersect(status_clip))));
                    let mut icon_ui = ui.new_child(egui::UiBuilder::new().max_rect(more.rect));
                    icon_ui.set_clip_rect(more.rect.intersect(ui.clip_rect()));
                    let _ = Icon::new(icons::spec(UiIcon::More)).show(&mut icon_ui);
                    more.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !status_fenced, i18n::t("Local status and controls")));
                    more.describe_for_accessibility(i18n::t("Zoom presets and local status controls"));
                    more.on_hover_text(i18n::t("Zoom presets and local status controls"));
                };
                if plan.compact {
                    let mut right = ui.new_child(
                        egui::UiBuilder::new()
                            .scope_id(compact_scope.with("right"))
                            .max_rect(plan.right)
                            .layout(Layout::right_to_left(Align::Center)),
                    );
                    right.set_clip_rect(plan.right.intersect(ui.clip_rect()));
                    if status_fenced {
                        right.disable();
                    }
                    draw_right(&mut right);
                    ui.expand_to_include_rect(plan.left.union(plan.right));
                } else {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if status_fenced {
                            ui.disable();
                        }
                        draw_right(ui);
                    });
                }
                responsive.finish(ui.ctx(), &status_input, document, status_fenced);
            });
        });
    ui.set_style(status_parent_style);
    #[cfg(test)]
    {
        assert!(Arc::ptr_eq(ui.style(), &status_style_receipt.0), "actual status parent restored original style Arc");
        assert!(Arc::ptr_eq(&ui.ctx().style_of(egui::Theme::Light), &status_style_receipt.1));
        assert!(Arc::ptr_eq(&ui.ctx().style_of(egui::Theme::Dark), &status_style_receipt.2));
    }

    let status_surface = status_scope.zip(status_popup).map(|(scope, (popup_id, popup_rect))| StatusSurface {
        rect: status_panel.response.rect.intersect(status_clip),
        scope,
        popup_id,
        popup_rect,
        popup_scope: status_popup_scope,
        focus: None,
    });
    let mut status_canvas = status_input.finish(ui.ctx(), status_surface);

    if autosave_toggle {
        let prefs = Arc::clone(&document.prefs);
        let root = document.file_root.clone();
        let mut status = document.status.clone();
        update_preferences(&prefs, root.as_deref(), &mut status, |next| next.autosave = !next.autosave);
        document.status = status;
        ui.ctx().request_repaint();
    }
    let language_competing = language_change.is_some();
    if let Some(language) = language_change {
        let prefs = Arc::clone(&document.prefs);
        let root = document.file_root.clone();
        let mut status = document.status.clone();
        update_preferences(&prefs, root.as_deref(), &mut status, |next| next.language = Some(language.clone()));
        document.status = status;
        apply_language_preference(Some(&language), ui.ctx());
    }
    if !compact_chrome && document.find_open {
        egui::Panel::left(("pho-docs-find-pane", &document.session_id))
            .exact_size(theme::size::NAV)
            .resizable(false)
            .show_separator_line(true)
            .frame(egui::Frame::new().fill(tokens.chrome).inner_margin(egui::Margin::symmetric(theme::spacing::MD as i8, theme::spacing::SM as i8)))
            .show(ui, |ui| render_find_pane(document, ui, &mut find_action));
    }
    let find_competing = find_action.is_some();
    if let Some(action) = find_action {
        apply_find_action(document, action);
        ui.ctx().request_repaint();
    }
    if !compact_chrome && document.nav_open && !document.find_open {
        egui::Panel::left(("pho-docs-nav-pane", &document.session_id))
            .exact_size(theme::size::NAV)
            .resizable(false)
            .show_separator_line(true)
            .frame(egui::Frame::new().fill(tokens.chrome).inner_margin(egui::Margin::symmetric(theme::spacing::MD as i8, theme::spacing::SM as i8)))
            .show(ui, |ui| render_navigation_pane(document, ui));
    }
    if !compact_chrome && document.styles_open {
        egui::Panel::right(("pho-docs-styles-pane", &document.session_id))
            .exact_size(theme::size::NAV)
            .resizable(false)
            .show_separator_line(true)
            .frame(egui::Frame::new().fill(tokens.chrome).inner_margin(egui::Margin::symmetric(theme::spacing::MD as i8, theme::spacing::SM as i8)))
            .show(ui, |ui| render_styles_pane(document, ui, &mut toolbar));
    }
    // Only the actual root Workspace caller opts into the deferred route.
    // A final locally accepted wide Clipboard Paste is not the enum alone:
    // all unrelated callers, compact groups, and overwritten winners retain
    // their ordinary dispatch. A competing input fails closed locally.
    let defer_root_paste = root_paste_out.is_some()
        && document.viewport_id == egui::ViewportId::ROOT
        && toolbar == Some(ToolbarAction::Paste)
        && root_paste_origin.is_some();
    let root_paste_leaf = if defer_root_paste
        && !find_competing
        && !top_autosave_toggle
        && !autosave_toggle
        && !language_competing
        && window_focus.is_none()
        && tab_request.is_none()
        && ribbon_display_change.is_none()
        && root_paste_document_available(document)
        && !wide_clipboard.retiring
        && !wide_clipboard.fence_transition
    {
        // The existing observe() granted this action before stamping its
        // same-real-frame repeat fence. Do not reject that granted action.
        root_paste_origin.and_then(|origin| {
            origin.activation(
                ui.ctx(),
                &wide_clipboard.events,
                wide_clipboard.entry_focus,
                wide_clipboard.pending_craft_activation,
                &wide_clipboard.route,
            )
        })
    } else {
        None
    };
    status_canvas.root_paste_capture = root_paste_leaf.is_some();
    let clipboard_id = wide_clipboard.id;
    if let Some((key, _)) = wide_clipboard.pending_craft_activation.filter(|(_, accepted)| Some(*accepted) == toolbar)
        && !wide_clipboard.route.craft_activation.contains(&key)
    {
        wide_clipboard.route.craft_activation.push(key);
    }
    wide_clipboard.route.find_open = document.find_open;
    let font_launcher = wide_font.accepted_launcher && toolbar == Some(ToolbarAction::OpenFontDialog) && !document.font_dialog;
    let font_id = wide_font.id;
    if let Some((key, _)) = wide_font.pending_craft_activation.filter(|(_, accepted)| Some(*accepted) == toolbar)
        && !wide_font.route.craft_activation.contains(&key)
    {
        wide_font.route.craft_activation.push(key);
    }
    wide_font.route.find_open = document.find_open;
    let paragraph_launcher = wide_paragraph.accepted_launcher && toolbar == Some(ToolbarAction::OpenParagraphDialog) && !document.paragraph_dialog;
    let paragraph_id = wide_paragraph.id;
    if let Some((key, _)) = wide_paragraph.pending_craft_activation.filter(|(_, accepted)| Some(*accepted) == toolbar)
        && !wide_paragraph.route.craft_activation.contains(&key)
    {
        wide_paragraph.route.craft_activation.push(key);
    }
    wide_paragraph.route.find_open = document.find_open;
    // status_canvas still holds the identical ordered snapshot from begin().
    // Join each scoped ownership decision exactly once before raw canvas routing.
    let raw = status_canvas.events.iter().map(|(event, _)| event.clone()).collect::<Vec<_>>();
    status_canvas.include_wide_paragraph(wide_paragraph.finish(ui.ctx(), &raw));
    status_canvas.include_wide_font(wide_font.finish(ui.ctx(), &raw));
    status_canvas.include_wide_clipboard(wide_clipboard.finish(ui.ctx(), &raw));
    status_canvas.include_font_modal_pointer(font_modal_pointer);
    if let Some(action) = toolbar {
        let close = if defer_root_paste { None } else { apply_toolbar_action(document, action, ui.ctx()) };
        if paragraph_launcher && document.paragraph_dialog {
            WideParagraphInputFrame::note_actual_launcher(ui.ctx(), paragraph_id);
        }
        if font_launcher && document.font_dialog {
            WideFontInputFrame::note_actual_launcher(ui.ctx(), font_id);
        }
        if let Some(close) = close {
            return Some(close);
        }
    }

    let mut canvas_action: Option<DocAction> = None;
    let text_view = document.outline_view || document.draft_view || document.text_fallback;
    let central_fill = if text_view { tokens.frame } else { tokens.workspace };
    let central_margin = if text_view { egui::Margin::same(theme::spacing::SM as i8) } else { egui::Margin::same(0) };
    egui::CentralPanel::default().frame(egui::Frame::new().fill(central_fill).inner_margin(central_margin)).show(ui, |ui| {
        if document.outline_view {
            render_outline_view(document, ui);
        } else if document.draft_view {
            render_draft_view(document, ui);
        } else if document.text_fallback {
            render_text_fallback(document, ui);
        } else {
            canvas_action = render_canvas(document, ui, &mut status_canvas);
        }
    });

    WideParagraphInputFrame::note_actual_focus(ui.ctx(), paragraph_id, status_canvas.actual_canvas, canvas_input_blocked(document));
    WideFontInputFrame::note_actual_focus(ui.ctx(), font_id, status_canvas.actual_canvas, canvas_input_blocked(document));
    WideClipboardInputFrame::note_actual_focus(ui.ctx(), clipboard_id, status_canvas.actual_canvas, canvas_input_blocked(document));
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
    let result = show_overlays(document, ui);
    if document_modal_open(document) {
        office::modal_titlebar_overlay(ui.ctx(), Some(document.viewport_id), "doc");
    }
    if result.is_none()
        && root_paste_document_available(document)
        && let (Some(out), Some(activation), Some(canvas)) = (root_paste_out, root_paste_leaf, status_canvas.root_paste_canvas)
    {
        *out = Some(RootPasteCandidate {
            session: document.session_id.clone(),
            activation,
            canvas,
            frame: ui.ctx().cumulative_frame_nr(),
            pass: ui.ctx().cumulative_pass_nr(),
        });
    }
    result
}

fn render_find_pane(document: &mut DocumentWindow, ui: &mut Ui, action: &mut Option<FindAction>) {
    let tokens = theme::tokens(ui);
    ui.add_space(theme::spacing::SM);
    ui.horizontal(|ui| {
        ui.label(RichText::new(i18n::t("Navigation")).strong().size(theme::font::TITLE).color(tokens.text_primary));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let close = IconButton::new(icons::spec(UiIcon::Close)).label(i18n::t("Close")).size(ControlSize::Sm).show(ui);
            let clicked = close.clicked();
            close.response.on_hover_text(i18n::t("Close"));
            if clicked {
                *action = Some(FindAction::Close);
            }
            let _ = Icon::new(icons::spec(UiIcon::ChevronDown)).show(ui);
        });
    });
    ui.add_space(theme::spacing::XS);
    let mut focused = false;
    let frame = egui::Frame::new()
        .fill(tokens.raised)
        .stroke(egui::Stroke::new(1.0, tokens.border))
        .corner_radius(theme::radius::SM)
        .inner_margin(egui::Margin::symmetric(theme::spacing::SM as i8, theme::spacing::XS as i8));
    frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            let _ = Icon::new(icons::spec(UiIcon::Search)).show(ui);
            let width = (ui.available_width() - 4.0).max(80.0);
            let query = ui.add(egui::TextEdit::singleline(&mut document.find_query).desired_width(width).hint_text(i18n::t("Find text")));
            if document.find_focus_query {
                query.request_focus();
                document.find_focus_query = false;
            }
            focused = query.has_focus();
        });
    });
    if focused {
        let (enter, shift, escape) =
            ui.input(|input| (input.key_pressed(egui::Key::Enter), input.modifiers.shift, input.key_pressed(egui::Key::Escape)));
        if escape {
            *action = Some(FindAction::Close);
        } else if enter {
            *action = Some(if shift { FindAction::Previous } else { FindAction::Next });
        }
    }
    ui.add_space(theme::spacing::SM);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::spacing::MD;
        for tab in FindPaneTab::ALL {
            let selected = document.find_pane_tab == tab;
            let color = if selected { tokens.accent_text } else { tokens.text_secondary };
            let response = ui.add(egui::Button::new(RichText::new(tab.label()).size(theme::font::LABEL).color(color)).frame(false));
            let rect = response.rect;
            if selected {
                ui.painter().line_segment(
                    [egui::pos2(rect.left() + 4.0, rect.bottom() - 1.0), egui::pos2(rect.right() - 4.0, rect.bottom() - 1.0)],
                    egui::Stroke::new(2.0, tokens.accent),
                );
            }
            if response.clicked() {
                document.find_pane_tab = tab;
                if tab == FindPaneTab::Headings && !document.nav_loaded {
                    if let Err(error) = document.refresh_navigation_outline() {
                        document.handle_error(error);
                    } else {
                        paint_if_needed(document);
                    }
                }
            }
        }
    });
    ui.add_space(theme::spacing::XS);
    ui.separator();
    ui.add_space(theme::spacing::XS);
    match document.find_pane_tab {
        FindPaneTab::Headings => {
            ui.label(
                RichText::new(i18n::t("Text outline (bounded, read-only; heading jump is not available in this prototype)."))
                    .size(theme::font::CAPTION)
                    .color(tokens.text_secondary),
            );
            ui.add_space(theme::spacing::XS);
            if !document.nav_loaded {
                ui.label(RichText::new(i18n::t("Refresh to read the document outline.")).color(tokens.text_secondary));
                if button(ui, i18n::t("Refresh"), Variant::GHOST) {
                    if let Err(error) = document.refresh_navigation_outline() {
                        document.handle_error(error);
                    } else {
                        paint_if_needed(document);
                    }
                }
                document.find_text_focused = focused;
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
        FindPaneTab::Pages => {
            ui.label(
                RichText::new(i18n::t(
                    "Page navigation is unavailable: pinned LibreOfficeKit reports the current page and paper size but not per-page layout geometry.",
                ))
                .color(tokens.text_secondary),
            );
        }
        FindPaneTab::Results => {
            if let Some(status) = &document.find_status {
                ui.label(RichText::new(status).strong().size(theme::font::LABEL).color(tokens.text_primary));
                ui.add_space(theme::spacing::XS);
            }
            let hint = if document.find_query.trim().is_empty() {
                i18n::t("Type in the search box to find text. Enter goes to the next match and Shift+Enter to the previous match.")
            } else {
                i18n::t("Press Enter to find the next match or Shift+Enter for the previous match.")
            };
            ui.label(RichText::new(hint).color(tokens.text_secondary));
            ui.add_space(theme::spacing::SM);
            ui.horizontal(|ui| {
                if button(ui, i18n::t("Previous"), Variant::GHOST) {
                    *action = Some(FindAction::Previous);
                }
                if button(ui, i18n::t("Next"), Variant::GHOST) {
                    *action = Some(FindAction::Next);
                }
            });
        }
    }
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
    let overlay_at_entry = document_modal_open(document);
    let mut leave = false;
    let mut new_page: Option<BackstagePage> = None;
    let mut focus: Option<WindowId> = None;
    let mut action: Option<DocAction> = None;
    let action_path: Option<PathBuf> = None;
    let mut template_selected: &'static str = "blank";
    let mut open_template: Option<&'static str> = None;

    egui::Panel::top(("pho-docs-backstage-top", &document.session_id))
        .exact_size(theme::size::TOP_BAR)
        .show_separator_line(true)
        .frame(egui::Frame::new().fill(tokens.titlebar).inner_margin(egui::Margin::symmetric(theme::spacing::SM as i8, 0)))
        .show(ui, |ui| {
            let title_rect = ui.max_rect();
            ui.style_mut().interaction.selectable_labels = false;
            let title_action = office::titlebar_action(ui, title_rect, "doc-backstage");
            let captions = office::app_captions(ui.ctx());
            let (left_inset, right_inset) = office::titlebar_insets(ui.ctx());
            let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
            ui.horizontal_centered(|ui| {
                if let Some((caps, plan)) = &captions
                    && !plan.left().is_empty()
                {
                    office::caption_buttons_for(ui, caps, plan, office::CaptionSide::Left, Some(document.viewport_id), maximized);
                }
                if left_inset > 0.0 {
                    ui.add_space(left_inset);
                }
                let _ = Icon::new(icons::spec(UiIcon::AppMark)).show(ui);
                ui.separator();
                ui.label(RichText::new(i18n::t("File")).strong().size(theme::font::TITLE).color(tokens.text_primary));
                ui.add(egui::Label::new(RichText::new(&document.name).size(theme::font::LABEL).color(tokens.text_secondary)).truncate());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if right_inset > 0.0 {
                        ui.add_space(right_inset);
                    }
                    if let Some((caps, plan)) = &captions
                        && !plan.right().is_empty()
                    {
                        office::caption_buttons_for(ui, caps, plan, office::CaptionSide::Right, Some(document.viewport_id), maximized);
                    }
                    office::account_placeholder(ui, tokens, "PHO", i18n::t("Local profile placeholder (no account or cloud)"));
                });
            });
            office::apply_titlebar_action(ui.ctx(), Some(document.viewport_id), title_action, maximized);
            if tokens.ribbon_accent.a() > 0 {
                let rect = ui.max_rect();
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 3.0), rect.right_bottom()),
                    0.0,
                    tokens.ribbon_accent,
                );
            }
        });
    // File Back remains the same local editor return action. Escape is
    // scoped to Backstage; open modals own their own Escape.
    if !document_modal_open(document) {
        let raw_escape = ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let retained_escape = pho_ui::runtime::keys::escape_mods(ui.ctx()).is_some_and(|mods| mods.is_none())
            && pho_ui::runtime::keys::with_window_intents(ui.ctx(), false, |intents| intents.take(pho_ui::runtime::keys::Intent::Cancel));
        leave = raw_escape || retained_escape;
    }
    let rail_page_id = egui::Id::unique(("backstage-rail-active-page", &document.session_id));
    let page_changed = ui.ctx().data_mut(|d| {
        let changed = d.get_temp::<BackstagePage>(rail_page_id) != Some(page);
        d.insert_temp(rail_page_id, page);
        changed
    });
    egui::Panel::left(("pho-docs-backstage-nav", &document.session_id))
        .exact_size(theme::size::BACKSTAGE_NAV)
        .resizable(false)
        .show_separator_line(true)
        .frame(egui::Frame::new().fill(tokens.chrome))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            if office::rail_item(ui, tokens, i18n::t("Back"), UiIcon::Back, false, true, i18n::t("Back")).clicked() {
                leave = true;
            }
            ui.add_space(6.0);
            let state = CommandState::for_document(document);
            // Back and footer stay reachable at compact heights. Only the
            // destination list scrolls when the full 40-point rows don't fit.
            let footer_space = 2.0 * theme::size::BACKSTAGE_ROW + 16.0 + 8.0;
            let main_height = (ui.available_height() - footer_space).max(1.0);
            // A persistent narrow thumb makes omitted destinations discoverable
            // without painting a fade that can look like a disabled command.
            let mut scroll = egui::style::ScrollStyle::solid();
            scroll.bar_inner_margin = 2.0;
            scroll.bar_outer_margin = 2.0;
            scroll.foreground_color = true;
            scroll.fade.strength = 0.0;
            ui.spacing_mut().scroll = scroll;
            egui::ScrollArea::vertical()
                .id_salt(("pho-docs-backstage-rail-scroll", &document.session_id))
                .max_height(main_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for entry in BackstagePage::ALL.into_iter().filter(|entry| *entry != BackstagePage::Options) {
                        if entry == BackstagePage::Info {
                            office::backstage_rail_separator(ui, tokens, 16.0);
                        }
                        let availability = backstage_availability(entry, state);
                        let enabled = matches!(availability, Availability::Enabled);
                        let tooltip = match availability {
                            Availability::Disabled(reason) => reason.to_owned(),
                            Availability::Enabled => entry.label().to_owned(),
                        };
                        let response =
                            office::rail_item(ui, tokens, entry.label(), icons::for_backstage(entry), entry == page, enabled, tooltip.as_str());
                        if page_changed
                            && entry == page
                            && (response.rect.top() < ui.clip_rect().top() + 2.0 || response.rect.bottom() > ui.clip_rect().bottom() - 2.0)
                        {
                            response.scroll_to_me_animation(Some(Align::Center), egui::style::ScrollAnimation::none());
                        }
                        if response.clicked() && enabled {
                            new_page = Some(entry);
                        }
                    }
                    // Keep the last outline clear of the scroll area's clip margin.
                    ui.add_space(4.0);
                });
            office::backstage_rail_separator(ui, tokens, 16.0);
            let _ = office::rail_item(
                ui,
                tokens,
                i18n::t("Account"),
                UiIcon::Account,
                false,
                false,
                i18n::t("Local profile placeholder (no account or cloud)"),
            );
            if office::rail_item(ui, tokens, i18n::t("Options"), UiIcon::Options, false, true, i18n::t("Options")).clicked() {
                new_page = Some(BackstagePage::Options);
            }
            ui.add_space(8.0);
        });
    if overlay_at_entry {
        // A live modal owns File navigation too; stale rail AT cannot leave
        // the pending error before it can actually be dismissed.
        leave = false;
        new_page = None;
    }
    if leave {
        ui.ctx().data_mut(|d| d.remove::<BackstagePage>(rail_page_id));
        document.leave_backstage();
        return None;
    }
    if let Some(next) = new_page {
        if next == BackstagePage::Options {
            ui.ctx().data_mut(|d| d.remove::<BackstagePage>(rail_page_id));
        }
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
    let (pinned_paths, recent_paths) = if matches!(page, BackstagePage::Home | BackstagePage::Open | BackstagePage::Recent) {
        document.file_root.as_deref().map(|root| (state::load_pinned(root), state::load_recent(root))).unwrap_or_default()
    } else {
        (Vec::new(), Vec::new())
    };
    let samples = local_samples();
    let snapshot_root = document.version_root().to_path_buf();
    let snapshot_doc = document.destination_path().to_path_buf();
    let snapshots = if page == BackstagePage::Info { versions::list_snapshots(&snapshot_root, &snapshot_doc) } else { Vec::new() };

    egui::CentralPanel::default().frame(egui::Frame::new().fill(tokens.frame)).show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt(("pho-docs-backstage-scroll", &document.session_id)).auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin::symmetric((theme::spacing::XL + theme::spacing::SM) as i8, 0)).show(ui, |ui| {
        ui.add_space(theme::spacing::XL);
        let heading = if page == BackstagePage::Home { i18n::t("New") } else { page.label() };
        page_heading(ui, tokens, heading);
        ui.add_space(theme::spacing::SM);
        match page {
            BackstagePage::Home => {
                render_local_template_cards(ui, tokens, &mut template_selected, &mut open_template);
                ui.add_space(theme::spacing::MD);
                render_backstage_chips(ui, tokens, &mut document.backstage_search, &mut document.backstage_favorites);
                ui.add_space(theme::spacing::SM);
                let paths = if document.backstage_favorites { &pinned_paths } else { &recent_paths };
                if let Some(path) = render_recent_table(ui, tokens, paths, &document.backstage_search, None) {
                    action = Some(DocAction::OpenPath(path));
                }
            }
            BackstagePage::New => {
                ui.label(
                    RichText::new(i18n::t(
                        "Create a blank local document; Save As chooses where it is written. Online templates require network access and are not used.",
                    ))
                    .color(tokens.text_secondary),
                );
                ui.add_space(theme::spacing::SM);
                render_local_template_cards(ui, tokens, &mut template_selected, &mut open_template);
                ui.add_space(theme::spacing::SM);
                ui.label(RichText::new(i18n::t("Local sample gallery (bundled sample/p0 files only)")).strong().color(tokens.text_primary));
                if samples.is_empty() {
                    ui.label(RichText::new(i18n::t("No local sample documents are available.")).color(tokens.text_secondary));
                }
                for entry in samples {
                    ui.horizontal(|ui| {
                        ui.label(&entry.name);
                        ui.label(RichText::new(entry.format).color(tokens.text_secondary));
                        if icon_text_button(ui, i18n::t("Preview"), UiIcon::Picture, Variant::GHOST) {
                            document.sample_preview = Some(entry.path.clone());
                        }
                        if icon_text_button(ui, i18n::t("Open"), UiIcon::Open, Variant::GHOST) {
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
                    if icon_text_button(ui, i18n::t("Open"), UiIcon::Open, Variant::PRIMARY) {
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
                ui.add_space(theme::spacing::MD);
                ui.separator();
                ui.add_space(theme::spacing::SM);
                render_backstage_chips(ui, tokens, &mut document.backstage_search, &mut document.backstage_favorites);
                ui.add_space(theme::spacing::SM);
                let paths = if document.backstage_favorites { &pinned_paths } else { &recent_paths };
                if let Some(path) = render_recent_table(ui, tokens, paths, &document.backstage_search, None) {
                    action = Some(DocAction::OpenPath(path));
                }
            }
            BackstagePage::Recent => {
                if !menu.entries().is_empty() {
                    ui.label(RichText::new(i18n::t("Open documents")).strong().color(tokens.text_primary));
                    for entry in menu.entries() {
                        let label = if entry.dirty { format!("{} *", entry.title) } else { entry.title.clone() };
                        let variant = if entry.active { Variant::PRIMARY } else { Variant::GHOST };
                        if button(ui, &label, variant) {
                            focus = Some(entry.id);
                        }
                    }
                    ui.add_space(theme::spacing::SM);
                }
                render_backstage_chips(ui, tokens, &mut document.backstage_search, &mut document.backstage_favorites);
                ui.add_space(theme::spacing::SM);
                let paths = if document.backstage_favorites { &pinned_paths } else { &recent_paths };
                if let Some(path) = render_recent_table(ui, tokens, paths, &document.backstage_search, None) {
                    action = Some(DocAction::OpenPath(path));
                }
            }
            BackstagePage::Info => {
                render_backstage_info(document, ui, tokens, &options_prefs, &snapshots, &mut action);
            }
            BackstagePage::Save => {
                if document.is_untitled() {
                    ui.label(
                        RichText::new(i18n::t("A new blank document needs a Save As destination before it can be saved."))
                            .color(tokens.text_secondary),
                    );
                    ui.add_space(theme::spacing::MD);
                    if icon_text_button(ui, i18n::t("Save As"), UiIcon::SaveAs, Variant::PRIMARY) {
                        document.open_backstage(BackstagePage::SaveAs);
                    }
                } else {
                    ui.label(RichText::new(i18n::t("Save changes to the original file.")).color(tokens.text_secondary));
                    ui.add_space(theme::spacing::MD);
                    if icon_text_button(ui, i18n::t("Save"), UiIcon::Save, Variant::PRIMARY) {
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
                if icon_text_button(ui, i18n::t("Generate PDF preview"), UiIcon::PrintPreview, Variant::PRIMARY) {
                    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_nanos());
                    let preview = document.state_area_root().join(format!("print-preview-{}-{nanos}.pdf", document.session_id));
                    if let Err(error) = document.generate_print_preview(&preview) {
                        document.handle_error(error);
                    }
                }
                if icon_text_button(ui, i18n::t("Export PDF…"), UiIcon::ExportPdf, Variant::GHOST) {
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
                    true,
                );
            }
        }
        });
        });
    });

    if let Some(template) = open_template {
        action = Some(if template == "blank" { DocAction::NewBlank } else { DocAction::NewTemplate(template) });
    }
    if let Some(path) = action_path {
        action = Some(DocAction::OpenPath(path));
    }
    document.options_page = options_page;
    if page == BackstagePage::Options && options_status != document.status {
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

fn change_option_preferences(
    prefs: &Arc<Mutex<UiPreferences>>,
    file_root: Option<&Path>,
    status: &mut Option<String>,
    commit: bool,
    change: impl FnOnce(&mut UiPreferences),
) -> Option<UiPreferences> {
    if commit {
        return update_preferences(prefs, file_root, status, change);
    }
    let mut guard = prefs.lock().unwrap_or_else(|poison| poison.into_inner());
    let mut next = guard.clone();
    change(&mut next);
    if next == *guard {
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

fn theme_choice_label(choice: theme::ThemeChoice) -> &'static str {
    match choice {
        theme::ThemeChoice::System => i18n::t("Use system setting"),
        theme::ThemeChoice::White => i18n::t("White"),
        theme::ThemeChoice::DarkGray => i18n::t("Dark Gray"),
        theme::ThemeChoice::Black => i18n::t("Black"),
        theme::ThemeChoice::Colorful => i18n::t("Colorful"),
    }
}

fn render_theme_controls(
    ui: &mut Ui,
    prefs: &Arc<Mutex<UiPreferences>>,
    file_root: Option<&Path>,
    status: &mut Option<String>,
    ctx: &egui::Context,
    commit: bool,
) {
    let tokens = theme::tokens(ui);
    let current = prefs.lock().unwrap_or_else(|poison| poison.into_inner()).clone();
    let not_configurable = i18n::t("This option is not configurable in this local-first prototype.");
    let background_reason = i18n::t("Office background images require network/cloud assets and are out of scope; No Background is used.");
    let privacy_reason = i18n::t("No account or cloud privacy settings are used; all data stays local.");
    let start_reason = i18n::t("The local Start window always opens; this is not configurable in this prototype.");
    ui.horizontal_wrapped(|ui| {
        let _ = Icon::new(icons::spec(UiIcon::Options)).show(ui);
        ui.label(RichText::new(i18n::t("General options for working with PHO Docs.")).color(tokens.text_primary));
    });
    ui.add_space(theme::spacing::MD);
    office::section_heading(ui, tokens, i18n::t("User Interface options"));
    ui.separator();
    ui.add_space(theme::spacing::XS);
    for (label, checked) in [
        (i18n::t("Show Mini Toolbar on selection"), true),
        (i18n::t("Enable Live Preview"), true),
        (i18n::t("Update document content while dragging"), true),
        (i18n::t("Collapse the ribbon automatically"), false),
        (i18n::t("Collapse the Search box by default"), false),
        (i18n::t("Enable modern comments"), false),
    ] {
        office::disabled_checkbox(ui, checked, label, not_configurable);
    }
    ui.horizontal_wrapped(|ui| {
        ui.add_sized([100.0, 20.0], egui::Label::new(RichText::new(i18n::t("ScreenTip style:")).color(tokens.text_primary)));
        let shown = ui.add_enabled_ui(false, |ui| {
            egui::ComboBox::from_id_salt("pho-docs-options-screentip")
                .width(ui.available_width().clamp(120.0, 230.0))
                .selected_text(i18n::t("Show feature descriptions in ScreenTips"))
                .show_ui(ui, |_ui| {});
        });
        let _ = office::disabled_tip(shown.response, not_configurable);
    });
    ui.add_space(theme::spacing::MD);
    office::section_heading(ui, tokens, i18n::t("When using multiple displays"));
    ui.separator();
    ui.add_space(theme::spacing::XS);
    let multi_reason = i18n::t("Multiple-display optimization is not configurable in this local prototype; windows use the system scale.");
    office::disabled_checkbox(ui, true, i18n::t("Optimize for best appearance"), multi_reason);
    office::disabled_checkbox(ui, false, i18n::t("Optimize for compatibility (application restart required)"), multi_reason);
    ui.add_space(theme::spacing::MD);
    office::section_heading(ui, tokens, i18n::t("Personalize your copy of PHO Docs"));
    ui.separator();
    ui.add_space(theme::spacing::XS);
    let mut user_name = i18n::t("PHO Docs").to_owned();
    let shown = ui.add_enabled_ui(false, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.add_sized([100.0, 20.0], egui::Label::new(RichText::new(i18n::t("User name:")).color(tokens.text_primary)));
            ui.add(egui::TextEdit::singleline(&mut user_name).desired_width(170.0));
        });
    });
    let _ = office::disabled_tip(shown.response, not_configurable);
    let mut initials = i18n::t("PD").to_owned();
    let shown = ui.add_enabled_ui(false, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.add_sized([100.0, 20.0], egui::Label::new(RichText::new(i18n::t("Initials:")).color(tokens.text_primary)));
            ui.add(egui::TextEdit::singleline(&mut initials).desired_width(70.0));
        });
    });
    let _ = office::disabled_tip(shown.response, not_configurable);
    office::disabled_checkbox(ui, true, i18n::t("Always use these values regardless of sign in to Office."), not_configurable);
    ui.horizontal_wrapped(|ui| {
        ui.add_sized([110.0, 20.0], egui::Label::new(RichText::new(i18n::t("Office Background:")).color(tokens.text_primary)));
        let shown = ui.add_enabled_ui(false, |ui| {
            egui::ComboBox::from_id_salt("pho-docs-options-background").width(170.0).selected_text(i18n::t("No Background")).show_ui(ui, |_ui| {});
        });
        let _ = office::disabled_tip(shown.response, background_reason);
    });
    let current_choice = theme::ThemeChoice::from_preference(current.theme.as_deref());
    let mut selected_theme: Option<Option<&'static str>> = None;
    let never = current.never_change_page_color;
    let mut selected_never = never;
    ui.horizontal_wrapped(|ui| {
        ui.add_sized([110.0, 20.0], egui::Label::new(RichText::new(i18n::t("Office Theme:")).color(tokens.text_primary)));
        egui::ComboBox::from_id_salt("pho-docs-options-theme").width(170.0).selected_text(theme_choice_label(current_choice)).show_ui(ui, |ui| {
            for (label, value) in [
                (i18n::t("Use system setting"), None),
                (i18n::t("White"), Some("white")),
                (i18n::t("Dark Gray"), Some("dark-gray")),
                (i18n::t("Black"), Some("black")),
                (i18n::t("Colorful"), Some("colorful")),
            ] {
                if ui.selectable_label(current.theme.as_deref() == value, label).clicked() {
                    selected_theme = Some(value);
                }
            }
        });
        ui.add_space(theme::spacing::MD);
        let shown = pho_ui::choice::Checkbox::new(Bind::given(never))
            .label(i18n::t("Never change the document page color"))
            .id_salt("pho-docs-never-change-page-color")
            .show(ui);
        selected_never = shown.value().copied().unwrap_or(never);
    });
    if let Some(value) = selected_theme
        && let Some(updated) = change_option_preferences(prefs, file_root, status, commit, |next_prefs| {
            next_prefs.theme = value.map(str::to_owned);
        })
        && commit
    {
        theme::apply_preference(ctx, updated.theme.as_deref(), updated.never_change_page_color);
    }
    if selected_never != never
        && let Some(updated) = change_option_preferences(prefs, file_root, status, commit, |next_prefs| {
            next_prefs.never_change_page_color = selected_never;
        })
        && commit
    {
        theme::apply_preference(ctx, updated.theme.as_deref(), updated.never_change_page_color);
    }
    let theme_note = if commit {
        i18n::t("The Office theme is saved locally and applied immediately; Use system setting follows the desktop light/dark mode (White or Black).")
    } else {
        i18n::t(
            "The Office theme is saved locally and applied when Options is accepted; Use system setting follows the desktop light/dark mode (White or Black).",
        )
    };
    ui.label(RichText::new(theme_note).size(theme::font::CAPTION).color(tokens.text_secondary));
    ui.label(
        RichText::new(i18n::t(
            "White paper is kept by default in Dark Gray and Black; unchecking this option recolors document pages to match the theme. It has no effect on White or Colorful.",
        ))
        .size(theme::font::CAPTION)
        .color(tokens.text_secondary),
    );
    ui.add_space(theme::spacing::MD);
    office::section_heading(ui, tokens, i18n::t("Privacy Settings"));
    ui.separator();
    ui.add_space(theme::spacing::XS);
    let shown = ui.add_enabled_ui(false, |ui| Button::new(i18n::t("Privacy Settings...")).variant(Variant::GHOST).size(ControlSize::Sm).show(ui));
    let _ = office::disabled_tip(shown.response, privacy_reason);
    ui.add_space(theme::spacing::MD);
    office::section_heading(ui, tokens, i18n::t("Start up options"));
    ui.separator();
    ui.add_space(theme::spacing::XS);
    office::disabled_checkbox(ui, true, i18n::t("Show the Start screen when this application starts"), start_reason);
}

/// The Info properties panel reflects only state reported by the local core.
fn backstage_info_statistics(document: &DocumentWindow) -> [(&'static str, String); 6] {
    let display = |number: Option<u32>| number.map_or_else(|| i18n::t("not reported").to_owned(), |n| n.to_string());
    [
        ("Canvas size", format!("{} × {} px", document.document_width_px, document.document_height_px)),
        ("Total pages", display(None)),
        ("Current page", display(document.page_number)),
        ("Words", display(document.word_count)),
        ("Characters", display(document.char_count)),
        ("Document core", i18n::t(if document.core_crashed { "stopped" } else { "running" }).to_owned()),
    ]
}

fn render_backstage_info_properties(document: &DocumentWindow, ui: &mut Ui, tokens: theme::Tokens) {
    ui.heading(i18n::t("Properties"));
    ui.add_space(theme::spacing::XS);
    egui::Grid::new("info-property-rows").num_columns(2).min_col_width(112.0).min_row_height(16.0).spacing(egui::vec2(16.0, 5.0)).show(ui, |ui| {
        for (label, value) in backstage_info_statistics(document) {
            ui.label(RichText::new(i18n::t(label)).color(tokens.text_secondary));
            ui.label(RichText::new(value).color(tokens.text_primary));
            ui.end_row();
        }
    });
    ui.add_space(theme::spacing::MD);
    ui.separator();
    ui.add_space(theme::spacing::XS);
    let blocker = i18n::t("Document properties are unavailable: pinned LibreOfficeKit exposes no ODT metadata read/write API.");
    ui.add(egui::Label::new(RichText::new(blocker).color(tokens.text_secondary)).wrap());
    let disabled = ui.add_enabled_ui(false, |ui| {
        egui::Grid::new("info-metadata-rows").num_columns(2).min_col_width(112.0).min_row_height(16.0).spacing(egui::vec2(16.0, 5.0)).show(
            ui,
            |ui| {
                for field in ["Title", "Author", "Subject", "Tags"] {
                    ui.label(i18n::t(field));
                    ui.label("—");
                    ui.end_row();
                }
            },
        );
    });
    let _ = office::disabled_tip(disabled.response, blocker);
}

fn render_backstage_info(
    document: &mut DocumentWindow,
    ui: &mut Ui,
    tokens: theme::Tokens,
    prefs: &Arc<Mutex<UiPreferences>>,
    snapshots: &[versions::SnapshotInfo],
    action: &mut Option<DocAction>,
) {
    ui.add(egui::Label::new(RichText::new(&document.name).strong().size(theme::font::TITLE).color(tokens.accent_text)).wrap());
    ui.add(egui::Label::new(RichText::new(document.destination_display()).color(tokens.text_secondary)).wrap());
    ui.add_space(theme::spacing::MD);
    let available = ui.available_width();
    let mut actions = |document: &mut DocumentWindow, ui: &mut Ui| {
        ui.heading(i18n::t("Manage Document"));
        ui.label(RichText::new(if document.is_dirty() { i18n::t("Modified") } else { i18n::t("Saved") }).color(tokens.text_primary));
        if let Some(status) = &document.status {
            ui.add(egui::Label::new(RichText::new(status).color(tokens.text_secondary)).wrap());
        }
        ui.add_space(theme::spacing::SM);
        ui.separator();
        ui.add_space(theme::spacing::SM);
        render_backstage_info_history(document, ui, tokens, snapshots, action);
    };
    // Word's wide layout keeps actions and properties distinct. A compact
    // File pane stacks the same information instead of clipping the action.
    if available >= 700.0 {
        let gap = theme::spacing::XL;
        let left = ((available - gap) * 0.58).clamp(390.0, 620.0);
        let right = ((available - gap) - left).clamp(270.0, 460.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(egui::vec2(left, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(left);
                actions(document, ui);
                ui.add_space(theme::spacing::SM);
                ui.separator();
                render_office_theme_summary(ui, tokens, prefs);
            });
            ui.allocate_ui_with_layout(egui::vec2(right, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(right);
                render_backstage_info_properties(document, ui, tokens);
            });
        });
    } else {
        actions(document, ui);
        ui.add_space(theme::spacing::MD);
        ui.separator();
        ui.add_space(theme::spacing::SM);
        render_backstage_info_properties(document, ui, tokens);
        ui.add_space(theme::spacing::SM);
        ui.separator();
        render_office_theme_summary(ui, tokens, prefs);
    }
}

fn render_backstage_info_history(
    document: &mut DocumentWindow,
    ui: &mut Ui,
    tokens: theme::Tokens,
    snapshots: &[versions::SnapshotInfo],
    action: &mut Option<DocAction>,
) {
    let snapshot_root = document.version_root().to_path_buf();
    let snapshot_doc = document.destination_path().to_path_buf();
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
        let _ = office::disabled_tip(disabled.response, note);
    } else if document.can_create_snapshot() && button(ui, i18n::t("Create snapshot of saved file"), Variant::PRIMARY) {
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
        for snapshot in snapshots {
            ui.separator();
            ui.add(egui::Label::new(&snapshot.file_name).wrap());
            ui.horizontal_wrapped(|ui| {
                let bytes = snapshot.bytes.to_string();
                ui.label(RichText::new(i18n::tf("{size} bytes", &[("size", &bytes)])).color(tokens.text_secondary));
                if button(ui, i18n::t("Restore as copy"), Variant::GHOST) {
                    match versions::restore_copy(&snapshot_root, &snapshot_doc, &snapshot.file_name) {
                        Ok(path) => *action = Some(DocAction::OpenPath(path)),
                        Err(error) => {
                            document.dialog = Some(Notice { title: i18n::t("Restore from snapshot failed").to_owned(), body: error });
                        }
                    }
                }
            });
        }
    }
}

fn render_office_theme_summary(ui: &mut Ui, tokens: theme::Tokens, prefs: &Arc<Mutex<UiPreferences>>) {
    let current = prefs.lock().unwrap_or_else(|poison| poison.into_inner()).clone();
    let choice = theme::ThemeChoice::from_preference(current.theme.as_deref());
    ui.add_space(theme::spacing::MD);
    ui.heading(i18n::t("Office Theme"));
    ui.label(i18n::tf("Current Office theme: {theme}", &[("theme", theme_choice_label(choice))]));
    ui.label(
        RichText::new(i18n::t("Local profile placeholder (no account or cloud); change the theme and page color in Options > General."))
            .color(tokens.text_secondary),
    );
}

fn ribbon_display_label(mode: RibbonDisplay) -> &'static str {
    match mode {
        RibbonDisplay::Always => i18n::t("Always show ribbon"),
        RibbonDisplay::TabsOnly => i18n::t("Show tabs only"),
        RibbonDisplay::AutoHide => i18n::t("Auto-hide ribbon"),
    }
}

fn ribbon_display_menu(ui: &mut Ui, tokens: theme::Tokens, current: RibbonDisplay) -> Option<RibbonDisplay> {
    let mut chosen = None;
    let (response, _) =
        egui::containers::menu::MenuButton::from_button(egui::Button::new("").min_size(egui::vec2(20.0, 20.0)).frame(false)).ui(ui, |ui| {
            ui.label(RichText::new(i18n::t("Ribbon Display Options")).strong().size(theme::font::CAPTION).color(tokens.text_secondary));
            for mode in RibbonDisplay::ALL {
                if ui.selectable_label(mode == current, ribbon_display_label(mode)).clicked() {
                    chosen = Some(mode);
                    ui.close();
                }
            }
        });
    let mut icon_ui = ui.new_child(egui::UiBuilder::new().max_rect(response.rect));
    icon_ui.set_clip_rect(response.rect.intersect(ui.clip_rect()));
    let _ = Icon::new(icons::spec(UiIcon::ChevronDown)).show(&mut icon_ui);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, i18n::t("Ribbon Display Options")));
    response.on_hover_text(i18n::t("Ribbon Display Options"));
    chosen
}

fn ribbon_visible(display: RibbonDisplay, collapsed: bool, pointer_over_top: bool, reveal: bool) -> bool {
    match display {
        RibbonDisplay::Always => !collapsed,
        RibbonDisplay::TabsOnly => !collapsed && reveal,
        RibbonDisplay::AutoHide => !collapsed && (pointer_over_top || reveal),
    }
}

#[allow(clippy::too_many_arguments)]
fn render_options_page(
    ui: &mut Ui,
    page: &mut OptionsPage,
    prefs: &Arc<Mutex<UiPreferences>>,
    file_root: Option<&Path>,
    status: &mut Option<String>,
    ctx: &egui::Context,
    on_ruler: &mut dyn FnMut(bool),
    commit: bool,
) {
    let tokens = theme::tokens(ui);
    for row in OptionsPage::ALL.chunks(5) {
        ui.horizontal_wrapped(|ui| {
            for entry in row {
                let entry = *entry;
                let enabled = entry.disabled_reason().is_none();
                let tooltip = entry.disabled_reason().unwrap_or_else(|| entry.label());
                if nav_button(ui, tokens, entry.label(), options_icon(entry), entry == *page, enabled, tooltip) {
                    *page = entry;
                }
            }
        });
    }
    ui.add_space(theme::spacing::SM);
    ui.separator();
    ui.add_space(theme::spacing::SM);
    if let Some(message) = status.as_deref() {
        ui.label(RichText::new(message).color(tokens.text_secondary));
    }
    if let Some(reason) = page.disabled_reason() {
        ui.label(RichText::new(reason).color(tokens.text_secondary));
        return;
    }
    render_options_content(*page, ui, prefs, file_root, status, ctx, on_ruler, commit);
}

#[allow(clippy::too_many_arguments)]
fn render_options_content(
    page: OptionsPage,
    ui: &mut Ui,
    prefs: &Arc<Mutex<UiPreferences>>,
    file_root: Option<&Path>,
    status: &mut Option<String>,
    ctx: &egui::Context,
    on_ruler: &mut dyn FnMut(bool),
    commit: bool,
) {
    let tokens = theme::tokens(ui);
    let current = prefs.lock().unwrap_or_else(|poison| poison.into_inner()).clone();
    match page {
        OptionsPage::General => {
            render_theme_controls(ui, prefs, file_root, status, ctx, commit);
            ui.add_space(theme::spacing::MD);
            ui.separator();
            ui.add_space(theme::spacing::SM);
            ui.label(RichText::new(i18n::t("Local-first prototype: document processing runs through the bundled LibreOfficeKit core; no network access, accounts or automatic macros.")).color(tokens.text_secondary));
            ui.label(RichText::new(i18n::t("On Unix, preferences and lists are stored only under the per-user state directory with private permissions (0700 directory, 0600 files, bounded size); other platforms use the per-user state directory ACLs until platform hardening.")).color(tokens.text_secondary));
        }
        OptionsPage::Display => {
            let choice = theme::ThemeChoice::from_preference(current.theme.as_deref());
            ui.label(RichText::new(i18n::t("Display")).strong().color(tokens.text_primary));
            ui.label(
                RichText::new(i18n::tf("Office theme: {theme} (configure in Options > General).", &[("theme", theme_choice_label(choice))]))
                    .color(tokens.text_secondary),
            );
            ui.add_space(theme::spacing::SM);
            let ruler_default = current.ruler_default;
            let shown = pho_ui::choice::Checkbox::new(Bind::given(ruler_default))
                .label(i18n::t("Show ruler by default"))
                .id_salt("pho-docs-ruler-default")
                .show(ui);
            let next = shown.value().copied().unwrap_or(ruler_default);
            if next != ruler_default
                && change_option_preferences(prefs, file_root, status, commit, |prefs| prefs.ruler_default = next).is_some()
                && commit
            {
                on_ruler(next);
            }
            ui.label(
                RichText::new(i18n::t("Zoom presets (Page Width, Fit Page, 100%) are in the status menu and View tab.")).color(tokens.text_secondary),
            );
            ui.add_space(theme::spacing::SM);
            let display_reason = i18n::t("Page background, field shading and print-layout display switches are not configurable in this prototype.");
            for (label, checked) in [
                (i18n::t("Show white space between pages in Print Layout"), true),
                (i18n::t("Show highlighter marks"), true),
                (i18n::t("Show document tooltips on hover"), true),
            ] {
                office::disabled_checkbox(ui, checked, label, display_reason);
            }
        }
        OptionsPage::Save => {
            let autosave = current.autosave;
            let shown = pho_ui::choice::Checkbox::new(Bind::given(autosave))
                .label(i18n::t("Enable local recovery autosave"))
                .id_salt("pho-docs-options-autosave")
                .show(ui);
            let next = shown.value().copied().unwrap_or(autosave);
            if next != autosave {
                let _ = change_option_preferences(prefs, file_root, status, commit, |next_prefs| next_prefs.autosave = next);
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
                    if button(ui, label, variant)
                        && change_option_preferences(prefs, file_root, status, commit, |next| next.language = value.map(str::to_owned)).is_some()
                        && commit
                    {
                        apply_language_preference(value, ctx);
                    }
                }
            });
            let language_note = if commit {
                i18n::t("The language choice is saved locally and applied immediately.")
            } else {
                i18n::t("The language choice is saved locally and applied when Options is accepted.")
            };
            ui.label(RichText::new(language_note).color(tokens.text_secondary));
            ui.add_space(theme::spacing::SM);
            office::disabled_checkbox(
                ui,
                false,
                i18n::t("Office authoring languages and proofing"),
                i18n::t("Local proofing languages require an offline dictionary backend; no network proofing is used."),
            );
        }
        OptionsPage::Keyboard => {
            let tokens = theme::tokens(ui);
            ui.label(RichText::new(i18n::t("Quick Access Toolbar")).strong().color(tokens.text_primary));
            for command in &current.qat {
                ui.horizontal(|ui| {
                    let label = i18n::t(command_spec(*command).label);
                    ui.label(label);
                    if button(ui, i18n::t("Remove"), Variant::GHOST) {
                        let _ = change_option_preferences(prefs, file_root, status, commit, |next| {
                            next.remove_qat(*command);
                        });
                    }
                });
            }
            if button(ui, i18n::t("Reset Quick Access Toolbar"), Variant::GHOST) {
                let _ = change_option_preferences(prefs, file_root, status, commit, |next| next.qat = UiPreferences::default().qat);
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
                        let _ = change_option_preferences(prefs, file_root, status, commit, |next| {
                            next.add_qat(spec.id);
                        });
                    }
                }
            });
            let qat_note = if commit {
                i18n::t("Quick Access Toolbar changes apply to open document windows and are saved locally.")
            } else {
                i18n::t("Quick Access Toolbar changes apply when Options is accepted.")
            };
            ui.label(RichText::new(qat_note).color(tokens.text_secondary));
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
            let _ = office::disabled_tip(disabled.response, reason);
        }
        OptionsPage::CustomizeRibbon => {
            ui.label(RichText::new(i18n::t("Visible ribbon tabs")).strong().color(tokens.text_primary));
            for tab in RibbonTab::ALL.into_iter().filter(|tab| *tab != RibbonTab::Home) {
                let key = tab_name(tab);
                let label = i18n::t(tab.label());
                let visible = !current.hidden_tabs.iter().any(|hidden| hidden == key);
                let shown = pho_ui::choice::Checkbox::new(Bind::given(visible))
                    .label(i18n::tf("Show {tab} tab", &[("tab", label)]))
                    .id_salt(("pho-docs-options-tab", key))
                    .show(ui);
                let next = shown.value().copied().unwrap_or(visible);
                if next != visible {
                    let _ = change_option_preferences(prefs, file_root, status, commit, |next_prefs| next_prefs.set_tab_hidden(key, !next));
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

fn destination_field(ui: &mut Ui, tokens: theme::Tokens, value: &mut String, id: egui::Id, label_id: egui::Id, width: f32) {
    let _ = ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 26.0;
        let visuals = ui.visuals_mut();
        visuals.extreme_bg_color = tokens.raised;
        visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, tokens.border);
        visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(1);
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, tokens.accent_border);
        visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, tokens.focus_ring);
        ui.add_sized(
            [width, 26.0],
            egui::TextEdit::singleline(value)
                .id(id)
                .desired_width(width)
                .margin(egui::Margin::symmetric(6, 3))
                .hint_text(i18n::t("Absolute destination path")),
        )
        .labelled_by(label_id)
    });
}

fn render_backstage_path(document: &mut DocumentWindow, page: BackstagePage, ui: &mut Ui) {
    let tokens = theme::tokens(ui);
    let (submit_label, icon, is_save_as) = match page {
        BackstagePage::SaveAs => (i18n::t("Save"), UiIcon::SaveAs, true),
        _ => (i18n::t("Export PDF"), UiIcon::ExportPdf, false),
    };
    let expected = if is_save_as { PathPanelKind::SaveAs } else { PathPanelKind::ExportPdf };
    let needs_panel = !matches!(&document.action_panel, Some(panel) if panel.kind == expected);
    if needs_panel {
        document.prepare_backstage_page(page);
    }
    let blocked = document_modal_open(document);
    let panel = document.action_panel.take();
    if let Some(mut panel) = panel {
        let mut submit = false;
        let mut cancel = false;
        let mut choose_another = false;
        let field_id = ui.make_persistent_id(("backstage-destination-field", &document.session_id, is_save_as));
        let width = ui.available_width().min(704.0);
        ui.scope(|ui| {
            ui.set_min_width(width);
            ui.set_max_width(width);
            ui.add_enabled_ui(!blocked, |ui| {
                if panel.overwrite.is_some() {
                    office::confirmation_heading(ui,tokens,i18n::t("This file already exists. Replace it?"));
                    ui.add(egui::Label::new(RichText::new(i18n::t("Replacement is blocked if another application changes the destination before writing.")).color(tokens.text_secondary)).wrap());
                    ui.add_space(theme::spacing::MD);
                    office::confirmation_metadata(ui,tokens,i18n::t("Absolute destination path"),panel.text.trim());
                    ui.add_space(theme::spacing::MD);
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        choose_another = office::confirmation_action_button(ui,tokens,i18n::t("Choose another path"),100.0,true).clicked();
                        submit = office::dialog_action_button(ui,tokens,i18n::t("Replace file"),90.0,true,false).clicked();
                        cancel = office::dialog_action_button(ui,tokens,i18n::t("Cancel"),74.0,true,false).clicked();
                    });
                } else {
                    let help = if is_save_as {
                        i18n::t("Save this document to a local destination. The new file becomes its save location.")
                    } else {
                        i18n::t("Export a PDF copy. The original document does not change.")
                    };
                    ui.add(egui::Label::new(RichText::new(help).color(tokens.text_secondary)).wrap());
                    ui.add_space(theme::spacing::MD);
                    let label = ui.label(RichText::new(i18n::t("Absolute destination path")).strong().color(tokens.text_primary));
                    // Read actual focus and a fresh plain Enter before TextEdit
                    // can surrender focus. Never auto-confirm the later overwrite screen.
                    let enter = ui.memory(|m| m.has_focus(field_id)) && ui.input(|input| {
                        input.events.iter().any(|event|matches!(event,egui::Event::Key{key:egui::Key::Enter,pressed:true,repeat:false,modifiers,..}if modifiers.is_none()))
                    });
                    let draw_actions = |ui: &mut Ui, submit: &mut bool, cancel: &mut bool| {
                        *submit |= office::dialog_icon_action_button(ui,tokens,submit_label,icon).clicked();
                        *cancel |= office::dialog_action_button(ui,tokens,i18n::t("Cancel"),74.0,true,false).clicked();
                    };
                    if width >= 600.0 {
                        let font=egui::FontId::proportional(theme::font::LABEL);
                        let measured=|label:&str|ui.painter().layout_no_wrap(label.to_owned(),font.clone(),tokens.text_primary).size().x;
                        let actions=(measured(submit_label)+38.0).max(80.0)+(measured(i18n::t("Cancel"))+14.0).max(74.0)+24.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            destination_field(ui,tokens,&mut panel.text,field_id,label.id,width-actions);
                            draw_actions(ui,&mut submit,&mut cancel);
                        });
                    } else {
                        destination_field(ui,tokens,&mut panel.text,field_id,label.id,width);
                        ui.add_space(theme::spacing::XS);
                        ui.horizontal(|ui| {ui.spacing_mut().item_spacing.x=8.0; draw_actions(ui,&mut submit,&mut cancel);});
                    }
                    submit |= enter;
                    ui.add_space(theme::spacing::XS);
                    ui.label(RichText::new(if is_save_as {i18n::t("Supported file extensions: .odt, .docx, .rtf, .txt")}
                        else {i18n::t("PDF destination must end in .pdf")}).color(tokens.text_secondary));
                }
            });
        });
        // A live Notice or another modal must not let a background AT event
        // or a key submit a file destination. Keep the actual pending draft.
        if blocked {
            document.action_panel = Some(panel);
        } else if cancel {
            document.leave_backstage();
        } else if choose_another {
            // A refusal drops the exact overwrite token, not the editable path.
            panel.overwrite = None;
            document.action_panel = Some(panel);
        } else if submit {
            let path = PathBuf::from(panel.text.trim());
            let confirmed = panel.overwrite.take();
            let result = if is_save_as { document.save_as(&path, confirmed.as_deref()) } else { document.export_pdf(&path, confirmed.as_deref()) };
            match result {
                Ok(_) => document.leave_backstage(),
                Err(EngineError::OverwriteRequired(overwrite)) => {
                    panel.overwrite = Some(overwrite);
                    document.action_panel = Some(panel);
                }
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

fn table_dimension_step(value: &mut String, delta: i32) -> bool {
    let Ok(current) = value.trim().parse::<i32>() else {
        return false;
    };
    if !(1..=20).contains(&current) {
        return false;
    }
    let next = (current + delta).clamp(1, 20);
    if next == current {
        return false;
    }
    *value = next.to_string();
    true
}

fn table_dimension_row(
    ui: &mut Ui,
    tokens: theme::Tokens,
    label: &str,
    increment: &str,
    decrement: &str,
    id: &'static str,
    value: &mut String,
) -> bool {
    let field_id = ui.make_persistent_id(("table-dimension", id));
    let focused_before = ui.memory(|m| m.has_focus(field_id));
    // Read the actual focused field's nonrepeat Up/Down before TextEdit
    // consumes them. This changes only the local draft, never the document.
    let delta = ui.input(|input| {
        input.events.iter().find_map(|event| match event {
            egui::Event::Key { key: egui::Key::ArrowUp, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none() => Some(1),
            egui::Event::Key { key: egui::Key::ArrowDown, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none() => Some(-1),
            _ => None,
        })
    });
    ui.horizontal(|ui| {
        let label_response = ui
            .allocate_ui_with_layout(egui::vec2(114.0, 24.0), Layout::left_to_right(Align::Center), |ui| {
                ui.set_width(114.0);
                ui.label(RichText::new(label).color(tokens.text_primary))
            })
            .inner;
        ui.spacing_mut().item_spacing.x = 0.0;
        let field = ui
            .scope(|ui| {
                ui.spacing_mut().interact_size.y = 24.0;
                let visuals = ui.visuals_mut();
                visuals.extreme_bg_color = tokens.raised;
                visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, tokens.border);
                visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(1);
                visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, tokens.accent_border);
                visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, tokens.focus_ring);
                ui.add_sized([58.0, 24.0], egui::TextEdit::singleline(value).id(field_id).desired_width(58.0).margin(egui::Margin::symmetric(4, 2)))
            })
            .inner
            .labelled_by(label_response.id);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            let parsed = value.trim().parse::<u32>().ok().filter(|n| (1..=20).contains(n));
            let up = office::dialog_spin_step(ui, tokens, increment, UiIcon::ChevronUp, parsed.is_some_and(|n| n < 20));
            let down = office::dialog_spin_step(ui, tokens, decrement, UiIcon::ChevronDown, parsed.is_some_and(|n| n > 1));
            if up.clicked() {
                let _ = table_dimension_step(value, 1);
            }
            if down.clicked() {
                let _ = table_dimension_step(value, -1);
            }
        });
        let _ = field;
    });
    if focused_before && let Some(delta) = delta {
        let _ = table_dimension_step(value, delta);
    }
    focused_before
}

fn show_insert_panel(document: &mut DocumentWindow, ui: &mut Ui) {
    let Some(panel) = document.insert_panel.clone() else { return };
    let mut open = true;
    let mut submit = false;
    let mut cancel = false;
    let mut edited = panel.clone();
    if matches!(panel, InsertPanel::Table { .. }) {
        let tokens = theme::dialog_tokens();
        let _ = office::bounded_dialog_shell(ui, i18n::t("Insert Table"), &mut open, 224.0, |ui| {
            let measuring = pho_ui::runtime::measure::active(ui.ctx());
            let draw = |ui: &mut Ui, edited: &mut InsertPanel, submit: &mut bool, cancel: &mut bool| {
                let InsertPanel::Table { rows, columns } = edited else {
                    return;
                };
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                office::section_heading(ui, tokens, i18n::t("Table size"));
                ui.separator();
                let enter = ui.input(|input| {
                    input.events.iter().any(
                        |event| matches!(event,egui::Event::Key{key:egui::Key::Enter,pressed:true,repeat:false,modifiers,..}if modifiers.is_none()),
                    )
                });
                // Same real 3×2 defaults, existing bounded dimension strings;
                // Word orders columns before rows.
                let columns_focused = table_dimension_row(
                    ui,
                    tokens,
                    i18n::t("Columns (1-20)"),
                    i18n::t("Increase columns"),
                    i18n::t("Decrease columns"),
                    "columns",
                    columns,
                );
                let rows_focused =
                    table_dimension_row(ui, tokens, i18n::t("Rows (1-20)"), i18n::t("Increase rows"), i18n::t("Decrease rows"), "rows", rows);
                if enter && (columns_focused || rows_focused) {
                    *submit = true;
                }
                ui.add_space(theme::spacing::SM);
                office::section_heading(ui, tokens, i18n::t("AutoFit behavior"));
                ui.separator();
                ui.add(
                    egui::Label::new(
                        RichText::new(i18n::t("AutoFit options are unavailable; the core uses its default table layout."))
                            .color(tokens.text_secondary),
                    )
                    .wrap(),
                );
                ui.add_space(theme::spacing::SM);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if office::dialog_action_button(ui, tokens, i18n::t("Cancel"), 74.0, true, false).clicked() {
                            *cancel = true;
                        }
                        if office::dialog_action_button(ui, tokens, i18n::t("OK"), 74.0, true, true).clicked() {
                            *submit = true;
                        }
                    });
                });
            };
            if measuring {
                ui.push_id("measuring", |ui| {
                    let mut scratch = edited.clone();
                    let mut ignored_submit = false;
                    let mut ignored_cancel = false;
                    draw(ui, &mut scratch, &mut ignored_submit, &mut ignored_cancel);
                });
            } else {
                draw(ui, &mut edited, &mut submit, &mut cancel);
            }
        });
    } else {
        // Native picture picker is a separate backend milestone. Keep the
        // existing validated local path form and behavior unchanged.
        let _shown = Dialog::new(i18n::t("Insert Picture")).pad(Pad::Control).opened(Bind::bound(&mut open)).show(ui, |ui, _cx| {
            let measuring = pho_ui::runtime::measure::active(ui.ctx());
            let draw = |ui: &mut Ui, edited: &mut InsertPanel, submit: &mut bool, cancel: &mut bool| {
                let InsertPanel::Picture { path } = edited else {
                    return;
                };
                ui.label(i18n::t("Local image path (PNG/JPEG/GIF/BMP, absolute, <=10 MiB)"));
                ui.add(egui::TextEdit::singleline(path).desired_width(480.0).hint_text(i18n::t("Absolute image path")));
                ui.label(
                    RichText::new(i18n::t("The image is copied into the private session before insertion.")).color(theme::tokens(ui).text_secondary),
                );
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
    }
    if cancel || (!open && (!submit || matches!(edited, InsertPanel::Table { .. }))) {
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

// Only the three actual callback values are reported. Current page must
// never masquerade as a total; the core does not expose the other Word rows.
fn word_count_rows(document: &DocumentWindow) -> [(&'static str, Option<u32>); 6] {
    [
        ("Total pages", None),
        ("Current page", document.page_number),
        ("Words", document.word_count),
        ("Characters", document.char_count),
        ("Paragraphs", None),
        ("Lines", None),
    ]
}

fn show_word_count_dialog(document: &mut DocumentWindow, ui: &mut Ui) -> Option<DocAction> {
    if !document.word_count_dialog {
        return None;
    }
    let mut open = true;
    let mut close_clicked = false;
    let rows = word_count_rows(document);
    let tokens = theme::dialog_tokens();
    office::statistics_dialog_shell(ui, i18n::t("Word Count"), &mut open, |ui| {
        ui.spacing_mut().interact_size.y = 16.0;
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 1.0);
        ui.label(RichText::new(i18n::t("Statistics:")).size(theme::font::LABEL).strong().color(tokens.text_primary));
        ui.separator();
        ui.add_space(2.0);
        for (label, number) in rows {
            let value = number.map_or_else(|| i18n::t("not reported").to_owned(), |number| number.to_string());
            let (rect, _) = ui.allocate_exact_size(egui::vec2(244.0, 18.0), egui::Sense::hover());
            let left = egui::Rect::from_min_size(rect.min, egui::vec2(132.0, 18.0));
            let right = egui::Rect::from_min_max(egui::pos2(left.right() + 8.0, rect.top()), rect.max);
            let mut label_ui = ui.new_child(egui::UiBuilder::new().max_rect(left).layout(Layout::left_to_right(Align::Center)));
            label_ui.label(RichText::new(i18n::t(label)).size(theme::font::LABEL).color(tokens.text_primary));
            let mut value_ui = ui.new_child(egui::UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)));
            value_ui.label(RichText::new(value).size(theme::font::LABEL).color(if number.is_some() {
                tokens.text_primary
            } else {
                tokens.text_secondary
            }));
        }
        ui.add_space(theme::spacing::XS);
        let note = ui.add(
            egui::Label::new(
                RichText::new(i18n::t("Character breakdown and inclusion options are not reported."))
                    .size(theme::font::CAPTION)
                    .color(tokens.text_secondary),
            )
            .wrap(),
        );
        note.on_hover_text(i18n::t("Statistics come from local LibreOfficeKit state callbacks; no network or document upload is used."));
        ui.add_space(theme::spacing::SM);
        let (footer, _) = ui.allocate_exact_size(egui::vec2(244.0, 24.0), egui::Sense::hover());
        let button_rect = egui::Rect::from_min_max(egui::pos2(footer.right() - 84.0, footer.top()), footer.max);
        // A bounded trailing slot avoids growing a content-sized dialog to the full viewport.
        let mut footer_ui = ui.new_child(egui::UiBuilder::new().max_rect(button_rect).layout(Layout::left_to_right(Align::Center)));
        let button = Button::new(i18n::t("Close"))
            .variant(Variant::SECONDARY)
            .size(ControlSize::Sm)
            .least_width(pho_ui::contract::LeastWidth::DialogButton)
            .default_stop()
            .show(&mut footer_ui);
        if button.clicked() && !pho_ui::runtime::measure::active(ui.ctx()) && !ui.is_sizing_pass() {
            close_clicked = true;
        }
    });
    if close_clicked || !open {
        document.word_count_dialog = false;
    }
    None
}

fn show_font_dialog(document: &mut DocumentWindow, ui: &mut Ui) -> Option<DocAction> {
    if !document.font_dialog {
        return None;
    }
    let tokens = theme::dialog_tokens();
    let font_name = document.format.font_name;
    let font_size = document.format.font_size;
    let bold = document.format.bold;
    let italic = document.format.italic;
    let underline = document.format.underline;
    let strikeout = document.format.strikeout;
    let subscript = document.format.subscript;
    let superscript = document.format.superscript;
    let text_color = document.format.text_color;
    let mut open = true;
    let mut close = false;
    let mut pending: Vec<ToolbarAction> = Vec::new();
    let effect_reason = i18n::t("This text effect is not exposed by pinned LibreOfficeKit in this prototype.");
    let dismiss_id = FontModalPointerRoute::dismissal_id(document, ui.ctx());
    let view = ui.ctx().input(|input| input.viewport_rect());
    let width = (view.width() * 0.94 - 24.0).clamp(300.0, 488.0);
    // The complete Font content scrolls independently below fixed tabs;
    // its immediate-apply Close footer never scrolls out of reach.
    let body_height = (view.height() * 0.96 - 154.0).clamp(180.0, 420.0);
    let receipt = office::font_dialog_shell(ui, i18n::t("Font"), &mut open, width, dismiss_id, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let _ = office::dialog_tab(ui, tokens, i18n::t("Font"), true, true);
            let advanced = office::dialog_tab(ui, tokens, i18n::t("Advanced"), false, false);
            let _ = office::disabled_tip(
                advanced,
                i18n::t("Advanced character spacing and typography options are not exposed by pinned LibreOfficeKit."),
            );
        });
        ui.separator();
        egui::ScrollArea::vertical().id_salt("pho-docs-font-body").max_height(body_height).auto_shrink([false, true]).show(ui, |ui| {
            ui.add_space(theme::spacing::XS);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(204.0);
                    ui.label(RichText::new(i18n::t("Font:")).color(tokens.text_primary));
                    egui::Frame::new().fill(tokens.raised).stroke(egui::Stroke::new(1.0, tokens.border)).show(ui, |ui| {
                        ui.set_width(200.0);
                        egui::ScrollArea::vertical().id_salt("pho-docs-font-family-list").max_height(110.0).auto_shrink([false, false]).show(
                            ui,
                            |ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                for font in FONT_FAMILIES {
                                    if office::font_list_choice(ui, tokens, font, font_name == font).clicked() {
                                        pending.push(ToolbarAction::FontName(font));
                                    }
                                }
                            },
                        );
                    });
                });
                ui.vertical(|ui| {
                    ui.set_width(116.0);
                    ui.label(RichText::new(i18n::t("Font style:")).color(tokens.text_primary));
                    egui::Frame::new().fill(tokens.raised).stroke(egui::Stroke::new(1.0, tokens.border)).show(ui, |ui| {
                        ui.set_width(112.0);
                        ui.set_min_height(110.0);
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        for (label, want_bold, want_italic) in [
                            (i18n::t("Regular"), false, false),
                            (i18n::t("Italic"), false, true),
                            (i18n::t("Bold"), true, false),
                            (i18n::t("Bold Italic"), true, true),
                        ] {
                            let selected = bold == want_bold && italic == want_italic;
                            if office::font_list_choice(ui, tokens, label, selected).clicked() && !selected {
                                if bold != want_bold {
                                    pending.push(ToolbarAction::Bold);
                                }
                                if italic != want_italic {
                                    pending.push(ToolbarAction::Italic);
                                }
                            }
                        }
                    });
                });
                ui.vertical(|ui| {
                    ui.set_width(112.0);
                    ui.label(RichText::new(i18n::t("Size:")).color(tokens.text_primary));
                    ui.add_space(theme::spacing::XS);
                    let size_value = match font_size {
                        crate::document::FontSizeState::Points(value) => {
                            format!("{} pt", font_size_text(crate::document::FontSizeState::Points(value)))
                        }
                        crate::document::FontSizeState::Default => i18n::t("Default").to_owned(),
                        crate::document::FontSizeState::Mixed => i18n::t("Mixed").to_owned(),
                        crate::document::FontSizeState::Unavailable => "—".to_owned(),
                    };
                    let disabled_size = format!("{size_value} ({})", i18n::t("Grow/Shrink only"));
                    let size_blocked = ui.add_enabled(
                        false,
                        egui::Button::new(RichText::new(disabled_size).size(theme::font::LABEL).color(tokens.text_secondary))
                            .min_size(egui::vec2(110.0, 24.0)),
                    );
                    let _ = office::disabled_tip(
                        size_blocked,
                        i18n::t("Absolute font sizes are unavailable with pinned LibreOfficeKit; use Grow Font and Shrink Font."),
                    );
                });
            });
            ui.add_space(theme::spacing::XS);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(i18n::t("Font color:")).strong().color(tokens.text_primary));
                    egui::ComboBox::from_id_salt("pho-docs-font-color").selected_text(text_color).show_ui(ui, |ui| {
                        for (label, value) in TEXT_COLORS {
                            if ui.selectable_label(text_color == label, label).clicked() && text_color != label {
                                pending.push(ToolbarAction::FontColor(label, value));
                            }
                        }
                    });
                });
                ui.vertical(|ui| {
                    ui.label(RichText::new(i18n::t("Underline style:")).strong().color(tokens.text_primary));
                    let selected = if underline { i18n::t("Single") } else { i18n::t("None") };
                    egui::ComboBox::from_id_salt("pho-docs-font-underline").selected_text(selected).show_ui(ui, |ui| {
                        for (label, value) in [(i18n::t("None"), false), (i18n::t("Single"), true)] {
                            if ui.selectable_label(underline == value, label).clicked() && underline != value {
                                pending.push(ToolbarAction::Underline);
                            }
                        }
                    });
                });
            });
            ui.add_space(theme::spacing::XS);
            ui.separator();
            ui.add_space(theme::spacing::XS);
            ui.label(RichText::new(i18n::t("Effects")).strong().color(tokens.text_primary));
            let effect_box = |ui: &mut Ui, label: &'static str, checked: bool, enabled: bool, id_salt: &'static str| -> bool {
                let shown = ui.add_enabled_ui(enabled, |ui| {
                    pho_ui::choice::Checkbox::new(Bind::given(checked)).label(i18n::t(label)).id_salt(id_salt).size(ControlSize::Sm).show(ui)
                });
                if !enabled {
                    let _ = office::disabled_tip(shown.response, effect_reason);
                }
                let next = shown.inner.value().copied().unwrap_or(checked);
                enabled && next != checked
            };
            egui::Grid::new("pho-docs-font-effects").num_columns(3).spacing([8.0, 2.0]).show(ui, |ui| {
                if effect_box(ui, "Strikethrough", strikeout, true, "pho-docs-font-strike") {
                    pending.push(ToolbarAction::Strikeout);
                }
                let _ = effect_box(ui, "Shadow", false, false, "pho-docs-font-shadow");
                let _ = effect_box(ui, "Small caps", false, false, "pho-docs-font-smallcaps");
                ui.end_row();
                let _ = effect_box(ui, "Double strikethrough", false, false, "pho-docs-font-double-strike");
                let _ = effect_box(ui, "Outline", false, false, "pho-docs-font-outline");
                let _ = effect_box(ui, "All caps", false, false, "pho-docs-font-allcaps");
                ui.end_row();
                if effect_box(ui, "Superscript", superscript, true, "pho-docs-font-super") {
                    pending.push(ToolbarAction::SuperScript);
                }
                let _ = effect_box(ui, "Emboss", false, false, "pho-docs-font-emboss");
                let _ = effect_box(ui, "Hidden", false, false, "pho-docs-font-hidden");
                ui.end_row();
                if effect_box(ui, "Subscript", subscript, true, "pho-docs-font-sub") {
                    pending.push(ToolbarAction::SubScript);
                }
                let _ = effect_box(ui, "Engrave", false, false, "pho-docs-font-engrave");
                ui.end_row();
            });
            ui.add_space(theme::spacing::XS);
            ui.label(RichText::new(i18n::t("Preview")).strong().color(tokens.text_primary));
            egui::Frame::new()
                .fill(tokens.sunken)
                .stroke(egui::Stroke::new(1.0, tokens.border))
                .corner_radius(theme::radius::SM)
                .inner_margin(egui::Margin::symmetric(theme::spacing::SM as i8, 4))
                .show(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 26.0),
                        Layout::centered_and_justified(egui::Direction::LeftToRight),
                        |ui| {
                            ui.label(
                                RichText::new(i18n::tf("Preview: {font}", &[("font", font_name)]))
                                    .strong()
                                    .size(theme::font::TITLE)
                                    .color(tokens.text_primary),
                            );
                        },
                    );
                });
            ui.add_space(theme::spacing::XS);
        });
        ui.separator();
        ui.horizontal(|ui| {
            let set_default = office::dialog_action_button(ui, tokens, i18n::t("Set As Default"), 86.0, false, false);
            let _ = office::disabled_tip(set_default, i18n::t("Changing the document default font is not implemented in this prototype."));
            let text_effects = office::dialog_action_button(ui, tokens, i18n::t("Text Effects..."), 86.0, false, false);
            let _ = office::disabled_tip(text_effects, effect_reason);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if office::dialog_action_button(ui, tokens, i18n::t("Close"), 74.0, true, true).clicked() {
                    close = true;
                }
            });
        });
    });
    if close || !open || receipt.closed {
        document.font_dialog = false;
        FontModalPointerRoute::note_shown(document, ui.ctx(), None);
        // Dismissal wins this pass even if a prior AT request activated a
        // formatting control while Craft processed Escape. No rollback or staged
        // transaction: actions from earlier live passes remain immediate.
        return None;
    }
    FontModalPointerRoute::note_shown(document, ui.ctx(), receipt.live);
    if receipt.dismiss_requested {
        // The same real Font body accepted our scoped Escape close. Even if the
        // bound open flag settles on a later discarded pass, a competing AT edit
        // from this pass must not be applied. Earlier live edits are unchanged.
        ui.ctx().request_repaint();
        return None;
    }
    for action in pending {
        if let Some(close_doc) = apply_toolbar_action(document, action, ui.ctx()) {
            return Some(close_doc);
        }
    }
    None
}

fn show_paragraph_dialog(document: &mut DocumentWindow, ui: &mut Ui) -> Option<DocAction> {
    if !document.paragraph_dialog {
        return None;
    }
    let tokens = theme::dialog_tokens();
    let alignment = document.format.alignment;
    let line_spacing = document.format.line_spacing;
    let mut open = true;
    let mut close = false;
    let mut pending: Option<ToolbarAction> = None;
    let view = ui.ctx().input(|input| input.viewport_rect());
    let width = (view.width() * 0.94 - 24.0).clamp(300.0, 488.0);
    let body_height = (view.height() * 0.96 - 154.0).clamp(180.0, 390.0);
    let _ = office::bounded_dialog_shell(ui, i18n::t("Paragraph"), &mut open, width, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let _ = office::dialog_tab(ui, tokens, i18n::t("Indents and Spacing"), true, true);
            let breaks = office::dialog_tab(ui, tokens, i18n::t("Line and Page Breaks"), false, false);
            let _ = office::disabled_tip(breaks, i18n::t("Line and page break flags are not exposed by pinned LibreOfficeKit."));
        });
        ui.separator();
        egui::ScrollArea::vertical().id_salt("pho-docs-paragraph-body").max_height(body_height).auto_shrink([false, true]).show(ui, |ui| {
            ui.add_space(theme::spacing::XS);
            office::section_heading(ui, tokens, i18n::t("General"));
            ui.separator();
            ui.label(RichText::new(i18n::t("Alignment:")).color(tokens.text_primary));
            ui.horizontal_wrapped(|ui| {
                for (label, value) in [
                    (i18n::t("Left"), Alignment::Left),
                    (i18n::t("Center"), Alignment::Center),
                    (i18n::t("Right"), Alignment::Right),
                    (i18n::t("Justify"), Alignment::Justify),
                ] {
                    if office::dialog_choice_button(ui, tokens, label, 92.0, alignment == value).clicked() && alignment != value {
                        pending = Some(ToolbarAction::Align(value));
                    }
                }
            });
            ui.add_space(theme::spacing::SM);
            office::section_heading(ui, tokens, i18n::t("Indentation"));
            ui.separator();
            let indent_note = i18n::t(
                "Absolute left/right and first-line indent fields are unavailable with pinned LibreOfficeKit; use the supported indent actions:",
            );
            ui.add(egui::Label::new(RichText::new(indent_note).color(tokens.text_secondary)).wrap());
            ui.horizontal_wrapped(|ui| {
                for (label, icon, action) in [
                    (i18n::t("Decrease Indent"), UiIcon::IndentDecrease, ToolbarAction::IndentDecrease),
                    (i18n::t("Increase Indent"), UiIcon::IndentIncrease, ToolbarAction::IndentIncrease),
                    (i18n::t("Hanging Indent"), UiIcon::HangingIndent, ToolbarAction::HangingIndent),
                ] {
                    if office::dialog_icon_action_button(ui, tokens, label, icon).clicked() {
                        pending = Some(action);
                    }
                }
            });
            ui.add_space(theme::spacing::SM);
            office::section_heading(ui, tokens, i18n::t("Spacing"));
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(i18n::t("Line spacing:")).color(tokens.text_primary));
                ui.scope(|ui| {
                    let visuals = ui.visuals_mut();
                    visuals.widgets.inactive.bg_fill = tokens.raised;
                    visuals.widgets.inactive.weak_bg_fill = tokens.raised;
                    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, tokens.border);
                    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(3);
                    egui::ComboBox::from_id_salt("pho-docs-paragraph-line-spacing").width(112.0).selected_text(line_spacing.label()).show_ui(
                        ui,
                        |ui| {
                            for spacing in LineSpacing::ALL {
                                if ui.selectable_label(line_spacing == spacing, spacing.label()).clicked() && line_spacing != spacing {
                                    pending = Some(ToolbarAction::LineSpacing(spacing));
                                }
                            }
                        },
                    );
                });
            });
            let spacing_note =
                i18n::t("Exact before/after paragraph fields and At least line spacing are unavailable; use the local paragraph spacing actions:");
            ui.add(egui::Label::new(RichText::new(spacing_note).color(tokens.text_secondary)).wrap());
            ui.horizontal_wrapped(|ui| {
                for (label, icon, action) in [
                    (i18n::t("Decrease paragraph spacing"), UiIcon::SpacingDecrease, ToolbarAction::ParagraphSpacingDecrease),
                    (i18n::t("Increase paragraph spacing"), UiIcon::SpacingIncrease, ToolbarAction::ParagraphSpacingIncrease),
                ] {
                    if office::dialog_icon_action_button(ui, tokens, label, icon).clicked() {
                        pending = Some(action);
                    }
                }
            });
            ui.add_space(theme::spacing::SM);
            egui::Frame::new().fill(tokens.sunken).stroke(egui::Stroke::new(1.0, tokens.border)).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
                ui.label(RichText::new(i18n::tf("Preview line spacing: {value}", &[("value", line_spacing.label())])).color(tokens.text_secondary));
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if office::dialog_action_button(ui, tokens, i18n::t("Close"), 74.0, true, true).clicked() {
                    close = true;
                }
            });
        });
    });
    // Same-pass dismissal wins. Prior immediate formatting remains applied,
    // and Close is deliberately not OK/Cancel or a rollback.
    if close || !open {
        document.paragraph_dialog = false;
        return None;
    }
    if let Some(action) = pending
        && let Some(close_doc) = apply_toolbar_action(document, action, ui.ctx())
    {
        return Some(close_doc);
    }
    None
}

/// Merge only fields changed from the baseline snapshot at dialog open into the current
/// preferences, preserving concurrent edits made by other document windows.
fn merge_options_draft(current: &UiPreferences, base: &UiPreferences, draft: &UiPreferences) -> UiPreferences {
    let mut merged = current.clone();
    if draft.language != base.language {
        merged.language = draft.language.clone();
    }
    if draft.theme != base.theme {
        merged.theme = draft.theme.clone();
    }
    if draft.never_change_page_color != base.never_change_page_color {
        merged.never_change_page_color = draft.never_change_page_color;
    }
    if draft.ribbon_display != base.ribbon_display {
        merged.ribbon_display = draft.ribbon_display;
    }
    if draft.ruler_default != base.ruler_default {
        merged.ruler_default = draft.ruler_default;
    }
    if draft.autosave != base.autosave {
        merged.autosave = draft.autosave;
    }
    if draft.hidden_tabs != base.hidden_tabs {
        merged.hidden_tabs = draft.hidden_tabs.clone();
    }
    if draft.qat != base.qat {
        merged.qat = draft.qat.clone();
    }
    merged
}

fn commit_options_draft(
    document: &mut DocumentWindow,
    prefs: &Arc<Mutex<UiPreferences>>,
    file_root: Option<&Path>,
    draft: &UiPreferences,
    error: &mut Option<String>,
    ctx: &egui::Context,
) -> bool {
    let previous = prefs.lock().unwrap_or_else(|poison| poison.into_inner()).clone();
    let baseline = document.options_base.clone().unwrap_or_else(|| previous.clone());
    let merged = merge_options_draft(&previous, &baseline, draft);
    let saved = match file_root {
        Some(root) => state::save_preferences(root, &merged),
        None => Err(i18n::t("UI preferences cannot be saved: a private state directory is unavailable.").to_owned()),
    };
    if let Err(failure) = saved {
        *error = Some(failure);
        return false;
    }
    *prefs.lock().unwrap_or_else(|poison| poison.into_inner()) = merged.clone();
    document.apply_options_preferences(&previous, &merged);
    theme::apply_preference(ctx, merged.theme.as_deref(), merged.never_change_page_color);
    apply_language_preference(merged.language.as_deref(), ctx);
    *error = None;
    true
}

fn show_options_dialog(document: &mut DocumentWindow, ui: &mut Ui) -> Option<DocAction> {
    if !document.options_dialog {
        return None;
    }
    let prefs = Arc::clone(&document.prefs);
    let root = document.file_root.clone();
    let ctx = ui.ctx().clone();
    let mut page = document.options_page;
    let mut error = document.options_error.clone();
    let mut open = true;
    let selected = OptionsPage::ALL.iter().position(|entry| *entry == page).unwrap_or(0);
    let nav: Vec<(&'static str, bool, &'static str, UiIcon)> = OptionsPage::ALL
        .iter()
        .map(|entry| (entry.label(), entry.disabled_reason().is_none(), entry.disabled_reason().unwrap_or(entry.label()), options_icon(*entry)))
        .collect();
    let mut pending_page = selected;
    let draft = document.options_draft.clone().unwrap_or_else(|| prefs.lock().unwrap_or_else(|poison| poison.into_inner()).clone());
    let staged = Arc::new(Mutex::new(draft));
    let outcome = office::options_dialog(
        ui,
        i18n::t("Options"),
        &mut open,
        &nav,
        selected,
        &mut |index| {
            pending_page = index;
            index
        },
        |ui| {
            if let Some(message) = error.as_deref().or(document.status.as_deref()) {
                ui.label(RichText::new(message).color(theme::tokens(ui).text_secondary));
            }
            if let Some(reason) = page.disabled_reason() {
                ui.label(RichText::new(reason).color(theme::tokens(ui).text_secondary));
            } else {
                let mut on_ruler = |_value: bool| {};
                render_options_content(page, ui, &staged, root.as_deref(), &mut error, &ctx, &mut on_ruler, false);
            }
        },
    );
    if let Some(entry) = OptionsPage::ALL.get(pending_page) {
        page = *entry;
        document.options_page = page;
    }
    let draft = staged.lock().unwrap_or_else(|poison| poison.into_inner()).clone();
    match outcome {
        office::OptionsDialogOutcome::Accepted => {
            if commit_options_draft(document, &prefs, root.as_deref(), &draft, &mut error, ui.ctx()) {
                document.cancel_options_dialog();
            } else {
                document.options_error = error;
                document.options_draft = Some(draft);
            }
        }
        office::OptionsDialogOutcome::Cancelled => {
            document.cancel_options_dialog();
        }
        office::OptionsDialogOutcome::Open => {
            document.options_error = error;
            document.options_draft = Some(draft);
        }
    }
    ui.ctx().request_repaint();
    None
}

fn replace_field_row(ui: &mut Ui, tokens: theme::Tokens, label: &str, hint: &str, id: &'static str, value: &mut String) -> (egui::Response, bool) {
    // Resolve the field ID before TextEdit handles Enter (which can
    // surrender focus). Use that real prior focus as the submit owner.
    let field_id = ui.make_persistent_id(("replace-field", id));
    let focused_before = ui.memory(|memory| memory.has_focus(field_id));
    let response = ui
        .horizontal(|ui| {
            let label_response = ui
                .allocate_ui_with_layout(egui::vec2(96.0, 24.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_width(96.0);
                    ui.set_max_width(96.0);
                    ui.label(RichText::new(label).size(theme::font::LABEL).color(tokens.text_primary))
                })
                .inner;
            let response = ui
                .scope(|ui| {
                    ui.spacing_mut().interact_size.y = 24.0;
                    let visuals = ui.visuals_mut();
                    visuals.extreme_bg_color = tokens.raised;
                    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, tokens.border);
                    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(1);
                    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, tokens.accent_border);
                    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, tokens.focus_ring);
                    let width = (ui.available_width() - 2.0).max(80.0);
                    ui.add_sized(
                        [width, 24.0],
                        egui::TextEdit::singleline(value).id(field_id).desired_width(width).margin(egui::Margin::symmetric(4, 2)).hint_text(hint),
                    )
                })
                .inner;
            response.labelled_by(label_response.id)
        })
        .inner;
    (response, focused_before)
}

fn show_replace_dialog(document: &mut DocumentWindow, ui: &mut Ui) -> Option<DocAction> {
    if !document.replace_dialog {
        return None;
    }
    let tokens = theme::dialog_tokens();
    let mut open = true;
    let mut close = false;
    let mut action: Option<FindAction> = None;
    let mut switch_to_find = false;
    let view = ui.ctx().input(|input| input.viewport_rect());
    let width = (view.width() * 0.94 - 24.0).clamp(300.0, 548.0);
    let _ = office::bounded_dialog_shell(ui, i18n::t("Find and Replace"), &mut open, width, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if office::dialog_tab(ui, tokens, i18n::t("Find"), false, true).clicked() {
                switch_to_find = true;
            }
            let _ = office::dialog_tab(ui, tokens, i18n::t("Replace"), true, true);
            let goto = office::dialog_tab(ui, tokens, i18n::t("Go To"), false, false);
            let _ = office::disabled_tip(
                goto,
                i18n::t("Go To is unavailable: pinned LibreOfficeKit's GoToPage command had no non-interactive document effect."),
            );
        });
        ui.separator();
        ui.add_space(6.0);
        let enter = ui.input(|input| {
            input.events.iter().any(|event| {
                matches!(event,
            egui::Event::Key {key:egui::Key::Enter,pressed:true,repeat:false,modifiers,..} if modifiers.is_none())
            })
        });
        let query_label = format!("{}:", i18n::t("Find what"));
        let (query, query_focused) =
            replace_field_row(ui, tokens, &query_label, i18n::t("Find text"), "pho-docs-replace-query", &mut document.find_query);
        if document.find_focus_query {
            query.request_focus();
            document.find_focus_query = false;
        }
        ui.add_space(24.0);
        let replacement_label = format!("{}:", i18n::t("Replace with"));
        let (_, replacement_focused) =
            replace_field_row(ui, tokens, &replacement_label, i18n::t("Replace with"), "pho-docs-replace-value", &mut document.find_replacement);
        // Empty query cannot search; do not trim a legitimate literal space
        // query or reject an empty replacement (delete the matched text).
        // Nonempty invalid inputs still use existing backend validation.
        let can_find = !document.find_query.is_empty();
        if can_find && query_focused && enter {
            action = Some(FindAction::Next);
        } else if can_find && replacement_focused && enter {
            action = Some(FindAction::Replace);
        }
        if let Some(status) = &document.find_status {
            ui.add_space(theme::spacing::XS);
            ui.label(RichText::new(status).color(tokens.text_secondary));
        } else {
            ui.add_space(14.0);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let more = office::dialog_action_button(ui, tokens, i18n::t("More >>"), 74.0, false, false);
            let _ = office::disabled_tip(
                more,
                i18n::t("Advanced search options (match case, whole words, wildcards) are not available in this prototype."),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if office::dialog_action_button(ui, tokens, i18n::t("Cancel"), 74.0, true, false).clicked() {
                    close = true;
                }
                if office::dialog_action_button(ui, tokens, i18n::t("Find Next"), 74.0, can_find, true).clicked() {
                    action = Some(FindAction::Next);
                }
                if office::dialog_action_button(ui, tokens, i18n::t("Replace All"), 74.0, can_find, false).clicked() {
                    action = Some(FindAction::ReplaceAll);
                }
                if office::dialog_action_button(ui, tokens, i18n::t("Replace"), 74.0, can_find, false).clicked() {
                    action = Some(FindAction::Replace);
                }
            });
        });
    });
    // Cancel and title close win in the same pass, without undoing
    // replacement actions from earlier passes.
    if close || !open {
        document.close_find();
    } else if switch_to_find {
        document.replace_dialog = false;
        document.find_replace = false;
        document.find_open = true;
        document.find_pane_tab = FindPaneTab::Results;
        document.find_focus_query = true;
        document.find_status = None;
    } else if let Some(action) = action {
        apply_find_action(document, action);
        ui.ctx().request_repaint();
        if matches!(action, FindAction::Close) {
            document.close_find();
        }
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
    if let Some(close) = show_options_dialog(document, ui) {
        return Some(close);
    }
    if let Some(close) = show_replace_dialog(document, ui) {
        return Some(close);
    }
    if let Some(close) = show_font_dialog(document, ui) {
        return Some(close);
    }
    if let Some(close) = show_paragraph_dialog(document, ui) {
        return Some(close);
    }
    if let Some(notice) = document.dialog.clone()
        && office::show_notice(ui, &notice.title, &notice.body)
    {
        document.dialog = None;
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
        ToolbarAction::InsertTableSize { columns, rows } => after_format(document, |d| d.insert_table(columns, rows)),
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
                document.close_find();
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
        ToolbarAction::OpenFontDialog => {
            document.font_dialog = true;
            ctx.request_repaint();
        }
        ToolbarAction::OpenParagraphDialog => {
            document.paragraph_dialog = true;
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
        RibbonTab::Draw => "Draw",
        RibbonTab::Design => "Design",
        RibbonTab::Layout => "Layout",
        RibbonTab::References => "References",
        RibbonTab::Mailings => "Mailings",
        RibbonTab::Review => "Review",
        RibbonTab::View => "View",
        RibbonTab::Help => "Help",
    }
}

fn tab_key(tab: RibbonTab) -> char {
    match tab {
        RibbonTab::Home => 'H',
        RibbonTab::Insert => 'I',
        RibbonTab::Draw => 'W',
        RibbonTab::Design => 'G',
        RibbonTab::Layout => 'L',
        RibbonTab::References => 'R',
        RibbonTab::Mailings => 'M',
        RibbonTab::Review => 'E',
        RibbonTab::View => 'V',
        RibbonTab::Help => 'Y',
    }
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
        CommandId::FontDialog => ToolbarAction::OpenFontDialog,
        CommandId::ParagraphDialog => ToolbarAction::OpenParagraphDialog,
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

fn is_combo_command(id: CommandId) -> bool {
    matches!(id, CommandId::FontFamily | CommandId::FontColor | CommandId::Highlight | CommandId::ParagraphStyle | CommandId::LineSpacing)
}

fn combo_width(id: CommandId) -> f32 {
    match id {
        CommandId::FontFamily => 100.0,
        CommandId::ParagraphStyle => 96.0,
        CommandId::FontColor | CommandId::Highlight => 70.0,
        CommandId::LineSpacing => 86.0,
        _ => 96.0,
    }
}

struct LineSpacingReceipt {
    combo: egui::Id,
    popup_scope: Option<egui::Id>,
    popup_leaves: Vec<egui::Id>,
}

fn render_combo_control(document: &DocumentWindow, ui: &mut Ui, id: CommandId, action: &mut Option<ToolbarAction>) {
    let _ = render_combo_control_observed(document, ui, id, action);
}

fn render_combo_control_observed(
    document: &DocumentWindow,
    ui: &mut Ui,
    id: CommandId,
    action: &mut Option<ToolbarAction>,
) -> Option<LineSpacingReceipt> {
    let state = CommandState::for_document(document);
    let availability = command_availability(id, state);
    let enabled = matches!(availability, Availability::Enabled);
    let tooltip = command_tooltip(id, state);
    let width = combo_width(id);
    let selected = |text: &str| RichText::new(text.to_owned()).size(theme::font::LABEL);
    match id {
        CommandId::FontFamily | CommandId::FontColor | CommandId::Highlight => {
            let _ = render_font_picker(document, ui, id, action);
        }
        CommandId::ParagraphStyle => {
            let response = ui.add_enabled_ui(enabled, |ui| {
                let combo = egui::ComboBox::from_id_salt(("pho-docs-style", &document.session_id))
                    .width(width)
                    .selected_text(selected(document.format.style.label()))
                    .show_ui(ui, |ui| {
                        for style in ParagraphStyle::ALL {
                            if ui.selectable_label(document.format.style == style, style.label()).clicked() {
                                *action = Some(ToolbarAction::Style(style));
                            }
                        }
                    });
                remember_ribbon_combo(document, ui.ctx(), combo.response.id);
            });
            let _ = office::tip(response.response, enabled, &tooltip);
        }
        CommandId::LineSpacing => {
            let mut popup_scope = None;
            let mut popup_leaves = Vec::new();
            let response = ui.add_enabled_ui(enabled, |ui| {
                let combo = egui::ComboBox::from_id_salt(("pho-docs-line-spacing", &document.session_id))
                    .width(width)
                    .selected_text(selected(document.format.line_spacing.label()))
                    .show_ui(ui, |ui| {
                        popup_scope = Some(ui.unique_id());
                        for spacing in LineSpacing::ALL {
                            let option = ui.selectable_label(document.format.line_spacing == spacing, spacing.label());
                            popup_leaves.push(option.id);
                            if option.clicked() {
                                *action = Some(ToolbarAction::LineSpacing(spacing));
                            }
                        }
                    });
                remember_ribbon_combo(document, ui.ctx(), combo.response.id);
                combo.response.id
            });
            let _ = office::tip(response.response, enabled, &tooltip);
            return Some(LineSpacingReceipt { combo: response.inner, popup_scope, popup_leaves });
        }
        _ => {}
    }
    None
}

// The existing Font controls retain their drawing and action order. These
// receipts name the actual picker and option widgets, never derived guesses.
fn render_font_picker(document: &DocumentWindow, ui: &mut Ui, id: CommandId, action: &mut Option<ToolbarAction>) -> FontPickerReceipt {
    let state = CommandState::for_document(document);
    let enabled = matches!(command_availability(id, state), Availability::Enabled);
    let tooltip = command_tooltip(id, state);
    let selected = |text: &str| RichText::new(text.to_owned()).size(theme::font::LABEL);
    let mut popup_scope = None;
    let mut popup_leaves = Vec::new();
    let mut choice = None;
    #[cfg(test)]
    let mut composite_icon_rect = None;
    let kind = match id {
        CommandId::FontFamily => FontPickerKind::Family,
        CommandId::FontColor => FontPickerKind::Color,
        CommandId::Highlight => FontPickerKind::Highlight,
        _ => unreachable!("registered Font picker"),
    };
    let combo = if kind == FontPickerKind::Family {
        let response = ui.add_enabled_ui(enabled, |ui| {
            let combo = egui::ComboBox::from_id_salt(("pho-docs-font-family", &document.session_id))
                .width(combo_width(id))
                .selected_text(selected(document.format.font_name))
                .show_ui(ui, |ui| {
                    popup_scope = Some(ui.unique_id());
                    for font in FONT_FAMILIES {
                        let option = ui.selectable_label(document.format.font_name == font, font);
                        popup_leaves.push(option.id);
                        if option.clicked() {
                            let selected = ToolbarAction::FontName(font);
                            *action = Some(selected);
                            choice = Some(selected);
                        }
                    }
                });
            remember_ribbon_combo(document, ui.ctx(), combo.response.id);
            combo.response.id
        });
        let _ = office::tip(response.response, enabled, &tooltip);
        response.inner
    } else {
        let is_color = id == CommandId::FontColor;
        let (current, values, icon) = if is_color {
            (document.format.text_color, &TEXT_COLORS[..], UiIcon::FontColor)
        } else {
            (document.format.highlight, &HIGHLIGHTS[..], UiIcon::Highlight)
        };
        let current_value = values.iter().find(|(label, _)| *label == current).map(|(_, value)| *value).unwrap_or(-1);
        let tokens = theme::tokens(ui);
        let response = ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let icon_response = Icon::new(icons::spec(icon)).show(ui);
                let rect = icon_response.rect;
                #[cfg(test)]
                {
                    composite_icon_rect = Some(rect);
                }
                let swatch = if current_value < 0 { tokens.sunken } else { theme::palette_color(current_value) };
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(egui::pos2(rect.left() + 2.0, rect.bottom() - 3.5), egui::vec2((rect.width() - 4.0).max(2.0), 2.5)),
                    1.0,
                    swatch,
                );
                let salt = if is_color { "pho-docs-text-color" } else { "pho-docs-highlight" };
                let combo = egui::ComboBox::from_id_salt((salt, &document.session_id)).width(18.0).selected_text("").show_ui(ui, |ui| {
                    popup_scope = Some(ui.unique_id());
                    for &(label, value) in values {
                        let option = ui.selectable_label(current == label, i18n::t(label));
                        popup_leaves.push(option.id);
                        if option.clicked() {
                            let selected = if is_color { ToolbarAction::FontColor(label, value) } else { ToolbarAction::Highlight(label, value) };
                            *action = Some(selected);
                            choice = Some(selected);
                        }
                    }
                });
                remember_ribbon_combo(document, ui.ctx(), combo.response.id);
                combo.response
            })
            .inner
        });
        let field = if is_color { i18n::t("Font color") } else { i18n::t("Highlight color") };
        response.inner.widget_info(|| {
            let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, enabled, field);
            info.current_text_value = Some(i18n::t(current).to_owned());
            info
        });
        let combo = response.inner.id;
        let _ = office::tip(response.response, enabled, &tooltip);
        combo
    };
    let popup_rect = popup_scope.and_then(|_| ui.memory(|m| m.area_rect(combo.with("popup"))));
    FontPickerReceipt {
        identity: FontPickerIdentity { kind, combo },
        popup_scope,
        popup_leaves,
        popup_rect,
        choice,
        #[cfg(test)]
        composite_icon_rect,
    }
}

#[derive(Clone, Copy)]
struct ParagraphLeafReceipt {
    id: egui::Id,
    accepted: Option<ToolbarAction>,
    focused_nonpointer: bool,
}

fn render_compact_command(document: &DocumentWindow, ui: &mut Ui, id: CommandId, action: &mut Option<ToolbarAction>) {
    let _ = render_compact_command_observed(document, ui, id, action);
}

fn render_compact_command_observed(
    document: &DocumentWindow,
    ui: &mut Ui,
    id: CommandId,
    action: &mut Option<ToolbarAction>,
) -> Option<ParagraphLeafReceipt> {
    if is_combo_command(id) {
        render_combo_control(document, ui, id, action);
        return None;
    }
    let state = CommandState::for_document(document);
    let availability = command_availability(id, state);
    let enabled = matches!(availability, Availability::Enabled);
    let tooltip = command_tooltip(id, state);
    let active = command_active(document, id);
    let label = i18n::t(command_spec(id).label);
    let icon = icons::for_command_active(id, active);
    // A ribbon command is a tool, not a tiny glyph beside a caption. The
    // tool role increases its icon only; the Md control and hit ID stay put.
    let shown = ui.add_enabled_ui(enabled, |ui| {
        IconButton::new(icons::spec(icon)).label(label).size(ControlSize::Md).glyphs(GlyphRole::Tool).selected(active).show(ui)
    });
    let leaf_id = shown.inner.response.id;
    // The pointer-hover click flag is sticky across the pointer's stay. Use
    // this pass's actual button click/hold, not a previous pointer activation.
    let focused_nonpointer = shown.inner.response.has_focus() && !shown.inner.held && !shown.inner.response.clicked_by(egui::PointerButton::Primary);
    let _ = office::tip(shown.response, enabled, &tooltip);
    let mut accepted = None;
    if shown.inner.clicked()
        && enabled
        && let Some(command) = toolbar_action_for_command(id)
    {
        *action = Some(command);
        accepted = Some(command);
    }
    Some(ParagraphLeafReceipt { id: leaf_id, accepted, focused_nonpointer })
}

// Classic desktop ribbon hierarchy, calibrated against the 100%-scale local
// Word reference. The values are icon slots, not the ink bounds of each SVG.
// Large tools keep a generous button; inline tools use the small glyph slot.
const RIBBON_LARGE_GLYPH: u8 = 32;
const RIBBON_SMALL_GLYPH: u8 = 18;
const RIBBON_MENU_ARROW: u8 = 8;

fn with_ribbon_glyphs<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    pho_ui::runtime::env::with_env(
        ui,
        |overrides| {
            overrides.values.set(ControlPlace::Ribbon);
            overrides.values.set(RibbonLook::new(RIBBON_LARGE_GLYPH, RIBBON_SMALL_GLYPH).arrow(RIBBON_MENU_ARROW));
        },
        body,
    )
}

fn render_stacked_command(document: &DocumentWindow, ui: &mut Ui, id: CommandId, action: &mut Option<ToolbarAction>) -> ClipboardLeafReceipt {
    let state = CommandState::for_document(document);
    let availability = command_availability(id, state);
    let enabled = matches!(availability, Availability::Enabled);
    let tooltip = command_tooltip(id, state);
    let active = command_active(document, id);
    let label = i18n::t(command_spec(id).label);
    let icon = icons::for_command_active(id, active);
    let variant = if active { Variant::PRIMARY } else { Variant::GHOST };
    let shown = ui.add_enabled_ui(enabled, |ui| {
        let show = |ui: &mut Ui| {
            Button::new(label).icon(icons::spec(icon)).variant(variant).size(ControlSize::Sm).arrangement(Arrangement::Stacked).show(ui)
        };
        if id == CommandId::Paste { with_ribbon_glyphs(ui, show) } else { show(ui) }
    });
    let leaf_id = shown.inner.response.id;
    let focused_nonpointer = shown.inner.response.has_focus() && !shown.inner.held && !shown.inner.response.clicked_by(egui::PointerButton::Primary);
    let _ = office::tip(shown.response, enabled, &tooltip);
    let mut accepted = None;
    if shown.inner.clicked()
        && enabled
        && let Some(command) = toolbar_action_for_command(id)
    {
        *action = Some(command);
        accepted = Some(command);
    }
    ClipboardLeafReceipt { id: leaf_id, accepted, focused_nonpointer }
}

fn render_disabled_placeholder(ui: &mut Ui, label: &'static str, icon: UiIcon, tooltip: &str) {
    let tokens = theme::tokens(ui);
    let shown = ui.add_enabled_ui(false, |ui| {
        Button::new(i18n::t(label)).icon(icons::spec(icon)).variant(Variant::GHOST).size(ControlSize::Md).arrangement(Arrangement::Stacked).show(ui)
    });
    let _ = office::disabled_tip(shown.response, tooltip);
    let _ = tokens;
}

fn render_horizontal_command(document: &DocumentWindow, ui: &mut Ui, id: CommandId, action: &mut Option<ToolbarAction>) -> ClipboardLeafReceipt {
    let state = CommandState::for_document(document);
    let availability = command_availability(id, state);
    let enabled = matches!(availability, Availability::Enabled);
    let tooltip = command_tooltip(id, state);
    let active = command_active(document, id);
    let label = i18n::t(command_spec(id).label);
    let icon = icons::for_command_active(id, active);
    let variant = if active { Variant::PRIMARY } else { Variant::GHOST };
    let shown = ui.add_enabled_ui(enabled, |ui| Button::new(label).icon(icons::spec(icon)).variant(variant).size(ControlSize::Md).show(ui));
    let leaf_id = shown.inner.response.id;
    let focused_nonpointer = shown.inner.response.has_focus() && !shown.inner.held && !shown.inner.response.clicked_by(egui::PointerButton::Primary);
    let _ = office::tip(shown.response, enabled, &tooltip);
    let mut accepted = None;
    if shown.inner.clicked()
        && enabled
        && let Some(command) = toolbar_action_for_command(id)
    {
        *action = Some(command);
        accepted = Some(command);
    }
    ClipboardLeafReceipt { id: leaf_id, accepted, focused_nonpointer }
}

fn render_style_gallery(document: &DocumentWindow, ui: &mut Ui, action: &mut Option<ToolbarAction>) {
    let tokens = theme::tokens(ui);
    // In the Word Black reference the style samples preview white paper,
    // even though the chrome and the More Styles button are dark. Honor the
    // explicit dark-page preference rather than assuming dark chrome means
    // dark document content.
    let preview = if tokens.page_recolor { tokens } else { theme::dialog_tokens() };
    let state = CommandState::for_document(document);
    let style_enabled = matches!(command_availability(CommandId::ParagraphStyle, state), Availability::Enabled);
    let no_spacing_reason = i18n::t("The No Spacing paragraph style is not available in the pinned LibreOfficeKit style set.");
    let entries: [(&'static str, Option<ParagraphStyle>, f32, f32); 6] = [
        ("Normal", Some(ParagraphStyle::Normal), theme::font::TITLE, 88.0),
        ("No Spacing", None, theme::font::TITLE, 78.0),
        ("Heading 1", Some(ParagraphStyle::Heading1), 18.0, 86.0),
        ("Heading 2", Some(ParagraphStyle::Heading2), 16.0, 86.0),
        ("Title", Some(ParagraphStyle::Title), 26.0, 72.0),
        ("Subtitle", Some(ParagraphStyle::Subtitle), theme::font::TITLE, 78.0),
    ];
    const CARD_HEIGHT: f32 = 58.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, theme::spacing::XS);
        for (label, style, font_size, card_width) in entries {
            let enabled = style.is_some() && style_enabled;
            let active = style.is_some_and(|style| document.format.style == style);
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(card_width, CARD_HEIGHT), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
            let display = style.map_or_else(|| i18n::t(label), ParagraphStyle::label);
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, active, display));
            if response.clicked()
                && enabled
                && let Some(style) = style
            {
                *action = Some(ToolbarAction::Style(style));
            }
            // A neutral Word-style sample, not a filled action button. Keep
            // distinct heading/title typography and show an outline on the
            // actually enabled selected card, hover, press and keyboard focus.
            let fill = if !enabled {
                preview.frame
            } else if response.is_pointer_button_down_on() {
                preview.pressed
            } else if response.hovered() {
                preview.hover
            } else {
                preview.raised
            };
            let stroke = if !enabled {
                preview.divider
            } else if response.has_focus() {
                preview.focus_ring
            } else if active || response.hovered() {
                preview.text_secondary
            } else {
                preview.border
            };
            ui.painter().rect_filled(rect, theme::radius::SM, fill);
            ui.painter().rect_stroke(
                rect,
                theme::radius::SM,
                egui::Stroke::new(if enabled && (active || response.has_focus()) { 1.5 } else { 1.0 }, stroke),
                egui::StrokeKind::Inside,
            );
            let text_color = if !enabled || style == Some(ParagraphStyle::Subtitle) {
                preview.text_secondary
            } else if matches!(style, Some(ParagraphStyle::Heading1 | ParagraphStyle::Heading2)) {
                preview.accent_text
            } else {
                preview.text_primary
            };
            // A translated sample must never bleed into the neighbouring
            // hit target. The full style name is retained in the tooltip and
            // its accessible name, even when the preview is ellipsized.
            let available = (card_width - 8.0).max(1.0);
            let natural = ui.painter().layout_no_wrap(display.to_owned(), egui::FontId::proportional(font_size), text_color);
            // Keep a readable 12pt floor and preferentially fit the full
            // sample into the existing compact-safe card width. Ellipsize
            // only after reaching that floor, e.g. unusually long labels.
            let fitted_size = (font_size * (available - 1.0) / natural.size().x.max(1.0)).clamp(theme::font::LABEL, font_size);
            let mut job = egui::text::LayoutJob::simple_singleline(display.to_owned(), egui::FontId::proportional(fitted_size), text_color);
            job.wrap.max_width = available;
            job.wrap.max_rows = 1;
            job.wrap.break_anywhere = true;
            let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
            let origin = rect.center() - galley.size() * 0.5;
            ui.painter().with_clip_rect(rect.shrink(3.0)).galley(origin, galley, text_color);
            let reason = if style.is_some() { command_tooltip(CommandId::ParagraphStyle, state) } else { no_spacing_reason.to_owned() };
            // A disabled style uses a hover-only response rather than a disabled
            // egui UI. Select the tooltip path using the actual response state
            // so its unavailability reason remains visible on pointer hover.
            let hover_enabled = response.enabled();
            let _ = office::tip(response, hover_enabled, &format!("{display}\n{reason}"));
        }
        let more_enabled = matches!(command_availability(CommandId::ToggleStylesPane, state), Availability::Enabled);
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(22.0, CARD_HEIGHT), if more_enabled { egui::Sense::click() } else { egui::Sense::hover() });
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, more_enabled, i18n::t("More styles")));
        let clicked = response.clicked() && more_enabled;
        let fill = if !more_enabled {
            tokens.frame
        } else if response.is_pointer_button_down_on() {
            tokens.pressed
        } else if response.hovered() {
            tokens.hover
        } else {
            tokens.raised
        };
        let border = if more_enabled && response.has_focus() { tokens.focus_ring } else { tokens.border };
        ui.painter().rect_filled(rect, theme::radius::SM, fill);
        ui.painter().rect_stroke(rect, theme::radius::SM, egui::Stroke::new(1.0, border), egui::StrokeKind::Inside);
        let reason = if more_enabled {
            i18n::t("More styles (opens the Styles pane)").to_owned()
        } else {
            command_tooltip(CommandId::ToggleStylesPane, state)
        };
        let hover_enabled = response.enabled();
        let _ = office::tip(response, hover_enabled, &reason);
        let c = rect.center();
        let stroke = egui::Stroke::new(1.5, tokens.text_secondary);
        ui.painter().line_segment([egui::pos2(c.x - 4.0, c.y - 2.0), egui::pos2(c.x, c.y + 2.0)], stroke);
        ui.painter().line_segment([egui::pos2(c.x, c.y + 2.0), egui::pos2(c.x + 4.0, c.y - 2.0)], stroke);
        if clicked {
            *action = Some(ToolbarAction::ToggleStylesPane);
        }
    });
}

fn render_clipboard_group(document: &DocumentWindow, ui: &mut Ui, group: &crate::commands::RibbonGroup, action: &mut Option<ToolbarAction>) {
    let _ = render_observed_clipboard_group(document, ui, group, action, false);
}

fn render_observed_clipboard_group(
    document: &DocumentWindow,
    ui: &mut Ui,
    group: &crate::commands::RibbonGroup,
    action: &mut Option<ToolbarAction>,
    observe: bool,
) -> Option<WideClipboardSurface> {
    let tokens = theme::tokens(ui);
    let mut leaves = Vec::new();
    let mut activated_leaf = None;
    let mut record = |leaf: ClipboardLeafReceipt| {
        if observe {
            leaves.push(leaf.id);
            if leaf.accepted.is_some() {
                activated_leaf = Some(leaf);
            }
        }
    };
    let receipt = office::ribbon_group_with_launcher(
        ui,
        tokens,
        i18n::t(group.label),
        |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, theme::spacing::XS);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, theme::spacing::XS);
                if let Some(paste) = group.commands.first() {
                    record(render_stacked_command(document, ui, *paste, action));
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, 2.0);
                    for command in group.commands.iter().skip(1) {
                        record(render_horizontal_command(document, ui, *command, action));
                    }
                });
            });
        },
        None,
    );
    if !observe {
        return None;
    }
    let bounds = leaves.iter().filter_map(|id| ui.ctx().read_response(*id).map(|r| (*id, r.rect))).collect::<Vec<_>>();
    Some(WideClipboardSurface {
        rect: receipt.rect,
        scope: receipt.scope,
        caption: receipt.legacy_caption,
        leaves,
        bounds,
        activated_leaf,
        focus: None,
    })
}

fn font_size_text(size: crate::document::FontSizeState) -> String {
    match size {
        crate::document::FontSizeState::Points(size) => {
            let value = format!("{size:.2}");
            value.trim_end_matches('0').trim_end_matches('.').to_owned()
        }
        crate::document::FontSizeState::Default => i18n::t("Default").to_owned(),
        crate::document::FontSizeState::Mixed | crate::document::FontSizeState::Unavailable => "—".to_owned(),
    }
}

fn font_size_accessible(size: crate::document::FontSizeState) -> String {
    match size {
        crate::document::FontSizeState::Points(value) => {
            let value = font_size_text(crate::document::FontSizeState::Points(value));
            format!("{value} pt")
        }
        crate::document::FontSizeState::Default => i18n::t("Default").to_owned(),
        crate::document::FontSizeState::Mixed => i18n::t("Mixed").to_owned(),
        crate::document::FontSizeState::Unavailable => i18n::t("Unavailable").to_owned(),
    }
}

fn text_mode_menu_label(in_text_mode: bool) -> &'static str {
    if in_text_mode { i18n::t("Leave text mode") } else { i18n::t("Enter text mode") }
}

fn render_font_size_combo(document: &DocumentWindow, ui: &mut Ui) -> egui::Id {
    let state = CommandState::for_document(document);
    let enabled = matches!(command_availability(CommandId::FontSize, state), Availability::Enabled);
    let tooltip = command_tooltip(CommandId::FontSize, state);
    let font_size = document.format.font_size;
    let shown = ui.add_enabled_ui(enabled, |ui| {
        let combo = egui::ComboBox::from_id_salt(("pho-docs-font-size", &document.session_id))
            .width(58.0)
            .selected_text(RichText::new(font_size_text(font_size)).size(theme::font::LABEL))
            .show_ui(ui, |_ui| {});
        remember_ribbon_combo(document, ui.ctx(), combo.response.id);
        combo.response
    });
    shown.inner.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, enabled, i18n::t("Font size"));
        info.current_text_value = Some(font_size_accessible(font_size));
        info
    });
    let id = shown.inner.id;
    let _ = office::tip(shown.response, enabled, &tooltip);
    id
}

fn font_group_rows(commands: &[CommandId]) -> (Vec<CommandId>, Vec<CommandId>) {
    let row1_ids =
        [CommandId::FontFamily, CommandId::FontSize, CommandId::GrowFont, CommandId::ShrinkFont, CommandId::ChangeCase, CommandId::ClearFormatting];
    let mut row1 = Vec::new();
    let mut row2 = Vec::new();
    for id in commands.iter().copied().filter(|id| *id != CommandId::FontDialog) {
        if row1_ids.contains(&id) {
            row1.push(id);
        } else {
            row2.push(id);
        }
    }
    (row1, row2)
}

#[derive(Default)]
struct FontGroupControls {
    leaves: Vec<egui::Id>,
    pickers: Vec<FontPickerReceipt>,
    activated_leaf: Option<ParagraphLeafReceipt>,
}

impl FontGroupControls {
    fn leaf(&mut self, receipt: Option<ParagraphLeafReceipt>) {
        if let Some(receipt) = receipt {
            self.leaves.push(receipt.id);
            if receipt.accepted.is_some() {
                self.activated_leaf = Some(receipt);
            }
        }
    }
    fn picker(&mut self, receipt: FontPickerReceipt) {
        self.leaves.push(receipt.identity.combo);
        self.pickers.push(receipt);
    }
}

fn render_font_group(
    document: &DocumentWindow,
    ui: &mut Ui,
    action: &mut Option<ToolbarAction>,
    commands: &[CommandId],
    dense: bool,
) -> FontGroupControls {
    let (row1, row2) = font_group_rows(commands);
    let mut controls = FontGroupControls::default();
    ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, theme::spacing::XS);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, theme::spacing::XS);
        for id in row1 {
            match id {
                CommandId::FontFamily => controls.picker(render_font_picker(document, ui, id, action)),
                CommandId::FontSize => controls.leaves.push(render_font_size_combo(document, ui)),
                _ => controls.leaf(render_compact_command_observed(document, ui, id, action)),
            }
        }
    });
    ui.horizontal(|ui| {
        // Only the eight outer gaps of the existing lower Font row change.
        // The actual color/highlight composite still owns its original inner gap.
        ui.spacing_mut().item_spacing = egui::vec2(if dense { 2.0 } else { theme::spacing::XS }, 2.0);
        for id in row2 {
            if matches!(id, CommandId::FontColor | CommandId::Highlight) {
                controls.picker(render_font_picker(document, ui, id, action));
            } else {
                controls.leaf(render_compact_command_observed(document, ui, id, action));
            }
        }
    });
    controls
}

fn render_observed_font_group(
    document: &DocumentWindow,
    ui: &mut Ui,
    group: &crate::commands::RibbonGroup,
    action: &mut Option<ToolbarAction>,
    observe: bool,
    dense_scope: Option<egui::Id>,
) -> Option<WideFontSurface> {
    let tokens = theme::tokens(ui);
    let mut controls = FontGroupControls::default();
    let add = |ui: &mut Ui| controls = render_font_group(document, ui, action, group.commands, dense_scope.is_some());
    let launcher = Some(("▾", i18n::t("Font dialog launcher")));
    let receipt = if let Some(scope) = dense_scope {
        office::ribbon_group_with_launcher_dense_font(ui, tokens, i18n::t(group.label), add, launcher, scope)
    } else {
        office::ribbon_group_with_launcher(ui, tokens, i18n::t(group.label), add, launcher)
    };
    if receipt.clicked {
        *action = Some(ToolbarAction::OpenFontDialog);
    }
    if !observe {
        return None;
    }
    if let Some(id) = receipt.launcher {
        controls.leaves.push(id);
    }
    // Each ID is from the actual just-rendered response. Use its current
    // bounds only for detecting a changed interaction layout.
    let bounds = controls.leaves.iter().filter_map(|id| ui.ctx().read_response(*id).map(|r| (*id, r.rect))).collect::<Vec<_>>();
    Some(WideFontSurface {
        rect: receipt.rect,
        scope: receipt.scope,
        dense_scope,
        caption: receipt.legacy_caption,
        leaves: controls.leaves,
        bounds,
        pickers: controls.pickers,
        activated_leaf: controls.activated_leaf,
        focus: None,
    })
}

// The registry remains the source of availability and dispatch for every
// Layout command. The ribbon consolidates the native page sizes and orientations
// into their own labelled, accessible drop-downs rather than seven tiny glyphs.
const LAYOUT_MARGIN_COMMANDS: &[CommandId] = &[CommandId::PageMargins];
const LAYOUT_ORIENTATION_COMMANDS: &[CommandId] = &[CommandId::OrientationPortrait, CommandId::OrientationLandscape];
const LAYOUT_SIZE_COMMANDS: &[CommandId] = &[CommandId::PageSizeLetter, CommandId::PageSizeLegal, CommandId::PageSizeA4, CommandId::PageSizeA5];
const LAYOUT_BREAK_COMMANDS: &[CommandId] = &[CommandId::InsertPagebreak];

fn layout_choice_selected(document: &DocumentWindow, command: CommandId) -> bool {
    match toolbar_action_for_command(command) {
        Some(ToolbarAction::Orientation(value)) => document.page_orientation == value,
        Some(ToolbarAction::PageSize(value)) => document.page_size == Some(value),
        _ => false,
    }
}

fn render_layout_menu(
    document: &DocumentWindow,
    ui: &mut Ui,
    label: &'static str,
    icon: UiIcon,
    arrangement: Arrangement,
    commands: &[CommandId],
    action: &mut Option<ToolbarAction>,
) {
    let state = CommandState::for_document(document);
    let enabled = commands.iter().any(|id| matches!(command_availability(*id, state), Availability::Enabled));
    let menu_memory_id = ui.scope_id().with(("layout-popup", label));
    let previous_id = ui.ctx().data(|d| d.get_temp::<egui::Id>(menu_memory_id));
    let expanded = previous_id.is_some_and(|id| egui::ComboBox::is_open(ui.ctx(), id));
    // Disable the control once, not both the scope and its child: the
    // second disabled painter would halve the already-muted icon contrast.
    let shown = with_ribbon_glyphs(ui, |ui| {
        Button::new(i18n::t(label))
            .icon(icons::spec(icon))
            .trailing_icon(icons::spec(UiIcon::ChevronDown))
            .variant(Variant::GHOST)
            .size(if arrangement == Arrangement::Inline { ControlSize::Md } else { ControlSize::Sm })
            .enabled(enabled)
            .arrangement(arrangement)
            .popup(PopupKind::Menu)
            .expanded(expanded)
            .show(ui)
    });
    let activated = shown.clicked();
    let response = shown.response;
    remember_ribbon_combo(document, ui.ctx(), response.id);
    ui.ctx().data_mut(|d| d.insert_temp(menu_memory_id, response.id));
    if !enabled {
        egui::Popup::close_id(ui.ctx(), response.id.with("popup"));
        if let Some(command) = commands.first() {
            let _ = office::disabled_tip(response, &command_tooltip(*command, state));
        }
        return;
    }
    let mut picked = false;
    egui::Popup::menu(&response).open_memory(activated.then_some(egui::SetOpenCommand::Toggle)).width(150.0).show(|ui| {
        for command in commands {
            let available = matches!(command_availability(*command, state), Availability::Enabled);
            let selected = layout_choice_selected(document, *command);
            let item = ui.add_enabled_ui(available, |ui| ui.selectable_label(selected, i18n::t(command_spec(*command).label)));
            if item.inner.clicked() && available {
                *action = toolbar_action_for_command(*command);
                picked = true;
                ui.close();
            }
            let _ = office::tip(item.response, available, &command_tooltip(*command, state));
        }
    });
    if picked {
        egui::Popup::close_id(ui.ctx(), response.id.with("popup"));
    }
}

fn render_page_setup(document: &DocumentWindow, ui: &mut Ui, action: &mut Option<ToolbarAction>) {
    let tokens = theme::tokens(ui);
    office::ribbon_group(ui, tokens, i18n::t("Page Setup"), |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, theme::spacing::XS);
            // The disabled Margins affordance has the same labelled dropdown
            // treatment, with its existing truthful backend reason.
            render_layout_menu(document, ui, "Margins", UiIcon::PageMargins, Arrangement::Stacked, LAYOUT_MARGIN_COMMANDS, action);
            // The menu's pictogram is stable across document state. A portrait
            // page learned from document extent is selected in the menu itself.
            render_layout_menu(document, ui, "Orientation", UiIcon::Portrait, Arrangement::Stacked, LAYOUT_ORIENTATION_COMMANDS, action);
            render_layout_menu(document, ui, "Size", UiIcon::PageSize, Arrangement::Stacked, LAYOUT_SIZE_COMMANDS, action);
            render_layout_menu(document, ui, "Breaks", UiIcon::PageBreak, Arrangement::Inline, LAYOUT_BREAK_COMMANDS, action);
        });
    });
}

// Insert keeps the actual registry and engine capabilities. The quick table
// grid is only a second UI entry to the existing validated insert_table path.
const TABLE_GRID_COLUMNS: u32 = 10;
const TABLE_GRID_ROWS: u32 = 8;
const TABLE_GRID_CELL: f32 = 22.0;

#[derive(Clone, Copy)]
struct InsertTableMenuState {
    trigger: egui::Id,
    epoch: u64,
}

fn insert_table_menu_id(document: &DocumentWindow) -> egui::Id {
    egui::Id::unique(("insert-table-menu", &document.session_id))
}

fn insert_table_popup_open(document: &DocumentWindow, ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<InsertTableMenuState>(insert_table_menu_id(document))).is_some_and(|state| egui::ComboBox::is_open(ctx, state.trigger))
}

fn insert_table_input_owned(document: &DocumentWindow, ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(insert_table_menu_id(document).with("owned-input"))).unwrap_or(false)
}

fn table_dimension_label(columns: u32, rows: u32) -> String {
    i18n::tf("Insert table: {columns} columns, {rows} rows", &[("columns", &columns.to_string()), ("rows", &rows.to_string())])
}

fn table_preview_label(columns: u32, rows: u32) -> String {
    i18n::tf("{columns} × {rows} Table", &[("columns", &columns.to_string()), ("rows", &rows.to_string())])
}

fn render_table_grid(ui: &mut Ui, keyboard_open: bool, action: &mut Option<ToolbarAction>) {
    let tokens = theme::tokens(ui);
    let width = TABLE_GRID_COLUMNS as f32 * TABLE_GRID_CELL;
    let height = TABLE_GRID_ROWS as f32 * TABLE_GRID_CELL;
    let (heading_rect, heading_response) = ui.allocate_exact_size(egui::vec2(width, 22.0), egui::Sense::hover());
    let (grid, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let cell_id = |columns, rows| ui.make_persistent_id(("table-grid-cell", columns, rows));
    let focused = (1..=TABLE_GRID_ROWS)
        .find_map(|rows| (1..=TABLE_GRID_COLUMNS).find_map(|columns| ui.memory(|m| m.has_focus(cell_id(columns, rows))).then_some((columns, rows))));
    let direction = ui.input_mut(|input| {
        [egui::Key::ArrowLeft, egui::Key::ArrowRight, egui::Key::ArrowUp, egui::Key::ArrowDown]
            .into_iter()
            .find(|key| input.consume_key(egui::Modifiers::NONE, *key))
    });
    let tab_to_dialog = focused.is_some() && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
    let keyboard_target = if let Some(direction) = direction {
        let (columns, rows) = focused.unwrap_or((1, 1));
        Some(match direction {
            egui::Key::ArrowLeft => (columns.saturating_sub(1).max(1), rows),
            egui::Key::ArrowRight => ((columns + 1).min(TABLE_GRID_COLUMNS), rows),
            egui::Key::ArrowUp => (columns, rows.saturating_sub(1).max(1)),
            egui::Key::ArrowDown => (columns, (rows + 1).min(TABLE_GRID_ROWS)),
            _ => (columns, rows),
        })
    } else if keyboard_open {
        Some((1, 1))
    } else {
        None
    };
    if direction.is_some() || tab_to_dialog {
        // Consume the menu navigation once, not again in egui's end-pass focus move.
        ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
    }
    let hover = ui.input(|input| input.pointer.hover_pos()).filter(|pos| grid.contains(*pos)).map(|pos| {
        (
            (((pos.x - grid.left()) / TABLE_GRID_CELL).floor() as u32 + 1).min(TABLE_GRID_COLUMNS),
            (((pos.y - grid.top()) / TABLE_GRID_CELL).floor() as u32 + 1).min(TABLE_GRID_ROWS),
        )
    });
    // A stationary mouse must not override a keyboard/AT dimension after
    // the arrow event has ended. Switch preview modality only on new input.
    let preview_id = ui.scope_id().with("table-grid-keyboard-preview");
    let keyboard_focus_event = ui.input(|input| {
        input
            .events
            .iter()
            .any(|event| matches!(event, egui::Event::AccessKitActionRequest(request) if request.action == egui::accesskit::Action::Focus))
    }) && focused.is_some();
    let pointer_moved =
        ui.input(|input| input.events.iter().any(|event| matches!(event, egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. })));
    let keyboard_preview = ui.ctx().data_mut(|data| {
        let previous = data.get_temp::<bool>(preview_id).unwrap_or(false);
        let current = if keyboard_target.is_some() || keyboard_focus_event {
            true
        } else if pointer_moved {
            false
        } else {
            previous
        };
        data.insert_temp(preview_id, current);
        current
    });
    let preview = if keyboard_preview { keyboard_target.or(focused).or(hover) } else { hover.or(focused) };
    let heading = preview.map_or_else(|| i18n::t("Insert Table").to_owned(), |(columns, rows)| table_preview_label(columns, rows));
    ui.painter().text(
        heading_rect.left_center(),
        egui::Align2::LEFT_CENTER,
        &heading,
        egui::FontId::proportional(theme::font::LABEL),
        tokens.text_primary,
    );
    heading_response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &heading));
    for rows in 1..=TABLE_GRID_ROWS {
        for columns in 1..=TABLE_GRID_COLUMNS {
            let origin = grid.min + egui::vec2((columns - 1) as f32 * TABLE_GRID_CELL, (rows - 1) as f32 * TABLE_GRID_CELL);
            let rect = egui::Rect::from_min_size(origin, egui::vec2(TABLE_GRID_CELL, TABLE_GRID_CELL));
            let response = ui.interact(rect, cell_id(columns, rows), egui::Sense::click());
            let label = table_dimension_label(columns, rows);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label));
            if keyboard_target == Some((columns, rows)) {
                response.request_focus();
            }
            let selected = preview.is_some_and(|(c, r)| columns <= c && rows <= r);
            let fill = if selected { tokens.selected } else { tokens.raised };
            let line = if response.has_focus() || selected { tokens.focus_ring } else { tokens.table_grid_border };
            ui.painter().rect(
                rect.shrink(1.5),
                1.0,
                fill,
                egui::Stroke::new(if response.has_focus() { 1.5 } else { 1.0 }, line),
                egui::StrokeKind::Inside,
            );
            if response.clicked() && action.is_none() {
                *action = Some(ToolbarAction::InsertTableSize { columns, rows });
                ui.close();
            }
        }
    }
    ui.separator();
    let dialog = ui.button(i18n::t("Insert Table…"));
    if tab_to_dialog {
        dialog.request_focus();
    }
    if dialog.clicked() && action.is_none() {
        *action = Some(ToolbarAction::InsertTableDialog);
        ui.close();
    }
}

fn render_insert_table_menu(document: &DocumentWindow, ui: &mut Ui, action: &mut Option<ToolbarAction>) {
    let state = CommandState::for_document(document);
    let enabled = matches!(command_availability(CommandId::InsertTable, state), Availability::Enabled);
    let id = insert_table_menu_id(document);
    let old = ui.ctx().data(|d| d.get_temp::<InsertTableMenuState>(id));
    let expanded = old.is_some_and(|s| egui::ComboBox::is_open(ui.ctx(), s.trigger));
    let shown = with_ribbon_glyphs(ui, |ui| {
        Button::new(i18n::t("Table"))
            .icon(icons::spec(icons::for_command(CommandId::InsertTable)))
            .trailing_icon(icons::spec(UiIcon::ChevronDown))
            .variant(Variant::GHOST)
            .size(ControlSize::Sm)
            .enabled(enabled)
            .arrangement(Arrangement::Stacked)
            .popup(PopupKind::Menu)
            .expanded(expanded)
            .show(ui)
    });
    let activated = shown.clicked();
    let response = shown.response;
    remember_ribbon_combo(document, ui.ctx(), response.id);
    if !enabled {
        egui::Popup::close_id(ui.ctx(), response.id.with("popup"));
        let _ = office::disabled_tip(response, &command_tooltip(CommandId::InsertTable, state));
        return;
    }
    let capture = ui.ctx().data_mut(|d| {
        let key = id.with("capture-open");
        let capture = d.get_temp::<bool>(key).unwrap_or(false);
        d.remove::<bool>(key);
        capture
    });
    let was_open = egui::ComboBox::is_open(ui.ctx(), response.id);
    let escape = ui.input(|input| input.key_pressed(egui::Key::Escape));
    let epoch = old.map_or(0, |s| s.epoch).wrapping_add(u64::from((activated || capture) && !was_open));
    ui.ctx().data_mut(|d| d.insert_temp(id, InsertTableMenuState { trigger: response.id, epoch }));
    if escape {
        egui::Popup::close_id(ui.ctx(), response.id.with("popup"));
        if was_open {
            response.request_focus();
        }
    } else {
        let keyboard_open = activated && !was_open && !response.clicked_by(egui::PointerButton::Primary);
        let command = if capture { Some(egui::SetOpenCommand::Bool(true)) } else { activated.then_some(egui::SetOpenCommand::Toggle) };
        egui::Popup::menu(&response).open_memory(command).width(TABLE_GRID_COLUMNS as f32 * TABLE_GRID_CELL).show(|ui| {
            ui.push_id(("table-grid", epoch), |ui| render_table_grid(ui, keyboard_open, action));
        });
    }
    if action.is_some() {
        egui::Popup::close_id(ui.ctx(), response.id.with("popup"));
    }
    if was_open || activated || capture || egui::ComboBox::is_open(ui.ctx(), response.id) {
        ui.ctx().data_mut(|d| d.insert_temp(id.with("owned-input"), true));
    }
    let _ = office::tip(response, true, &command_tooltip(CommandId::InsertTable, state));
}

fn render_insert_tool(document: &DocumentWindow, ui: &mut Ui, id: CommandId, action: &mut Option<ToolbarAction>) {
    let state = CommandState::for_document(document);
    let enabled = matches!(command_availability(id, state), Availability::Enabled);
    let label = i18n::t(command_spec(id).label);
    let shown = with_ribbon_glyphs(ui, |ui| {
        let mut button = Button::new(label)
            .icon(icons::spec(icons::for_command(id)))
            .variant(Variant::GHOST)
            .size(ControlSize::Sm)
            .arrangement(Arrangement::Stacked)
            .enabled(enabled);
        if matches!(id, CommandId::InsertCoverPage | CommandId::InsertBlankPage | CommandId::InsertPagebreak)
            && let Some((first, rest)) = label.split_once(' ')
        {
            button = button.painted(format!("{first}\n{rest}"));
        } else if id == CommandId::InsertPicture {
            // One real local source; do not advertise a fake source dropdown.
            button = button.painted(i18n::t("Pictures"));
        }
        button.show(ui)
    });
    // A popup's click-away gesture must never choose a different Insert tool.
    if shown.clicked() && enabled && !insert_table_input_owned(document, ui.ctx()) {
        *action = toolbar_action_for_command(id);
    }
    let _ = office::tip(shown.response, enabled, &command_tooltip(id, state));
}

fn render_insert_group(document: &DocumentWindow, ui: &mut Ui, group: &crate::commands::RibbonGroup, action: &mut Option<ToolbarAction>) {
    let tokens = theme::tokens(ui);
    office::ribbon_group_centered(ui, tokens, i18n::t(group.label), |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, 2.0);
            for id in group.commands.iter().copied() {
                if id == CommandId::InsertTable {
                    render_insert_table_menu(document, ui, action);
                } else {
                    render_insert_tool(document, ui, id, action);
                }
            }
        });
    });
}

fn render_review_group(document: &DocumentWindow, ui: &mut Ui, group: &crate::commands::RibbonGroup, action: &mut Option<ToolbarAction>) {
    let tokens = theme::tokens(ui);
    let state = CommandState::for_document(document);
    office::ribbon_group_centered(ui, tokens, i18n::t(group.label), |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, 2.0);
            for id in group.commands.iter().copied() {
                let enabled = matches!(command_availability(id, state), Availability::Enabled);
                let label = i18n::t(command_spec(id).label);
                let shown = with_ribbon_glyphs(ui, |ui| {
                    let mut button = Button::new(label)
                        .icon(icons::spec(icons::for_command(id)))
                        .variant(Variant::GHOST)
                        .size(ControlSize::Sm)
                        .arrangement(Arrangement::Stacked)
                        .enabled(enabled);
                    if matches!(id, CommandId::WordCountDialog | CommandId::ReviewTrackChanges)
                        && let Some((first, rest)) = label.split_once(' ')
                    {
                        button = button.painted(format!("{first}\n{rest}"));
                    }
                    button.show(ui)
                });
                if shown.clicked() && enabled {
                    *action = toolbar_action_for_command(id);
                }
                let _ = office::tip(shown.response, enabled, &command_tooltip(id, state));
            }
        });
    });
}

// View uses the command registry as its only source of truth. A labelled
// large or inline button still dispatches precisely the existing command.
fn render_view_tool(document: &DocumentWindow, ui: &mut Ui, id: CommandId, arrangement: Arrangement, action: &mut Option<ToolbarAction>) {
    let state = CommandState::for_document(document);
    let enabled = matches!(command_availability(id, state), Availability::Enabled);
    let active = command_active(document, id);
    let label = i18n::t(command_spec(id).label);
    let icon = icons::for_command_active(id, active);
    let shown = with_ribbon_glyphs(ui, |ui| {
        let mut button = Button::new(label)
            .icon(icons::spec(icon))
            .variant(if active { Variant::PRIMARY } else { Variant::GHOST })
            .size(if arrangement == Arrangement::Stacked { ControlSize::Sm } else { ControlSize::Md })
            .selected(active)
            .enabled(enabled)
            .arrangement(arrangement);
        if id == CommandId::ZoomReset {
            // The existing reset action is exactly Word's 100% preset.
            button = button.painted("100%");
        }
        button.show(ui)
    });
    if shown.clicked() && enabled {
        *action = toolbar_action_for_command(id);
    }
    let _ = office::tip(shown.response, enabled, &command_tooltip(id, state));
}

fn render_view_switch(document: &DocumentWindow, ui: &mut Ui, id: CommandId, action: &mut Option<ToolbarAction>) {
    let state = CommandState::for_document(document);
    let enabled = matches!(command_availability(id, state), Availability::Enabled);
    let checked = command_active(document, id);
    let shown = pho_ui::choice::Checkbox::new(Bind::given(checked))
        .label(i18n::t(command_spec(id).label))
        .size(ControlSize::Sm)
        .enabled(enabled)
        .id_salt(id as u8)
        .show(ui);
    if enabled && shown.value().copied().unwrap_or(checked) != checked {
        *action = toolbar_action_for_command(id);
    }
    let _ = office::tip(shown.response, enabled, &command_tooltip(id, state));
}

fn render_view_group(document: &DocumentWindow, ui: &mut Ui, group: &crate::commands::RibbonGroup, action: &mut Option<ToolbarAction>) {
    let tokens = theme::tokens(ui);
    office::ribbon_group_centered(ui, tokens, i18n::t(group.label), |ui| {
        // Keep the supported tools named, correctly sized and on the same
        // top lane; individual registry groups continue to page at narrow widths.
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, 2.0);
            match group.label {
                "Views" => {
                    for id in group.commands.iter().copied().take(2) {
                        render_view_tool(document, ui, id, Arrangement::Stacked, action);
                    }
                    ui.vertical(|ui| {
                        for id in group.commands.iter().copied().skip(2) {
                            render_view_tool(document, ui, id, Arrangement::Inline, action);
                        }
                    });
                }
                "Show" => {
                    // Word exposes visibility settings as labelled checkboxes.
                    // The fourth PHO-only setting remains visible in a second column.
                    for commands in group.commands.chunks(3) {
                        ui.vertical(|ui| {
                            // Three compact checkbox rows fit above the
                            // centered caption at the reference 24px pitch.
                            ui.spacing_mut().interact_size.y = 22.0;
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for id in commands {
                                // Craft expands labelled checks in vertical
                                // flow; a horizontal row keeps natural width.
                                ui.horizontal(|ui| render_view_switch(document, ui, *id, action));
                            }
                        });
                    }
                }
                "Zoom" => {
                    if let Some(id) = group.commands.first().copied() {
                        render_view_tool(document, ui, id, Arrangement::Stacked, action);
                    }
                    ui.vertical(|ui| {
                        for id in group.commands.iter().copied().skip(1).take(2) {
                            render_view_tool(document, ui, id, Arrangement::Inline, action);
                        }
                    });
                    ui.vertical(|ui| {
                        for id in group.commands.iter().copied().skip(3) {
                            render_view_tool(document, ui, id, Arrangement::Inline, action);
                        }
                    });
                }
                "Window" | "Page Navigation" => {
                    ui.vertical(|ui| {
                        for id in group.commands.iter().copied() {
                            render_view_tool(document, ui, id, Arrangement::Inline, action);
                        }
                    });
                }
                _ => {
                    for id in group.commands.iter().copied() {
                        render_view_tool(document, ui, id, Arrangement::Stacked, action);
                    }
                }
            }
        });
    });
}

fn render_ribbon_group(
    document: &DocumentWindow,
    ui: &mut Ui,
    group: &crate::commands::RibbonGroup,
    action: &mut Option<ToolbarAction>,
    observe_paragraph: Option<&mut Option<WideParagraphSurface>>,
    balanced_scope: Option<egui::Id>,
) {
    if group.tab == RibbonTab::Insert {
        render_insert_group(document, ui, group, action);
        return;
    }
    if group.tab == RibbonTab::Review {
        render_review_group(document, ui, group, action);
        return;
    }
    if group.tab == RibbonTab::View {
        render_view_group(document, ui, group, action);
        return;
    }
    if group.tab == RibbonTab::Layout && group.label == "Page Setup" {
        render_page_setup(document, ui, action);
        return;
    }
    if group.tab == RibbonTab::Home && group.label == "Clipboard" {
        render_clipboard_group(document, ui, group, action);
        return;
    }
    if group.tab == RibbonTab::Home && group.label == "Styles" {
        let tokens = theme::tokens(ui);
        office::ribbon_group(ui, tokens, i18n::t(group.label), |ui| render_style_gallery(document, ui, action));
        return;
    }
    if group.tab == RibbonTab::Home && group.label == "Editing" {
        let tokens = theme::tokens(ui);
        office::ribbon_group(ui, tokens, i18n::t(group.label), |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, 2.0);
                for command in group.commands {
                    render_horizontal_command(document, ui, *command, action);
                }
            });
        });
        return;
    }
    if group.tab == RibbonTab::Home && group.label == "Font" {
        let _ = render_observed_font_group(document, ui, group, action, false, None);
        return;
    }
    let tokens = theme::tokens(ui);
    let commands = group.commands;
    let combos: Vec<CommandId> = commands.iter().copied().filter(|id| is_combo_command(*id)).collect();
    let mut icons: Vec<CommandId> = commands.iter().copied().filter(|id| !is_combo_command(*id)).collect();
    let is_paragraph = group.tab == RibbonTab::Home && group.label == "Paragraph";
    let launcher = if is_paragraph { Some(("▾", i18n::t("Paragraph dialog launcher"))) } else { None };
    let mut line_spacing = None;
    let mut paragraph_leaves = Vec::new();
    let mut activated_leaf = None;
    let group_receipt = office::ribbon_group_with_launcher_scoped(
        ui,
        tokens,
        i18n::t(group.label),
        |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, theme::spacing::XS);
            if combos.is_empty() && commands.len() <= 4 {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, theme::spacing::XS);
                    for command in commands {
                        render_stacked_command(document, ui, *command, action);
                    }
                });
            } else if !combos.is_empty() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, theme::spacing::XS);
                    for command in &combos {
                        if is_paragraph && observe_paragraph.is_some() && *command == CommandId::LineSpacing {
                            line_spacing = render_combo_control_observed(document, ui, *command, action);
                        } else {
                            render_combo_control(document, ui, *command, action);
                        }
                    }
                    // Keep the existing flattened keyboard/command order;
                    // only the all-fit balanced Paragraph wraps five icons
                    // after LineSpacing instead of leaving twelve below.
                    let take = icons.len().min(if is_paragraph && balanced_scope.is_some() { 5 } else { 2 });
                    for command in icons.drain(..take) {
                        if observe_paragraph.is_some() {
                            if let Some(leaf) = render_compact_command_observed(document, ui, command, action) {
                                paragraph_leaves.push(leaf.id);
                                if leaf.accepted.is_some() {
                                    activated_leaf = Some(leaf);
                                }
                            }
                        } else {
                            render_compact_command(document, ui, command, action);
                        }
                    }
                });
                if !icons.is_empty() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, theme::spacing::XS);
                        for command in icons.drain(..) {
                            if observe_paragraph.is_some() {
                                if let Some(leaf) = render_compact_command_observed(document, ui, command, action) {
                                    paragraph_leaves.push(leaf.id);
                                    if leaf.accepted.is_some() {
                                        activated_leaf = Some(leaf);
                                    }
                                }
                            } else {
                                render_compact_command(document, ui, command, action);
                            }
                        }
                    });
                }
            } else if icons.len() <= 8 {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, theme::spacing::XS);
                    for command in icons {
                        render_compact_command(document, ui, command, action);
                    }
                });
            } else {
                let mid = icons.len() / 2;
                for chunk in [&icons[..mid], &icons[mid..]] {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(theme::spacing::XS, theme::spacing::XS);
                        for command in chunk {
                            render_compact_command(document, ui, *command, action);
                        }
                    });
                }
            }
        },
        launcher,
        balanced_scope,
    );
    if group_receipt.clicked && is_paragraph {
        *action = Some(ToolbarAction::OpenParagraphDialog);
        activated_leaf = None;
    }
    if let Some(observed) = observe_paragraph
        && let Some(line) = line_spacing
    {
        paragraph_leaves.push(line.combo);
        paragraph_leaves.extend(group_receipt.launcher);
        *observed = Some(WideParagraphSurface {
            rect: group_receipt.rect,
            scope: group_receipt.scope,
            balanced_scope,
            balanced_caption: group_receipt.balanced_caption,
            combo: line.combo,
            leaves: paragraph_leaves,
            popup_leaves: line.popup_leaves,
            activated_leaf,
            popup_rect: ui.memory(|m| m.area_rect(line.combo.with("popup"))),
            popup_scope: line.popup_scope,
            focus: None,
        });
    }
}

// Include the actual Home-only placeholders, not just the command registry.
const HOME_EXTRA_GROUPS: [(&str, &str, UiIcon, &str); 4] = [
    ("Voice", "Dictate", UiIcon::Dictate, "Local dictation is not implemented in this prototype; network dictation is out of scope for v1."),
    (
        "Sensitivity",
        "Sensitivity",
        UiIcon::Sensitivity,
        "Sensitivity labels require cloud/tenant services, which are out of scope for this local-first v1.",
    ),
    ("Editor", "Editor", UiIcon::Editor, "Editor suggestions require a local proofing backend and are unavailable offline; no cloud editor is used."),
    ("Add-ins", "Add-ins", UiIcon::AddIns, "Add-ins are disabled in this local-first v1 prototype."),
];

#[derive(Clone, Copy)]
enum RibbonEntry {
    Registered(&'static crate::commands::RibbonGroup),
    Extra(&'static str, &'static str, UiIcon, &'static str),
}

impl RibbonEntry {
    fn label(self) -> &'static str {
        match self {
            Self::Registered(group) => group.label,
            Self::Extra(group, ..) => group,
        }
    }
}

fn ribbon_entries(tab: RibbonTab) -> Vec<RibbonEntry> {
    let mut groups = ribbon_groups(tab).map(RibbonEntry::Registered).collect::<Vec<_>>();
    if tab == RibbonTab::Home {
        groups.extend(HOME_EXTRA_GROUPS.into_iter().map(|(group, label, icon, reason)| RibbonEntry::Extra(group, label, icon, reason)));
    }
    groups
}

fn render_ribbon_entry(document: &DocumentWindow, ui: &mut Ui, entry: RibbonEntry, action: &mut Option<ToolbarAction>) {
    match entry {
        RibbonEntry::Registered(group) => render_ribbon_group(document, ui, group, action, None, None),
        RibbonEntry::Extra(group, label, icon, reason) => {
            let tokens = theme::tokens(ui);
            office::ribbon_group(ui, tokens, i18n::t(group), |ui| render_disabled_placeholder(ui, label, icon, i18n::t(reason)));
        }
    }
}

fn ribbon_separator(ui: &mut Ui) {
    ui.add_space(1.0);
    ui.separator();
    ui.add_space(1.0);
}

#[derive(Clone, PartialEq)]
struct RibbonMeasureKey {
    tab: RibbonTab,
    language: String,
    dark: bool,
    pixels_per_point: f32,
    font_name: &'static str,
    font_size: String,
    color: &'static str,
    highlight: &'static str,
    spacing: LineSpacing,
}

#[derive(Clone)]
struct RibbonWidths {
    key: RibbonMeasureKey,
    groups: Vec<f32>,
    separator: f32,
    balanced_paragraph: Option<(usize, f32)>,
    dense_font: Option<(usize, f32)>,
}

fn measure_ribbon(document: &DocumentWindow, live: &Ui, tab: RibbonTab, entries: &[RibbonEntry]) -> RibbonWidths {
    let key = RibbonMeasureKey {
        tab,
        language: i18n::language().to_owned(),
        dark: live.visuals().dark_mode,
        pixels_per_point: live.ctx().pixels_per_point(),
        font_name: document.format.font_name,
        font_size: font_size_text(document.format.font_size),
        color: document.format.text_color,
        highlight: document.format.highlight,
        spacing: document.format.line_spacing,
    };
    let cache = egui::Id::unique(("ribbon-widths", &document.session_id, tab as u8));
    if let Some(widths) = live.ctx().data(|data| data.get_temp::<RibbonWidths>(cache))
        && widths.key == key
    {
        return widths;
    }

    // A genuinely separate egui context: no live widget IDs, keyboard/pointer/AT events,
    // focus, popups, rendering or document actions can escape this measurement pass.
    // Use the same font definitions and style as the live ribbon, not guessed breakpoints.
    let ctx = egui::Context::default();
    crate::install_runtime(&ctx, crate::decide_frame(), &key.language);
    ctx.set_fonts(live.ctx().fonts(|fonts| fonts.definitions().clone()));
    ctx.set_pixels_per_point(key.pixels_per_point);
    ctx.set_style_of(if key.dark { egui::Theme::Dark } else { egui::Theme::Light }, live.style().clone());
    ctx.set_theme(if key.dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
    let mut groups = Vec::new();
    let mut separator = 0.0;
    let mut balanced_paragraph = None;
    let mut dense_font = None;
    for _ in 0..2 {
        groups.clear();
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(8192.0, 256.0))), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            ui.allocate_ui_with_layout(egui::vec2(8192.0, theme::size::RIBBON - 8.0), Layout::left_to_right(Align::Min), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    for (index, entry) in entries.iter().copied().enumerate() {
                        if index > 0 {
                            let x = ui.cursor().left();
                            ribbon_separator(ui);
                            separator = (ui.cursor().left() - x).max(0.0);
                        }
                        let x = ui.cursor().left();
                        let mut never_dispatch = None;
                        render_ribbon_entry(document, ui, entry, &mut never_dispatch);
                        debug_assert!(never_dispatch.is_none(), "input-free ribbon measure produced an action");
                        groups.push((ui.cursor().left() - x).max(1.0));
                    }
                });
            });
            // Measure the actual alternate group separately in this input-free
            // context; never add a duplicate group to the live tree or change
            // the baseline page packing measurements.
            if tab == RibbonTab::Home
                && let Some((index, RibbonEntry::Registered(group))) = entries.iter().copied().enumerate().find(|(_, e)| e.label() == "Paragraph")
            {
                ui.allocate_ui_with_layout(egui::vec2(8192.0, theme::size::RIBBON - 8.0), Layout::left_to_right(Align::Min), |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        let x = ui.cursor().left();
                        let mut never_dispatch = None;
                        render_ribbon_group(
                            document,
                            ui,
                            group,
                            &mut never_dispatch,
                            None,
                            Some(egui::Id::unique(("measure-balanced-paragraph", &document.session_id))),
                        );
                        debug_assert!(never_dispatch.is_none(), "input-free balanced measure produced an action");
                        let width = ui.cursor().left() - x;
                        balanced_paragraph = (width.is_finite() && width > 0.0).then_some((index, width));
                    });
                });
            }
            if tab == RibbonTab::Home
                && let Some((index, RibbonEntry::Registered(group))) = entries.iter().copied().enumerate().find(|(_, e)| e.label() == "Font")
            {
                ui.allocate_ui_with_layout(egui::vec2(8192.0, theme::size::RIBBON - 8.0), Layout::left_to_right(Align::Min), |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        let x = ui.cursor().left();
                        let mut never_dispatch = None;
                        let _ = render_observed_font_group(
                            document,
                            ui,
                            group,
                            &mut never_dispatch,
                            false,
                            Some(egui::Id::unique(("measure-dense-font", &document.session_id))),
                        );
                        debug_assert!(never_dispatch.is_none(), "input-free dense Font measure produced an action");
                        let width = ui.cursor().left() - x;
                        dense_font = (width.is_finite() && width > 0.0).then_some((index, width));
                    });
                });
            }
        });
        output.textures_delta.clear();
    }
    let measured = RibbonWidths { key, groups, separator, balanced_paragraph, dense_font };
    live.ctx().data_mut(|data| data.insert_temp(cache, measured.clone()));
    measured
}

// Font is an optional substitution after the original page packing and prior
// B1 selection. Never promote a compact page or replace an already selected
// Paragraph layout just to make the new alternate fit.
fn selected_dense_font(measured: &RibbonWidths, row: f32, adaptive: bool, balanced_paragraph: Option<f32>) -> Option<f32> {
    if adaptive {
        return None;
    }
    let (font_index, width) = measured.dense_font?;
    let (paragraph_index, _) = measured.balanced_paragraph?;
    let balanced = balanced_paragraph?;
    let original_font = *measured.groups.get(font_index)?;
    let original_paragraph = *measured.groups.get(paragraph_index)?;
    if font_index == paragraph_index || !width.is_finite() || width <= 0.0 || width >= original_font {
        return None;
    }
    let total = measured.groups.iter().sum::<f32>() + measured.separator * measured.groups.len().saturating_sub(1) as f32;
    let combined = total - original_paragraph + balanced - original_font + width;
    (total <= row && combined <= row).then_some(width)
}

// If everything fits, retain the original wide ribbon. Otherwise pack contiguous whole groups
// into explicit pages, never duplicate a group or include a clipped trailing hit target.
fn ribbon_pages(widths: &[f32], gap: f32, row: f32, pager: f32) -> Vec<std::ops::Range<usize>> {
    if widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32 <= row {
        return std::iter::once(0..widths.len()).collect();
    }
    let capacity = (row - pager).max(1.0);
    let mut pages = Vec::new();
    let mut start = 0;
    let mut used = 0.0;
    for (i, width) in widths.iter().copied().enumerate() {
        if i > start && used + gap + width > capacity {
            pages.push(start..i);
            start = i;
            used = 0.0;
        }
        used += if i == start { width } else { gap + width };
    }
    pages.push(start..widths.len());
    pages
}

#[derive(Clone)]
struct RibbonPage {
    tab: RibbonTab,
    anchor: usize,
    range: std::ops::Range<usize>,
    visible: bool,
    adaptive: bool,
    // Only the independently measured all-fit alternate is selected. Original
    // widths/ranges remain the source of the compact threshold and pager.
    balanced_paragraph: Option<f32>,
    dense_font: Option<f32>,
    row: f32,
    scale: f32,
    widths: Vec<f32>,
    gap: f32,
    language: String,
    epoch: u64,
    nav: [Option<egui::Id>; 2],
    group_focus: Option<egui::Id>,
    // The old route's combo identities are retired on navigation, tab switch and layout change.
    combos: Vec<egui::Id>,
}

fn ribbon_page_id(document: &DocumentWindow) -> egui::Id {
    egui::Id::unique(("ribbon-page", &document.session_id))
}

fn ribbon_combo_id(document: &DocumentWindow) -> egui::Id {
    ribbon_page_id(document).with("combos")
}

fn remember_ribbon_combo(document: &DocumentWindow, ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|data| {
        let mut ids = data.get_temp::<Vec<egui::Id>>(ribbon_combo_id(document)).unwrap_or_default();
        if !ids.contains(&id) {
            ids.push(id);
            data.insert_temp(ribbon_combo_id(document), ids);
        }
    });
}

fn dismiss_ribbon_combos(ctx: &egui::Context, ids: &[egui::Id]) -> bool {
    let mut was_open = false;
    for id in ids {
        if egui::ComboBox::is_open(ctx, *id) {
            was_open = true;
            egui::Popup::close_id(ctx, id.with("popup"));
        }
    }
    was_open
}

fn adaptive_ribbon_popup_open(document: &DocumentWindow, ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document))).is_some_and(|page| {
        page.visible
            && (page.adaptive || matches!(page.tab, RibbonTab::Layout | RibbonTab::Insert))
            && page.combos.iter().any(|id| egui::ComboBox::is_open(ctx, *id))
    })
}

fn retire_ribbon_page(document: &mut DocumentWindow, ctx: &egui::Context) {
    if let Some(mut page) = ctx.data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document)))
        && page.visible
    {
        document.ribbon_navigation_input |= dismiss_ribbon_combos(ctx, &page.combos);
        for id in page.nav.into_iter().flatten().chain(page.group_focus) {
            if ctx.memory(|memory| memory.has_focus(id)) {
                document.ribbon_navigation_input = true;
                ctx.memory_mut(|memory| memory.surrender_focus(id));
            }
        }
        page.visible = false;
        page.anchor = 0;
        page.epoch = page.epoch.wrapping_add(1);
        page.combos.clear();
        page.nav = [None; 2];
        page.group_focus = None;
        ctx.data_mut(|data| {
            data.insert_temp(ribbon_page_id(document), page);
            data.remove::<Vec<egui::Id>>(ribbon_combo_id(document));
        });
    }
}

// Compact widths use a labelled inline pager instead of copying individual command handlers
// into an overflow menu. The original full group is rendered on its selected page.
fn render_ribbon(
    document: &mut DocumentWindow,
    ui: &mut Ui,
    tab: RibbonTab,
    action: &mut Option<ToolbarAction>,
    display: RibbonDisplay,
    retiring: bool,
    (wide_paragraph, wide_font, wide_clipboard, root_paste_origin): (
        &mut WideParagraphInputFrame,
        &mut WideFontInputFrame,
        &mut WideClipboardInputFrame,
        &mut Option<RootRibbonPasteOrigin>,
    ),
) -> Option<RibbonDisplay> {
    let tokens = theme::tokens(ui);
    let entries = ribbon_entries(tab);
    let measured = measure_ribbon(document, ui, tab, &entries);
    let mut chosen = None;
    office::ribbon_surface(ui, tokens, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            let content_height = (theme::size::RIBBON - 8.0).max(48.0);
            let row = (ui.available_width() - 24.0).max(120.0);
            // Two named compact 24pt arrows preserve the full Styles gallery at 640pt.
            let pager_width = 32.0;
            let pages = ribbon_pages(&measured.groups, measured.separator, row, pager_width);
            let adaptive = pages.len() > 1 || measured.groups.iter().any(|w| *w > row);
            let balanced_paragraph = (!adaptive).then_some(measured.balanced_paragraph).flatten().and_then(|(index, width)| {
                let total = measured.groups.iter().sum::<f32>() + measured.separator * measured.groups.len().saturating_sub(1) as f32;
                (total - measured.groups[index] + width <= row).then_some(width)
            });
            let dense_font = selected_dense_font(&measured, row, adaptive, balanced_paragraph);
            let previous = ui.ctx().data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document)));
            let anchor = previous.as_ref().filter(|p| p.tab == tab && p.visible).map_or(0, |p| p.anchor);
            let page_index = pages.iter().position(|r| r.contains(&anchor)).unwrap_or(0);
            let range = pages[page_index].clone();
            let changed = previous.as_ref().is_some_and(|p| {
                p.tab != tab
                    || !p.visible
                    || p.adaptive != adaptive
                    || p.balanced_paragraph != balanced_paragraph
                    || p.dense_font != dense_font
                    || (balanced_paragraph.is_some() && (p.scale != measured.key.pixels_per_point || wide_paragraph.route.surface.is_none()))
                    || (dense_font.is_some() && (p.scale != measured.key.pixels_per_point || wide_font.route.surface.is_none()))
                    || p.range != range
                    || p.language != measured.key.language
                    || (adaptive
                        && (p.row != row || p.scale != measured.key.pixels_per_point || p.widths != measured.groups || p.gap != measured.separator))
                    || retiring
            });
            let epoch = if changed { previous.as_ref().map_or(1, |p| p.epoch.wrapping_add(1)) } else { previous.as_ref().map_or(0, |p| p.epoch) };
            let old_nav_focus = previous
                .as_ref()
                .and_then(|p| p.nav.iter().position(|id| id.is_some_and(|id| ui.memory(|m| m.has_focus(id) || m.had_focus_last_frame(id)))));
            let popup_dismissal =
                previous.as_ref().filter(|p| p.adaptive || matches!(p.tab, RibbonTab::Layout | RibbonTab::Insert)).is_some_and(|p| {
                    p.combos.iter().any(|id| {
                        if !egui::ComboBox::is_open(ui.ctx(), *id) {
                            return false;
                        }
                        let popup_rect = ui.memory(|m| m.area_rect(id.with("popup")));
                        ui.input(|input| {
                            input.key_pressed(egui::Key::Escape)
                            || input.events.iter().any(
                                |event| matches!(event, egui::Event::PointerButton {pos, ..} if popup_rect.is_none_or(|rect| !rect.contains(*pos))),
                            )
                        })
                    })
                });
            if changed && let Some(p) = &previous {
                let closed_popup = dismiss_ribbon_combos(ui.ctx(), &p.combos);
                document.ribbon_navigation_input |= old_nav_focus.is_some() || closed_popup || p.group_focus.is_some();
                if let Some(id) = p.group_focus {
                    ui.memory_mut(|memory| memory.surrender_focus(id));
                }
                if !adaptive || retiring {
                    for id in p.nav.into_iter().flatten() {
                        ui.memory_mut(|memory| memory.surrender_focus(id));
                    }
                }
            }
            ui.ctx().data_mut(|data| data.remove::<Vec<egui::Id>>(ribbon_combo_id(document)));
            let mut ribbon_action = None;
            let mut local_paste_origin = None;
            let mut nav = [None; 2];
            let mut group_focus = None;
            let mut next_anchor = range.start;
            if !adaptive {
                // Exact original layout/IDs for full-width, all-fit ribbons.
                let group_body = ui.allocate_ui_with_layout(egui::vec2(row, content_height), Layout::left_to_right(Align::Min), |ui| {
                    egui::ScrollArea::horizontal()
                        .id_salt(("pho-docs-ribbon-scroll", &document.session_id))
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                for (index, entry) in entries.iter().copied().enumerate() {
                                    if index > 0 {
                                        ribbon_separator(ui);
                                    }
                                    if let RibbonEntry::Registered(group) = entry
                                        && group.tab == RibbonTab::Home
                                        && group.label == "Clipboard"
                                    {
                                        let mut clipboard_action = None;
                                        if let Some(surface) = render_observed_clipboard_group(document, ui, group, &mut clipboard_action, true) {
                                            let leaf = surface.activated_leaf.filter(|leaf| surface.leaves.first() == Some(&leaf.id));
                                            if wide_clipboard.observe(
                                                ui.ctx(),
                                                surface,
                                                changed,
                                                retiring || (document.find_open && !wide_clipboard.route.find_open),
                                                clipboard_action,
                                            ) && clipboard_action.is_some()
                                            {
                                                local_paste_origin =
                                                    (clipboard_action == Some(ToolbarAction::Paste)).then_some(RootRibbonPasteOrigin {
                                                        leaf,
                                                        competing_toolbar: action.is_some() || ribbon_action.is_some(),
                                                    });
                                                ribbon_action = clipboard_action;
                                            }
                                        }
                                    } else if let RibbonEntry::Registered(group) = entry
                                        && group.tab == RibbonTab::Home
                                        && group.label == "Font"
                                    {
                                        let mut font_action = None;
                                        let dense_scope = dense_font.map(|_| egui::Id::unique(("pho-docs-dense-font", &document.session_id, epoch)));
                                        if let Some(surface) = render_observed_font_group(document, ui, group, &mut font_action, true, dense_scope)
                                            && wide_font.observe(
                                                ui.ctx(),
                                                surface,
                                                changed,
                                                retiring || (document.find_open && !wide_font.route.find_open),
                                                font_action,
                                            )
                                            && font_action.is_some()
                                        {
                                            local_paste_origin = None;
                                            ribbon_action = font_action;
                                        }
                                    } else if let RibbonEntry::Registered(group) = entry
                                        && group.tab == RibbonTab::Home
                                        && group.label == "Paragraph"
                                    {
                                        let mut surface = None;
                                        let mut paragraph_action = None;
                                        let balanced_scope = balanced_paragraph
                                            .map(|_| egui::Id::unique(("pho-docs-balanced-paragraph", &document.session_id, epoch)));
                                        render_ribbon_group(document, ui, group, &mut paragraph_action, Some(&mut surface), balanced_scope);
                                        if let Some(surface) = surface
                                            && wide_paragraph.observe(
                                                ui.ctx(),
                                                surface,
                                                changed,
                                                retiring || (document.find_open && !wide_paragraph.route.find_open),
                                                paragraph_action,
                                            )
                                            && paragraph_action.is_some()
                                        {
                                            // Preserve the original group's position in the
                                            // ribbon's normal last-action-wins order.
                                            local_paste_origin = None;
                                            ribbon_action = paragraph_action;
                                        }
                                    } else {
                                        // Preserve the original last-action-wins order,
                                        // including any identical-valued later action.
                                        let mut entry_action = None;
                                        render_ribbon_entry(document, ui, entry, &mut entry_action);
                                        if entry_action.is_some() {
                                            local_paste_origin = None;
                                            ribbon_action = entry_action;
                                        }
                                    }
                                }
                            });
                        });
                });
                // View, Insert and Review focusable controls own navigation keys
                // in the all-fit ribbon just as on an adaptive page.
                if matches!(tab, RibbonTab::View | RibbonTab::Insert | RibbonTab::Review) {
                    group_focus = ui.memory(|memory| memory.focused()).filter(|id| {
                        ui.ctx().read_response(*id).is_some_and(|response| {
                            response.layer_id == ui.layer_id()
                                && group_body.response.rect.contains(response.rect.center())
                                && response.sense.interactive()
                        })
                    });
                    if group_focus.is_some() || ribbon_action.is_some() {
                        document.ribbon_navigation_input = true;
                        document.ribbon_keyboard_capture |= ui.input(|input| {
                            [egui::Key::Enter, egui::Key::Space, egui::Key::Tab, egui::Key::Escape].into_iter().any(|key| input.key_down(key))
                        });
                    }
                }
            } else {
                let content_width = (row - pager_width).max(1.0);
                let group_body = ui.allocate_ui_with_layout(egui::vec2(content_width, content_height), Layout::left_to_right(Align::Min), |ui| {
                    // Reserve this complete column even when the visible page has a short group.
                    // The pager stays in the same right-hand slot on every page.
                    ui.set_min_width(content_width);
                    // Only an unusually oversized single group gets an explicit, visible scrollbar.
                    // At supported minimum widths, the complete group must fit without scrolling.
                    let oversized = range.len() == 1 && measured.groups[range.start] > content_width;
                    let mut draw_groups = |ui: &mut Ui| {
                        if retiring {
                            ui.disable();
                        }
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                            for (i, entry) in entries[range.clone()].iter().copied().enumerate() {
                                if i > 0 {
                                    ribbon_separator(ui);
                                }
                                ui.push_id(("ribbon-group-page", tab as u8, entry.label(), epoch), |ui| {
                                    render_ribbon_entry(document, ui, entry, &mut ribbon_action);
                                });
                            }
                        });
                    };
                    if oversized {
                        egui::ScrollArea::horizontal()
                            .id_salt(("ribbon-oversized", tab as u8, range.start, epoch))
                            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                            .auto_shrink([false, false])
                            .show(ui, draw_groups);
                    } else {
                        draw_groups(ui);
                    }
                });
                group_focus = ui.memory(|memory| memory.focused()).filter(|id| {
                    ui.ctx().read_response(*id).is_some_and(|response| {
                        response.layer_id == ui.layer_id()
                            && group_body.response.rect.contains(response.rect.center())
                            && response.sense.interactive()
                    })
                });
                if group_focus.is_some() || ribbon_action.is_some() {
                    document.ribbon_navigation_input = true;
                    document.ribbon_keyboard_capture |= ui.input(|input| {
                        [egui::Key::Enter, egui::Key::Space, egui::Key::Tab, egui::Key::Escape].into_iter().any(|key| input.key_down(key))
                    });
                }
                ui.allocate_ui_with_layout(egui::vec2(pager_width, content_height), Layout::top_down(Align::Center), |ui| {
                    ui.set_min_width(pager_width);
                    ui.push_id(("ribbon-pager", &document.session_id, tab as u8, epoch), |ui| {
                        let mut navigation = None;
                        let focus_target = old_nav_focus.map(|index| {
                            if index == 0 && page_index == 0 {
                                1
                            } else if index == 1 && page_index + 1 == pages.len() {
                                0
                            } else {
                                index
                            }
                        });
                        for (index, (icon, name, enabled)) in [
                            (UiIcon::Back, "Previous ribbon groups", page_index > 0),
                            (UiIcon::Next, "More ribbon groups", page_index + 1 < pages.len()),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let shown = ui.add_enabled_ui(enabled && !retiring, |ui| {
                                IconButton::new(icons::spec(icon)).label(i18n::t(name)).size(ControlSize::Md).show(ui)
                            });
                            let clicked = shown.inner.clicked();
                            let response = shown.inner.response;
                            nav[index] = Some(response.id);
                            if response.has_focus() || clicked {
                                document.ribbon_navigation_input = true;
                                document.ribbon_keyboard_capture |= ui.input(|input| {
                                    [egui::Key::Enter, egui::Key::Space, egui::Key::Tab, egui::Key::Escape].into_iter().any(|key| input.key_down(key))
                                });
                            }
                            if response.is_pointer_button_down_on() {
                                document.ribbon_pointer_input = true;
                                document.ribbon_pointer_capture = true;
                            }
                            if clicked && enabled && !retiring && navigation.is_none() {
                                navigation = Some(index);
                            }
                            if changed && focus_target == Some(index) && enabled && !retiring {
                                response.request_focus();
                            }
                            let _ = office::tip(response, enabled && !retiring, i18n::t(name));
                        }
                        if let Some(direction) = navigation {
                            next_anchor = pages[if direction == 0 { page_index - 1 } else { page_index + 1 }].start;
                            ui.ctx().request_repaint();
                        }
                    });
                });
            }

            ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
                chosen = ribbon_display_menu(ui, tokens, display);
            });
            let combos = ui.ctx().data(|data| data.get_temp::<Vec<egui::Id>>(ribbon_combo_id(document))).unwrap_or_default();
            if (adaptive || matches!(tab, RibbonTab::Layout | RibbonTab::Insert)) && combos.iter().any(|id| egui::ComboBox::is_open(ui.ctx(), *id)) {
                document.ribbon_navigation_input = true;
                document.ribbon_pointer_input = true;
                document.ribbon_pointer_capture = ui.input(|input| input.pointer.any_down());
            }
            if next_anchor != range.start || retiring || chosen.is_some() || popup_dismissal {
                wide_paragraph.accepted_launcher = false;
                wide_paragraph.pending_craft_activation = None;
                wide_font.accepted_launcher = false;
                wide_font.pending_craft_activation = None;
                wide_clipboard.pending_craft_activation = None;
                if chosen.is_some() || retiring {
                    wide_paragraph.retiring = true;
                    wide_font.retiring = true;
                    wide_clipboard.retiring = true;
                }
                document.ribbon_navigation_input |= dismiss_ribbon_combos(ui.ctx(), &combos);
            } else if !changed && ribbon_action.is_some() {
                // Egui's native CloseOnClick only sees pointer clicks. An accessibility/keyboard
                // choice must retire the exact compact ribbon picker before dispatch as well.
                if adaptive || matches!(tab, RibbonTab::Layout | RibbonTab::Insert) {
                    document.ribbon_navigation_input |= dismiss_ribbon_combos(ui.ctx(), &combos);
                }
                wide_paragraph.accepted_launcher &= ribbon_action == Some(ToolbarAction::OpenParagraphDialog);
                wide_paragraph.pending_craft_activation =
                    wide_paragraph.pending_craft_activation.filter(|(_, accepted)| Some(*accepted) == ribbon_action);
                wide_font.accepted_launcher &= ribbon_action == Some(ToolbarAction::OpenFontDialog);
                wide_font.pending_craft_activation = wide_font.pending_craft_activation.filter(|(_, accepted)| Some(*accepted) == ribbon_action);
                wide_clipboard.pending_craft_activation =
                    wide_clipboard.pending_craft_activation.filter(|(_, accepted)| Some(*accepted) == ribbon_action);
                *root_paste_origin = local_paste_origin;
                *action = ribbon_action;
            } else {
                wide_paragraph.accepted_launcher = false;
                wide_paragraph.pending_craft_activation = None;
                wide_font.accepted_launcher = false;
                wide_font.pending_craft_activation = None;
                wide_clipboard.pending_craft_activation = None;
            }
            // Avoid dispatch of an old ribbon action on the exact navigation/resize frame;
            // a fresh action from the newly laid out group is available on the next frame.
            ui.ctx().data_mut(|data| {
                data.insert_temp(
                    ribbon_page_id(document),
                    RibbonPage {
                        tab,
                        anchor: next_anchor,
                        range,
                        visible: !retiring,
                        adaptive,
                        balanced_paragraph,
                        dense_font,
                        row,
                        scale: measured.key.pixels_per_point,
                        widths: measured.groups.clone(),
                        gap: measured.separator,
                        language: measured.key.language.clone(),
                        epoch,
                        nav,
                        group_focus,
                        combos,
                    },
                )
            });
        });
    });
    chosen
}

fn render_navigation_pane(document: &mut DocumentWindow, ui: &mut Ui) {
    let tokens = theme::tokens(ui);
    ui.add_space(theme::spacing::SM);
    ui.horizontal(|ui| {
        let _ = Icon::new(icons::spec(UiIcon::NavPane)).show(ui);
        ui.label(RichText::new(i18n::t("Navigation")).strong().size(theme::font::TITLE).color(tokens.text_primary));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let refresh = IconButton::new(icons::spec(UiIcon::Refresh)).label(i18n::t("Refresh")).size(ControlSize::Sm).show(ui);
            let clicked = refresh.clicked();
            refresh.response.on_hover_text(i18n::t("Refresh"));
            if clicked {
                if let Err(error) = document.refresh_navigation_outline() {
                    document.handle_error(error);
                } else {
                    paint_if_needed(document);
                }
            }
        });
    });
    ui.label(
        RichText::new(i18n::t("Text outline (bounded, read-only; heading jump is not available in this prototype)."))
            .size(theme::font::CAPTION)
            .color(tokens.text_secondary),
    );
    ui.add_space(theme::spacing::XS);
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
    ui.horizontal(|ui| {
        let _ = Icon::new(icons::spec(UiIcon::StylesPane)).show(ui);
        ui.label(RichText::new(i18n::t("Styles")).strong().size(theme::font::TITLE).color(tokens.text_primary));
    });
    ui.label(RichText::new(i18n::t("Paragraph styles")).size(theme::font::CAPTION).color(tokens.text_secondary));
    ui.add_space(theme::spacing::XS);
    ui.add_enabled_ui(enabled, |ui| {
        for style in ParagraphStyle::ALL {
            let active = document.format.style == style;
            let variant = if active { Variant::PRIMARY } else { Variant::GHOST };
            if icon_text_button(ui, style.label(), UiIcon::ParagraphStyle, variant) {
                *action = Some(ToolbarAction::Style(style));
            }
        }
    });
}

fn show_text_fallback(document: &mut DocumentWindow, ui: &mut Ui, menu: &WindowMenu) -> Option<DocAction> {
    let tokens = theme::tokens(ui);
    let mut window_focus: Option<WindowId> = None;
    let mut leave = false;
    egui::Panel::top(("pho-docs-fallback-top", &document.session_id))
        .exact_size(theme::size::TOP_BAR)
        .show_separator_line(true)
        .frame(egui::Frame::new().fill(tokens.chrome).inner_margin(egui::Margin::symmetric(theme::spacing::SM as i8, 0)))
        .show(ui, |ui| {
            let title_rect = ui.max_rect();
            ui.style_mut().interaction.selectable_labels = false;
            let title_action = office::titlebar_action(ui, title_rect, "doc-fallback");
            let captions = office::app_captions(ui.ctx());
            let (left_inset, right_inset) = office::titlebar_insets(ui.ctx());
            let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
            ui.horizontal_centered(|ui| {
                if let Some((caps, plan)) = &captions
                    && !plan.left().is_empty()
                {
                    office::caption_buttons_for(ui, caps, plan, office::CaptionSide::Left, Some(document.viewport_id), maximized);
                }
                if left_inset > 0.0 {
                    ui.add_space(left_inset);
                }
                let _ = Icon::new(icons::spec(UiIcon::AppMark)).show(ui);
                ui.add(egui::Label::new(RichText::new(&document.name).strong().size(theme::font::TITLE).color(tokens.text_primary)).truncate());
                ui.label(RichText::new(i18n::t("Text mode (read-only)")).size(theme::font::CAPTION).color(tokens.text_secondary));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if right_inset > 0.0 {
                        ui.add_space(right_inset);
                    }
                    if let Some((caps, plan)) = &captions
                        && !plan.right().is_empty()
                    {
                        office::caption_buttons_for(ui, caps, plan, office::CaptionSide::Right, Some(document.viewport_id), maximized);
                    }
                    let _ = ui.menu_button(
                        RichText::new(format!("{} ▾", i18n::t("Window"))).size(theme::font::LABEL).color(tokens.text_primary),
                        |ui| {
                            for entry in menu.entries() {
                                let label = if entry.dirty { format!("{} *", entry.title) } else { entry.title.clone() };
                                if ui.selectable_label(entry.active, label).clicked() {
                                    window_focus = Some(entry.id);
                                }
                            }
                        },
                    );
                });
            });
            let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
            office::apply_titlebar_action(ui.ctx(), Some(document.viewport_id), title_action, maximized);
        });
    egui::Panel::bottom(("pho-docs-fallback-status", &document.session_id))
        .exact_size(theme::size::STATUS_BAR)
        .show_separator_line(true)
        .frame(egui::Frame::new().fill(tokens.chrome).inner_margin(egui::Margin::symmetric(theme::spacing::SM as i8, 0)))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if icon_text_button(ui, i18n::t("Leave text mode"), UiIcon::DraftView, Variant::PRIMARY) {
                    leave = true;
                }
                ui.separator();
                let _ = Icon::new(icons::spec(if document.is_dirty() { UiIcon::Modified } else { UiIcon::Saved })).show(ui);
                ui.label(
                    RichText::new(if document.is_dirty() { i18n::t("Modified") } else { i18n::t("Saved") })
                        .size(theme::font::CAPTION)
                        .color(tokens.text_secondary),
                );
            });
        });
    egui::CentralPanel::default().frame(egui::Frame::new().fill(tokens.frame).inner_margin(egui::Margin::same(theme::spacing::SM as i8))).show(
        ui,
        |ui| {
            ui.add_space(theme::spacing::SM);
            page_card(ui, tokens, |ui| render_text_fallback(document, ui));
        },
    );
    if leave {
        document.leave_text_fallback();
        ui.ctx().request_repaint();
        return None;
    }
    if let Some(target) = window_focus {
        return Some(DocAction::Focus(target));
    }
    let result = show_overlays(document, ui);
    if document_modal_open(document) {
        office::modal_titlebar_overlay(ui.ctx(), Some(document.viewport_id), "doc");
    }
    result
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
            let rich = if selected { RichText::new(text).strong().color(tokens.accent_text) } else { RichText::new(text).color(tokens.text_primary) };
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
        ui.horizontal(|ui| {
            let _ = Icon::new(icons::spec(UiIcon::DraftView)).show(ui);
            ui.label(RichText::new(i18n::t("Text mode (read-only)")).strong().size(theme::font::HEADING).color(tokens.text_primary));
        });
        ui.label(
            RichText::new(i18n::t("Use Up, Down, Page Up, Page Down, Home and End to read lines; Escape leaves Text mode."))
                .size(theme::font::CAPTION)
                .color(tokens.text_secondary),
        );
        ui.add_space(theme::spacing::XS);
        ui.separator();
        render_fallback_lines(ui, &document.fallback_lines, document.fallback_index, scroll_target);
    });
}

/// Horizontal ruler clipping uses the actual rendered page, including
/// scrollbar allocation and horizontal scrolling, rather than guessing its
/// position from the full viewport before the scroll area is laid out.
fn ruler_visible_rect(strip: egui::Rect, page: egui::Rect, viewport: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(strip.left().max(page.left()).max(viewport.left()), strip.top()),
        egui::pos2(strip.right().min(page.right()).min(viewport.right()), strip.bottom()),
    )
}

fn render_ruler(document: &DocumentWindow, ui: &mut Ui, strip: egui::Rect, page: egui::Rect, viewport: egui::Rect) {
    let rect = ruler_visible_rect(strip, page, viewport);
    if !rect.is_positive() {
        return;
    }
    let tokens = theme::tokens(ui);
    let response = ui.interact(rect, egui::Id::unique(("pho-docs-horizontal-ruler-label", &document.session_id)), egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), i18n::t("Ruler")));
    let _ = response.on_hover_text(i18n::t("Ruler (page size geometry from LibreOfficeKit; margin editing is unavailable)"));
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, tokens.raised);
    let baseline = rect.bottom() - 1.0;
    painter.line_segment([egui::pos2(rect.left(), baseline), egui::pos2(rect.right(), baseline)], egui::Stroke::new(1.0, tokens.divider));
    let inch = 96.0 * document.zoom;
    if inch >= 8.0 {
        // Start at the first visible tick. Never iterate over the whole
        // offscreen page when scrolling a long/wide document.
        let first = ((rect.left() - page.left()) / inch).ceil().max(0.0) as usize;
        let mut inches = first;
        let mut x = page.left() + inches as f32 * inch;
        while x <= rect.right() + 0.5 {
            let major = inches.is_multiple_of(4);
            let height = if major { theme::size::RULER * 0.6 } else { theme::size::RULER * 0.32 };
            painter.line_segment(
                [egui::pos2(x, baseline), egui::pos2(x, baseline - height)],
                egui::Stroke::new(1.0, if major { tokens.border } else { tokens.divider }),
            );
            x += inch;
            inches += 1;
        }
    }
    if let Some(metrics) = document.ruler_metrics
        && metrics.page_width > 0.0
    {
        for margin in [metrics.margin1, metrics.margin2] {
            let x = page.left() + (margin / metrics.page_width).clamp(0.0, 1.0) * page.width();
            painter.line_segment([egui::pos2(x, rect.top() + 2.0), egui::pos2(x, baseline)], egui::Stroke::new(1.0, tokens.accent));
        }
    }
}

/// Word-like document scrollbar: full-width, non-overlay thumb, no page fade.
/// This style is deliberately local to the canvas, not menus or other panes.
fn canvas_scroll_style(mut scroll: egui::style::ScrollStyle) -> egui::style::ScrollStyle {
    scroll.floating = false;
    scroll.content_margin = egui::Margin::ZERO;
    scroll.bar_width = theme::size::CANVAS_SCROLL_THUMB;
    scroll.bar_inner_margin = theme::size::CANVAS_SCROLL_GUTTER;
    scroll.bar_outer_margin = theme::size::CANVAS_SCROLL_GUTTER;
    scroll.foreground_color = true;
    scroll.fade.strength = 0.0;
    scroll
}

fn preset_zoom(preset: ZoomPreset, page_width: f32, page_height: f32, available_width: f32, available_height: f32) -> f32 {
    let usable_width = (available_width - theme::size::PAGE_MARGIN_X * 2.0).max(1.0);
    let usable_height = (available_height - theme::size::PAGE_MARGIN_Y * 2.0).max(1.0);
    let width_zoom = usable_width / page_width.max(1.0);
    let zoom = match preset {
        ZoomPreset::PageWidth => width_zoom,
        ZoomPreset::WholePage => width_zoom.min(usable_height / page_height.max(1.0)),
    };
    zoom.clamp(0.5, 3.0)
}

fn canvas_fit_size(available: egui::Vec2, horizontal_ruler: bool, vertical_ruler: bool, scroll: egui::style::ScrollStyle) -> egui::Vec2 {
    let bars = canvas_scroll_style(scroll).allocated_width();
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
    painter.line_segment([egui::pos2(baseline, ruler_rect.top()), egui::pos2(baseline, ruler_rect.bottom())], egui::Stroke::new(1.0, tokens.divider));
    let inch = 96.0 * document.zoom;
    if inch >= 8.0 {
        let mut y = canvas_rect.top();
        let mut inches: usize = 0;
        while y <= ruler_rect.bottom() + 0.5 && inches < 10_000 {
            if y >= ruler_rect.top() - 0.5 {
                let major = inches.is_multiple_of(4);
                let reach = if major { theme::size::RULER * 0.6 } else { theme::size::RULER * 0.32 };
                painter.line_segment(
                    [egui::pos2(baseline, y), egui::pos2(baseline - reach, y)],
                    egui::Stroke::new(1.0, if major { tokens.border } else { tokens.divider }),
                );
            }
            y += inch;
            inches += 1;
        }
    }
}

struct MiniToolbarState {
    pos: egui::Pos2,
    entries: Vec<(CommandId, bool, bool, String)>,
}

fn mini_toolbar_estimate_width(entries: usize) -> f32 {
    // Generous upper bound for icon + label buttons (including Vietnamese labels) plus frame padding.
    entries as f32 * 112.0 + 32.0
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
    let width = mini_toolbar_estimate_width(entries.len());
    let pos = egui::pos2(
        doc_pos.x.clamp(screen.left() + 4.0, (screen.right() - width - 4.0).max(screen.left() + 4.0)),
        (doc_pos.y - 34.0).max(screen.top() + 4.0),
    );
    Some(MiniToolbarState { pos, entries })
}

fn show_mini_toolbar(ctx: &egui::Context, mini: &MiniToolbarState, session_id: &str) -> (egui::Rect, Option<ToolbarAction>) {
    let mut mini_action: Option<ToolbarAction> = None;
    let area = egui::Area::new(egui::Id::unique(("pho-docs-selection-mini-toolbar", session_id)))
        .order(egui::Order::Foreground)
        .fixed_pos(mini.pos)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (id, enabled, active, tooltip) in &mini.entries {
                        let variant = if *active { Variant::PRIMARY } else { Variant::GHOST };
                        let label = i18n::t(command_spec(*id).label);
                        let added = ui.add_enabled_ui(*enabled, |ui| {
                            Button::new(label)
                                .icon(icons::spec(icons::for_command_active(*id, *active)))
                                .variant(variant)
                                .size(ControlSize::Sm)
                                .show(ui)
                        });
                        let clicked = added.inner.clicked();
                        let _ = office::tip(added.response, *enabled, tooltip);
                        if clicked && *enabled {
                            mini_action = toolbar_action_for_command(*id);
                        }
                    }
                });
            });
        });
    (area.response.rect, mini_action)
}

fn render_outline_view(document: &mut DocumentWindow, ui: &mut Ui) {
    let tokens = theme::tokens(ui);
    page_card(ui, tokens, |ui| {
        ui.add_space(theme::spacing::SM);
        ui.horizontal(|ui| {
            let _ = Icon::new(icons::spec(UiIcon::OutlineView)).show(ui);
            ui.label(RichText::new(i18n::t("Outline View")).strong().size(theme::font::HEADING).color(tokens.text_primary));
            let refresh = IconButton::new(icons::spec(UiIcon::Refresh)).label(i18n::t("Refresh")).size(ControlSize::Sm).show(ui);
            let clicked = refresh.clicked();
            refresh.response.on_hover_text(i18n::t("Refresh"));
            if clicked && let Err(error) = document.refresh_navigation_outline() {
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
    });
}

fn render_draft_view(document: &DocumentWindow, ui: &mut Ui) {
    let tokens = theme::tokens(ui);
    page_card(ui, tokens, |ui| {
        ui.add_space(theme::spacing::SM);
        ui.horizontal(|ui| {
            let _ = Icon::new(icons::spec(UiIcon::DraftView)).show(ui);
            ui.label(RichText::new(i18n::t("Draft View")).strong().size(theme::font::HEADING).color(tokens.text_primary));
        });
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
    });
}

fn render_canvas(document: &mut DocumentWindow, ui: &mut Ui, status: &mut StatusCanvasInput) -> Option<DocAction> {
    let ctx = ui.ctx().clone();
    let mut doc_action: Option<DocAction> = None;
    let available = ui.available_size();
    let saved_style = ui.style().clone();
    let tokens = theme::tokens(ui);
    ui.spacing_mut().scroll = canvas_scroll_style(ui.spacing().scroll);
    {
        let visuals = &mut ui.style_mut().visuals;
        visuals.extreme_bg_color = tokens.canvas_scroll_track;
        visuals.widgets.inactive.fg_stroke.color = tokens.canvas_scroll_thumb;
        visuals.widgets.hovered.fg_stroke.color = tokens.canvas_scroll_hover;
        visuals.widgets.active.fg_stroke.color = tokens.canvas_scroll_hover;
    }
    let fit = canvas_fit_size(available, document.ruler_open, document.vertical_ruler_open, ui.spacing().scroll);
    if let Some(preset) = document.zoom_preset {
        document.zoom = preset_zoom(preset, document.document_width_px.max(1) as f32, document.document_height_px.max(1) as f32, fit.x, fit.y);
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
    let horizontal_ruler_strip =
        document.ruler_open.then(|| ui.allocate_exact_size(egui::vec2(ui.available_width(), theme::size::RULER), egui::Sense::hover()).0);
    let mut canvas_rect_for_ruler: Option<egui::Rect> = None;
    let (page_width, _) = document.rendered_extent_px();
    let visible_width = (ui.available_width() - ui.spacing().scroll.allocated_width()).max(1.0);
    let horizontal_overflow = page_width as f32 * document.zoom + 2.0 * theme::size::PAGE_MARGIN_X > visible_width + 0.01;
    // Keep the vertical gutter stable from the first frame. Only show a
    // horizontal scrollbar when a zoomed page actually overflows the fixed
    // gutter, rather than letting an animated bar re-center the page during a click.
    let scroll_output = egui::ScrollArea::new([horizontal_overflow, true])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        .auto_shrink([false, false])
        .horizontal_scroll_bar_label(i18n::t("Horizontal document scroll"))
        .vertical_scroll_bar_label(i18n::t("Vertical document scroll"))
        .show_viewport(ui, |ui, viewport| {
            // The scroll area paints its own track/thumb from the outer style;
            // context menus and mini-toolbar content retain ordinary shell colors.
            ui.style_mut().visuals = saved_style.visuals.clone();
            let tokens = theme::tokens(ui);
            let (extent_width, extent_height) = document.rendered_extent_px();
            let page_size = egui::vec2(extent_width as f32 * document.zoom, extent_height as f32 * document.zoom).max(egui::vec2(1.0, 1.0));
            let viewport_width = ui.available_width().max(1.0);
            let outer_size =
                egui::vec2((page_size.x + theme::size::PAGE_MARGIN_X * 2.0).max(viewport_width), page_size.y + theme::size::PAGE_MARGIN_Y * 2.0);
            let (outer_rect, response) = ui.allocate_exact_size(outer_size, egui::Sense::click_and_drag());
            let page_rect = egui::Rect::from_min_size(
                egui::pos2(outer_rect.left() + ((outer_rect.width() - page_size.x) / 2.0).max(0.0), outer_rect.top() + theme::size::PAGE_MARGIN_Y),
                page_size,
            );
            // The content-space viewport exposes the exact visible page area;
            // the raw engine event router must never treat a scrollbar, ruler
            // or clipped-off page region as a document hit.
            let visible_page = page_rect.intersect(viewport.translate(outer_rect.min.to_vec2()));
            canvas_rect_for_ruler = Some(page_rect);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Document, ui.is_enabled(), i18n::t("Document canvas")));

            let blocked = canvas_input_blocked(document);
            #[cfg(test)]
            tests::root_paste_test_observe_canvas(&ctx, &response, page_rect, blocked);
            let mini_state = if blocked { None } else { mini_toolbar_state(document, page_rect, &ctx) };

            let paper_painter = ui.painter_at(outer_rect);
            // The Word desktop page is a flat square-edged sheet. The border
            // lives outside the tile rectangle, so it cannot cover document pixels.
            paper_painter.rect_filled(page_rect, 0.0, tokens.page);
            let painter = ui.painter_at(page_rect);
            let page_color = tokens.page_recolor.then_some(tokens.page);
            for (index, tile) in document.tiles.iter_mut().enumerate() {
                let texture = tile.texture_id(&ctx, format!("pho-docs-tile-{}-{index}", document.session_id), page_color);
                let min = page_rect.min + egui::vec2(tile.x_px as f32 * document.zoom, tile.y_px as f32 * document.zoom);
                let tile_size = egui::vec2(tile.width as f32 * document.zoom, tile.height as f32 * document.zoom);
                painter.image(
                    texture,
                    egui::Rect::from_min_size(min, tile_size),
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    theme::image_tint(),
                );
            }
            paper_painter.rect_stroke(page_rect, 0.0, egui::Stroke::new(1.0, tokens.page_border), egui::StrokeKind::Outside);
            if response.clicked() {
                response.request_focus();
            }
            status.actual_canvas = Some(response.id);
            if status.restore_paragraph_canvas_focus && !blocked && response.enabled() && ctx.memory(|m| m.focused()).is_none() {
                response.request_focus();
            }
            let mut mini_rect: Option<egui::Rect> = None;
            let mut mini_action: Option<ToolbarAction> = None;
            if let Some(mini) = &mini_state {
                let (rect, action) = show_mini_toolbar(&ctx, mini, &document.session_id);
                mini_rect = Some(rect);
                mini_action = action;
            }
            if !blocked {
                doc_action = process_canvas_input(document, ui, page_rect, visible_page, mini_rect, status);
            }
            if let Some(action) = mini_action {
                let result = apply_toolbar_action(document, action, &ctx);
                if result.is_some() {
                    doc_action = result;
                }
            }
            let mut menu_action: Option<ToolbarAction> = None;
            let read_only = document.read_only_view;
            response.context_menu(|ui| {
                ui.label(RichText::new(i18n::t("Clipboard")).size(theme::font::CAPTION).strong().color(theme::tokens(ui).text_secondary));
                if !read_only {
                    if icon_text_button(ui, i18n::t("Cut"), UiIcon::Cut, Variant::GHOST) {
                        menu_action = Some(ToolbarAction::Cut);
                    }
                    if icon_text_button(ui, i18n::t("Copy"), UiIcon::Copy, Variant::GHOST) {
                        menu_action = Some(ToolbarAction::Copy);
                    }
                    if icon_text_button(ui, i18n::t("Paste"), UiIcon::Paste, Variant::GHOST) {
                        menu_action = Some(ToolbarAction::Paste);
                    }
                    ui.menu_button(i18n::t("Paste options"), |ui| {
                        if button(ui, i18n::t("Keep Text Only"), Variant::GHOST) {
                            menu_action = Some(ToolbarAction::Paste);
                        }
                        let blocked = ui.add_enabled_ui(false, |ui| button(ui, i18n::t("Keep Source Formatting"), Variant::GHOST));
                        let _ = office::disabled_tip(
                            blocked.response,
                            i18n::t("Rich HTML/RTF paste is disabled: it requires a sanitized R3 clipboard backend."),
                        );
                    });
                } else if button(ui, i18n::t("Copy"), Variant::GHOST) {
                    menu_action = Some(ToolbarAction::Copy);
                }
                if icon_text_button(ui, i18n::t("Select All"), UiIcon::SelectAll, Variant::GHOST) {
                    menu_action = Some(ToolbarAction::SelectAll);
                }
            });
            if let Some(action) = menu_action {
                let result = apply_toolbar_action(document, action, &ctx);
                if result.is_some() {
                    doc_action = result;
                }
            }
            if status.root_paste_capture && !blocked && mini_action.is_none() && menu_action.is_none() && !response.context_menu_opened() {
                status.root_paste_canvas = RootPasteCanvas::from_response(&ctx, &response, page_rect);
            }
        });
    // The scrollbar style and paint tokens are scoped to the canvas only.
    *ui.style_mut() = (*saved_style).clone();
    if let (Some(strip), Some(page)) = (horizontal_ruler_strip, canvas_rect_for_ruler) {
        render_ruler(document, ui, strip, page, scroll_output.inner_rect);
    }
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

fn process_canvas_input(
    document: &mut DocumentWindow,
    ui: &mut Ui,
    rect: egui::Rect,
    visible: egui::Rect,
    blocked_pointer_rect: Option<egui::Rect>,
    status: &mut StatusCanvasInput,
) -> Option<DocAction> {
    let read_only = document.read_only_view;
    let canvas_pressed = !document.ribbon_pointer_input
        && if status.events.is_empty() {
            ui.input(|input| input.pointer.any_pressed() && input.pointer.interact_pos().is_some_and(|pos| visible.contains(pos)))
        } else {
            status.has_canvas_press(visible)
        };
    if canvas_pressed {
        document.ribbon_reveal = false;
    }
    let events = ui.input(|input| input.events.clone());
    let outside_press_id = egui::Id::unique(("pho-docs-canvas-outside-press", &document.session_id));
    let mut outside_press = ui.ctx().data(|data| data.get_temp::<[bool; 5]>(outside_press_id)).unwrap_or_default();
    let tab_popup_owned = ui.ctx().data(|d| d.get_temp::<bool>(compact_tab_input_id(document))).unwrap_or(false);
    let shortcut = if status.blocks_shortcuts() || tab_popup_owned || insert_table_input_owned(document, ui.ctx()) {
        None
    } else {
        ui.input_mut(|input| {
            crate::commands::SHORTCUT_COMMANDS
                .iter()
                .copied()
                .find(|command| shortcut_allowed_in_view(read_only, *command) && consume_shortcut(input, *command))
        })
    };
    if let Some(command) = shortcut {
        return toolbar_action_for_command(command).and_then(|action| apply_toolbar_action(document, action, ui.ctx()));
    }

    for event in events {
        if let egui::Event::PointerButton { pos, button, pressed, .. } = &event {
            let index = *button as usize;
            if *pressed {
                outside_press[index] = !visible.contains(*pos);
            } else if std::mem::take(&mut outside_press[index]) {
                // Do not send a release for a press that started on a scrollbar
                // or an offscreen region, even if it ends over the page.
                continue;
            }
        }
        if status.owns(&event)
            || find_owns_canvas_event(document, &event)
            || (document.ribbon_pointer_input && matches!(&event, egui::Event::PointerButton { .. }))
        {
            continue;
        }
        if let egui::Event::PointerButton { pos, .. } = &event
            && pointer_in_mini_toolbar(*pos, blocked_pointer_rect)
        {
            continue;
        }
        // Read Mode keeps pointer selection (drag) and Copy/Select All shortcuts, but blocks
        // text/IME/paste/key editing and formatting input.
        if read_only
            && !matches!(&event, egui::Event::PointerButton { pos, pressed, .. } if if *pressed { visible.contains(*pos) } else { rect.contains(*pos) })
        {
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
        if document.ribbon_navigation_input
            && matches!(&event, egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Paste(_) | egui::Event::Key { .. })
        {
            continue;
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
            egui::Event::PointerButton { pos, button, pressed, modifiers } if if pressed { visible.contains(pos) } else { rect.contains(pos) } => {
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
    ui.ctx().data_mut(|data| data.insert_temp(outside_press_id, outside_press));
    if !document.ribbon_pointer_input
        && !outside_press[egui::PointerButton::Primary as usize]
        && !status.primary_owned
        && ui.input(|input| input.pointer.primary_down())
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

enum KeyTipRoute {
    File,
    Tab(RibbonTab),
}

fn key_tip_route(key: egui::Key) -> Option<KeyTipRoute> {
    Some(match key {
        egui::Key::F => KeyTipRoute::File,
        egui::Key::H => KeyTipRoute::Tab(RibbonTab::Home),
        egui::Key::I => KeyTipRoute::Tab(RibbonTab::Insert),
        egui::Key::W => KeyTipRoute::Tab(RibbonTab::Draw),
        egui::Key::G => KeyTipRoute::Tab(RibbonTab::Design),
        egui::Key::L => KeyTipRoute::Tab(RibbonTab::Layout),
        egui::Key::R => KeyTipRoute::Tab(RibbonTab::References),
        egui::Key::M => KeyTipRoute::Tab(RibbonTab::Mailings),
        egui::Key::E => KeyTipRoute::Tab(RibbonTab::Review),
        egui::Key::V => KeyTipRoute::Tab(RibbonTab::View),
        egui::Key::Y => KeyTipRoute::Tab(RibbonTab::Help),
        _ => return None,
    })
}

fn key_tip_transition_pending(mut active: bool, events: &[egui::Event]) -> bool {
    for event in events {
        if let egui::Event::Key { key, pressed: true, modifiers, .. } = event {
            if matches!(key, egui::Key::AltLeft | egui::Key::AltRight) {
                active = !active;
            } else if active && modifiers.alt && key_tip_route(*key).is_some() {
                return true;
            } else if active && *key == egui::Key::Escape {
                active = false;
            }
        }
    }
    false
}

fn key_tip_action(document: &mut DocumentWindow, key: egui::Key) -> bool {
    match key_tip_route(key) {
        Some(KeyTipRoute::File) => document.open_backstage(BackstagePage::Home),
        Some(KeyTipRoute::Tab(tab)) => document.active_tab = tab,
        None => return false,
    }
    document.ribbon_reveal = true;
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
    // Synthetic regression only: the actual UI route must not cut if its
    // clipboard offer fails. This never executes in a production build.
    #[cfg(test)]
    if ctx.data_mut(|data| {
        let id = egui::Id::unique("clipboard-probe-one-shot-offer-error");
        let fail = data.get_temp::<bool>(id).unwrap_or(false);
        data.remove::<bool>(id);
        fail
    }) {
        return Err("synthetic clipboard offer failure".into());
    }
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
    let mut choices = [false; 3];
    let title = i18n::t("Recovery draft available");
    let message =
        i18n::tf("A recovery draft exists for {name}. Restore it into the editor, discard it, or keep it for later.", &[("name", &document.name)]);
    let closed = office::confirmation_dialog_shell(ui, title, &mut open, |ui| {
        let tokens = theme::tokens(ui);
        let measuring = pho_ui::runtime::measure::active(ui.ctx());
        office::confirmation_heading(ui, tokens, i18n::t("Restore your recovery draft?"));
        ui.label(egui::RichText::new(&message).color(tokens.text_primary));
        ui.add_space(theme::spacing::MD);
        office::confirmation_metadata(ui, tokens, i18n::t("File name"), &document.name);
        ui.add_space(theme::spacing::MD);
        ui.separator();
        let draw = |ui: &mut Ui, picked: &mut [bool; 3]| {
            *picked = office::confirmation_action_row(
                ui,
                tokens,
                [(i18n::t("Restore"), 70.0), (i18n::t("Discard recovery draft"), 86.0), (i18n::t("Keep draft"), 74.0)],
            );
        };
        if measuring {
            ui.push_id("measuring", |ui| draw(ui, &mut [false; 3]));
        } else {
            draw(ui, &mut choices);
        }
    });
    // Keep/title close wins over any simultaneous destructive action; if two
    // incompatible choices arrive in one pass we require a new deliberate choice.
    match (open && !closed, choices) {
        (false, _) => RecoveryReply::Dismissed,
        (true, [_, _, true]) => RecoveryReply::Keep,
        (true, [true, false, false]) => RecoveryReply::Restore,
        (true, [false, true, false]) => RecoveryReply::Discard,
        _ => RecoveryReply::Open,
    }
}

fn show_unsaved_dialog(document: &DocumentWindow, ui: &mut Ui) -> CloseReply {
    let mut open = true;
    let mut choices = [false; 3];
    let title = i18n::t("Unsaved changes");
    let message = i18n::tf("Save changes to {name} before closing?", &[("name", &document.name)]);
    let destination = if document.is_untitled() {
        i18n::t("Choose a destination when saving.").to_owned()
    } else {
        document.destination_path().parent().map(|path| path.to_string_lossy().into_owned()).unwrap_or_else(|| document.destination_display())
    };
    let closed = office::confirmation_dialog_shell(ui, title, &mut open, |ui| {
        let tokens = theme::tokens(ui);
        let measuring = pho_ui::runtime::measure::active(ui.ctx());
        office::confirmation_heading(ui, tokens, i18n::t("Save your changes to this file?"));
        ui.label(RichText::new(&message).color(tokens.text_primary));
        ui.add_space(theme::spacing::MD);
        office::confirmation_metadata(ui, tokens, i18n::t("File name"), &document.name);
        ui.add_space(theme::spacing::MD);
        office::confirmation_metadata(ui, tokens, i18n::t("Save location"), &destination);
        ui.add_space(theme::spacing::MD);
        ui.separator();
        let draw = |ui: &mut Ui, picked: &mut [bool; 3]| {
            *picked =
                office::confirmation_action_row(ui, tokens, [(i18n::t("Save"), 70.0), (i18n::t("Don't Save"), 86.0), (i18n::t("Cancel"), 70.0)]);
        };
        if measuring {
            ui.push_id("measuring", |ui| draw(ui, &mut [false; 3]));
        } else {
            draw(ui, &mut choices);
        }
    });
    match (open && !closed, choices) {
        (false, _) => CloseReply::Dismissed,
        (true, [_, _, true]) => CloseReply::Picked(UnsavedChoice::Cancel),
        (true, [true, false, false]) => CloseReply::Picked(UnsavedChoice::Save),
        (true, [false, true, false]) => CloseReply::Picked(UnsavedChoice::Discard),
        _ => CloseReply::Open,
    }
}

fn button_icon(label: &str) -> Option<UiIcon> {
    let is = |key: &'static str| label == i18n::t(key);
    if is("Close") || is("Cancel") || is("Remove") {
        Some(UiIcon::Close)
    } else if is("OK") || is("Insert") || is("Keep draft") {
        Some(UiIcon::Check)
    } else if is("Save") {
        Some(UiIcon::Save)
    } else if is("Save As") {
        Some(UiIcon::SaveAs)
    } else if is("Open") || is("Open sample") {
        Some(UiIcon::Open)
    } else if is("Cut") {
        Some(UiIcon::Cut)
    } else if is("Copy") {
        Some(UiIcon::Copy)
    } else if is("Paste") || is("Keep Text Only") || is("Keep Source Formatting") {
        Some(UiIcon::Paste)
    } else if is("Select All") {
        Some(UiIcon::SelectAll)
    } else if is("Refresh") || is("Reset Quick Access Toolbar") || is("Restore as copy") {
        Some(UiIcon::Refresh)
    } else if is("Add") {
        Some(UiIcon::NewBlank)
    } else if is("Create snapshot of saved file") {
        Some(UiIcon::SaveAs)
    } else if is("Previous") {
        Some(UiIcon::Back)
    } else if is("Next") {
        Some(UiIcon::Next)
    } else if is("Find Next") {
        Some(UiIcon::Find)
    } else if is("Replace") || is("Replace All") {
        Some(UiIcon::Replace)
    } else if is("Restore") {
        Some(UiIcon::Refresh)
    } else if is("Discard") {
        Some(UiIcon::DiscardDraft)
    } else if is("Leave text mode") || is("Text mode") {
        Some(UiIcon::DraftView)
    } else {
        None
    }
}

fn button(ui: &mut Ui, label: &str, variant: Variant) -> bool {
    let mut control = Button::new(label.to_owned()).variant(variant).size(ControlSize::Sm);
    if let Some(icon) = button_icon(label) {
        control = control.icon(icons::spec(icon));
    }
    control.show(ui).clicked()
}

fn icon_text_button(ui: &mut Ui, label: &str, icon: UiIcon, variant: Variant) -> bool {
    Button::new(label.to_owned()).icon(icons::spec(icon)).variant(variant).size(ControlSize::Sm).show(ui).clicked()
}

fn options_icon(page: OptionsPage) -> UiIcon {
    match page {
        OptionsPage::General => UiIcon::Options,
        OptionsPage::Display => UiIcon::ThemeLight,
        OptionsPage::Save => UiIcon::Save,
        OptionsPage::Language => UiIcon::Language,
        OptionsPage::Accessibility => UiIcon::FocusMode,
        OptionsPage::Keyboard => UiIcon::Edit,
        OptionsPage::Proofing => UiIcon::Spelling,
        OptionsPage::Advanced => UiIcon::Options,
        OptionsPage::CustomizeRibbon => UiIcon::Filter,
        OptionsPage::AddIns => UiIcon::Help,
        OptionsPage::TrustCenter => UiIcon::Info,
    }
}

fn nav_button(ui: &mut Ui, tokens: theme::Tokens, label: &str, icon: UiIcon, active: bool, enabled: bool, tooltip: &str) -> bool {
    let variant = if active { Variant::PRIMARY } else { Variant::GHOST };
    let response = ui.add_enabled_ui(enabled, |ui| {
        let _ = tokens;
        Button::new(label.to_owned()).icon(icons::spec(icon)).variant(variant).size(ControlSize::Sm).show(ui)
    });
    let _ = office::tip(response.response, enabled, tooltip);
    response.inner.clicked() && enabled
}

fn page_card_metrics(available: f32) -> (f32, f32, f32) {
    let available = available.max(1.0);
    let width = (available - theme::spacing::XXL).clamp(1.0, 920.0);
    let pad = ((available - width) / 2.0).max(0.0);
    let inner = (width - 2.0 * theme::spacing::XL).max(0.0);
    (width, pad, inner)
}

fn page_card(ui: &mut Ui, tokens: theme::Tokens, add: impl FnOnce(&mut Ui)) {
    let (width, pad, inner_width) = page_card_metrics(ui.available_width());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(pad);
        ui.allocate_ui_with_layout(egui::vec2(width, ui.available_height()), Layout::top_down(Align::Min), |ui| {
            egui::Frame::new()
                .fill(tokens.raised)
                .stroke(egui::Stroke::new(1.0, tokens.border))
                .corner_radius(theme::radius::LG)
                .inner_margin(egui::Margin::same(theme::spacing::XL as i8))
                .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 14, spread: 0, color: tokens.shadow })
                .show(ui, |ui| {
                    ui.set_width(inner_width);
                    add(ui);
                });
        });
    });
}

fn page_heading(ui: &mut Ui, tokens: theme::Tokens, text: &str) {
    ui.label(RichText::new(text).strong().size(theme::font::HEADING).color(tokens.text_primary));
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
        assert!(document.ribbon_reveal, "Alt key tab switch reveals Show tabs only ribbon");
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
        document.focus_mode = true;
        document.open_find(false);
        assert!(!document.find_open && !document.find_replace, "Find/Navigation pane is unavailable in compact Focus view");
        document.focus_mode = false;
        document.read_only_view = true;
        document.open_find(true);
        assert!(!document.replace_dialog && !document.find_open, "Replace dialog is unavailable in read-only view");
        document.read_only_view = false;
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
            assert!(matches!(document.save_as(&second_seed, None), Err(EngineError::UnsafePath(_))), "cannot overwrite another window's seed");
            assert!(matches!(document.save_as(&seed, None), Err(EngineError::UnsafePath(_))), "cannot Save As onto the seed itself");
            assert_eq!(fs::read(&second_seed).unwrap_or_default(), second_before);
            assert!(seed.exists() && second_seed.exists());
            document.save_as(&destination, None).unwrap_or_else(|error| panic!("save as: {error}"));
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
            action = process_canvas_input(document, ui, rect, rect, None, &mut StatusCanvasInput::default());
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
            theme: None,
            never_change_page_color: false,
            ribbon_display: state::RibbonDisplay::Always,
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
                render_options_page(ui, &mut page, &prefs, Some(&state_root), &mut status, &options_ctx, &mut ruler_change, true);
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
            render_options_page(ui, &mut page, &prefs, Some(&state_root), &mut status, &options_ctx, &mut ruler_change, true);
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
        assert_eq!(visible_ribbon_tabs(&[]).len(), 10);
        let filtered = visible_ribbon_tabs(&["Review".into(), "Home".into()]);
        assert!(filtered.contains(&RibbonTab::Home) && !filtered.contains(&RibbonTab::Review));
        assert_eq!(filtered.len(), 9);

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
            let _ = render_canvas(document, ui, &mut StatusCanvasInput::default());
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

        let _ = apply_toolbar_action(document, ToolbarAction::OpenFontDialog, &ctx);
        assert!(document.font_dialog);
        let mut output = ctx.run_ui(input.clone(), |ui| {
            let _ = show_font_dialog(document, ui);
        });
        output.textures_delta.clear();
        assert!(document.font_dialog);
        document.font_dialog = false;
        let _ = apply_toolbar_action(document, ToolbarAction::OpenParagraphDialog, &ctx);
        assert!(document.paragraph_dialog);
        let mut output = ctx.run_ui(input.clone(), |ui| {
            let _ = show_paragraph_dialog(document, ui);
        });
        output.textures_delta.clear();
        assert!(document.paragraph_dialog);
        document.paragraph_dialog = false;
        document.options_dialog = true;
        assert!(document_shortcuts_blocked(document));
        let mut output = ctx.run_ui(input.clone(), |ui| {
            let _ = show_options_dialog(document, ui);
        });
        output.textures_delta.clear();
        assert!(document.options_dialog);
        document.options_dialog = false;
        document.replace_dialog = true;
        document.find_replace = true;
        let mut output = ctx.run_ui(input, |ui| {
            let _ = show_replace_dialog(document, ui);
        });
        output.textures_delta.clear();
        assert!(document.replace_dialog);
        document.close_find();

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
        document.font_dialog = true;
        assert!(document_shortcuts_blocked(document));
        document.font_dialog = false;
        document.paragraph_dialog = true;
        assert!(document_shortcuts_blocked(document));
        document.paragraph_dialog = false;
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
        document.font_dialog = true;
        assert!(document_shortcuts_blocked(document) && auxiliary_exit_blocked(document));
        document.font_dialog = false;
        document.paragraph_dialog = true;
        assert!(document_shortcuts_blocked(document) && auxiliary_exit_blocked(document));
        document.paragraph_dialog = false;
        document.options_dialog = true;
        assert!(document_shortcuts_blocked(document) && auxiliary_exit_blocked(document) && canvas_input_blocked(document));
        document.options_dialog = false;
        document.replace_dialog = true;
        assert!(document_shortcuts_blocked(document) && auxiliary_exit_blocked(document));
        document.replace_dialog = false;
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
    #[test]
    fn p5d_preset_zoom_accounts_page_margins_and_rulers() {
        let scroll = egui::style::ScrollStyle::default();
        for (horizontal, vertical) in [(false, false), (true, false), (false, true), (true, true)] {
            let fit = canvas_fit_size(egui::vec2(1100.0, 640.0), horizontal, vertical, scroll);
            let width_zoom = preset_zoom(ZoomPreset::PageWidth, 800.0, 1000.0, fit.x, fit.y);
            assert!(800.0 * width_zoom + 2.0 * theme::size::PAGE_MARGIN_X <= fit.x + 0.01);
            let page_zoom = preset_zoom(ZoomPreset::WholePage, 800.0, 1000.0, fit.x, fit.y);
            assert!(800.0 * page_zoom + 2.0 * theme::size::PAGE_MARGIN_X <= fit.x + 0.01);
            assert!(1000.0 * page_zoom + 2.0 * theme::size::PAGE_MARGIN_Y <= fit.y + 0.01);
        }
    }

    #[test]
    fn p5d_page_card_gutters_and_narrow_widths_stay_inside() {
        for available in [1100.0, 520.0, 360.0, 200.0, 80.0] {
            let (width, pad, inner) = page_card_metrics(available);
            assert!(width + 2.0 * pad <= available + 0.01, "gutter overflow at {available}");
            assert!(inner + 2.0 * theme::spacing::XL <= width + 0.01, "inner width over card at {available}");
            assert!((pad - ((available - width) / 2.0)).abs() < 0.01);
        }
    }

    #[test]
    fn p5d_ruler_layout_aligns_page_edges_when_fit() {
        let strip = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, theme::size::RULER));
        let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 20.0), egui::vec2(883.0, 500.0));
        let page = egui::Rect::from_min_size(egui::pos2(231.5, 39.0), egui::vec2(420.0, 720.0));
        let aligned = ruler_visible_rect(strip, page, viewport);
        assert_eq!(aligned.x_range(), page.x_range());
        let scrolled = egui::Rect::from_min_size(egui::pos2(-90.0, 39.0), egui::vec2(1100.0, 720.0));
        let clipped = ruler_visible_rect(strip, scrolled, viewport);
        assert_eq!(clipped.x_range(), viewport.x_range(), "ruler is clipped to the actual content viewport");
    }

    #[test]
    fn p5d_mini_toolbar_actual_rect_is_blocked_at_edges_including_vietnamese() {
        let _ = i18n::set_language("vi");
        let entries: Vec<(CommandId, bool, bool, String)> =
            [CommandId::Bold, CommandId::Italic, CommandId::Underline, CommandId::Copy, CommandId::Cut]
                .into_iter()
                .map(|id| (id, true, false, i18n::t(command_spec(id).label).to_owned()))
                .collect();
        let state = MiniToolbarState { pos: egui::pos2(120.0, 120.0), entries };
        let ctx = egui::Context::default();
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1100.0, 720.0))), ..Default::default() };
        let mut actual = egui::Rect::NOTHING;
        let mut action = Some(ToolbarAction::Save);
        let mut output = ctx.run_ui(input, |_ui| {
            let (rect, picked) = show_mini_toolbar(&ctx, &state, "mini-test");
            actual = rect;
            action = picked;
        });
        output.textures_delta.clear();
        assert_eq!(action, None);
        assert!(actual.width() > 0.0);
        assert!(actual.width() <= mini_toolbar_estimate_width(state.entries.len()));
        assert!(pointer_in_mini_toolbar(actual.left_center(), Some(actual)));
        assert!(pointer_in_mini_toolbar(actual.right_center(), Some(actual)));
        assert!(pointer_in_mini_toolbar(egui::pos2(actual.right() - 1.0, actual.center().y), Some(actual)));
        assert!(!pointer_in_mini_toolbar(egui::pos2(actual.right() + 1.0, actual.center().y), Some(actual)));
        assert!(!pointer_in_mini_toolbar(egui::pos2(actual.left() - 1.0, actual.center().y), Some(actual)));
        let _ = i18n::set_language("en");
    }

    #[test]
    fn dux1a_slot_requires_real_clearance_and_is_inside_header() {
        let bar = egui::Rect::from_min_size(egui::pos2(8.0, 0.0), egui::vec2(624.0, 40.0));
        let gap = theme::spacing::XS;
        let right = 340.0 + 28.0 + 2.0 * gap;
        assert!(compact_search_slot(bar, 340.0, right - 0.5).is_none());
        assert!(compact_search_slot(bar, 430.0, 410.0).is_none());
        let slot = compact_search_slot(bar, 340.0, right).unwrap_or_else(|| panic!("exact fit"));
        assert_eq!(slot.width(), 28.0);
        assert!(bar.contains_rect(slot) && slot.left() >= 340.0 + gap && slot.right() <= right - gap);
    }

    #[test]
    fn dux1a_named_search_reaches_palette_and_preserves_find_and_source() {
        let dir = TestDir::new("dux1a-entry");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("note.odt", source_bytes());
        let id = workspace.open_path_from_root(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let menu = workspace.window_menu();
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        for language in ["en", "vi"] {
            assert!(i18n::set_language(language));
            for width in [640.0, 900.0, 1100.0, 1366.0, 1920.0] {
                let ctx = dux1a_context();
                let mut time = 0.0;
                let mut frame = |document: &mut DocumentWindow, events| dux1a_frame(&ctx, document, &menu, width, &mut time, events);
                let _ = frame(document, vec![]);
                let tree = dux1a_tree(frame(document, vec![]));
                let (search, rect) = dux1a_search_node(&tree).unwrap_or_else(|| panic!("missing title Search at {width} / {language}"));
                assert!(rect.width() >= 24.0 && rect.height() >= 24.0, "undersized Search: {rect:?}");
                for (id, node) in &tree.nodes {
                    if *id == search {
                        continue;
                    }
                    let relevant = node.role() == egui::accesskit::Role::Button
                        || [Some(i18n::t("Saved")), Some(i18n::t("Modified")), Some(document.name.as_str())].contains(&node.label());
                    if relevant
                        && let Some(b) = node.bounds()
                        && b.y0 < 40.0
                        && b.y1 > b.y0
                        && b.x1 > b.x0
                    {
                        let other = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
                        assert!(!other.intersects(rect), "default Search overlaps {:?}, {other:?}, {rect:?} at {width} / {language}", node.label());
                    }
                }
                let pos = rect.center();
                let _ = frame(document, vec![dux1a_at(search, egui::accesskit::Action::Click)]);
                assert!(document.command_search_open, "AT opens the palette at {width} / {language}");
                let _ = frame(document, vec![dux1a_key(egui::Key::Escape, egui::Modifiers::NONE)]);
                assert!(!document.command_search_open);
                let pointer =
                    |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
                let key = |key, modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
                let _ = frame(document, vec![egui::Event::PointerMoved(pos), pointer(true)]);
                let _ = frame(document, vec![pointer(false)]);
                assert!(document.command_search_open, "pointer at {width} {pos:?}");
                let _ = frame(document, vec![key(egui::Key::Escape, egui::Modifiers::NONE)]);
                assert!(!document.command_search_open, "Escape");
                let _ = frame(document, vec![key(egui::Key::Enter, egui::Modifiers::NONE)]);
                assert!(document.command_search_open, "Enter reopens the focused Search control at {width}");
                document.close_command_search();
                let _ = frame(document, vec![key(egui::Key::Q, egui::Modifiers::ALT)]);
                assert!(document.command_search_open, "Alt+Q still uses the same palette");
                document.close_command_search();
                let _ = frame(document, vec![key(egui::Key::F, egui::Modifiers::COMMAND)]);
                assert!(document.find_open && !document.command_search_open, "Ctrl+F remains text Find");
                document.close_find();
                assert!(!document.is_dirty() && !document.word_count_dialog);
            }
        }
        let _ = i18n::set_language("en");
        assert_eq!(std::fs::read(path).unwrap_or_else(|error| panic!("source: {error}")), source_bytes());
    }

    fn dux1a_frame(
        ctx: &egui::Context,
        document: &mut DocumentWindow,
        menu: &WindowMenu,
        width: f32,
        time: &mut f64,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        *time += 0.045;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 640.0))),
            time: Some(*time),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let _ = show_document(document, ui, menu);
        });
        // This event/geometry harness has no renderer; the separate image capture consumes textures.
        output.textures_delta.clear();
        output
    }

    fn dux1a_tree(output: egui::FullOutput) -> egui::accesskit::TreeUpdate {
        output.platform_output.accesskit_update.unwrap_or_else(|| panic!("missing accessibility tree"))
    }

    fn dux1a_search_node(tree: &egui::accesskit::TreeUpdate) -> Option<(egui::accesskit::NodeId, egui::Rect)> {
        let mut found = tree.nodes.iter().filter_map(|(id, node)| {
            let b = node.bounds()?;
            (node.role() == egui::accesskit::Role::Button && node.label() == Some(i18n::t("Search")) && b.y0 < 48.0)
                .then(|| (*id, egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32))))
        });
        let first = found.next();
        assert!(found.next().is_none(), "titlebar exposes duplicate Search buttons");
        first
    }

    fn dux1a_key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    fn dux1a_at(id: egui::accesskit::NodeId, action: egui::accesskit::Action) -> egui::Event {
        egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
            action,
            target_node: id,
            target_tree: egui::accesskit::TreeId::ROOT,
            data: None,
        })
    }

    fn dux1a_context() -> egui::Context {
        let ctx = egui::Context::default();
        crate::install_runtime(&ctx, crate::decide_frame(), i18n::language());
        crate::icons::install();
        crate::theme::install(&ctx);
        ctx.enable_accesskit();
        ctx
    }

    #[test]
    fn word_style_gallery_previews_keep_distinct_hits_and_disabled_no_spacing() {
        let dir = TestDir::new("word-style-gallery");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("styles.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        document.format.style = ParagraphStyle::Normal;
        let ctx = dux1a_context();
        let mut now = 0.0;
        let mut frame = |events| {
            now += 0.05;
            let mut action = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 160.0))),
                    time: Some(now),
                    events,
                    ..Default::default()
                },
                |ui| render_style_gallery(document, ui, &mut action),
            );
            output.textures_delta.clear();
            (output, action)
        };
        let (output, action) = frame(vec![]);
        assert_eq!(action, None);
        let labels = [
            ParagraphStyle::Normal.label(),
            i18n::t("No Spacing"),
            ParagraphStyle::Heading1.label(),
            ParagraphStyle::Heading2.label(),
            ParagraphStyle::Title.label(),
            ParagraphStyle::Subtitle.label(),
            i18n::t("More styles"),
        ];
        // The actual paint output must show all six sample strings in English
        // without ellipses. A long translated name still has its full AT label.
        for label in &labels[..6] {
            let galley = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == *label => Some(&text.galley),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing painted sample {label}"));
            if i18n::language() == "en" {
                assert!(!galley.elided, "English style preview clipped: {label}");
            }
        }
        let tree = dux1a_tree(output);
        let mut cards = Vec::new();
        for name in labels {
            let node = tree
                .nodes
                .iter()
                .find_map(|(_, n)| (n.role() == egui::accesskit::Role::Button && n.label() == Some(name)).then_some(n))
                .unwrap_or_else(|| panic!("missing card {name}"));
            let b = node.bounds().unwrap_or_else(|| panic!("missing bounds"));
            let rect = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
            assert!((rect.height() - 58.0).abs() < 1.0, "{name}: {rect:?}");
            assert_eq!(node.is_disabled(), name == i18n::t("No Spacing"), "{name}");
            if name == i18n::t("No Spacing") {
                assert!(!node.supports_action(egui::accesskit::Action::Click));
                assert!(node.description().is_some_and(|description| {
                    description.contains(i18n::t("The No Spacing paragraph style is not available in the pinned LibreOfficeKit style set."))
                }));
            }
            cards.push(rect);
        }
        assert!(cards.windows(2).all(|pair| pair[0].right() <= pair[1].left()), "preview hit targets overlap");
        for (index, expected) in [(1, None), (2, Some(ToolbarAction::Style(ParagraphStyle::Heading1))), (6, Some(ToolbarAction::ToggleStylesPane))] {
            let pos = cards[index].center();
            let (_, before) = frame(vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)]);
            assert_eq!(before, None);
            let (_, after) = frame(vec![status_input_button(pos, false)]);
            assert_eq!(after, expected);
        }
        assert!(!document.is_dirty());
    }

    #[test]
    fn word_styles_preview_uses_paper_preference_in_dark_chrome() {
        let dir = TestDir::new("word-dark-style-gallery");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("styles.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        let ctx = dux1a_context();
        for never_change_page_color in [true, false] {
            theme::apply_preference(&ctx, Some("black"), never_change_page_color);
            let mut action = None;
            let mut output = ctx.run_ui(
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 160.0))), ..Default::default() },
                |ui| render_style_gallery(document, ui, &mut action),
            );
            let palette =
                if never_change_page_color { theme::dialog_tokens() } else { theme::Tokens::from_theme(theme::ThemeChoice::Black, false, true) };
            assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect) if (rect.rect.size() - egui::vec2(88.0,58.0)).length() < 0.1 && rect.fill == palette.raised)), "wrong paper preview at preference {never_change_page_color}");
            output.textures_delta.clear();
            assert_eq!(action, None);
        }
    }

    fn dux1b_frame(
        ctx: &egui::Context,
        document: &mut DocumentWindow,
        menu: &WindowMenu,
        width: f32,
        time: &mut f64,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        *time += 0.045;
        let height = if width <= 640.0 {
            480.0
        } else if width <= 900.0 {
            600.0
        } else if width <= 1100.0 {
            800.0
        } else if width <= 1366.0 {
            768.0
        } else {
            1032.0
        };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height))),
            time: Some(*time),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let _ = show_document(document, ui, menu);
        });
        output.textures_delta.clear();
        output
    }
    fn dux1b_leaf_nodes(tree: &egui::accesskit::TreeUpdate) -> Vec<(egui::accesskit::NodeId, String, egui::Rect)> {
        tree.nodes
            .iter()
            .filter_map(|(id, node)| {
                let b = node.bounds()?;
                let name = node
                    .label()
                    .or(node.value())
                    .or_else(|| {
                        // Craft labels its check boxes by relation, not necessarily a
                        // direct label. Include them in the same all-width leaf matrix.
                        node.labelled_by().iter().find_map(|label_id| {
                            tree.nodes.iter().find(|(id, _)| id == label_id).and_then(|(_, label)| label.label().or(label.value()))
                        })
                    })?
                    .to_owned();
                let rect = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
                let is_leaf =
                    matches!(node.role(), egui::accesskit::Role::Button | egui::accesskit::Role::ComboBox | egui::accesskit::Role::CheckBox);
                (is_leaf
                    && rect.top() >= theme::size::TOP_BAR + theme::size::TAB_BAR - 2.0
                    && rect.top() < theme::size::TOP_BAR + theme::size::TAB_BAR + theme::size::RIBBON - 2.0
                    && ![i18n::t("Previous ribbon groups"), i18n::t("More ribbon groups"), i18n::t("Ribbon Display Options")]
                        .contains(&name.as_str()))
                .then_some((*id, name, rect))
            })
            .collect()
    }

    fn dux1b_leaf_signature(tree: &egui::accesskit::TreeUpdate, id: egui::accesskit::NodeId, label: String) -> (String, String, bool, bool) {
        let node = tree.nodes.iter().find(|(node_id, _)| *node_id == id).map(|(_, node)| node).unwrap_or_else(|| panic!("leaf"));
        (label, format!("{:?}", node.role()), node.is_disabled(), node.supports_action(egui::accesskit::Action::Click))
    }

    fn dux1b_named_node(tree: &egui::accesskit::TreeUpdate, name: &'static str) -> Option<(egui::accesskit::NodeId, egui::Rect)> {
        tree.nodes.iter().find_map(|(id, node)| {
            let b = node.bounds()?;
            (node.role() == egui::accesskit::Role::Button && node.label() == Some(i18n::t(name)))
                .then(|| (*id, egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32))))
        })
    }

    fn dux1b_settled_tree(
        ctx: &egui::Context,
        document: &mut DocumentWindow,
        menu: &WindowMenu,
        width: f32,
        time: &mut f64,
    ) -> egui::accesskit::TreeUpdate {
        for _ in 0..2 {
            let _ = dux1b_frame(ctx, document, menu, width, time, vec![]);
        }
        dux1a_tree(dux1b_frame(ctx, document, menu, width, time, vec![]))
    }

    fn dux1c_scaled_search_frame(
        ctx: &egui::Context,
        document: &mut DocumentWindow,
        menu: &WindowMenu,
        width: f32,
        scale: f32,
        time: &mut f64,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        *time += 0.045;
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 640.0))),
            time: Some(*time),
            events,
            ..Default::default()
        };
        input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap_or_else(|| panic!("root viewport")).native_pixels_per_point = Some(scale);
        let mut output = ctx.run_ui(input, |ui| {
            let _ = show_document(document, ui, menu);
        });
        assert_eq!(output.pixels_per_point, scale, "actual DPI");
        output.textures_delta.clear();
        output
    }

    #[test]
    fn dux1c_wide_search_actual_paint_hit_and_neighbours_at_real_dpi() {
        let dir = TestDir::new("dux1c-search-geometry");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("A very long synthetic Vietnamese title with preserved status.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        for custom in [false, true] {
            if custom {
                let mut prefs = doc.prefs.lock().unwrap_or_else(|e| e.into_inner());
                for spec in crate::commands::COMMAND_SPECS {
                    let _ = prefs.add_qat(spec.id);
                }
                assert_eq!(prefs.qat.len(), 12);
                drop(prefs);
                doc.send_key(KeyEventKind::KeyInput, 0x0503, true, 0).unwrap_or_else(|e| panic!("{e}"));
                assert!(doc.is_dirty());
            }
            let qat = doc.qat_commands();
            for language in ["en", "vi"] {
                assert!(i18n::set_language(language));
                for theme_name in ["white", "black", "colorful"] {
                    let choice = theme::ThemeChoice::from_preference(Some(theme_name));
                    let tokens = theme::Tokens::from_theme(choice, true, false);
                    let edge = if theme_name == "black" { 0x75 } else { 0xD6 };
                    assert_eq!(tokens.title_search_border.to_array(), [edge, edge, edge, 0xFF]);
                    let fill = if theme_name == "black" { 0x1F } else { 0xFA };
                    assert_eq!(tokens.sunken.to_array(), [fill, fill, fill, 0xFF]);
                    for scale in [1.0, 1.25] {
                        let ctx = dux1a_context();
                        theme::apply_preference(&ctx, Some(theme_name), true);
                        let mut time = 0.0;
                        let mut wide_id = None;
                        for width in [640.0, 900.0, 1100.0, 1366.0, 1615.0, 1616.0, 1920.0, 3200.0] {
                            let _ = dux1c_scaled_search_frame(&ctx, doc, &menu, width, scale, &mut time, vec![]);
                            let output = dux1c_scaled_search_frame(&ctx, doc, &menu, width, scale, &mut time, vec![]);
                            let painted = output
                                .shapes
                                .iter()
                                .filter_map(|shape| match &shape.shape {
                                    egui::Shape::Rect(r)
                                        if r.fill == tokens.sunken
                                            && r.stroke == egui::Stroke::new(1.0, tokens.title_search_border)
                                            && r.corner_radius == egui::CornerRadius::same(3)
                                            && r.stroke_kind == egui::StrokeKind::Inside =>
                                    {
                                        Some(r.rect)
                                    }
                                    _ => None,
                                })
                                .collect::<Vec<_>>();
                            let tree = dux1a_tree(output);
                            let actual = dux1a_search_node(&tree);
                            if width >= 1616.0 {
                                let (id, hit) = actual.unwrap_or_else(|| panic!("missing wide Search {width}/{language}/{theme_name}/{scale}"));
                                // The panel's separator consumes part of its nominal 40pt height.
                                // Compare against the actual registered titlebar, not the nominal band.
                                let bar = ctx
                                    .interactive_rects_last_pass()
                                    .into_iter()
                                    .find(|r| r.width() >= width - 16.5 && r.height() >= 37.0 && r.top() <= 0.5 && r.bottom() <= 40.5)
                                    .unwrap_or_else(|| panic!("actual titlebar region"));
                                let expected = titlebar_regions(bar, true, 0.0, theme_name == "colorful").search;
                                assert_eq!(hit, expected, "actual named hit {width}/{language}/{theme_name}/{scale}");
                                assert_eq!(painted, vec![hit], "one painted field and identical hit");
                                assert!(ctx.interactive_rects_last_pass().contains(&hit), "actual interactive rect");
                                if let Some(old) = wide_id {
                                    assert_eq!(id, old, "stable wide Search identity across widths");
                                }
                                wide_id = Some(id);
                            } else {
                                assert!(painted.is_empty(), "compact path acquired a wide field");
                                if let Some((_, hit)) = actual {
                                    assert!(hit.width() <= 28.5 && hit.width() >= 24.0);
                                } else {
                                    assert!(custom, "default QAT Search is missing at {width}/{language}");
                                }
                            }
                            if let Some((search, r)) = actual {
                                for (id, n) in &tree.nodes {
                                    if *id == search {
                                        continue;
                                    }
                                    let relevant = n.role() == egui::accesskit::Role::Button
                                        || [Some(i18n::t("Saved")), Some(i18n::t("Modified")), Some(doc.name.as_str())].contains(&n.label());
                                    if relevant
                                        && let Some(b) = n.bounds()
                                        && b.y0 < 40.0
                                        && b.x1 > b.x0
                                        && b.y1 > b.y0
                                    {
                                        let other =
                                            egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
                                        assert!(!other.intersect(r).is_positive(), "Search overlaps {:?}: {other:?}/{r:?}", n.label());
                                    }
                                }
                            }
                            assert_eq!(doc.qat_commands(), qat);
                            assert_eq!(doc.is_dirty(), custom);
                        }
                    }
                }
            }
        }
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
        assert!(i18n::set_language("en"));
    }

    #[test]
    fn dux1c_search_new_edge_clicks_and_stale_blank_drag_are_safe() {
        let dir = TestDir::new("dux1c-search-edges");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("search-edge.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        let to = 1920.0;
        let _ = dux1c_scaled_search_frame(&ctx, doc, &menu, to, 1.25, &mut time, vec![]);
        let tree = dux1a_tree(dux1c_scaled_search_frame(&ctx, doc, &menu, to, 1.25, &mut time, vec![]));
        let (_, target) = dux1a_search_node(&tree).unwrap_or_else(|| panic!("wide target"));
        let legacy = egui::Rect::from_min_max(egui::pos2(775.0, 6.0), egui::pos2(1145.0, 34.0));
        let wm = |output: &egui::FullOutput| {
            output
                .viewport_output
                .values()
                .flat_map(|v| &v.commands)
                .any(|command| matches!(command, egui::ViewportCommand::StartDrag | egui::ViewportCommand::Maximized(_)))
        };
        for pos in [egui::pos2(target.right() - 1.5, target.center().y), egui::pos2(target.center().x, target.bottom() - 1.5)] {
            assert!(target.contains(pos) && !legacy.contains(pos), "actual newly gained field hit");
            let pointer =
                |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            time += 1.0;
            let _ = dux1c_scaled_search_frame(&ctx, doc, &menu, to, 1.25, &mut time, vec![]);
            for events in [vec![egui::Event::PointerMoved(pos), pointer(pos, true)], vec![pointer(pos, false)]] {
                assert!(!wm(&dux1c_scaled_search_frame(&ctx, doc, &menu, to, 1.25, &mut time, events)));
            }
            assert!(doc.command_search_open, "physical click on gained edge opens same Search");
            doc.close_command_search();
            time += 1.0;
            let from = [1366.0, 1500.0, 1540.0, 1580.0, 1615.0]
                .into_iter()
                .find(|width| {
                    for _ in 0..2 {
                        let _ = dux1c_scaled_search_frame(&ctx, doc, &menu, *width, 1.25, &mut time, vec![]);
                    }
                    pos.x < *width - 8.0 && !ctx.interactive_rects_last_pass().iter().any(|r| r.width() < *width * 0.97 && r.contains(pos))
                })
                .unwrap_or_else(|| panic!("no real former blank drag zone for gained edge {pos:?}"));
            let moved = pos + egui::vec2(22.0, 0.0);
            let _ = dux1c_scaled_search_frame(&ctx, doc, &menu, from, 1.25, &mut time, vec![egui::Event::PointerMoved(pos), pointer(pos, true)]);
            assert!(
                wm(&dux1c_scaled_search_frame(&ctx, doc, &menu, from, 1.25, &mut time, vec![egui::Event::PointerMoved(moved)])),
                "blank drag positive control"
            );
            let _ = dux1c_scaled_search_frame(&ctx, doc, &menu, from, 1.25, &mut time, vec![pointer(moved, false)]);
            time += 1.0;
            let _ = dux1c_scaled_search_frame(&ctx, doc, &menu, from, 1.25, &mut time, vec![egui::Event::PointerMoved(pos), pointer(pos, true)]);
            assert!(
                !wm(&dux1c_scaled_search_frame(&ctx, doc, &menu, to, 1.25, &mut time, vec![egui::Event::PointerMoved(moved)])),
                "new field blocks stale title drag"
            );
            assert!(!wm(&dux1c_scaled_search_frame(&ctx, doc, &menu, to, 1.25, &mut time, vec![pointer(moved, false)])));
            doc.close_command_search();
        }
        assert!(!doc.is_dirty());
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    #[test]
    fn dux1b_packing_keeps_whole_groups_in_order_and_wide_path() {
        // View's two additional group containers and Review's Proofing,
        // Comments, Tracking split preserve all original commands.
        assert_eq!(RibbonTab::ALL.iter().map(|t| ribbon_entries(*t).len()).sum::<usize>(), 28);
        assert_eq!(ribbon_pages(&[110.0, 195.0, 250.0, 85.0], 3.0, 700.0, 48.0), vec![0..4]);
        assert_eq!(ribbon_pages(&[110.0, 195.0, 250.0, 85.0], 3.0, 400.0, 48.0), vec![0..2, 2..4]);
        assert_eq!(ribbon_pages(&[541.0, 25.0], 3.0, 600.0, 48.0), vec![0..2]);
        assert_eq!(ribbon_pages(&[541.0, 250.0], 3.0, 600.0, 48.0), vec![0..1, 1..2]);
        for width in [300.0, 640.0, 900.0, 1100.0, 1366.0, 1920.0, 2560.0] {
            let widths = [175.0, 300.0, 340.0, 541.0, 98.0, 65.0, 75.0, 90.0, 70.0];
            let pages = ribbon_pages(&widths, 3.0, width, 50.0);
            assert_eq!(pages.iter().flat_map(|r| r.clone()).collect::<Vec<_>>(), (0..widths.len()).collect::<Vec<_>>());
        }
    }

    #[test]
    fn dux1b_each_existing_leaf_reachable_at_all_supported_widths() {
        let dir = TestDir::new("dux1b-matrix");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("ribbon.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let document = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        for language in ["en", "vi"] {
            assert!(i18n::set_language(language));
            for (theme_name, scale) in [("white", 1.0), ("black", 1.0), ("white", 1.25), ("black", 1.25)] {
                let ctx = dux1a_context();
                theme::apply_preference(&ctx, Some(theme_name), false);
                ctx.set_pixels_per_point(scale);
                let mut time = 0.0;
                for tab in RibbonTab::ALL {
                    document.active_tab = tab;
                    retire_ribbon_page(document, &ctx);
                    let wide = dux1b_settled_tree(&ctx, document, &menu, 3200.0, &mut time);
                    let mut expected =
                        dux1b_leaf_nodes(&wide).into_iter().map(|(id, label, _)| dux1b_leaf_signature(&wide, id, label)).collect::<Vec<_>>();
                    expected.sort();
                    let wide_page = ctx
                        .data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document)))
                        .unwrap_or_else(|| panic!("missing actual ribbon state or named target"));
                    assert!(!wide_page.adaptive, "no fully fitting wide ribbon for {language}/{theme_name}/{tab:?}: {:?}", wide_page.widths);
                    assert!(!expected.is_empty(), "no actual ribbon leaf {tab:?}");
                    for width in [640.0, 900.0, 1100.0, 1366.0, 1920.0] {
                        retire_ribbon_page(document, &ctx);
                        let mut actual = Vec::new();
                        let mut groups = Vec::new();
                        let mut pager_x: Option<f32> = None;
                        for _ in 0..ribbon_entries(tab).len() {
                            let tree = dux1b_settled_tree(&ctx, document, &menu, width, &mut time);
                            let page = ctx
                                .data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document)))
                                .unwrap_or_else(|| panic!("missing actual ribbon state or named target"));
                            let nav = dux1b_named_node(&tree, "More ribbon groups");
                            let nodes = dux1b_leaf_nodes(&tree);
                            let group_width =
                                page.widths[page.range.clone()].iter().sum::<f32>() + page.gap * page.range.len().saturating_sub(1) as f32;
                            assert!(
                                group_width <= page.row - if page.adaptive { 32.0 } else { 0.0 } + 0.5,
                                "oversized group at supported width {language}/{theme_name}/{scale}/{tab:?}/{width}: {:?}, {group_width}",
                                page.range
                            );
                            let hit_rects = ctx.interactive_rects_last_pass();
                            let prev = dux1b_named_node(&tree, "Previous ribbon groups");
                            let card_interior = egui::Rect::from_min_max(
                                egui::pos2(8.5, theme::size::TOP_BAR + theme::size::TAB_BAR + 0.5),
                                egui::pos2(width - 8.5, theme::size::TOP_BAR + theme::size::TAB_BAR + theme::size::RIBBON - 0.5),
                            );
                            let (_, display_options) =
                                dux1b_named_node(&tree, "Ribbon Display Options").unwrap_or_else(|| panic!("actual display options"));
                            assert!(card_interior.contains_rect(display_options), "display options touch or leave card: {display_options:?}");
                            for arrow in [prev, nav].into_iter().flatten() {
                                let rect = arrow.1;
                                assert!(
                                    rect.width() >= 24.0 && rect.height() >= 24.0 && card_interior.contains_rect(rect),
                                    "bad arrow target {rect:?}"
                                );
                            }
                            if let (Some((_, previous)), Some((_, next))) = (prev, nav) {
                                assert!(!previous.intersect(next).is_positive(), "pager targets overlap");
                                let x = next.center().x;
                                assert!((previous.center().x - x).abs() <= 0.6, "pager arrows misaligned: {previous:?} {next:?}");
                                if let Some(first) = pager_x {
                                    assert!(
                                        (first - x).abs() <= 0.6,
                                        "pager moved across pages: {language}/{theme_name}/{tab:?}/{width}/{scale}, {first} vs {x}"
                                    );
                                } else {
                                    pager_x = Some(x);
                                }
                                let (_, display) =
                                    dux1b_named_node(&tree, "Ribbon Display Options").unwrap_or_else(|| panic!("actual display options"));
                                assert!(
                                    next.right() <= display.left() + 0.6 && display.left() - next.right() < 32.0,
                                    "pager not anchored beside display menu: {next:?} {display:?}"
                                );
                            }
                            for (node_id, label, bounds) in &nodes {
                                assert!(
                                    bounds.bottom() <= theme::size::TOP_BAR + theme::size::TAB_BAR + theme::size::RIBBON + 1.0,
                                    "vertical ribbon overflow {label}: {bounds:?}"
                                );
                                let node = tree.nodes.iter().find(|(id, _)| id == node_id).map(|(_, n)| n).unwrap_or_else(|| panic!("missing node"));
                                if !node.is_disabled() && node.supports_action(egui::accesskit::Action::Click) {
                                    assert!(
                                        hit_rects.iter().any(|hit| hit.expand(1.0).contains_rect(*bounds)),
                                        "partially clipped or absent actual hit rect {label}: {bounds:?}"
                                    );
                                }
                                assert!(
                                    card_interior.contains_rect(*bounds),
                                    "ribbon leaf touches or leaves card {label} {bounds:?} at {language}/{theme_name}/{tab:?}/{width}/{scale}, page {:?}",
                                    page.range
                                );
                                if let Some((_, nav)) = nav {
                                    assert!(bounds.right() <= nav.left() + 0.5, "group overlaps pager: {label} {bounds:?} vs {nav:?}");
                                }
                            }
                            actual.extend(nodes.into_iter().map(|(id, label, _)| dux1b_leaf_signature(&tree, id, label)));
                            groups.extend(page.range.clone());
                            if page.range.end == ribbon_entries(tab).len() {
                                break;
                            }
                            let (next, _) = nav.unwrap_or_else(|| panic!("missing labelled More page {tab:?}/{width}"));
                            let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![dux1a_at(next, egui::accesskit::Action::Click)]);
                        }
                        actual.sort();
                        assert_eq!(
                            groups,
                            (0..ribbon_entries(tab).len()).collect::<Vec<_>>(),
                            "group reach {language}/{theme_name}/{scale}/{tab:?}/{width}"
                        );
                        assert_eq!(actual, expected, "leaf reach {language}/{theme_name}/{scale}/{tab:?}/{width}");
                    }
                }
            }
        }
        assert!(!document.is_dirty(), "navigation must not edit document");
        assert_eq!(std::fs::read(source).unwrap_or_else(|e| panic!("source: {e}")), source_bytes());
        assert!(i18n::set_language("en"));
    }

    #[test]
    fn dux1b_navigation_retires_old_leaf_and_does_not_type() {
        let dir = TestDir::new("dux1b-action");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("ribbon.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let document = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        let width = 640.0;
        let tree = dux1b_settled_tree(&ctx, document, &menu, width, &mut time);
        let (next, next_rect) =
            dux1b_named_node(&tree, "More ribbon groups").unwrap_or_else(|| panic!("missing actual ribbon state or named target"));
        let first = ctx
            .data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document)))
            .unwrap_or_else(|| panic!("missing actual ribbon state or named target"));
        assert!(first.adaptive);
        let pos = next_rect.center();
        let pointer = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![egui::Event::PointerMoved(pos), pointer(true)]);
        let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![pointer(false)]);
        let tree = dux1b_settled_tree(&ctx, document, &menu, width, &mut time);
        let current = ctx
            .data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document)))
            .unwrap_or_else(|| panic!("missing actual ribbon state or named target"));
        assert!(current.range.start > first.range.start);
        let (previous, _) =
            dux1b_named_node(&tree, "Previous ribbon groups").unwrap_or_else(|| panic!("missing actual ribbon state or named target"));
        let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![dux1a_at(previous, egui::accesskit::Action::Focus)]);
        let _ = dux1b_frame(
            &ctx,
            document,
            &menu,
            width,
            &mut time,
            vec![dux1a_key(egui::Key::Space, egui::Modifiers::NONE), egui::Event::Text(" ".to_owned())],
        );
        let tree = dux1b_settled_tree(&ctx, document, &menu, width, &mut time);
        let current = ctx
            .data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document)))
            .unwrap_or_else(|| panic!("missing actual ribbon state or named target"));
        assert_eq!(current.range.start, first.range.start);
        assert!(!document.is_dirty(), "pager Space leaked into canvas");
        let (new_next, _) = dux1b_named_node(&tree, "More ribbon groups").unwrap_or_else(|| panic!("missing actual ribbon state or named target"));
        assert_ne!(new_next, next, "retired page identity reused");
        let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![dux1a_at(next, egui::accesskit::Action::Click)]);
        let _ = dux1b_settled_tree(&ctx, document, &menu, width, &mut time);
        let current = ctx
            .data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document)))
            .unwrap_or_else(|| panic!("missing actual ribbon state or named target"));
        assert_eq!(current.range.start, first.range.start, "stale AT page click accepted");
        let _ = dux1b_frame(&ctx, document, &menu, 3200.0, &mut time, vec![dux1a_at(new_next, egui::accesskit::Action::Click)]);
        let wide = dux1b_settled_tree(&ctx, document, &menu, 3200.0, &mut time);
        assert!(dux1b_named_node(&wide, "More ribbon groups").is_none());
        assert_eq!(std::fs::read(source).unwrap_or_else(|e| panic!("source: {e}")), source_bytes());
    }

    #[test]
    fn dux1b_real_font_picker_positive_and_escape_beats_accessibility_result() {
        let dir = TestDir::new("dux1b-combo");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("ribbon.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let document = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        let width = 640.0;
        // Reach the actual Font renderer via the compact pager, not a command-search surrogate.
        for _ in 0..ribbon_entries(RibbonTab::Home).len() {
            let tree = dux1b_settled_tree(&ctx, document, &menu, width, &mut time);
            let page = ctx.data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document))).unwrap_or_else(|| panic!("page"));
            if page.range.contains(&1) {
                break;
            }
            let (next, _) = dux1b_named_node(&tree, "More ribbon groups").unwrap_or_else(|| panic!("next"));
            let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![dux1a_at(next, egui::accesskit::Action::Click)]);
        }
        let initial = document.format.font_name;
        let chosen = FONT_FAMILIES.iter().copied().find(|font| *font != initial).unwrap_or_else(|| panic!("font inventory"));
        for (font, escape, pointer) in [(chosen, false, false), (initial, true, false), (initial, false, true)] {
            let tree = dux1b_settled_tree(&ctx, document, &menu, width, &mut time);
            let page = ctx.data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document))).unwrap_or_else(|| panic!("page"));
            assert!(page.range.contains(&1) && page.adaptive);
            let combo = *page.combos.first().unwrap_or_else(|| panic!("Font family combo"));
            assert!(
                tree.nodes.iter().any(|(id, node)| *id == combo.accesskit_id()
                    && node.role() == egui::accesskit::Role::ComboBox
                    && node.supports_action(egui::accesskit::Action::Click)),
                "Font family combo must be accessible"
            );
            assert!(!egui::ComboBox::is_open(&ctx, combo), "prior chooser must be closed before genuine reopen");
            let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![dux1a_at(combo.accesskit_id(), egui::accesskit::Action::Click)]);
            let tree = dux1b_settled_tree(&ctx, document, &menu, width, &mut time);
            assert!(egui::ComboBox::is_open(&ctx, combo), "actual Font family popup did not open");
            let (target, node) =
                tree.nodes.iter().find(|(_, node)| node.label() == Some(font)).unwrap_or_else(|| panic!("actual font option {font} absent"));
            if pointer {
                let bounds = node.bounds().unwrap_or_else(|| panic!("font option bounds"));
                let pos = egui::pos2(((bounds.x0 + bounds.x1) / 2.0) as f32, ((bounds.y0 + bounds.y1) / 2.0) as f32);
                let popup = ctx.memory(|m| m.area_rect(combo.with("popup"))).unwrap_or_else(|| panic!("actual popup"));
                assert!(popup.contains(pos), "positive font pointer must land inside popup");
                let click =
                    |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
                let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![egui::Event::PointerMoved(pos), click(true)]);
                let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![click(false)]);
            } else {
                let mut events = vec![dux1a_at(*target, egui::accesskit::Action::Click)];
                if escape {
                    events.push(dux1a_key(egui::Key::Escape, egui::Modifiers::NONE));
                }
                let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, events);
                if escape {
                    let _ = dux1b_frame(
                        &ctx,
                        document,
                        &menu,
                        width,
                        &mut time,
                        vec![egui::Event::Key {
                            key: egui::Key::Escape,
                            physical_key: None,
                            pressed: false,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        }],
                    );
                }
            }
            let _ = dux1b_settled_tree(&ctx, document, &menu, width, &mut time);
            assert_eq!(document.format.font_name, if escape { chosen } else { font }, "actual selected font / Escape cancellation");
            assert!(!egui::ComboBox::is_open(&ctx, combo), "accepted or dismissed adaptive chooser must close");
            println!("actual Font picker: selected={font} escape={escape} pointer={pointer}, closed after action");
        }
        assert_eq!(std::fs::read(source).unwrap_or_else(|e| panic!("source: {e}")), source_bytes());
    }

    fn dux1b_trace_counts(path: &Path) -> [usize; 5] {
        let log = fs::read_to_string(path).unwrap_or_else(|e| panic!("trace: {e}"));
        [
            log.lines().filter(|l| *l == "command|.uno:Bold").count(),
            log.lines().filter(|l| l.starts_with("key|")).count(),
            log.lines().filter(|l| l.starts_with("ext_text_input|")).count(),
            log.lines().filter(|l| l.starts_with("mouse|")).count(),
            log.lines().filter(|l| *l == "command|.uno:CharFontName").count(),
        ]
    }

    fn dux1b_font_page(ctx: &egui::Context, document: &mut DocumentWindow, menu: &WindowMenu, time: &mut f64) -> egui::accesskit::TreeUpdate {
        document.active_tab = RibbonTab::Home;
        for _ in 0..ribbon_entries(RibbonTab::Home).len() {
            let tree = dux1b_settled_tree(ctx, document, menu, 640.0, time);
            let page = ctx.data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document))).unwrap_or_else(|| panic!("page"));
            if page.range.contains(&1) {
                return tree;
            }
            let (next, _) = dux1b_named_node(&tree, "More ribbon groups").unwrap_or_else(|| panic!("Font route"));
            let _ = dux1b_frame(ctx, document, menu, 640.0, time, vec![dux1a_at(next, egui::accesskit::Action::Click)]);
        }
        panic!("no Font group");
    }

    fn dux1b_traced_config(dir: &TestDir) -> (EngineConfig, PathBuf) {
        let config = dir.config();
        let bridge = dir.path().join("fake_bridge.py");
        let trace = dir.path().join("requests.log");
        let script = fs::read_to_string(&bridge).unwrap_or_else(|e| panic!("{e}"));
        let marker = "    message = json.loads(payload)\n";
        assert_eq!(script.matches(marker).count(), 1);
        // Instrument just the local synthetic fixture; never capture real document data.
        let replacement = format!(
            "{marker}    with open({:?}, 'a', encoding='utf-8') as trace:\n        print(message.get('type', ''), message.get('command', ''), sep='|', file=trace)\n        if message.get('command') == '.uno:InsertTable': print('table-args|', message.get('args', ''), sep='', file=trace)\n",
            trace.to_string_lossy()
        );
        fs::write(&bridge, script.replace(marker, &replacement)).unwrap_or_else(|e| panic!("{e}"));
        (config, trace)
    }

    #[test]
    fn dux1b_adaptive_leaf_keyboard_dispatch_once_and_stale_routes_do_not_dispatch() {
        let dir = TestDir::new("dux1b-trace");
        let (config, trace) = dux1b_traced_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("ribbon.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let document = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        let tree = dux1b_font_page(&ctx, document, &menu, &mut time);
        let (bold, _) = dux1b_named_node(&tree, "Bold").unwrap_or_else(|| panic!("actual Bold"));
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![dux1a_at(bold, egui::accesskit::Action::Focus)]);
        let tree = dux1b_settled_tree(&ctx, document, &menu, 640.0, &mut time);
        assert_eq!(tree.focus, bold, "actual keyboard focus");
        let before = dux1b_trace_counts(&trace);
        for (idx, key) in [egui::Key::Enter, egui::Key::Space].into_iter().enumerate() {
            let mut events = vec![dux1a_key(key, egui::Modifiers::NONE)];
            if key == egui::Key::Space {
                events.push(egui::Event::Text(" ".to_owned()));
            }
            let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, events);
            let _ = dux1b_frame(
                &ctx,
                document,
                &menu,
                640.0,
                &mut time,
                vec![egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }],
            );
            assert_eq!(
                dux1b_trace_counts(&trace),
                [before[0] + idx + 1, before[1], before[2], before[3], before[4]],
                "keyboard activation leaked or dispatched more than once"
            );
        }
        let settled = dux1b_settled_tree(&ctx, document, &menu, 640.0, &mut time);
        let (bold, _) = dux1b_named_node(&settled, "Bold").unwrap_or_else(|| panic!("Bold"));
        let (next, _) = dux1b_named_node(&settled, "More ribbon groups").unwrap_or_else(|| panic!("More"));
        let expected = dux1b_trace_counts(&trace);
        let _ = dux1b_frame(
            &ctx,
            document,
            &menu,
            640.0,
            &mut time,
            vec![dux1a_at(bold, egui::accesskit::Action::Click), dux1a_at(next, egui::accesskit::Action::Click)],
        );
        let _ = dux1b_settled_tree(&ctx, document, &menu, 640.0, &mut time);
        assert_eq!(dux1b_trace_counts(&trace), expected, "retired leaf dispatched with pager");
        assert!(!ctx.data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document))).unwrap_or_else(|| panic!("page")).range.contains(&1));
        retire_ribbon_page(document, &ctx);
        let tree = dux1b_font_page(&ctx, document, &menu, &mut time);
        let (bold2, _) = dux1b_named_node(&tree, "Bold").unwrap_or_else(|| panic!("Bold"));
        assert_ne!(bold, bold2);
        let (insert, _) = dux1b_named_node(&tree, "Insert").unwrap_or_else(|| panic!("Insert tab"));
        let _ = dux1b_frame(
            &ctx,
            document,
            &menu,
            640.0,
            &mut time,
            vec![dux1a_at(bold2, egui::accesskit::Action::Click), dux1a_at(insert, egui::accesskit::Action::Click)],
        );
        assert_eq!(document.active_tab, RibbonTab::Insert);
        assert_eq!(dux1b_trace_counts(&trace), expected, "retired leaf dispatched with tab");
        for preenabled in [true, false] {
            retire_ribbon_page(document, &ctx);
            let tree = dux1b_font_page(&ctx, document, &menu, &mut time);
            let (stale, _) = dux1b_named_node(&tree, "Bold").unwrap_or_else(|| panic!("Bold key-tip control"));
            document.key_tips = preenabled;
            let alt = egui::Modifiers { alt: true, ..egui::Modifiers::NONE };
            let mut events = vec![dux1a_at(stale, egui::accesskit::Action::Click)];
            if !preenabled {
                events.push(dux1a_key(egui::Key::AltLeft, alt));
            }
            events.push(dux1a_key(egui::Key::I, alt));
            let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, events);
            assert_eq!(document.active_tab, RibbonTab::Insert, "actual key tips did not switch");
            assert_eq!(dux1b_trace_counts(&trace), expected, "stale leaf with key-tip route preenabled={preenabled}");
        }

        retire_ribbon_page(document, &ctx);
        let tree = dux1b_font_page(&ctx, document, &menu, &mut time);
        let (bold3, _) = dux1b_named_node(&tree, "Bold").unwrap_or_else(|| panic!("Bold"));
        document.ribbon_collapsed = true;
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![dux1a_at(bold3, egui::accesskit::Action::Click)]);
        assert_eq!(dux1b_trace_counts(&trace), expected, "collapsed ribbon dispatched stale leaf");
        document.ribbon_collapsed = false;
        let _ = dux1b_settled_tree(&ctx, document, &menu, 640.0, &mut time);
        // Positive control: normal pointer interaction with the actual document canvas resumes typing.
        let pos = egui::pos2(320.0, 300.0);
        let click = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![egui::Event::PointerMoved(pos), click(true)]);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![click(false)]);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![egui::Event::Text("x".to_owned())]);
        assert!(dux1b_trace_counts(&trace)[2] > expected[2] && dux1b_trace_counts(&trace)[3] > expected[3], "normal pointer/typing did not resume");
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    #[test]
    fn dux1b_stationary_pager_rapid_double_clicks_never_activate_styles() {
        let dir = TestDir::new("dux1b-pager-double-click");
        let (config, trace) = dux1b_traced_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("ribbon.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let document = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        let _ = dux1b_settled_tree(&ctx, document, &menu, 640.0, &mut time);
        let before = dux1b_trace_counts(&trace);
        let all_commands = || {
            fs::read_to_string(&trace)
                .unwrap_or_else(|e| panic!("{e}"))
                .lines()
                .filter(|l| l.starts_with("command|"))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let initial_commands = all_commands();
        let initial_style = document.format.style;
        for (name, forward) in [("More ribbon groups", true), ("Previous ribbon groups", false)] {
            // Start a fresh double-click sequence for each direction. Egui's triple-click
            // counter also examines the preceding click time across different targets.
            time += 1.0;
            let tree = dux1b_settled_tree(&ctx, document, &menu, 640.0, &mut time);
            let (_, original) = dux1b_named_node(&tree, name).unwrap_or_else(|| panic!("actual {name}"));
            let pos = original.center();
            let click = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            let mut anchor = ctx.data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document))).unwrap_or_else(|| panic!("page")).range.start;
            for repeat in 0..2 {
                let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![egui::Event::PointerMoved(pos), click(true)]);
                let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![click(false)]);
                if repeat == 1 {
                    assert!(
                        ctx.input(|input| input.pointer.button_double_clicked(egui::PointerButton::Primary)),
                        "actual repeat {name} must meet double-click timing (triple={})",
                        ctx.input(|input| input.pointer.button_triple_clicked(egui::PointerButton::Primary))
                    );
                }
                // One intervening display frame represents a rapid second click just as the next page appears.
                let tree = dux1a_tree(dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![]));
                let page = ctx.data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document))).unwrap_or_else(|| panic!("page"));
                assert!(
                    if forward { page.range.start > anchor } else { page.range.start < anchor },
                    "physical click must navigate {name}, repeat={repeat}"
                );
                anchor = page.range.start;
                let (_, current) = dux1b_named_node(&tree, name).unwrap_or_else(|| panic!("actual {name} remains visible"));
                assert!(
                    (original.center() - current.center()).length() <= 0.6 && (original.size() - current.size()).length() <= 0.6,
                    "physical target moved: {original:?} -> {current:?}"
                );
                assert_eq!(all_commands(), initial_commands, "pager unexpectedly dispatched backend command");
                assert_eq!(dux1b_trace_counts(&trace), before, "pager forwarded input to document");
            }
        }
        assert_eq!(document.format.style, initial_style);
        assert!(!document.is_dirty());
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    #[test]
    fn dux1b_picker_click_away_drops_stale_result_and_captures_pointer_release() {
        let dir = TestDir::new("dux1b-picker-trace");
        let (config, trace) = dux1b_traced_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("ribbon.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let document = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        let _ = dux1b_font_page(&ctx, document, &menu, &mut time);
        let page = ctx.data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(document))).unwrap_or_else(|| panic!("page"));
        let combo = *page.combos.first().unwrap_or_else(|| panic!("actual font combo"));
        let initial = document.format.font_name;
        let other = FONT_FAMILIES.iter().copied().find(|name| *name != initial).unwrap_or_else(|| panic!("font"));
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![dux1a_at(combo.accesskit_id(), egui::accesskit::Action::Click)]);
        let tree = dux1b_settled_tree(&ctx, document, &menu, 640.0, &mut time);
        assert!(egui::ComboBox::is_open(&ctx, combo));
        let target =
            tree.nodes.iter().find(|(_, node)| node.label() == Some(other)).map(|(id, _)| *id).unwrap_or_else(|| panic!("actual popup option"));
        let pos = egui::pos2(500.0, 360.0);
        let popup = ctx.memory(|m| m.area_rect(combo.with("popup"))).unwrap_or_else(|| panic!("popup rect"));
        assert!(!popup.contains(pos), "click-away must land outside popup");
        let canvas = tree
            .nodes
            .iter()
            .find_map(|(_, node)| {
                let b = node.bounds()?;
                (node.label() == Some("Document canvas"))
                    .then(|| egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)))
            })
            .unwrap_or_else(|| panic!("canvas"));
        assert!(canvas.contains(pos), "click-away must be on actual canvas");
        let before = dux1b_trace_counts(&trace);
        let click = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let _ = dux1b_frame(
            &ctx,
            document,
            &menu,
            640.0,
            &mut time,
            vec![egui::Event::PointerMoved(pos), click(true), dux1a_at(target, egui::accesskit::Action::Click)],
        );
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![click(false)]);
        let _ = dux1b_settled_tree(&ctx, document, &menu, 640.0, &mut time);
        assert!(!egui::ComboBox::is_open(&ctx, combo), "click-away did not close popup");
        assert_eq!(document.format.font_name, initial);
        assert_eq!(dux1b_trace_counts(&trace), before, "click-away leaked format or pointer events");
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![click(true)]);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![click(false)]);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![egui::Event::Text("x".to_owned())]);
        let after = dux1b_trace_counts(&trace);
        assert!(after[2] > before[2] && after[3] > before[3], "fresh canvas pointer/text positive control");
        assert_eq!(after[4], before[4]);
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    #[test]
    fn page_setup_registry_commands_have_truthful_menu_selection() {
        let groups: Vec<_> = ribbon_groups(RibbonTab::Layout).flat_map(|group| group.commands.iter().copied()).collect();
        let presented: Vec<_> = LAYOUT_MARGIN_COMMANDS
            .iter()
            .copied()
            .chain(LAYOUT_ORIENTATION_COMMANDS.iter().copied())
            .chain(LAYOUT_SIZE_COMMANDS.iter().copied())
            .chain(LAYOUT_BREAK_COMMANDS.iter().copied())
            .collect();
        assert_eq!(presented.len(), groups.len());
        assert!(groups.iter().all(|id| presented.contains(id)), "Layout renderer dropped a registry command");
        let dir = TestDir::new("layout-labels");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("layout.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        document.page_size = None;
        assert!(!LAYOUT_SIZE_COMMANDS.iter().any(|id| layout_choice_selected(document, *id)), "no fabricated initial paper size");
        document.page_size = Some(PageSize::Letter);
        document.page_orientation = PageOrientation::Landscape;
        assert!(layout_choice_selected(document, CommandId::PageSizeLetter));
        assert!(layout_choice_selected(document, CommandId::OrientationLandscape));
        assert!(!layout_choice_selected(document, CommandId::InsertPagebreak));
    }

    fn compact_tab_node(tree: &egui::accesskit::TreeUpdate, label: &str) -> Option<(egui::accesskit::NodeId, egui::Rect)> {
        tree.nodes.iter().find_map(|(id, node)| {
            let b = node.bounds()?;
            (node.label() == Some(label)
                && node.role() == egui::accesskit::Role::Button
                && b.y0 >= f64::from(theme::size::TOP_BAR - 2.0)
                && b.y1 <= f64::from(theme::size::TOP_BAR + theme::size::TAB_BAR + 1.0))
            .then(|| (*id, egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32))))
        })
    }

    #[test]
    fn compact_tabs_actual_width_language_theme_matrix_keeps_active_and_all_tabs_reachable() {
        let dir = TestDir::new("compact-tab-matrix");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("tabs.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|error| panic!("{error}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        for lang in ["en", "vi"] {
            assert!(i18n::set_language(lang));
            for theme_name in ["white", "black"] {
                for scale in [1.0, 1.25] {
                    let ctx = dux1a_context();
                    theme::apply_preference(&ctx, Some(theme_name), false);
                    ctx.set_pixels_per_point(scale);
                    let mut time = 0.;
                    for width in [640.0, 1100.0, 1920.0] {
                        doc.active_tab = RibbonTab::View;
                        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                        let plan = ctx.data(|d| d.get_temp::<CompactTabState>(compact_tab_state_id(doc)));
                        let (_, file) = compact_tab_node(&tree, i18n::t("File")).unwrap_or_else(|| panic!("File {lang}/{width}"));
                        let (_, active) = compact_tab_node(&tree, RibbonTab::View.label()).unwrap_or_else(|| panic!("active View {lang}/{width}"));
                        let (_, editing) = compact_tab_node(&tree, i18n::t("Editing")).unwrap_or_else(|| panic!("Editing {lang}/{width}"));
                        let guard = ["Comments", "Editing", "Catch up", "Share", "Ribbon Display Options"]
                            .iter()
                            .filter_map(|label| compact_tab_node(&tree, i18n::t(label)).map(|(_, rect)| rect.left()))
                            .fold(editing.left(), f32::min);
                        assert!(file.right() <= active.left() && active.right() <= guard, "{file:?} {active:?} {guard}");
                        let hits = ctx.interactive_rects_last_pass();
                        for rect in [file, active] {
                            assert!(hits.iter().any(|hit| hit.expand(1.0).contains_rect(rect)), "clipped direct tab {rect:?}");
                        }
                        if width == 1920.0 {
                            assert!(plan.is_none(), "desktop should retain original tabs");
                        }
                        if width == 640.0 {
                            assert!(plan.is_some(), "narrow should show overflow");
                        }
                        if let Some(state) = plan {
                            assert!(state.plan.shown.contains(&RibbonTab::View));
                            let (more, bounds) = compact_tab_node(&tree, i18n::t("More tabs")).unwrap_or_else(|| panic!("More tabs {lang}/{width}"));
                            assert!(bounds.width() >= 32. && bounds.height() >= 24. && bounds.right() <= guard, "{bounds:?}");
                            assert!(hits.iter().any(|hit| hit.expand(1.).contains_rect(bounds)), "clipped More tabs");
                            assert_eq!(state.plan.shown.len() + state.plan.omitted.len(), RibbonTab::ALL.len());
                            for tab in &state.plan.shown {
                                assert!(compact_tab_node(&tree, tab.label()).is_some(), "missing direct {tab:?}");
                            }
                            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(more, egui::accesskit::Action::Click)]);
                            let popup = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                            assert!(compact_tab_popup_open(doc, &ctx), "open overflow {lang}/{width}");
                            for tab in &state.plan.omitted {
                                assert!(
                                    popup
                                        .nodes
                                        .iter()
                                        .any(|(_, n)| n.label() == Some(tab.label()) && n.supports_action(egui::accesskit::Action::Click)),
                                    "missing overflow {tab:?}"
                                );
                            }
                            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_key(egui::Key::Escape, egui::Modifiers::NONE)]);
                            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                            assert!(!compact_tab_popup_open(doc, &ctx));
                        } else {
                            for tab in RibbonTab::ALL {
                                let (_, rect) =
                                    compact_tab_node(&tree, tab.label()).unwrap_or_else(|| panic!("desktop missing {tab:?} {width}/{lang}"));
                                assert!(
                                    rect.right() <= guard && hits.iter().any(|hit| hit.expand(1.).contains_rect(rect)),
                                    "clipped {tab:?} {rect:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    #[test]
    fn compact_tabs_all_active_keytip_labels_fit_at_minimum_width() {
        let dir = TestDir::new("compact-tab-keytips");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("tabs.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|error| panic!("{error}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        for lang in ["en", "vi"] {
            assert!(i18n::set_language(lang));
            let ctx = dux1a_context();
            let mut time = 0.;
            for key_tips in [false, true] {
                doc.key_tips = key_tips;
                for tab in RibbonTab::ALL {
                    doc.active_tab = tab;
                    let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
                    let state = ctx.data(|d| d.get_temp::<CompactTabState>(compact_tab_state_id(doc))).unwrap_or_else(|| panic!("compact"));
                    let (_, active) =
                        compact_tab_node(&tree, &ribbon_tab_text(tab, key_tips)).unwrap_or_else(|| panic!("active {tab:?}/{lang}/{key_tips}"));
                    let (_, more) = compact_tab_node(&tree, i18n::t("More tabs")).unwrap_or_else(|| panic!("More"));
                    let (_, file) = compact_tab_node(&tree, &ribbon_file_text(key_tips)).unwrap_or_else(|| panic!("File"));
                    let right = ["Comments", "Editing", "Catch up", "Share"]
                        .iter()
                        .filter_map(|label| compact_tab_node(&tree, i18n::t(label)).map(|(_, r)| r.left()))
                        .fold(640., f32::min);
                    let hits = ctx.interactive_rects_last_pass();
                    assert!(
                        state.plan.shown.contains(&tab) && file.right() <= active.left() && active.right() <= more.left() && more.right() <= right,
                        "clipped {tab:?}/{lang}/{key_tips}: {file:?} {active:?} {more:?} {right}"
                    );
                    assert!([file, active, more].iter().all(|r| hits.iter().any(|hit| hit.expand(1.).contains_rect(*r))));
                }
            }
        }
        assert!(!doc.is_dirty());
    }

    #[test]
    fn compact_tabs_actual_keyboard_pointer_resize_and_dismissal_do_not_edit_canvas() {
        let dir = TestDir::new("compact-tab-input");
        let (config, trace) = dux1b_traced_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("tabs.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|error| panic!("{error}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        doc.prefs.lock().unwrap_or_else(|e| e.into_inner()).hidden_tabs.push("Draw".to_owned());
        doc.active_tab = RibbonTab::Home;
        let ctx = dux1a_context();
        let mut time = 0.;
        let width = 640.;
        let before = dux1b_trace_counts(&trace);
        let settled = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let (more, _) = compact_tab_node(&settled, "More tabs").unwrap_or_else(|| panic!("More"));
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(more, egui::accesskit::Action::Focus)]);
        let key = |key| vec![dux1a_key(key, egui::Modifiers::NONE)];
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, key(egui::Key::Space));
        let _ = dux1b_frame(
            &ctx,
            doc,
            &menu,
            width,
            &mut time,
            vec![egui::Event::Key { key: egui::Key::Space, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }],
        );
        let popup = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert!(compact_tab_popup_open(doc, &ctx));
        assert!(!popup.nodes.iter().any(|(_, n)| n.label() == Some("Draw")), "hidden preference resurrected");
        let state = ctx.data(|d| d.get_temp::<CompactTabState>(compact_tab_state_id(doc))).unwrap_or_else(|| panic!("state"));
        let index = state.plan.omitted.iter().position(|tab| *tab == RibbonTab::View).unwrap_or_else(|| panic!("View omission"));
        // Keyboard opens the menu, focuses its first item, then ArrowDown
        // navigates to View and Enter activates without AT item targeting.
        assert_eq!(popup.focus, egui::accesskit::NodeId(state.menu_leaves[0].value()));
        for _ in 0..index {
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, key(egui::Key::ArrowDown));
            let _ = dux1b_frame(
                &ctx,
                doc,
                &menu,
                width,
                &mut time,
                vec![egui::Event::Key {
                    key: egui::Key::ArrowDown,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, key(egui::Key::Enter));
        let _ = dux1b_frame(
            &ctx,
            doc,
            &menu,
            width,
            &mut time,
            vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }],
        );
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert_eq!(doc.active_tab, RibbonTab::View);
        assert!(compact_tab_node(&tree, "View").is_some() && !compact_tab_popup_open(doc, &ctx));
        let click =
            |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let more = compact_tab_node(&tree, "More tabs").unwrap_or_else(|| panic!("More")).1.center();
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(more), click(more, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![click(more, false)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let ruler = dux1b_leaf_nodes(&tree).into_iter().find(|(_, label, _)| label == "Ruler").unwrap_or_else(|| panic!("Ruler hit")).2.center();
        let was_ruler = doc.ruler_open;
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(ruler), click(ruler, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![click(ruler, false)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert!(!compact_tab_popup_open(doc, &ctx) && doc.ruler_open == was_ruler, "click-away triggered underlying Ruler");
        let (more, _) = compact_tab_node(&tree, "More tabs").unwrap_or_else(|| panic!("More"));
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(more, egui::accesskit::Action::Click)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let target = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("References") && n.supports_action(egui::accesskit::Action::Click))
            .unwrap_or_else(|| panic!("References menu item"));
        let b = target.1.bounds().unwrap_or_else(|| panic!("bounds"));
        let pos = egui::pos2(((b.x0 + b.x1) / 2.) as f32, ((b.y0 + b.y1) / 2.) as f32);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(pos), click(pos, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![click(pos, false)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert_eq!(doc.active_tab, RibbonTab::References);
        assert!(compact_tab_node(&tree, "References").is_some());
        // Escape wins over a concurrent stale AT item and click-away does not edit.
        let (more, _) = compact_tab_node(&tree, "More tabs").unwrap_or_else(|| panic!("More"));
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(more, egui::accesskit::Action::Click)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let view = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("View") && n.supports_action(egui::accesskit::Action::Click))
            .unwrap_or_else(|| panic!("View menu"))
            .0;
        let _ = dux1b_frame(
            &ctx,
            doc,
            &menu,
            width,
            &mut time,
            vec![dux1a_key(egui::Key::Escape, egui::Modifiers::NONE), dux1a_at(view, egui::accesskit::Action::Click)],
        );
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert_eq!(doc.active_tab, RibbonTab::References);
        assert!(!compact_tab_popup_open(doc, &ctx));
        let (more, _) = compact_tab_node(&tree, "More tabs").unwrap_or_else(|| panic!("More"));
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(more, egui::accesskit::Action::Click)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let stale = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("View") && n.supports_action(egui::accesskit::Action::Click))
            .unwrap_or_else(|| panic!("stale View"))
            .0;
        let pos = egui::pos2(320., 330.);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(pos), click(pos, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![click(pos, false)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert!(!compact_tab_popup_open(doc, &ctx));
        let (more, _) = compact_tab_node(&tree, "More tabs").unwrap_or_else(|| panic!("More"));
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(more, egui::accesskit::Action::Click)]);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(stale, egui::accesskit::Action::Click)]);
        let wide = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        assert!(compact_tab_node(&wide, "More tabs").is_none());
        assert_eq!(doc.active_tab, RibbonTab::References);
        let narrow = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let (more, _) = compact_tab_node(&narrow, "More tabs").unwrap_or_else(|| panic!("More"));
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(more, egui::accesskit::Action::Click)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        let current = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("View") && n.supports_action(egui::accesskit::Action::Click))
            .unwrap_or_else(|| panic!("current View"))
            .0;
        assert_ne!(current, stale);
        let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(stale, egui::accesskit::Action::Click)]);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
        assert_eq!(doc.active_tab, RibbonTab::References);
        assert_eq!(dux1b_trace_counts(&trace), before, "top tab menu leaked raw editor input");
        assert!(!doc.is_dirty());
    }

    #[test]
    fn insert_ribbon_registry_and_large_roles_match_supported_tools() {
        let commands: Vec<_> = ribbon_groups(RibbonTab::Insert).flat_map(|group| group.commands.iter().copied()).collect();
        assert_eq!(
            commands,
            vec![
                CommandId::InsertCoverPage,
                CommandId::InsertBlankPage,
                CommandId::InsertPagebreak,
                CommandId::InsertTable,
                CommandId::InsertPicture,
                CommandId::InsertLink
            ]
        );
        let dir = TestDir::new("insert-role-geometry");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("insert.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        doc.active_tab = RibbonTab::Insert;
        for lang in ["en", "vi"] {
            assert!(i18n::set_language(lang));
            for (theme_name, scale) in [("white", 1.0), ("black", 1.25)] {
                let ctx = dux1a_context();
                theme::apply_preference(&ctx, Some(theme_name), false);
                ctx.set_pixels_per_point(scale);
                let mut time = 0.;
                for width in [640., 1100., 1920.] {
                    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                    let mut bounds = Vec::new();
                    for (label, disabled) in
                        [("Cover Page", true), ("Blank Page", true), ("Page Break", false), ("Table", false), ("Picture", false), ("Link", true)]
                    {
                        let (node_id, rect) = dux1b_named_node(&tree, label).unwrap_or_else(|| panic!("{label}/{lang}/{width}"));
                        let node = &tree.nodes.iter().find(|(id, _)| *id == node_id).unwrap_or_else(|| panic!("node")).1;
                        assert_eq!(node.is_disabled(), disabled, "{label}");
                        assert!(
                            rect.width() >= 32.
                                && rect.height() >= 58.
                                && rect.bottom() <= theme::size::TOP_BAR + theme::size::TAB_BAR + theme::size::RIBBON - 2.0,
                            "{label} {rect:?}"
                        );
                        bounds.push(rect);
                    }
                    assert!(bounds.windows(2).all(|pair| pair[0].right() <= pair[1].left() && (pair[0].top() - pair[1].top()).abs() < 1.0));
                }
            }
        }
    }

    fn backstage_rail_nodes(tree: &egui::accesskit::TreeUpdate) -> Vec<(egui::accesskit::NodeId, String, egui::Rect, bool, bool)> {
        tree.nodes
            .iter()
            .filter_map(|(id, node)| {
                let label = node.label()?;
                let b = node.bounds()?;
                let rect = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
                (node.role() == egui::accesskit::Role::Button && rect.left() < theme::size::BACKSTAGE_NAV && rect.top() >= theme::size::TOP_BAR - 1.)
                    .then_some((*id, label.to_owned(), rect, node.is_disabled(), node.toggled() == Some(egui::accesskit::Toggled::True)))
            })
            .collect()
    }

    #[test]
    fn backstage_rail_full_width_rows_selected_disabled_and_compact_pins() {
        let dir = TestDir::new("backstage-rail-geometry");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("rail.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        for lang in ["en", "vi"] {
            assert!(i18n::set_language(lang));
            for (theme_name, scale) in [("white", 1.), ("black", 1.25)] {
                let ctx = dux1a_context();
                theme::apply_preference(&ctx, Some(theme_name), false);
                ctx.set_pixels_per_point(scale);
                let mut time = 0.;
                doc.open_backstage(BackstagePage::Info);
                for width in [640., 1100., 1920.] {
                    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                    let nodes = backstage_rail_nodes(&tree);
                    let item = |label| {
                        nodes.iter().find(|(_, name, ..)| name == i18n::t(label)).unwrap_or_else(|| panic!("missing {label}: {nodes:?}")).clone()
                    };
                    assert_eq!(nodes.len(), BackstagePage::ALL.len() + 2, "one node per actual destination + Back/Account");
                    let (_, _, back, back_disabled, _) = item("Back");
                    let (_, _, account, account_disabled, _) = item("Account");
                    let (_, _, options, options_disabled, _) = item("Options");
                    let height = if width == 640. {
                        480.
                    } else if width == 1100. {
                        800.
                    } else {
                        1032.
                    };
                    assert!(!back_disabled && account_disabled && !options_disabled);
                    assert_eq!(back.height(), theme::size::BACKSTAGE_BACK);
                    assert!(back.top() >= theme::size::TOP_BAR - 1. && back.bottom() <= height);
                    assert_eq!(account.height(), theme::size::BACKSTAGE_ROW);
                    assert_eq!(options.height(), theme::size::BACKSTAGE_ROW);
                    assert!(
                        account.bottom() <= options.top() && options.bottom() <= height && options.bottom() >= height - 12.,
                        "{account:?}/{options:?}"
                    );
                    for entry in BackstagePage::ALL {
                        let (_, _, rect, disabled, selected) =
                            nodes.iter().find(|(_, name, ..)| name == entry.label()).unwrap_or_else(|| panic!("missing {entry:?}"));
                        assert_eq!(rect.height(), theme::size::BACKSTAGE_ROW);
                        assert!(
                            rect.width() >= theme::size::BACKSTAGE_NAV - 12. && rect.right() <= theme::size::BACKSTAGE_NAV + 1.,
                            "{entry:?} {rect:?}"
                        );
                        assert!(!disabled);
                        assert_eq!(*selected, entry == BackstagePage::Info);
                    }
                    if width >= 1100. {
                        let (_, _, home, _, _) = item("Home");
                        let (_, _, new, _, _) = item("New");
                        let (_, _, recent, _, _) = item("Recent");
                        let (_, _, info, _, _) = item("Info");
                        let (_, _, export, _, _) = item("Export PDF");
                        assert!((home.top() - 94.).abs() <= 2.);
                        assert_eq!(new.top(), home.bottom());
                        assert!((info.top() - recent.bottom() - 16.).abs() <= 1.);
                        assert!(export.bottom() < account.top());
                    }
                    let hit = ctx.interactive_rects_last_pass();
                    for rect in [back, options] {
                        assert!(hit.iter().any(|h| h.expand(1.).contains_rect(rect)), "pinned target clipped {rect:?}");
                    }
                }
                doc.core_crashed = true;
                let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
                for entry in [BackstagePage::Save, BackstagePage::SaveAs, BackstagePage::Print, BackstagePage::ExportPdf] {
                    assert!(
                        backstage_rail_nodes(&tree).iter().any(|(_, label, _, disabled, _)| label == entry.label() && *disabled),
                        "crashed {entry:?}"
                    );
                }
                doc.core_crashed = false;
            }
        }
        assert!(!doc.is_dirty());
        assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
    }

    #[test]
    fn backstage_rail_actual_pointer_keyboard_scroll_at_and_back_release() {
        let dir = TestDir::new("backstage-rail-actions");
        let (config, trace) = dux1b_traced_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("rail.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.;
        let before = dux1b_trace_counts(&trace);
        let key = |key| dux1a_key(key, egui::Modifiers::NONE);
        let release = |key| egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE };
        let click =
            |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let node = |tree: &egui::accesskit::TreeUpdate, name: &'static str| {
            let (id, _, rect, _, _) =
                backstage_rail_nodes(tree).into_iter().find(|(_, label, ..)| label == i18n::t(name)).unwrap_or_else(|| panic!("rail target {name}"));
            (id, rect)
        };
        doc.open_backstage(BackstagePage::Home);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        let (_, info) = node(&tree, "Info");
        // Click the trailing empty space of the row, not the text or icon.
        let pos = egui::pos2(info.right() - 8., info.center().y);
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![egui::Event::PointerMoved(pos), click(pos, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![click(pos, false)]);
        assert_eq!(doc.backstage, Some(BackstagePage::Info));
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        let (home, _) = node(&tree, "Home");
        let (new, _) = node(&tree, "New");
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![dux1a_at(home, egui::accesskit::Action::Focus)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![key(egui::Key::Tab)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![release(egui::Key::Tab)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        assert_eq!(tree.focus, new, "Tab moves between destinations");
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![key(egui::Key::Space), egui::Event::Text(" ".to_owned())]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![release(egui::Key::Space)]);
        assert_eq!(doc.backstage, Some(BackstagePage::New));
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let (export, initial) = node(&tree, "Export PDF");
        let (_, account) = node(&tree, "Account");
        assert!(initial.bottom() > account.top() - 16., "compact list must require scrolling: {initial:?}/{account:?}");
        // Physical wheel scroll reaches the last destination without moving the footer.
        let wheel = |delta| egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0., delta),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        };
        for _ in 0..3 {
            let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::PointerMoved(egui::pos2(80., 280.)), wheel(-90.)]);
        }
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let (_, visible) = node(&tree, "Export PDF");
        assert!(visible.bottom() <= account.top() - 16. + 1. && visible.top() >= theme::size::TOP_BAR, "visible after wheel {visible:?}");
        let pinned = node(&tree, "Account").1;
        assert_eq!((pinned.top(), pinned.bottom()), (account.top(), account.bottom()), "footer pinned vertically");
        assert!((pinned.right() - account.right()).abs() <= 0.5, "footer width stable despite scroll-bar animation");
        // Return rail to top, then focus an offscreen destination by AT:
        // real focus must also scroll it into the visible hit region.
        for _ in 0..4 {
            let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![wheel(180.)]);
        }
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(export, egui::accesskit::Action::Focus)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let (_, rect) = node(&tree, "Export PDF");
        assert_eq!(tree.focus, export);
        assert!(rect.bottom() <= account.top() - 16. + 1. && rect.top() >= theme::size::TOP_BAR, "focus reveals offscreen row: {rect:?}");
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![key(egui::Key::Enter)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![release(egui::Key::Enter)]);
        assert_eq!(doc.backstage, Some(BackstagePage::ExportPdf));
        assert!(matches!(&doc.action_panel,Some(panel) if panel.kind==PathPanelKind::ExportPdf));
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let (account, _) = node(&tree, "Account");
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(account, egui::accesskit::Action::Click)]);
        assert_eq!(doc.backstage, Some(BackstagePage::ExportPdf));
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let (options, _) = node(&tree, "Options");
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(options, egui::accesskit::Action::Click)]);
        assert!(doc.options_dialog && doc.backstage.is_none());
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![key(egui::Key::Escape)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![release(egui::Key::Escape)]);
        assert!(!doc.options_dialog);
        doc.open_backstage(BackstagePage::Home);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let (back, _) = node(&tree, "Back");
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(back, egui::accesskit::Action::Focus)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![key(egui::Key::Space), egui::Event::Text(" ".to_owned())]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![release(egui::Key::Space)]);
        assert!(doc.backstage.is_none(), "Back Space returns to the editor");
        doc.open_backstage(BackstagePage::Info);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![key(egui::Key::Escape)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![release(egui::Key::Escape)]);
        assert!(doc.backstage.is_none(), "File Escape returns to the editor");
        assert_eq!(dux1b_trace_counts(&trace), before, "File navigation must not type in the canvas");
        assert!(!doc.is_dirty());
        assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
    }

    #[test]
    fn backstage_info_responsive_properties_are_truthful() {
        let dir = TestDir::new("info-properties");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("info.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        doc.open_backstage(BackstagePage::Info);
        doc.page_number = Some(2);
        doc.word_count = Some(0);
        doc.char_count = Some(114);
        for lang in ["en", "vi"] {
            assert!(i18n::set_language(lang));
            let stats = backstage_info_statistics(doc);
            assert_eq!(stats[0], ("Canvas size", "854 × 1094 px".to_owned()));
            assert_eq!(stats[1], ("Total pages", i18n::t("not reported").to_owned()));
            assert_eq!(stats[2], ("Current page", "2".to_owned()));
            assert_eq!(stats[3], ("Words", "0".to_owned()));
            assert_eq!(stats[4], ("Characters", "114".to_owned()));
            for (theme_name, scale) in [("white", 1.0), ("black", 1.25)] {
                let ctx = dux1a_context();
                theme::apply_preference(&ctx, Some(theme_name), false);
                ctx.set_pixels_per_point(scale);
                let mut time = 0.;
                for width in [640., 1100., 1920.] {
                    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                    let labels = tree.nodes.iter().filter_map(|(_, n)| Some((n.value()?, n.bounds()?))).collect::<Vec<_>>();
                    let label = |name| {
                        labels
                            .iter()
                            .find(|(text, _)| *text == i18n::t(name))
                            .map(|(_, r)| *r)
                            .unwrap_or_else(|| panic!("missing {name}/{lang}/{width} {labels:?}"))
                    };
                    let manage = label("Manage Document");
                    let properties = label("Properties");
                    if width >= 1100. {
                        assert!((manage.y0 - properties.y0).abs() <= 2. && properties.x0 > manage.x1, "wide layout: {manage:?}/{properties:?}");
                    } else {
                        assert!(properties.y0 > manage.y1 && (properties.x0 - manage.x0).abs() <= 2., "compact layout: {manage:?}/{properties:?}");
                    }
                    let mut value_left: Option<f64> = None;
                    for (name, value) in &stats {
                        let row = label(name);
                        let (_, cell) = labels
                            .iter()
                            .find(|(text, r)| *text == value && (r.y0 - row.y0).abs() <= 3. && r.x0 > row.x1)
                            .unwrap_or_else(|| panic!("missing value {name}/{lang}/{width} {labels:?}"));
                        assert!(cell.x1 <= width as f64 && row.x0 >= theme::size::BACKSTAGE_NAV as f64, "{name} {row:?} {cell:?}");
                        if let Some(x) = value_left {
                            assert!((cell.x0 - x).abs() <= 2., "aligned properties {name}: {cell:?} / {x}");
                        }
                        value_left = Some(cell.x0);
                    }
                    let title = label("Title");
                    let dash = labels
                        .iter()
                        .find(|(text, r)| *text == "—" && (r.y0 - title.y0).abs() <= 3. && r.x0 > title.x1)
                        .map(|(_, r)| *r)
                        .unwrap_or_else(|| panic!("metadata row"));
                    assert!((dash.x0 - value_left.unwrap_or_default()).abs() <= 2., "metadata also aligned");
                    let (_, button) = dux1b_named_node(&tree, "Create snapshot of saved file").unwrap_or_else(|| panic!("snapshot button"));
                    let height = if width == 640. {
                        480.
                    } else if width == 1100. {
                        800.
                    } else {
                        1032.
                    };
                    assert!(button.right() <= width && button.bottom() <= height, "action clipped {button:?}");
                    if width == 640. {
                        let wheel = |delta| egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            delta: egui::vec2(0., delta),
                            phase: egui::TouchPhase::Move,
                            source: egui::MouseWheelSource::Unknown,
                            modifiers: egui::Modifiers::NONE,
                        };
                        for _ in 0..3 {
                            let _ = dux1b_frame(
                                &ctx,
                                doc,
                                &menu,
                                width,
                                &mut time,
                                vec![egui::Event::PointerMoved(egui::pos2(400., 350.)), wheel(-100.)],
                            );
                        }
                        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                        assert!(
                            tree.nodes
                                .iter()
                                .any(|(_, n)| n.value() == Some(i18n::t("Current page")) && n.bounds().is_some_and(|r| r.y0 >= 40. && r.y1 <= 480.)),
                            "compact properties scroll into view"
                        );
                        for _ in 0..5 {
                            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![wheel(250.)]);
                        }
                    }
                }
            }
        }
        assert!(!doc.is_dirty());
        assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
    }

    #[test]
    fn backstage_info_actual_snapshot_keyboard_pointer_restore_and_dirty_guard() {
        let dir = TestDir::new("info-actions");
        let (config, trace) = dux1b_traced_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("info.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        let state = doc.version_root().to_path_buf();
        doc.open_backstage(BackstagePage::Info);
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.;
        let before = dux1b_trace_counts(&trace);
        let press = |key| dux1a_key(key, egui::Modifiers::NONE);
        let release = |key| egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE };
        let click =
            |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        let target = dux1b_named_node(&tree, "Create snapshot of saved file").unwrap_or_else(|| panic!("snapshot")).0;
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![dux1a_at(target, egui::accesskit::Action::Focus)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![press(egui::Key::Space), egui::Event::Text(" ".to_owned())]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![release(egui::Key::Space)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        assert_eq!(versions::list_snapshots(&state, &source).len(), 1);
        assert!(doc.status.as_ref().is_some_and(|s| s.contains("Version snapshot created")));
        assert!(tree.nodes.iter().any(|(_, n)| n.value().is_some_and(|s| s.contains("Version snapshot created"))));
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let (_, rect) = dux1b_named_node(&tree, "Create snapshot of saved file").unwrap_or_else(|| panic!("compact snapshot"));
        let pos = rect.center();
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::PointerMoved(pos), click(pos, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![click(pos, false)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        assert_eq!(versions::list_snapshots(&state, &source).len(), 2);
        let restore = dux1b_named_node(&tree, "Restore as copy").unwrap_or_else(|| panic!("restore")).0;
        let mut action = None;
        time += 0.045;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 480.))),
                time: Some(time),
                events: vec![dux1a_at(restore, egui::accesskit::Action::Click)],
                ..Default::default()
            },
            |ui| action = show_document(doc, ui, &menu),
        );
        output.textures_delta.clear();
        let Some(DocAction::OpenPath(copy)) = action else { panic!("restore must return real copy path") };
        assert_ne!(copy, source);
        assert_eq!(fs::read(copy).unwrap_or_default(), source_bytes());
        doc.mark_edited();
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let (target, _) = dux1b_named_node(&tree, "Create snapshot of saved file").unwrap_or_else(|| panic!("disabled snapshot"));
        let node = &tree.nodes.iter().find(|(id, _)| *id == target).unwrap_or_else(|| panic!("node")).1;
        assert!(node.is_disabled());
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(target, egui::accesskit::Action::Click)]);
        assert_eq!(versions::list_snapshots(&state, &source).len(), 2);
        assert_eq!(dux1b_trace_counts(&trace), before);
        assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
    }

    #[test]
    fn review_large_roles_and_truthful_disabled_states() {
        let dir = TestDir::new("review-geometry");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("review.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        doc.active_tab = RibbonTab::Review;
        for lang in ["en", "vi"] {
            assert!(i18n::set_language(lang));
            for (theme_name, scale) in [("white", 1.0), ("black", 1.25)] {
                let ctx = dux1a_context();
                theme::apply_preference(&ctx, Some(theme_name), false);
                ctx.set_pixels_per_point(scale);
                let mut time = 0.;
                for width in [640., 1100., 1920.] {
                    let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                    let leaves = dux1b_leaf_nodes(&tree);
                    assert_eq!(leaves.len(), 4);
                    let mut bounds = Vec::new();
                    for (label, disabled) in [("Spelling", true), ("Word Count", false), ("Comments", true), ("Track Changes", true)] {
                        let (id, _, rect) =
                            leaves.iter().find(|(_, name, _)| name == i18n::t(label)).unwrap_or_else(|| panic!("{label}/{lang}/{width}"));
                        let node = &tree.nodes.iter().find(|(key, _)| key == id).unwrap_or_else(|| panic!("node")).1;
                        assert_eq!(node.is_disabled(), disabled, "{label}");
                        assert!(rect.width() >= 32. && rect.height() >= 58., "{label} {rect:?}");
                        bounds.push(*rect);
                    }
                    assert!(bounds.windows(2).all(|pair| pair[0].right() <= pair[1].left()));
                }
            }
        }
    }

    #[test]
    fn review_word_count_live_statistics_and_modal_input() {
        let dir = TestDir::new("word-count-modal");
        let (config, trace) = dux1b_traced_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("review.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        doc.active_tab = RibbonTab::Review;
        doc.word_count = Some(0);
        doc.char_count = Some(114);
        doc.page_number = Some(2);
        assert_eq!(
            word_count_rows(doc),
            [("Total pages", None), ("Current page", Some(2)), ("Words", Some(0)), ("Characters", Some(114)), ("Paragraphs", None), ("Lines", None)]
        );
        let before = dux1b_trace_counts(&trace);
        let release = |key| egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE };
        let press = |key| dux1a_key(key, egui::Modifiers::NONE);
        let click =
            |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for (lang, theme_name, width) in [("en", "white", 1920.), ("vi", "black", 640.)] {
            assert!(i18n::set_language(lang));
            let ctx = dux1a_context();
            theme::apply_preference(&ctx, Some(theme_name), false);
            let mut time = 0.;
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            let (target, _) = dux1b_named_node(&tree, "Word Count").unwrap_or_else(|| panic!("Word Count"));
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(target, egui::accesskit::Action::Focus)]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![press(egui::Key::Space), egui::Event::Text(" ".to_owned())]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![release(egui::Key::Space)]);
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(doc.word_count_dialog, "keyboard opens dialog");
            let labels = tree.nodes.iter().filter_map(|(_, n)| Some((n.value()?, n.bounds()?))).collect::<Vec<_>>();
            let mut right: Option<f64> = None;
            for (label, number) in word_count_rows(doc) {
                let value = number.map_or_else(|| i18n::t("not reported").to_owned(), |n| n.to_string());
                let (_, row) = labels.iter().find(|(name, _)| *name == i18n::t(label)).unwrap_or_else(|| panic!("missing row {label}: {labels:?}"));
                let (_, cell) = labels
                    .iter()
                    .find(|(name, r)| *name == value && (r.y0 - row.y0).abs() <= 2. && r.x0 >= row.x1)
                    .unwrap_or_else(|| panic!("missing value {label}: {labels:?}"));
                if let Some(x) = right {
                    assert!((cell.x1 - x).abs() <= 2., "{label} {cell:?} {x} {labels:?}");
                }
                right = Some(cell.x1);
                assert!(row.x0 >= 0. && cell.x1 <= width as f64);
            }
            let (close, bounds) = tree
                .nodes
                .iter()
                .filter_map(|(id, n)| {
                    let b = n.bounds()?;
                    (n.role() == egui::accesskit::Role::Button && n.label() == Some(i18n::t("Close"))).then_some((*id, b))
                })
                .max_by(|a, b| a.1.y0.total_cmp(&b.1.y0))
                .unwrap_or_else(|| panic!("Close footer"));
            assert!(bounds.x1 >= right.unwrap_or_default() - 4., "Close must be trailing: {bounds:?} / {right:?}");
            let pos = egui::pos2(((bounds.x0 + bounds.x1) / 2.) as f32, ((bounds.y0 + bounds.y1) / 2.) as f32);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::Text("x".to_owned())]);
            let outside = egui::pos2(40., 350.);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(outside), click(outside, true)]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![click(outside, false)]);
            assert!(doc.word_count_dialog);
            if width == 640. {
                let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(pos), click(pos, true)]);
                let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![click(pos, false)]);
            } else {
                let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(close, egui::accesskit::Action::Focus)]);
                let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![press(egui::Key::Enter)]);
                let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![release(egui::Key::Enter)]);
            }
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(!doc.word_count_dialog, "footer dismissal");
            let (target, _) = dux1b_named_node(&tree, "Word Count").unwrap_or_else(|| panic!("reopen"));
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(target, egui::accesskit::Action::Click)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(doc.word_count_dialog);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![press(egui::Key::Escape)]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![release(egui::Key::Escape)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(!doc.word_count_dialog, "Escape dismissal");
        }
        assert_eq!(dux1b_trace_counts(&trace), before, "modal input leaked");
        assert!(!doc.is_dirty());
        assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
    }

    #[test]
    fn insert_table_grid_actual_keyboard_pointer_at_dialog_and_dismissal() {
        let dir = TestDir::new("insert-grid");
        let (config, trace) = dux1b_traced_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("insert.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        doc.active_tab = RibbonTab::Insert;
        let args = || {
            fs::read_to_string(&trace)
                .unwrap_or_else(|e| panic!("{e}"))
                .lines()
                .filter_map(|line| line.strip_prefix("table-args|"))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let before = dux1b_trace_counts(&trace);
        let ctx = dux1a_context();
        let mut time = 0.;
        let release = |key| egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE };
        let press = |key| dux1a_key(key, egui::Modifiers::NONE);
        let click =
            |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let open = |ctx: &egui::Context, doc: &mut DocumentWindow, width: f32, time: &mut f64| {
            let tree = dux1b_settled_tree(ctx, doc, &menu, width, time);
            let (table, _) = dux1b_named_node(&tree, "Table").unwrap_or_else(|| panic!("Table"));
            let _ = dux1b_frame(ctx, doc, &menu, width, time, vec![dux1a_at(table, egui::accesskit::Action::Click)]);
            let tree = dux1b_settled_tree(ctx, doc, &menu, width, time);
            assert!(insert_table_popup_open(doc, ctx), "table popup at {width}");
            tree
        };
        let cell = |tree: &egui::accesskit::TreeUpdate, columns: u32, rows: u32| {
            let label = table_dimension_label(columns, rows);
            let (id, node) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(&label) && node.supports_action(egui::accesskit::Action::Click))
                .unwrap_or_else(|| panic!("{label}"));
            let b = node.bounds().unwrap_or_else(|| panic!("cell bounds"));
            (*id, egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)))
        };
        let mut expected = Vec::new();
        let breaks = || fs::read_to_string(&trace).unwrap_or_default().lines().filter(|line| *line == "command|.uno:InsertPagebreak").count();
        let mut expected_breaks = 0;
        for width in [1920., 640.] {
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            let (table, _) = dux1b_named_node(&tree, "Table").unwrap_or_else(|| panic!("Table"));
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(table, egui::accesskit::Action::Focus)]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![press(egui::Key::Space), egui::Event::Text(" ".to_owned())]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![release(egui::Key::Space)]);
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(insert_table_popup_open(doc, &ctx), "keyboard opens Table");
            let first = cell(&tree, 1, 1);
            assert_eq!(tree.focus, first.0, "keyboard opens to first dimension");
            let mut cells = Vec::new();
            for rows in 1..=TABLE_GRID_ROWS {
                for columns in 1..=TABLE_GRID_COLUMNS {
                    let (_, rect) = cell(&tree, columns, rows);
                    assert_eq!((rect.width(), rect.height()), (TABLE_GRID_CELL, TABLE_GRID_CELL));
                    let height = if width == 640. { 480. } else { 1032. };
                    assert!(rect.left() >= 0. && rect.right() <= width && rect.top() >= 0. && rect.bottom() <= height);
                    assert!(ctx.interactive_rects_last_pass().iter().any(|hit| hit.expand(1.).contains_rect(rect)), "grid hit clipped {rect:?}");
                    cells.push(rect);
                }
            }
            assert_eq!(cells.len(), 80);
            assert!(cells.iter().enumerate().all(|(i, rect)| cells.iter().skip(i + 1).all(|other| !rect.intersect(*other).is_positive())));
            let hover_pos = cell(&tree, 5, 4).1.center();
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(hover_pos)]);
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(tree.nodes.iter().any(|(_, node)| node.value() == Some(&table_preview_label(5, 4))), "pointer preview");
            for key in [egui::Key::ArrowRight, egui::Key::ArrowRight, egui::Key::ArrowDown] {
                let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![press(key)]);
                let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![release(key)]);
            }
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert_eq!(tree.focus, cell(&tree, 3, 2).0, "focus 3×2");
            assert!(
                tree.nodes.iter().any(|(_, node)| node.value() == Some(&table_preview_label(3, 2))),
                "stationary pointer must not override keyboard preview"
            );
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![press(egui::Key::Enter)]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![release(egui::Key::Enter)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            expected.push(crate::document::table_args(3, 2));
            assert_eq!(args(), expected);
            assert!(!insert_table_popup_open(doc, &ctx));
            let tree = open(&ctx, doc, width, &mut time);
            let (_, rect) = cell(&tree, 5, 4);
            let pos = rect.center();
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(pos), click(pos, true)]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![click(pos, false)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            expected.push(crate::document::table_args(5, 4));
            assert_eq!(args(), expected, "pointer 5×4");
            let tree = open(&ctx, doc, width, &mut time);
            let at = cell(&tree, 2, 3).0;
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(at, egui::accesskit::Action::Click)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            expected.push(crate::document::table_args(2, 3));
            assert_eq!(args(), expected, "AT 2×3");
            let tree = open(&ctx, doc, width, &mut time);
            let stale = cell(&tree, 10, 8).0;
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![press(egui::Key::Escape), dux1a_at(stale, egui::accesskit::Action::Click)]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![release(egui::Key::Escape)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert_eq!(args(), expected);
            assert!(!insert_table_popup_open(doc, &ctx));
            let tree = open(&ctx, doc, width, &mut time);
            let current = cell(&tree, 10, 8).0;
            assert_ne!(stale, current, "reopened grid must not recycle menu cell IDs");
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(stale, egui::accesskit::Action::Click)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert_eq!(args(), expected);
            // Outside a grid click is consumed and can't edit the canvas.
            let pos = egui::pos2(width / 2., 370.);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(pos), click(pos, true)]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![click(pos, false)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(!insert_table_popup_open(doc, &ctx));
            assert_eq!(args(), expected);
            let tree = open(&ctx, doc, width, &mut time);
            // Clicking Page Break to dismiss does not insert a break underneath.
            let (_, break_rect) = dux1b_named_node(&tree, "Page Break").unwrap_or_else(|| panic!("Page Break"));
            let pos = break_rect.center();
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(pos), click(pos, true)]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![click(pos, false)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(!insert_table_popup_open(doc, &ctx));
            assert_eq!(breaks(), expected_breaks, "click-away must not dispatch Page Break");
            let tree = open(&ctx, doc, width, &mut time);
            let (dialog, _) = dux1b_named_node(&tree, "Insert Table…").unwrap_or_else(|| panic!("advanced table dialog"));
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![press(egui::Key::Tab)]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![release(egui::Key::Tab)]);
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert_eq!(tree.focus, dialog, "Tab jumps from matrix to advanced dialog, not through 80 cells");
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![press(egui::Key::Enter)]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![release(egui::Key::Enter)]);
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(matches!(&doc.insert_panel,Some(InsertPanel::Table{rows,columns}) if rows=="2" && columns=="3"));
            assert!(!insert_table_popup_open(doc, &ctx));
            let (cancel, _) = dux1b_named_node(&tree, "Cancel").unwrap_or_else(|| panic!("Cancel"));
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(cancel, egui::accesskit::Action::Click)]);
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(doc.insert_panel.is_none());
            let (picture, _) = dux1b_named_node(&tree, "Picture").unwrap_or_else(|| panic!("Picture"));
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(picture, egui::accesskit::Action::Click)]);
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(matches!(&doc.insert_panel,Some(InsertPanel::Picture{path}) if path.is_empty()));
            let (cancel, _) = dux1b_named_node(&tree, "Cancel").unwrap_or_else(|| panic!("Cancel"));
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(cancel, egui::accesskit::Action::Click)]);
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(doc.insert_panel.is_none());
            let (page_break, _) = dux1b_named_node(&tree, "Page Break").unwrap_or_else(|| panic!("fresh Page Break"));
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(page_break, egui::accesskit::Action::Click)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            expected_breaks += 1;
            assert_eq!(breaks(), expected_breaks, "fresh Page Break still dispatches");
        }
        assert_eq!(args(), expected);
        assert_eq!(dux1b_trace_counts(&trace), before, "table interactions leaked raw canvas input");
        assert!(doc.is_dirty(), "actual quick table insertion edits the session");
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    #[test]
    fn view_ribbon_registry_groups_keep_every_existing_command() {
        let mut actual: Vec<_> = ribbon_groups(RibbonTab::View).flat_map(|group| group.commands.iter().copied()).collect();
        let mut expected = vec![
            CommandId::ReadMode,
            CommandId::FocusMode,
            CommandId::OutlineView,
            CommandId::DraftView,
            CommandId::WebLayout,
            CommandId::SideBySideView,
            CommandId::SplitView,
            CommandId::ToggleNavPane,
            CommandId::ToggleStylesPane,
            CommandId::Ruler,
            CommandId::VerticalRuler,
            CommandId::GoToPage,
            CommandId::PageGaps,
            CommandId::ZoomOut,
            CommandId::ZoomIn,
            CommandId::ZoomReset,
            CommandId::ZoomPageWidth,
            CommandId::ZoomPage,
        ];
        actual.sort_by_key(|id| *id as u8);
        expected.sort_by_key(|id| *id as u8);
        assert_eq!(actual, expected, "View grouping duplicated or lost a registry command");
    }

    #[test]
    fn view_ribbon_actual_checkbox_keyboard_pointer_and_zoom_routes() {
        let dir = TestDir::new("view-ribbon");
        let (config, trace) = dux1b_traced_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("view.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|error| panic!("{error}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        doc.active_tab = RibbonTab::View;
        for width in [1920.0, 640.0] {
            let ctx = dux1a_context();
            let mut time = 0.0;
            doc.ruler_open = false;
            doc.styles_open = false;
            let before = dux1b_trace_counts(&trace);
            let reach = |document: &mut DocumentWindow, time: &mut f64, label: &str| {
                retire_ribbon_page(document, &ctx);
                for _ in 0..ribbon_entries(RibbonTab::View).len() {
                    let tree = dux1b_settled_tree(&ctx, document, &menu, width, time);
                    if let Some((id, _, bounds)) = dux1b_leaf_nodes(&tree).into_iter().find(|(_, name, _)| name == label) {
                        let node = tree.nodes.iter().find(|(node_id, _)| *node_id == id).unwrap_or_else(|| panic!("{label}"));
                        return (id, bounds, node.1.clone());
                    }
                    let (next, _) = dux1b_named_node(&tree, "More ribbon groups").unwrap_or_else(|| panic!("missing {label}"));
                    let _ = dux1b_frame(&ctx, document, &menu, width, time, vec![dux1a_at(next, egui::accesskit::Action::Click)]);
                }
                panic!("unreachable {label}");
            };
            let (ruler, _, node) = reach(doc, &mut time, "Ruler");
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            let navigation =
                dux1b_leaf_nodes(&tree).into_iter().find(|(_, name, _)| name == "Navigation Pane").unwrap_or_else(|| panic!("Navigation Pane")).2;
            let caption = tree
                .nodes
                .iter()
                .find_map(|(_, node)| (node.label() == Some("Show") || node.value() == Some("Show")).then(|| node.bounds()).flatten())
                .unwrap_or_else(|| panic!("Show caption"));
            assert!(f64::from(navigation.bottom()) + 1.0 <= caption.y0, "navigation checkbox {navigation:?} overlaps caption {caption:?} at {width}");
            assert_eq!(node.role(), egui::accesskit::Role::CheckBox);
            assert_eq!(node.toggled(), Some(egui::accesskit::Toggled::False));
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(ruler, egui::accesskit::Action::Click)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(doc.ruler_open, "AT Ruler at {width}");
            let (ruler, _, node) = reach(doc, &mut time, "Ruler");
            assert_eq!(node.toggled(), Some(egui::accesskit::Toggled::True));
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(ruler, egui::accesskit::Action::Focus)]);
            let _ = dux1b_frame(
                &ctx,
                doc,
                &menu,
                width,
                &mut time,
                vec![dux1a_key(egui::Key::Space, egui::Modifiers::NONE), egui::Event::Text(" ".to_owned())],
            );
            let _ = dux1b_frame(
                &ctx,
                doc,
                &menu,
                width,
                &mut time,
                vec![egui::Event::Key { key: egui::Key::Space, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }],
            );
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(!doc.ruler_open, "keyboard Ruler at {width}");
            let (_, styles, node) = reach(doc, &mut time, "Styles Pane");
            assert_eq!(node.role(), egui::accesskit::Role::CheckBox);
            let pos = styles.center();
            let click = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(pos), click(true)]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![click(false)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert!(doc.styles_open, "pointer Styles Pane {width}");
            let (reset, _, node) = reach(doc, &mut time, "Reset zoom");
            assert_eq!(node.role(), egui::accesskit::Role::Button);
            doc.clear_zoom_preset();
            doc.zoom = 1.3;
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(reset, egui::accesskit::Action::Click)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert_eq!(doc.zoom, 1.0);
            for (label, preset) in [("Fit Page", ZoomPreset::WholePage), ("Page Width", ZoomPreset::PageWidth)] {
                let (node, _, _) = reach(doc, &mut time, label);
                let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(node, egui::accesskit::Action::Click)]);
                let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                assert_eq!(doc.zoom_preset, Some(preset));
            }
            for disabled in ["Web Layout", "Side-by-Side", "Split", "Go To Page", "Page Gaps"] {
                let (_, _, node) = reach(doc, &mut time, disabled);
                assert!(node.is_disabled(), "false capability: {disabled}");
            }
            assert_eq!(dux1b_trace_counts(&trace), before, "view controls leaked raw input at {width}");
            assert!(!doc.is_dirty());
        }
        assert_eq!(fs::read(source).unwrap_or_else(|error| panic!("{error}")), source_bytes());
    }

    #[test]
    fn calibrated_ribbon_roles_keep_distinct_actual_hit_areas() {
        let dir = TestDir::new("ribbon-glyph-metrics");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("ribbon.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        for scale in [1.0, 1.25] {
            let ctx = dux1a_context();
            ctx.set_pixels_per_point(scale);
            let mut time = 0.0;
            for width in [640.0, 1920.0] {
                doc.active_tab = RibbonTab::Home;
                retire_ribbon_page(doc, &ctx);
                let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                let bounds = |name| dux1b_named_node(&tree, name).unwrap_or_else(|| panic!("{name}")).1;
                let paste = bounds("Paste");
                let cut = bounds("Cut");
                let copy = bounds("Copy");
                assert!(paste.width() >= 40.0 && paste.height() >= 58.0, "{paste:?}");
                assert!(paste.height() >= cut.height() * 2.0, "{paste:?} {cut:?}");
                assert!(!paste.intersect(cut).is_positive() && !paste.intersect(copy).is_positive());
                doc.active_tab = RibbonTab::Layout;
                retire_ribbon_page(doc, &ctx);
                let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                let bounds = |name| dux1b_named_node(&tree, name).unwrap_or_else(|| panic!("{name}")).1;
                let large = [bounds("Margins"), bounds("Orientation"), bounds("Size")];
                let breaks = bounds("Breaks");
                for rect in large {
                    assert!(rect.width() >= 40.0 && rect.height() >= 58.0, "{rect:?}");
                    assert!(rect.height() >= breaks.height() * 2.0 && (rect.top() - breaks.top()).abs() <= 1.0, "large {rect:?}, small {breaks:?}");
                    assert!(!rect.intersect(breaks).is_positive());
                }
                assert!(breaks.width() >= 40.0 && breaks.height() >= 24.0, "{breaks:?}");
                assert!(large.windows(2).all(|pair| !pair[0].intersect(pair[1]).is_positive()));
            }
        }
    }

    #[test]
    fn page_setup_actual_menus_dispatch_and_dismiss_without_canvas_input() {
        let dir = TestDir::new("layout-menus");
        let (config, trace) = dux1b_traced_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("ribbon.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        doc.active_tab = RibbonTab::Layout;
        for (width, orientation, size, orientation_label, size_label, accesskit) in [
            (1920.0, PageOrientation::Landscape, PageSize::Letter, "Landscape", "Letter", true),
            (640.0, PageOrientation::Portrait, PageSize::A4, "Portrait", "A4", false),
            (640.0, PageOrientation::Landscape, PageSize::Legal, "Landscape", "Legal", true),
        ] {
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            let (margins, _) = dux1b_named_node(&tree, "Margins").unwrap_or_else(|| panic!("Margins"));
            assert!(tree.nodes.iter().find(|(id, _)| *id == margins).unwrap_or_else(|| panic!("Margins node")).1.is_disabled());
            let before = dux1b_trace_counts(&trace);
            for (label, option) in [("Orientation", orientation_label), ("Size", size_label)] {
                let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                let (button, _) = dux1b_named_node(&tree, label).unwrap_or_else(|| panic!("{label}"));
                let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(button, egui::accesskit::Action::Click)]);
                let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                let (target, option_node) = tree
                    .nodes
                    .iter()
                    .find(|(_, node)| node.label() == Some(option) && node.bounds().is_some() && node.supports_action(egui::accesskit::Action::Click))
                    .unwrap_or_else(|| {
                        panic!("popup choice {option}; nodes: {:?}", tree.nodes.iter().filter_map(|(_, n)| n.label()).collect::<Vec<_>>())
                    });
                assert!(!option_node.is_disabled(), "disabled {option}");
                if accesskit {
                    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(*target, egui::accesskit::Action::Click)]);
                } else {
                    let b = option_node.bounds().unwrap_or_else(|| panic!("bounds for {option}"));
                    let pos = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
                    let click =
                        |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
                    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(pos), click(true)]);
                    let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![click(false)]);
                }
                let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                assert!(
                    !ctx.data(|data| data.get_temp::<RibbonPage>(ribbon_page_id(doc)))
                        .unwrap_or_else(|| panic!("page"))
                        .combos
                        .iter()
                        .any(|id| egui::ComboBox::is_open(&ctx, *id)),
                    "{label} / {option} at {width} remains open; orientation {:?}, size {:?}",
                    doc.page_orientation,
                    doc.page_size
                );
            }
            assert_eq!(doc.page_orientation, orientation);
            assert_eq!(doc.page_size, Some(size));
            let after = dux1b_trace_counts(&trace);
            // Each existing page-format action collapses the fake bridge's selection
            // with one documented key down/up pair. No extra pointer/text or key
            // events may enter the document from the popup itself.
            assert_eq!(after[1] - before[1], 4);
            assert_eq!(after[2..4], before[2..4], "page setup activation leaked raw document input");

            // Clicking outside an open menu on the actual canvas dismisses it
            // and must not turn the dismissal click/release into a document edit.
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            let (size_button, _) = dux1b_named_node(&tree, "Size").unwrap_or_else(|| panic!("Size"));
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(size_button, egui::accesskit::Action::Click)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            let pos = egui::pos2(width / 2.0, 370.0);
            let click = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![egui::Event::PointerMoved(pos), click(true)]);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![click(false)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert_eq!(doc.page_size, Some(size));
            assert_eq!(dux1b_trace_counts(&trace), after, "click-away leaked document input");
            // Escape must dismiss without reading the page as raw keyboard input.
            let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            let (orientation_button, _) = dux1b_named_node(&tree, "Orientation").unwrap_or_else(|| panic!("Orientation"));
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_at(orientation_button, egui::accesskit::Action::Click)]);
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![dux1a_key(egui::Key::Escape, egui::Modifiers::NONE)]);
            let _ = dux1b_frame(
                &ctx,
                doc,
                &menu,
                width,
                &mut time,
                vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
            assert_eq!(doc.page_orientation, orientation);
            assert_eq!(dux1b_trace_counts(&trace), after, "Escape leaked document input");
        }
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920.0, &mut time);
        let before_break = dux1b_trace_counts(&trace);
        let (breaks, rect) = dux1b_named_node(&tree, "Breaks").unwrap_or_else(|| panic!("Breaks"));
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![dux1a_at(breaks, egui::accesskit::Action::Focus)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![dux1a_key(egui::Key::Enter, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(
            &ctx,
            doc,
            &menu,
            1920.0,
            &mut time,
            vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }],
        );
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920.0, &mut time);
        let option = tree
            .nodes
            .iter()
            .find_map(|(id, node)| {
                let b = node.bounds()?;
                (node.label() == Some("Page Break") && b.y0 >= rect.bottom() as f64 - 2.0).then_some(*id)
            })
            .unwrap_or_else(|| panic!("keyboard opened Breaks"));
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![dux1a_at(option, egui::accesskit::Action::Click)]);
        let log = fs::read_to_string(trace).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(log.lines().filter(|l| *l == "command|.uno:InsertPagebreak").count(), 1);
        assert_eq!(log.lines().filter(|l| l.starts_with("key|")).count(), before_break[1], "keyboard menu activation leaked into canvas");
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    include!("wide_paragraph_input_tests.rs");
    include!("wide_font_input_tests.rs");
    include!("wide_clipboard_input_tests.rs");
    include!("font_modal_input_tests.rs");
    include!("root_ribbon_paste_tests.rs");
    include!("font_modal_escape_tests.rs");

    fn status_input_trace_config(dir: &TestDir) -> (EngineConfig, PathBuf) {
        let config = dir.config();
        let bridge = dir.path().join("fake_bridge.py");
        let trace = dir.path().join("status-input.log");
        let script = fs::read_to_string(&bridge).unwrap_or_else(|e| panic!("{e}"));
        let marker = "    message = json.loads(payload)\n";
        assert_eq!(script.matches(marker).count(), 1);
        // Record only requests sent to the synthetic fixture, not real user data.
        let replacement = format!(
            "{marker}    with open({:?}, 'a', encoding='utf-8') as trace:\n        print(message.get('type',''), message.get('event',''), message.get('command',''), message.get('x',''), message.get('y',''), message.get('text',''), message.get('button',''), message.get('key_code',''), sep='|', file=trace)\n",
            trace.to_string_lossy()
        );
        fs::write(&bridge, script.replace(marker, &replacement)).unwrap_or_else(|e| panic!("{e}"));
        (config, trace)
    }

    fn status_input_trace(path: &Path) -> Vec<String> {
        fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("trace: {e}"))
            .lines()
            .filter(|line| ["mouse|", "key|", "ext_text_input|", "command|"].iter().any(|prefix| line.starts_with(prefix)))
            .map(str::to_owned)
            .collect()
    }

    fn status_input_surface(ctx: &egui::Context, document: &DocumentWindow) -> StatusSurface {
        ctx.data(|data| data.get_temp::<StatusInputRoute>(status_input_id(document)))
            .and_then(|route| route.surface)
            .unwrap_or_else(|| panic!("actual status surface"))
    }

    fn status_input_node(
        tree: &egui::accesskit::TreeUpdate,
        role: egui::accesskit::Role,
        label: &str,
        surface: &StatusSurface,
    ) -> (egui::accesskit::NodeId, egui::Pos2) {
        let (id, hit) = tree
            .nodes
            .iter()
            .find_map(|(id, node)| {
                let b = node.bounds()?;
                let r = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)).intersect(surface.rect);
                (node.role() == role && node.label().or(node.value()) == Some(label) && r.is_positive()).then_some((*id, r))
            })
            .unwrap_or_else(|| panic!("actual {role:?} {label} in {:?}", surface.rect));
        (id, hit.center())
    }

    fn status_input_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
    }

    fn status_input_key(key: egui::Key, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }
    }

    fn status_input_click(ctx: &egui::Context, document: &mut DocumentWindow, menu: &WindowMenu, width: f32, time: &mut f64, pos: egui::Pos2) {
        let _ = dux1b_frame(ctx, document, menu, width, time, vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)]);
        let _ = dux1b_frame(ctx, document, menu, width, time, vec![status_input_button(pos, false)]);
    }

    fn status_geometry_frame(
        ctx: &egui::Context,
        document: &mut DocumentWindow,
        menu: &WindowMenu,
        dimensions: egui::Vec2,
        scale: f32,
        time: &mut f64,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        *time += 0.045;
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, dimensions)),
            time: Some(*time),
            events,
            ..Default::default()
        };
        input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap_or_else(|| panic!("root viewport")).native_pixels_per_point = Some(scale);
        let mut output = ctx.run_ui(input, |ui| {
            let parent_style = Arc::clone(ui.style());
            let light_style = ctx.style_of(egui::Theme::Light);
            let dark_style = ctx.style_of(egui::Theme::Dark);
            let _ = show_document(document, ui, menu);
            // The unchanged Ribbon locally mutates and restores spacing with COW;
            // the exact merged baseline restores the full Style but not the outer
            // document's original Arc. The status-local Arc is checked above.
            assert_eq!(ui.style().as_ref(), parent_style.as_ref(), "document parent style values changed");
            assert!(Arc::ptr_eq(&ctx.style_of(egui::Theme::Light), &light_style));
            assert!(Arc::ptr_eq(&ctx.style_of(egui::Theme::Dark), &dark_style), "status separator changed global style");
        });
        assert_eq!(output.pixels_per_point, scale, "actual native-pixel scale");
        assert_eq!(ctx.input(|i| i.content_rect().size()), dimensions, "actual logical viewport");
        output.textures_delta.clear();
        output
    }

    fn status_geometry_measure(
        ctx: &egui::Context,
        document: &DocumentWindow,
        output: &egui::FullOutput,
        dimensions: egui::Vec2,
        tokens: theme::Tokens,
        long_notice_overflows: bool,
    ) -> (egui::Rect, egui::Rect) {
        let surface = status_input_surface(ctx, document);
        let top = dimensions.y - theme::size::STATUS_BAR;
        let expected = egui::Rect::from_min_max(egui::pos2(0.0, top), dimensions.to_pos2());
        assert_eq!(surface.rect, expected, "actual visible status panel");
        let scope = ctx.widget_rect_last_pass(surface.scope).unwrap_or_else(|| panic!("actual status content scope rect"));
        assert!(
            scope.rect.top() >= top + 1.0 - 0.01 && scope.rect.bottom() <= dimensions.y + 0.01,
            "actual status content overflow: {:?}",
            scope.rect
        );
        let fill = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(r) if r.fill == tokens.status && r.rect.width() >= dimensions.x - 0.5 && r.rect.top() >= top - 1.0 => {
                    Some((r.rect, shape.clip_rect))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("actual status paint"));
        assert!(
            (fill.0.top() - (top + 1.0)).abs() <= 0.01 && (fill.0.bottom() - dimensions.y).abs() <= 0.01,
            "status fill must have 21 actual points: {fill:?}"
        );
        assert_eq!(fill.1.bottom(), dimensions.y);
        let lines = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::LineSegment { points, stroke }
                    if (points[0].y - points[1].y).abs() < 0.01
                        && (points[1].x - points[0].x).abs() >= dimensions.x - 0.5
                        && (points[0].y - (top + 0.5)).abs() < 0.01 =>
                {
                    Some(*stroke)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(lines, vec![egui::Stroke::new(1.0, tokens.status_separator)], "one actual top edge with reserved width");
        let inner_dividers = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::LineSegment { points, stroke }
                    if (points[0].x - points[1].x).abs() < 0.01
                        && points[0].y >= top
                        && points[1].y <= dimensions.y + 0.01
                        && points[1].y - points[0].y >= 19.9
                        && points[0].x >= shape.clip_rect.left()
                        && points[0].x <= shape.clip_rect.right() =>
                {
                    Some(*stroke)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(inner_dividers.iter().all(|stroke| stroke.color == tokens.divider), "visible inner status dividers retain original style");
        // The exact merged baseline's single-line notice can exceed the entire
        // compact viewport, leaving all separators off screen. Only the actual
        // overflowing notice fixture may exercise that unchanged horizontal route.
        assert_eq!(inner_dividers.is_empty(), long_notice_overflows, "original visible divider presence");
        let central = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(r)
                    if r.fill == tokens.workspace
                        && r.rect.width() >= dimensions.x - 0.5
                        && r.rect.top() > 0.0
                        && (r.rect.bottom() - top).abs() < 0.01 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("actual central workspace ends at corrected status edge"));
        let (width, height) = document.rendered_extent_px();
        let physical = egui::vec2(width as f32 * document.zoom, height as f32 * document.zoom);
        let page = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(r) if r.fill == tokens.page && (r.rect.size() - physical).length() < 0.05 && r.rect.top() > 0.0 => {
                    assert!(shape.clip_rect.bottom() <= top + 0.01, "page render clip crosses status");
                    Some(r.rect)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("actual fixed document physical page rect {physical:?}"));
        (central, page)
    }

    fn status_geometry_named_rects(tree: &egui::accesskit::TreeUpdate, surface: &StatusSurface) -> Vec<(egui::accesskit::NodeId, egui::Rect, bool)> {
        use egui::accesskit::{Action, Role};
        [
            (Role::Button, "Print Layout", false),
            (Role::Button, "Read Mode", false),
            (Role::Button, "Focus", false),
            (Role::Button, "Local status and controls", false),
            (Role::Button, "Zoom in", false),
            (Role::Button, "Zoom out", false),
            (Role::Button, "Proofing", true),
            (Role::Button, "Web Layout", true),
            (Role::Slider, "Zoom", false),
            (Role::SpinButton, "Zoom", false),
        ]
        .into_iter()
        .map(|(role, name, disabled)| {
            let localized = if name == "100%" { name } else { i18n::t(name) };
            let mut matches = tree.nodes.iter().filter_map(|(id, node)| {
                let b = node.bounds()?;
                let r = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
                (node.role() == role && node.label().or(node.value()) == Some(localized) && r.top() >= surface.rect.top() - 5.0)
                    .then_some((*id, node, r))
            });
            let (id, node, r) = matches.next().unwrap_or_else(|| panic!("actual status control {name} {role:?}"));
            assert!(matches.next().is_none(), "duplicate actual status control {name} {role:?}");
            assert_eq!(node.is_disabled(), disabled, "status availability {name}");
            if role == Role::Button {
                assert_eq!(node.supports_action(Action::Click), !disabled, "status click action {name}");
            }
            assert!(
                r.top() >= surface.rect.top() + 1.0 - 0.01 && r.bottom() <= surface.rect.bottom() + 0.01,
                "vertically clipped status control {name} {r:?}, {:?}",
                surface.rect
            );
            assert!((r.height() - 20.0).abs() < 0.1, "status control height {name} {r:?}");
            (id, r, disabled)
        })
        .collect()
    }

    #[test]
    fn status_geometry_actual_frame_fill_leaf_hits_and_style_at_real_dpi() {
        let dir = TestDir::new("status-geometry");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("A very long synthetic title for status geometry.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        let cases = [(640.0, 480.0), (900.0, 600.0), (1100.0, 800.0), (1366.0, 768.0), (1920.0, 1032.0)];
        let mut count = 0;
        for language in ["en", "vi"] {
            assert!(i18n::set_language(language));
            for theme_name in ["white", "black", "colorful", "dark-gray"] {
                let choice = theme::ThemeChoice::from_preference(Some(theme_name));
                let dark = matches!(theme_name, "black" | "dark-gray");
                let tokens = theme::Tokens::from_theme(choice, true, dark);
                for scale in [1.0, 1.25] {
                    let ctx = dux1a_context();
                    theme::apply_preference(&ctx, Some(theme_name), true);
                    let mut time = 0.0;
                    let mut ids: Option<(bool, Vec<egui::accesskit::NodeId>)> = None;
                    for (width, height) in cases {
                        if matches!(theme_name, "colorful" | "dark-gray") && width != 640.0 && width != 1920.0 {
                            continue;
                        }
                        doc.status = None;
                        doc.zoom = 1.0;
                        doc.zoom_preset = None;
                        let dimensions = egui::vec2(width, height);
                        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
                        let out = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
                        let (_, page) = status_geometry_measure(&ctx, doc, &out, dimensions, tokens, false);
                        let extent = doc.rendered_extent_px();
                        assert_eq!(page.size(), egui::vec2(extent.0 as f32, extent.1 as f32));
                        let tree = dux1a_tree(out);
                        let surface = status_input_surface(&ctx, doc);
                        let leaves = status_geometry_named_rects(&tree, &surface);
                        // Actual physical zoom order and view role sizes, not a
                        // separate synthetic layout or only painted glyphs.
                        let rect = |index: usize| leaves[index].1;
                        assert!(
                            rect(5).right() <= rect(8).left() && rect(8).right() <= rect(4).left() && rect(4).right() <= rect(9).left(),
                            "Word order: minus, slider, plus, percentage"
                        );
                        assert!(
                            rect(2).right() <= rect(1).left() && rect(1).right() <= rect(0).left() && rect(0).right() <= rect(7).left(),
                            "Focus / Read / Print / Web order"
                        );
                        assert!((rect(2).width() - STATUS_FOCUS_WIDTH).abs() < 0.1);
                        let actual_ids = leaves.iter().map(|(id, _, _)| *id).collect::<Vec<_>>();
                        let compact = status_responsive_state(&ctx, doc).compact.unwrap_or_else(|| panic!("actual status route"));
                        assert_eq!(compact, width == 640.0, "actual default compact route {width}");
                        if let Some((previous_mode, previous)) = &ids {
                            if *previous_mode == compact {
                                assert_eq!(&actual_ids, previous, "status IDs stable on unchanged route across width");
                            } else {
                                assert!(actual_ids.iter().all(|id| !previous.contains(id)), "retired status route IDs must differ");
                            }
                        }
                        ids = Some((compact, actual_ids));
                        status_assert_horizontal(&tree, &surface, dimensions.x);
                        let hits = ctx.interactive_rects_last_pass();
                        for (_, rect, disabled) in leaves {
                            if !disabled {
                                assert!(
                                    hits.iter().any(|h| (h.min - rect.min).length() < 0.7 && (h.max - rect.max).length() < 0.7),
                                    "actual full-height status hit not found {rect:?}"
                                );
                            }
                        }
                        println!(
                            "status geometry {width}x{height} {language}/{theme_name} scale={scale} : outer22 fill21, 10 actual status controls"
                        );
                        count += 1;
                    }
                }
            }
        }
        assert_eq!(count, 56, "complete width/theme/locale/DPI matrix");
        assert!(i18n::set_language("en"));
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    #[test]
    fn status_geometry_keeps_height_for_dirty_truncated_and_long_single_line_notice() {
        let dir = TestDir::new("status-geometry-notice");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("status-notice.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        doc.mark_edited();
        assert!(doc.is_dirty());
        for language in ["en", "vi"] {
            assert!(i18n::set_language(language));
            let ctx = dux1a_context();
            theme::apply_preference(&ctx, Some("white"), true);
            let tokens = theme::Tokens::from_theme(theme::ThemeChoice::White, true, false);
            let mut time = 0.0;
            for (dimensions, long) in [(egui::vec2(640.0, 480.0), false), (egui::vec2(640.0, 480.0), true), (egui::vec2(1920.0, 1032.0), true)] {
                let notice = match (language, long) {
                    ("vi", true) => "Thông báo tổng hợp dài, chỉ kiểm tra thanh trạng thái trên tài liệu mẫu. ".repeat(4),
                    (_, true) => "Long synthetic notice for checking status geometry only. ".repeat(4),
                    ("vi", false) => "Thông báo ngắn".to_owned(),
                    (_, false) => "Short notice".to_owned(),
                };
                doc.page_number = Some(123);
                doc.word_count = Some(98765);
                doc.char_count = Some(654321);
                for _ in 0..2 {
                    doc.status = Some(notice.clone());
                    doc.tile_truncated = true;
                    let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, 1.25, &mut time, vec![]);
                }
                doc.status = Some(notice.clone());
                doc.tile_truncated = true;
                let out = status_geometry_frame(&ctx, doc, &menu, dimensions, 1.25, &mut time, vec![]);
                let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("actual status accessibility tree"));
                let bounds = tree
                    .nodes
                    .iter()
                    .find_map(|(_, node)| node.label().or(node.value()).is_some_and(|label| label.contains(&notice)).then(|| node.bounds()).flatten())
                    .unwrap_or_else(|| panic!("actual status notice bounds"));
                assert!(bounds.x1 <= f64::from(dimensions.x), "actual full accessible notice exceeds viewport: {bounds:?}");
                assert!(bounds.y0 >= f64::from(dimensions.y - 21.0) && bounds.y1 <= f64::from(dimensions.y), "actual notice vertically clipped");
                let _ = status_geometry_measure(&ctx, doc, &out, dimensions, tokens, false);
                let surface = status_input_surface(&ctx, doc);
                assert_eq!(surface.rect.height(), 22.0);
                status_assert_horizontal(tree, &surface, dimensions.x);
                println!("actual dirty/truncated notice {language} {dimensions:?} long={long} fully bounded status and canvas geometry verified");
            }
        }
        assert!(i18n::set_language("en"));
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    fn status_responsive_state(ctx: &egui::Context, doc: &DocumentWindow) -> StatusResponsiveState {
        ctx.data(|data| data.get_temp::<StatusResponsiveState>(status_responsive_id(status_input_id(doc))))
            .unwrap_or_else(|| panic!("actual responsive status state"))
    }

    fn status_assert_horizontal(tree: &egui::accesskit::TreeUpdate, surface: &StatusSurface, width: f32) {
        use egui::accesskit::Role;
        let mut right = Vec::new();
        let mut left = Vec::new();
        for (_, node) in &tree.nodes {
            let Some(b) = node.bounds() else { continue };
            let Some(name) = node.label().or(node.value()) else { continue };
            let rect = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
            if rect.top() < surface.rect.top() || rect.bottom() > surface.rect.bottom() + 0.01 {
                continue;
            }
            if node.role() == Role::Label || (node.role() == Role::Button && name == i18n::t("Proofing")) {
                left.push((name, rect));
            } else if matches!(node.role(), Role::Button | Role::Slider | Role::SpinButton) {
                right.push((name, rect));
            }
        }
        let (_, more) = right.iter().find(|(name, _)| *name == i18n::t("Local status and controls")).unwrap_or_else(|| panic!("actual More edge"));
        let right_left = more.left();
        assert!(
            (width - theme::spacing::SM - right_left - STATUS_RIGHT_WIDTH).abs() <= 0.1,
            "actual right cluster width changed {right_left} at {width}"
        );
        assert_eq!(right.len(), 9, "actual right view/zoom/More actionable and disabled leaves");
        for (name, rect) in &right {
            assert!(
                rect.left() >= right_left - 0.05 && rect.right() <= width - theme::spacing::SM + 0.05,
                "right status hit outside reservation: {name} {rect:?}"
            );
        }
        for (i, (name, rect)) in right.iter().enumerate() {
            assert!(right[i + 1..].iter().all(|(_, other)| rect.intersect(*other).width() <= 0.05), "overlapping right control {name}");
        }
        assert!(
            left.iter().any(|(name, _)| name.starts_with(i18n::tf("Page {page}", &[("page", "")]).trim())),
            "actual page label remains discoverable"
        );
        for (name, rect) in &left {
            assert!(
                rect.left() >= theme::spacing::SM - 0.05 && rect.right() <= right_left - STATUS_GROUP_GAP + 0.05,
                "left metadata overlaps right controls: {name} {rect:?} right={right_left}"
            );
        }
        for (i, (name, rect)) in left.iter().enumerate() {
            assert!(left[i + 1..].iter().all(|(_, other)| rect.intersect(*other).width() <= 0.05), "overlapping left metadata {name} {rect:?}");
        }
    }

    fn status_actual_page_shape(output: &egui::FullOutput, document: &DocumentWindow, tokens: theme::Tokens) -> (egui::Rect, egui::Rect) {
        let (width, height) = document.rendered_extent_px();
        let size = egui::vec2(width as f32 * document.zoom, height as f32 * document.zoom);
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect) if rect.fill == tokens.page && (rect.rect.size() - size).length() < 0.05 && rect.rect.top() > 0.0 => {
                    Some((rect.rect, shape.clip_rect))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("actual document page shape and clip"))
    }

    #[test]
    fn word_paper_canvas_flat_border_scroll_and_zoom_geometry() {
        let dir = TestDir::new("word-paper-workspace");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("paper.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        let dimensions = egui::vec2(1100.0, 800.0);
        let scroll = canvas_scroll_style(egui::style::ScrollStyle::default());
        assert!(!scroll.floating && scroll.fade.strength == 0.0);
        assert_eq!(scroll.allocated_width(), 17.0);
        for (choice, name, scale) in [(theme::ThemeChoice::White, "white", 1.0), (theme::ThemeChoice::Black, "black", 1.25)] {
            let ctx = dux1a_context();
            theme::apply_preference(&ctx, Some(name), true);
            let tokens = theme::Tokens::from_theme(choice, true, name == "black");
            doc.zoom = 1.0;
            doc.zoom_preset = None;
            doc.ruler_open = false;
            doc.vertical_ruler_open = false;
            let mut time = 0.0;
            for _ in 0..6 {
                let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
            }
            let output = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
            let (central, _) = status_geometry_measure(&ctx, doc, &output, dimensions, tokens, false);
            let (page, _) = status_actual_page_shape(&output, doc, tokens);
            assert!(
                (page.top() - central.top() - theme::size::PAGE_MARGIN_Y).abs() <= 1.0 / scale,
                "paper top spacing at {scale}: {page:?} {central:?}"
            );
            let paper_shapes = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(r) if r.rect == page => Some(r),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert!(paper_shapes.iter().any(|r| r.fill == tokens.page && r.corner_radius == egui::CornerRadius::ZERO));
            assert!(paper_shapes.iter().any(|r| r.stroke == egui::Stroke::new(1.0, tokens.page_border)
                && r.stroke_kind == egui::StrokeKind::Outside
                && r.corner_radius == egui::CornerRadius::ZERO));
            let tree = dux1a_tree(output);
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, n)| n.role() == egui::accesskit::Role::ScrollBar && n.label() == Some(i18n::t("Vertical document scroll"))),
                "visible named scrollbar at {scale}"
            );
            let pos = egui::pos2(page.center().x, central.top() + 80.0);
            let _ = status_geometry_frame(
                &ctx,
                doc,
                &menu,
                dimensions,
                scale,
                &mut time,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, -80.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            let output = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
            let (after, _) = status_actual_page_shape(&output, doc, tokens);
            assert!(after.top() < page.top(), "wheel must move the actual paper at {scale}");
            assert_eq!(after.size(), page.size());
            assert!(!doc.is_dirty(), "scrolling is not editing");
            // At 200% the page extends underneath the scrollbar in raw
            // content coordinates. A press beginning on the actual bar and
            // released over the paper must stay outside the engine route.
            doc.zoom = 2.0;
            for _ in 0..6 {
                let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
            }
            let tree = dux1a_tree(status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]));
            let bounds = tree
                .nodes
                .iter()
                .find_map(|(_, n)| {
                    (n.role() == egui::accesskit::Role::ScrollBar && n.label() == Some(i18n::t("Vertical document scroll")))
                        .then(|| n.bounds())
                        .flatten()
                })
                .unwrap_or_else(|| panic!("scrollbar bounds"));
            let bar = egui::pos2(((bounds.x0 + bounds.x1) * 0.5) as f32, ((bounds.y0 + bounds.y1) * 0.5) as f32);
            let target = egui::pos2(central.center().x, central.top() + 80.0);
            let before = status_input_trace(&trace);
            let _ = status_geometry_frame(
                &ctx,
                doc,
                &menu,
                dimensions,
                scale,
                &mut time,
                vec![egui::Event::PointerMoved(bar), status_input_button(bar, true)],
            );
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![egui::Event::PointerMoved(target)]);
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![status_input_button(target, false)]);
            assert_eq!(status_input_trace(&trace), before, "scrollbar-origin gesture must not reach engine");
        }
    }

    #[test]
    fn status_responsive_more_exposes_full_omitted_details_with_bounded_popup() {
        use egui::accesskit::{Action, Role};
        let dir = TestDir::new("status-responsive-details");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("status-responsive.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        doc.mark_edited();
        let before = status_input_trace(&trace);
        for language in ["en", "vi"] {
            assert!(i18n::set_language(language));
            let ctx = dux1a_context();
            theme::apply_preference(&ctx, Some("black"), true);
            let tokens = theme::Tokens::from_theme(theme::ThemeChoice::Black, true, true);
            let dimensions = egui::vec2(640.0, 480.0);
            let mut time = 0.0;
            let notice = if language == "vi" {
                "Thông báo mẫu rất dài, chỉ kiểm tra giao diện.\nDòng thứ hai có dấu tiếng Việt. ".repeat(12)
            } else {
                "Long synthetic notice for status layout only.\nSecond line remains available. ".repeat(12)
            };
            let notice = format!("{notice}\n{}", "W".repeat(256));
            let set = |doc: &mut DocumentWindow| {
                doc.status = Some(notice.clone());
                doc.tile_truncated = true;
                doc.page_number = Some(u32::MAX);
                doc.word_count = Some(u32::MAX);
                doc.char_count = Some(u32::MAX);
            };
            for _ in 0..3 {
                set(doc);
                let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, 1.25, &mut time, vec![]);
            }
            set(doc);
            let out = status_geometry_frame(&ctx, doc, &menu, dimensions, 1.25, &mut time, vec![]);
            let _ = status_geometry_measure(&ctx, doc, &out, dimensions, tokens, false);
            let page_before = status_actual_page_shape(&out, doc, tokens);
            let tree = dux1a_tree(out);
            let surface = status_input_surface(&ctx, doc);
            status_assert_horizontal(&tree, &surface, dimensions.x);
            let (more, _) = status_input_node(&tree, Role::Button, i18n::t("Local status and controls"), &surface);
            set(doc);
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, 1.25, &mut time, vec![dux1a_at(more, Action::Click)]);
            for _ in 0..2 {
                set(doc);
                let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, 1.25, &mut time, vec![]);
            }
            set(doc);
            let tree = dux1a_tree(status_geometry_frame(&ctx, doc, &menu, dimensions, 1.25, &mut time, vec![]));
            assert!(egui::Popup::is_id_open(&ctx, surface.popup_id), "actual compact More opened");
            let area = ctx.memory(|memory| memory.area_rect(surface.popup_id)).unwrap_or_else(|| panic!("actual popup area"));
            let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, dimensions);
            assert!(viewport.expand(0.1).contains_rect(area), "actual popup not fully inside viewport: {area:?}");
            assert!(area.height() < dimensions.y - 22.0, "long details must not expand popup beyond available height");
            let texts = tree.nodes.iter().filter_map(|(_, node)| node.label().or(node.value())).collect::<Vec<_>>();
            for label in [
                notice.as_str(),
                i18n::t("Only part of the document is rendered (tile limit)."),
                i18n::t("Text Predictions: Off"),
                i18n::t("Accessibility: Unavailable"),
            ] {
                assert!(texts.contains(&label), "actual full omitted detail missing: {label}");
            }
            let proof = tree
                .nodes
                .iter()
                .find(|(_, node)| node.role() == Role::Button && node.label() == Some(i18n::t("Proofing")))
                .unwrap_or_else(|| panic!("actual omitted Proofing"));
            println!("actual omitted Proofing disabled={} Click={}", proof.1.is_disabled(), proof.1.supports_action(Action::Click));
            assert!(proof.1.is_disabled() && !proof.1.supports_action(Action::Click), "omitted proofing must not become available");
            assert!(texts.contains(&i18n::t("Proofing is unavailable: no offline dictionary engine is wired and network proofing is never used.")));
            assert!(texts.contains(&i18n::tf("Page {page}", &[("page", &u32::MAX.to_string())]).as_str()));
            assert!(texts.contains(&i18n::tf("{count} words", &[("count", &u32::MAX.to_string())]).as_str()));
            let (auto, _) = dux1b_named_node(&tree, if doc.autosave_enabled() { "AutoSave: On" } else { "AutoSave: Off" })
                .unwrap_or_else(|| panic!("original AutoSave action still reachable"));
            assert!(tree.nodes.iter().any(|(id, node)| *id == auto && !node.is_disabled()));
            // Real wheel scroll over the long read-only details must move those
            // actual label bounds, not the underlying document's page/scroll area.
            let node_rect = |tree: &egui::accesskit::TreeUpdate, name: &str| {
                tree.nodes
                    .iter()
                    .find_map(|(_, n)| {
                        let b = n.bounds()?;
                        (n.label().or(n.value()) == Some(name))
                            .then(|| egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)))
                    })
                    .unwrap_or_else(|| panic!("actual {name} bounds"))
            };
            let page = node_rect(&tree, i18n::t("Document canvas"));
            let old_notice = node_rect(&tree, &notice);
            let visible_notice = old_notice.intersect(area);
            assert!(visible_notice.is_positive(), "real visible notice details before wheel");
            let wheel_pos = visible_notice.center();
            set(doc);
            let _ = status_geometry_frame(
                &ctx,
                doc,
                &menu,
                dimensions,
                1.25,
                &mut time,
                vec![
                    egui::Event::PointerMoved(wheel_pos),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, -120.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            for _ in 0..3 {
                set(doc);
                let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, 1.25, &mut time, vec![]);
            }
            set(doc);
            let scroll_output = status_geometry_frame(&ctx, doc, &menu, dimensions, 1.25, &mut time, vec![]);
            assert_eq!(status_actual_page_shape(&scroll_output, doc, tokens), page_before, "popup wheel changed real document page rect or clip");
            let scrolled = dux1a_tree(scroll_output);
            assert!(node_rect(&scrolled, &notice).top() < old_notice.top() - 1.0, "details scroll must actually move the long label");
            assert_eq!(node_rect(&scrolled, i18n::t("Document canvas")), page, "popup wheel moved the underlying document canvas");
            assert_eq!(doc.zoom, 1.0, "popup wheel changed zoom");
            set(doc);
            let _ = status_geometry_frame(
                &ctx,
                doc,
                &menu,
                dimensions,
                1.25,
                &mut time,
                vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)],
            );
            set(doc);
            let _ = status_geometry_frame(
                &ctx,
                doc,
                &menu,
                dimensions,
                1.25,
                &mut time,
                vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)],
            );
            assert!(!egui::Popup::is_id_open(&ctx, surface.popup_id));
        }
        assert_eq!(status_input_trace(&trace), before, "read-only status details or dismissal leaked raw document input");
        assert!(i18n::set_language("en"));
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    #[test]
    fn status_responsive_retired_routes_never_dispatch_and_current_actions_still_work() {
        use egui::accesskit::{Action, Role};
        let dir = TestDir::new("status-responsive-routes");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("status-routes.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        let wide = dux1b_settled_tree(&ctx, doc, &menu, 1920.0, &mut time);
        let old_surface = status_input_surface(&ctx, doc);
        let (wide_plus, _) = status_input_node(&wide, Role::Button, "Zoom in", &old_surface);
        let (wide_more, _) = status_input_node(&wide, Role::Button, "Local status and controls", &old_surface);
        let before = status_input_trace(&trace);
        let saved_auto = doc.autosave_enabled();
        let label = if saved_auto { "AutoSave: On" } else { "AutoSave: Off" };
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![dux1a_at(wide_more, Action::Click)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920.0, &mut time);
        assert!(egui::Popup::is_id_open(&ctx, old_surface.popup_id));
        let (old_auto, _) = dux1b_named_node(&tree, label).unwrap_or_else(|| panic!("actual wide menu action"));
        let _ = dux1b_frame(
            &ctx,
            doc,
            &menu,
            640.0,
            &mut time,
            vec![dux1a_at(old_auto, Action::Click), status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)],
        );
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
        assert!(!egui::Popup::is_id_open(&ctx, old_surface.popup_id));
        assert_eq!(doc.autosave_enabled(), saved_auto);
        assert_eq!(status_input_trace(&trace), before);
        let compact = dux1b_settled_tree(&ctx, doc, &menu, 640.0, &mut time);
        let surface = status_input_surface(&ctx, doc);
        let (first_plus, _) = status_input_node(&compact, Role::Button, "Zoom in", &surface);
        let (first_more, _) = status_input_node(&compact, Role::Button, "Local status and controls", &surface);
        let first_epoch = status_responsive_state(&ctx, doc).epoch;
        assert_ne!(first_plus, wide_plus);
        assert_ne!(first_more, wide_more);
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![dux1a_at(first_more, Action::Click)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640.0, &mut time);
        assert!(egui::Popup::is_id_open(&ctx, surface.popup_id));
        let (old_compact_auto, _) = dux1b_named_node(&tree, label).unwrap_or_else(|| panic!("actual compact menu action"));
        // A changed set of details closes the actual old popup before dispatch.
        doc.status = Some("Synthetic changed notice for the open status menu. ".repeat(8));
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![dux1a_at(old_compact_auto, Action::Click)]);
        assert!(!egui::Popup::is_id_open(&ctx, surface.popup_id));
        assert_eq!(doc.autosave_enabled(), saved_auto);
        assert_eq!(status_input_trace(&trace), before);
        doc.status = None;
        let unchanged = dux1b_settled_tree(&ctx, doc, &menu, 640.0, &mut time);
        let after_popup_retire = status_input_node(&unchanged, Role::Button, "Zoom in", &status_input_surface(&ctx, doc)).0;
        assert_ne!(after_popup_retire, first_plus, "material open-popup details transition retires compact identities");
        assert!(status_responsive_state(&ctx, doc).epoch > first_epoch);
        let metadata_id = |tree: &egui::accesskit::TreeUpdate, name: &str| {
            tree.nodes
                .iter()
                .find_map(|(id, n)| (n.role() == Role::Label && n.label().or(n.value()) == Some(name)).then_some(*id))
                .unwrap_or_else(|| panic!("actual metadata {name}"))
        };
        let page_id = metadata_id(&unchanged, "Page —");
        let words_id = metadata_id(&unchanged, "Words: —");
        doc.status = Some("Closed-menu synthetic notice".to_owned());
        let stable = dux1b_settled_tree(&ctx, doc, &menu, 640.0, &mut time);
        assert_eq!(metadata_id(&stable, "Page —"), page_id, "page identity shifted with metadata slots");
        assert_eq!(metadata_id(&stable, "Words: —"), words_id, "words identity shifted with metadata slots");
        assert_eq!(
            status_input_node(&stable, Role::Button, "Zoom in", &status_input_surface(&ctx, doc)).0,
            after_popup_retire,
            "ordinary dynamic left does not shift right IDs"
        );
        doc.status = None;
        let stable = dux1b_settled_tree(&ctx, doc, &menu, 640.0, &mut time);
        let (new_more, _) = status_input_node(&stable, Role::Button, "Local status and controls", &status_input_surface(&ctx, doc));
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![dux1a_at(new_more, Action::Click)]);
        let reopened = dux1b_settled_tree(&ctx, doc, &menu, 640.0, &mut time);
        let (new_auto, _) = dux1b_named_node(&reopened, label).unwrap_or_else(|| panic!("current real menu action"));
        assert_ne!(new_auto, old_compact_auto, "retired popup item ID recycled");
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![dux1a_at(old_compact_auto, Action::Click)]);
        assert_eq!(doc.autosave_enabled(), saved_auto, "retired popup item dispatched after reopen");
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![dux1a_at(first_plus, Action::Click)]);
        assert_eq!(doc.zoom, 1.0);
        let wide = dux1b_settled_tree(&ctx, doc, &menu, 1920.0, &mut time);
        assert_eq!(status_input_node(&wide, Role::Button, "Zoom in", &status_input_surface(&ctx, doc)).0, wide_plus, "wide original ID recovered");
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![dux1a_at(wide_plus, Action::Click)]);
        let compact = dux1b_settled_tree(&ctx, doc, &menu, 640.0, &mut time);
        let (second_plus, _) = status_input_node(&compact, Role::Button, "Zoom in", &status_input_surface(&ctx, doc));
        assert!(status_responsive_state(&ctx, doc).epoch > first_epoch);
        assert_ne!(first_plus, second_plus);
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![dux1a_at(first_plus, Action::Click)]);
        assert_eq!(doc.zoom, 1.0, "old compact ID recycled");
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![dux1a_at(second_plus, Action::Click)]);
        assert!((doc.zoom - 1.1).abs() < 0.001, "actual current compact action broken");
        assert_eq!(status_input_trace(&trace), before);
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    #[test]
    fn status_responsive_focus_and_held_gestures_do_not_leak_or_commit_stale_zoom() {
        use egui::accesskit::{Action, Role};
        let dir = TestDir::new("status-responsive-gestures");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("status-gestures.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920.0, &mut time);
        let surface = status_input_surface(&ctx, doc);
        let (wide_plus, _) = status_input_node(&tree, Role::Button, "Zoom in", &surface);
        let before = status_input_trace(&trace);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![dux1a_at(wide_plus, Action::Focus)]);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 1920.0, &mut time);
        assert!(ctx.memory(|m| m.focused()).is_some_and(|id| id.accesskit_id() == wide_plus), "actual wide Zoom in focus");
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640.0, &mut time);
        let surface = status_input_surface(&ctx, doc);
        let (compact_plus, plus) = status_input_node(&tree, Role::Button, "Zoom in", &surface);
        assert!(ctx.memory(|m| m.focused()).is_some_and(|id| id.accesskit_id() == compact_plus), "restore actual corresponding focus");
        // A held press on the old route cannot fire when released after resize.
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![egui::Event::PointerMoved(plus), status_input_button(plus, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![status_input_button(plus, false)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920.0, &mut time);
        assert_eq!(doc.zoom, 1.0);
        assert_eq!(status_input_trace(&trace), before);
        let (number, _) = status_input_node(&tree, Role::SpinButton, "Zoom", &status_input_surface(&ctx, doc));
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![dux1a_at(number, Action::Focus)]);
        assert!(ctx.memory(|m| m.focused()).is_some_and(|id| status_input_surface(&ctx, doc).contains_focus(&ctx, id)), "real numeric focus");
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![status_input_key(egui::Key::A, true, egui::Modifiers::COMMAND)]);
        let _ = dux1b_frame(
            &ctx,
            doc,
            &menu,
            1920.0,
            &mut time,
            vec![status_input_key(egui::Key::A, false, egui::Modifiers::COMMAND), egui::Event::Text("175".to_owned())],
        );
        let draft_output = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![]);
        let draft_shapes = draft_output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text().contains("175") => Some((text.galley.text(), text.visual_bounding_rect())),
                _ => None,
            })
            .collect::<Vec<_>>();
        let draft_nodes = draft_output
            .platform_output
            .accesskit_update
            .as_ref()
            .unwrap_or_else(|| panic!("actual draft tree"))
            .nodes
            .iter()
            .filter_map(|(_, node)| {
                let value = node.value()?;
                (value.contains("175") || node.role() == Role::SpinButton).then_some((node.role(), node.label(), value, node.bounds()))
            })
            .collect::<Vec<_>>();
        println!("actual pre-resize draft shapes={draft_shapes:?} nodes={draft_nodes:?}");
        assert!(draft_shapes.iter().any(|(text, _)| *text == "175"), "actual numeric draft must be painted before resize");
        assert!(
            draft_nodes.iter().any(|(role, label, value, _)| *role == Role::SpinButton && *label == Some("Zoom") && *value == "175 %"),
            "actual SpinButton draft value before resize"
        );
        assert_eq!(doc.zoom, 1.0, "actual unapplied numeric draft must not update zoom yet");
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 640.0, &mut time);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920.0, &mut time);
        assert_eq!(doc.zoom, 1.0, "discarded numeric draft committed on route re-entry");
        assert_eq!(status_input_trace(&trace), before);
        let (number, _) = status_input_node(&tree, Role::SpinButton, "Zoom", &status_input_surface(&ctx, doc));
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![dux1a_at(number, Action::Focus)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![status_input_key(egui::Key::A, true, egui::Modifiers::COMMAND)]);
        let _ = dux1b_frame(
            &ctx,
            doc,
            &menu,
            1920.0,
            &mut time,
            vec![status_input_key(egui::Key::A, false, egui::Modifiers::COMMAND), egui::Event::Text("150".to_owned())],
        );
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
        assert!((doc.zoom - 1.5).abs() < 0.001, "fresh numeric activation remains real");
        assert_eq!(status_input_trace(&trace), before);
        // A genuine canvas-origin drag must still receive its matching release across a compact resize.
        let canvas = egui::pos2(960.0, 300.0);
        let end = egui::pos2(320.0, 460.0);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![egui::Event::PointerMoved(end)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![status_input_button(end, false)]);
        let after = status_input_trace(&trace);
        let events = &after[before.len()..];
        assert_eq!(events.iter().filter(|line| line.starts_with("mouse|button_down|")).count(), 1, "actual canvas press {events:?}");
        assert_eq!(events.iter().filter(|line| line.starts_with("mouse|button_up|")).count(), 1, "actual canvas release {events:?}");
        let canvas = egui::pos2(320.0, 300.0);
        status_input_click(&ctx, doc, &menu, 640.0, &mut time, canvas);
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![egui::Event::Text("x".to_owned())]);
        assert!(status_input_trace(&trace).iter().skip(after.len()).any(|line| line.starts_with("ext_text_input|")), "fresh canvas typing restored");
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    #[test]
    fn status_responsive_focus_loss_does_not_leave_controls_disabled_or_leak_late_release() {
        use egui::accesskit::{Action, Role};
        let dir = TestDir::new("status-responsive-focus-loss");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("status-focus-loss.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640.0, &mut time);
        let surface = status_input_surface(&ctx, doc);
        let (_, number) = status_input_node(&tree, Role::SpinButton, "Zoom", &surface);
        let before = status_input_trace(&trace);
        status_input_click(&ctx, doc, &menu, 640.0, &mut time, number);
        assert!(ctx.memory(|m| m.focused()).is_some_and(|focus| status_input_surface(&ctx, doc).contains_focus(&ctx, focus)), "actual numeric focus");
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::A, true, egui::Modifiers::COMMAND)]);
        let _ = dux1b_frame(
            &ctx,
            doc,
            &menu,
            640.0,
            &mut time,
            vec![status_input_key(egui::Key::A, false, egui::Modifiers::COMMAND), egui::Event::Text("125".to_owned())],
        );
        for _ in 0..2 {
            let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![]);
        }
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
        for _ in 0..2 {
            let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![]);
        }
        assert!((doc.zoom - 1.25).abs() < 0.001, "actual local numeric Enter committed before loss");
        assert!(
            ctx.data(|d| d.get_temp::<StatusInputRoute>(status_input_id(doc))).is_some_and(|r| r.keys.contains(&egui::Key::Enter)),
            "actual held status key tombstone before loss"
        );
        let zoom = doc.zoom;
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![]);
        time += 0.045;
        let mut lost = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1032.0))),
                time: Some(time),
                focused: false,
                events: vec![egui::Event::WindowFocused(false)],
                ..Default::default()
            },
            |ui| {
                let _ = show_document(doc, ui, &menu);
            },
        );
        lost.textures_delta.clear();
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![egui::Event::WindowFocused(true)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920.0, &mut time);
        assert!(
            ctx.data(|d| d.get_temp::<StatusInputRoute>(status_input_id(doc))).is_some_and(|r| r.keys.contains(&egui::Key::Enter)),
            "raw #42 tombstone must remain until actual old up"
        );
        let surface = status_input_surface(&ctx, doc);
        let (plus, hit) = status_input_node(&tree, Role::Button, "Zoom in", &surface);
        assert!(
            tree.nodes.iter().any(|(id, node)| *id == plus && !node.is_disabled() && node.supports_action(Action::Click)),
            "fresh status control stays enabled after missing old key up"
        );
        status_input_click(&ctx, doc, &menu, 1920.0, &mut time, hit);
        assert!((doc.zoom - (zoom + 0.1)).abs() < 0.001, "fresh actual Zoom in blocked by stale UI fence");
        let after_zoom = doc.zoom;
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
        assert_eq!(doc.zoom, after_zoom);
        assert_eq!(status_input_trace(&trace), before, "delayed old status up leaked or caused action");
        // A held status pointer that leaves the window and loses focus also
        // retains raw ownership independently of the retired control namespace.
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920.0, &mut time);
        let (_, hit) = status_input_node(&tree, Role::Button, "Zoom in", &status_input_surface(&ctx, doc));
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![egui::Event::PointerMoved(hit), status_input_button(hit, true)]);
        time += 0.045;
        let mut lost = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0))),
                time: Some(time),
                focused: false,
                events: vec![egui::Event::PointerGone, egui::Event::WindowFocused(false)],
                ..Default::default()
            },
            |ui| {
                let _ = show_document(doc, ui, &menu);
            },
        );
        lost.textures_delta.clear();
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![egui::Event::WindowFocused(true)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640.0, &mut time);
        let (plus, _) = status_input_node(&tree, Role::Button, "Zoom in", &status_input_surface(&ctx, doc));
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![dux1a_at(plus, Action::Click)]);
        assert!((doc.zoom - (after_zoom + 0.1)).abs() < 0.001, "fresh AT action blocked by abandoned pointer fence");
        let after_zoom = doc.zoom;
        let canvas = egui::pos2(320.0, 300.0);
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, false)]);
        assert_eq!(doc.zoom, after_zoom);
        assert_eq!(status_input_trace(&trace), before, "late old status pointer up leaked");
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    #[test]
    fn status_responsive_transition_fence_survives_actual_discard_pass() {
        use egui::accesskit::{Action, Role};
        let dir = TestDir::new("status-responsive-discard");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("status-discard.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        ctx.options_mut(|options| options.max_passes = std::num::NonZeroUsize::new(2).unwrap());
        let old = dux1b_settled_tree(&ctx, doc, &menu, 1920.0, &mut time);
        let surface = status_input_surface(&ctx, doc);
        let (old_plus, _) = status_input_node(&old, Role::Button, "Zoom in", &surface);
        let before = status_input_trace(&trace);
        let mut pass_count = 0;
        time += 0.045;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0))),
                time: Some(time),
                events: vec![dux1a_at(old_plus, Action::Click)],
                ..Default::default()
            },
            |ui| {
                pass_count += 1;
                let _ = show_document(doc, ui, &menu);
                if ui.ctx().current_pass_index() == 0 {
                    ui.ctx().request_discard("actual status route transition probe");
                }
            },
        );
        let actual_passes = out.platform_output.num_completed_passes;
        out.textures_delta.clear();
        let tree = dux1a_tree(out);
        let surface = status_input_surface(&ctx, doc);
        let (plus, _) = status_input_node(&tree, Role::Button, "Zoom in", &surface);
        let node = tree.nodes.iter().find(|(id, _)| *id == plus).unwrap_or_else(|| panic!("actual status button"));
        println!(
            "real transition discard passes {pass_count}/{actual_passes}: new status Plus disabled={} Click={}",
            node.1.is_disabled(),
            node.1.supports_action(Action::Click)
        );
        assert_eq!(pass_count, 2);
        assert_eq!(actual_passes, 2);
        assert_ne!(old_plus, plus);
        assert_eq!(doc.zoom, 1.0);
        assert_eq!(status_input_trace(&trace), before);
        assert!(
            node.1.is_disabled() && !node.1.supports_action(Action::Click),
            "the actual transition frame (including its discard pass) must remain fenced"
        );
        let settled = dux1b_settled_tree(&ctx, doc, &menu, 640.0, &mut time);
        let (current, _) = status_input_node(&settled, Role::Button, "Zoom in", &status_input_surface(&ctx, doc));
        assert_eq!(current, plus);
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![dux1a_at(current, Action::Click)]);
        assert!((doc.zoom - 1.1).abs() < 0.001, "actual fresh next-frame action");
        assert_eq!(status_input_trace(&trace), before);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640.0, &mut time);
        let (_, hit) = status_input_node(&tree, Role::Button, "Zoom in", &status_input_surface(&ctx, doc));
        let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![egui::Event::PointerMoved(hit), status_input_button(hit, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![]);
        let mut release_passes = 0;
        time += 0.045;
        let mut release = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1032.0))),
                time: Some(time),
                events: vec![status_input_button(hit, false), dux1a_at(old_plus, Action::Click)],
                ..Default::default()
            },
            |ui| {
                release_passes += 1;
                let _ = show_document(doc, ui, &menu);
                if ui.ctx().current_pass_index() == 0 {
                    ui.ctx().request_discard("actual status held-release discard probe");
                }
            },
        );
        assert_eq!(release_passes, 2);
        assert_eq!(release.platform_output.num_completed_passes, 2);
        release.textures_delta.clear();
        let tree = dux1a_tree(release);
        let node = tree.nodes.iter().find(|(id, _)| *id == old_plus).unwrap_or_else(|| panic!("actual original wide ID"));
        assert!(node.1.is_disabled() && !node.1.supports_action(Action::Click), "matching held release frame must remain fenced through discard");
        assert!((doc.zoom - 1.1).abs() < 0.001);
        assert_eq!(status_input_trace(&trace), before);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920.0, &mut time);
        let (current, _) = status_input_node(&tree, Role::Button, "Zoom in", &status_input_surface(&ctx, doc));
        assert_eq!(current, old_plus);
        let _ = dux1b_frame(&ctx, doc, &menu, 1920.0, &mut time, vec![dux1a_at(current, Action::Click)]);
        assert!((doc.zoom - 1.2).abs() < 0.001);
        assert_eq!(status_input_trace(&trace), before);
    }

    fn status_geometry_click(
        ctx: &egui::Context,
        doc: &mut DocumentWindow,
        menu: &WindowMenu,
        dimensions: egui::Vec2,
        scale: f32,
        time: &mut f64,
        pos: egui::Pos2,
    ) {
        let _ = status_geometry_frame(ctx, doc, menu, dimensions, scale, time, vec![egui::Event::PointerMoved(pos), status_input_button(pos, true)]);
        let _ = status_geometry_frame(ctx, doc, menu, dimensions, scale, time, vec![status_input_button(pos, false)]);
    }

    fn status_menu_preset_node(tree: &egui::accesskit::TreeUpdate, label: &str, area: egui::Rect) -> (egui::accesskit::NodeId, egui::Pos2) {
        tree.nodes
            .iter()
            .find_map(|(id, node)| {
                let b = node.bounds()?;
                let rect = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
                (node.label() == Some(label) && node.supports_action(egui::accesskit::Action::Click) && area.expand(1.).contains_rect(rect))
                    .then_some((*id, rect.center()))
            })
            .unwrap_or_else(|| panic!("actual zoom menu preset {label}"))
    }

    fn status_open_preset_menu(
        ctx: &egui::Context,
        doc: &mut DocumentWindow,
        menu: &WindowMenu,
        dimensions: egui::Vec2,
        scale: f32,
        time: &mut f64,
    ) -> egui::accesskit::TreeUpdate {
        let tree = dux1a_tree(status_geometry_frame(ctx, doc, menu, dimensions, scale, time, vec![]));
        let surface = status_input_surface(ctx, doc);
        let (more, _) = status_input_node(&tree, egui::accesskit::Role::Button, i18n::t("Local status and controls"), &surface);
        let _ = status_geometry_frame(ctx, doc, menu, dimensions, scale, time, vec![dux1a_at(more, egui::accesskit::Action::Click)]);
        for _ in 0..2 {
            let _ = status_geometry_frame(ctx, doc, menu, dimensions, scale, time, vec![]);
        }
        assert!(egui::Popup::is_id_open(ctx, surface.popup_id));
        dux1a_tree(status_geometry_frame(ctx, doc, menu, dimensions, scale, time, vec![]))
    }

    #[test]
    fn status_zoom_presets_menu_keyboard_pointer_at_and_compact_discoverability() {
        use egui::accesskit::{Action, Role};
        let dir = TestDir::new("status-preset-menu");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("presets.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        let before = status_input_trace(&trace);
        for (lang, theme_name, dimensions, scale) in [
            ("en", "white", egui::vec2(1920., 1032.), 1.0),
            ("vi", "black", egui::vec2(640., 480.), 1.25),
            ("en", "white", egui::vec2(1100., 800.), 1.0),
        ] {
            assert!(i18n::set_language(lang));
            let ctx = dux1a_context();
            theme::apply_preference(&ctx, Some(theme_name), false);
            doc.reset_zoom();
            let mut time = 0.;
            let frame = |doc: &mut DocumentWindow, time: &mut f64, events| status_geometry_frame(&ctx, doc, &menu, dimensions, scale, time, events);
            let _ = frame(doc, &mut time, vec![]);
            let tree = dux1a_tree(frame(doc, &mut time, vec![]));
            let surface = status_input_surface(&ctx, doc);
            let (more, _) = status_input_node(&tree, Role::Button, i18n::t("Local status and controls"), &surface);
            let node = &tree.nodes.iter().find(|(id, _)| *id == more).unwrap_or_else(|| panic!("More")).1;
            assert_eq!(node.description(), Some(i18n::t("Zoom presets and local status controls")));
            let _ = frame(doc, &mut time, vec![dux1a_at(more, Action::Focus)]);
            let _ = frame(doc, &mut time, vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE), egui::Event::Text(" ".to_owned())]);
            let _ = frame(doc, &mut time, vec![status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)]);
            for _ in 0..2 {
                let _ = frame(doc, &mut time, vec![]);
            }
            let tree = dux1a_tree(frame(doc, &mut time, vec![]));
            assert!(egui::Popup::is_id_open(&ctx, surface.popup_id), "keyboard opens status menu");
            let area = status_input_surface(&ctx, doc).popup_rect.unwrap_or_else(|| panic!("actual popup rect"));
            assert!(egui::Rect::from_min_size(egui::Pos2::ZERO, dimensions).expand(1.).contains_rect(area));
            assert!(tree.nodes.iter().any(|(_, n)| n.value() == Some(i18n::t("Zoom presets"))));
            for label in ["100%", i18n::t("Fit Page"), i18n::t("Page Width")] {
                let (id, pos) = status_menu_preset_node(&tree, label, area);
                let node = &tree.nodes.iter().find(|(n, _)| *n == id).unwrap_or_else(|| panic!("preset node")).1;
                assert!(!node.is_disabled() && node.supports_action(Action::Click));
                assert_eq!(node.toggled() == Some(egui::accesskit::Toggled::True), label == "100%");
                assert!(area.contains(pos));
            }
            let (fit, _) = status_menu_preset_node(&tree, i18n::t("Fit Page"), area);
            let _ = frame(doc, &mut time, vec![dux1a_at(fit, Action::Focus)]);
            let _ = frame(doc, &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
            let _ = frame(doc, &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
            assert_eq!(doc.zoom_preset, Some(ZoomPreset::WholePage), "keyboard Fit Page");
            assert!(!egui::Popup::is_id_open(&ctx, surface.popup_id));
            let tree = status_open_preset_menu(&ctx, doc, &menu, dimensions, scale, &mut time);
            let area = status_input_surface(&ctx, doc).popup_rect.unwrap_or_else(|| panic!("popup area"));
            let (fit, _) = status_menu_preset_node(&tree, i18n::t("Fit Page"), area);
            assert!(tree.nodes.iter().any(|(id, n)| *id == fit && n.toggled() == Some(egui::accesskit::Toggled::True)));
            let (_, page_width) = status_menu_preset_node(&tree, i18n::t("Page Width"), area);
            status_geometry_click(&ctx, doc, &menu, dimensions, scale, &mut time, page_width);
            assert_eq!(doc.zoom_preset, Some(ZoomPreset::PageWidth), "pointer Page Width");
            let tree = status_open_preset_menu(&ctx, doc, &menu, dimensions, scale, &mut time);
            let area = status_input_surface(&ctx, doc).popup_rect.unwrap_or_else(|| panic!("popup area"));
            let (reset, _) = status_menu_preset_node(&tree, "100%", area);
            let _ = frame(doc, &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE), dux1a_at(reset, Action::Click)]);
            let _ = frame(doc, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
            assert_eq!(doc.zoom_preset, Some(ZoomPreset::PageWidth), "dismissal wins stale AT preset");
            assert!(!egui::Popup::is_id_open(&ctx, surface.popup_id));
            let tree = status_open_preset_menu(&ctx, doc, &menu, dimensions, scale, &mut time);
            let area = status_input_surface(&ctx, doc).popup_rect.unwrap_or_else(|| panic!("popup area"));
            let (reset, _) = status_menu_preset_node(&tree, "100%", area);
            let _ = frame(doc, &mut time, vec![dux1a_at(reset, Action::Click)]);
            assert_eq!(doc.zoom, 1.0);
            assert_eq!(doc.zoom_preset, None, "AT reset");
        }
        assert_eq!(status_input_trace(&trace), before, "menu origin input must not enter canvas");
        assert!(!doc.is_dirty());
        assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
    }

    #[test]
    fn status_geometry_existing_presets_view_and_zoom_actions_remain_operable() {
        use egui::accesskit::{Action, Role};
        let dir = TestDir::new("status-geometry-actions");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("status-presets.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        theme::apply_preference(&ctx, Some("black"), true);
        let tokens = theme::Tokens::from_theme(theme::ThemeChoice::Black, true, true);
        let dimensions = egui::vec2(1920.0, 1032.0);
        let scale = 1.25;
        let mut time = 0.0;
        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
        let before = status_input_trace(&trace);
        for rulers in [false, true] {
            doc.ruler_open = rulers;
            doc.vertical_ruler_open = rulers;
            for (label, preset) in [("Fit Page", ZoomPreset::WholePage), ("Page Width", ZoomPreset::PageWidth)] {
                let popup = status_open_preset_menu(&ctx, doc, &menu, dimensions, scale, &mut time);
                let area = status_input_surface(&ctx, doc).popup_rect.unwrap_or_else(|| panic!("preset popup"));
                let (target, _) = status_menu_preset_node(&popup, label, area);
                let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![dux1a_at(target, Action::Click)]);
                let output = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
                let (central, _) = status_geometry_measure(&ctx, doc, &output, dimensions, tokens, false);
                // The shape is snapped to physical pixels (e.g. 1920.2pt at
                // 125%), whereas the layout's actual logical viewport is 1920pt.
                let logical = egui::vec2(dimensions.x, central.height());
                let available = canvas_fit_size(logical, rulers, rulers, ctx.global_style().spacing.scroll);
                let expected = preset_zoom(preset, doc.document_width_px as f32, doc.document_height_px as f32, available.x, available.y);
                assert_eq!(doc.zoom_preset, Some(preset), "actual status preset action {label}");
                assert!(
                    (doc.zoom - expected).abs() < 0.0001,
                    "actual recalculation of {label}: actual={} expected={expected} central={central:?} rulers={rulers}",
                    doc.zoom
                );
                let previous = canvas_fit_size(logical + egui::vec2(0.0, 7.0), rulers, rulers, ctx.global_style().spacing.scroll);
                let prior = preset_zoom(preset, doc.document_width_px as f32, doc.document_height_px as f32, previous.x, previous.y);
                if preset == ZoomPreset::WholePage {
                    assert!(prior > expected + 0.001, "actual reclaimed height must change height-limited Fit Page");
                } else {
                    assert_eq!(prior, expected, "Page Width unaffected by vertical space");
                }
            }
        }
        let popup = status_open_preset_menu(&ctx, doc, &menu, dimensions, scale, &mut time);
        let area = status_input_surface(&ctx, doc).popup_rect.unwrap_or_else(|| panic!("preset popup"));
        let (_, reset) = status_menu_preset_node(&popup, "100%", area);
        status_geometry_click(&ctx, doc, &menu, dimensions, scale, &mut time, reset);
        assert_eq!(doc.zoom, 1.0);
        assert!(doc.zoom_preset.is_none());
        let mut tree = dux1a_tree(status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]));
        let (_, minus) = status_input_node(&tree, Role::Button, "Zoom out", &status_input_surface(&ctx, doc));
        status_geometry_click(&ctx, doc, &menu, dimensions, scale, &mut time, minus);
        assert!((doc.zoom - 0.9).abs() < 0.001);
        tree = dux1a_tree(status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]));
        let (plus, _) = status_input_node(&tree, Role::Button, "Zoom in", &status_input_surface(&ctx, doc));
        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![dux1a_at(plus, Action::Click)]);
        assert!((doc.zoom - 1.0).abs() < 0.001);
        tree = dux1a_tree(status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]));
        let (minus, _) = status_input_node(&tree, Role::Button, "Zoom out", &status_input_surface(&ctx, doc));
        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![dux1a_at(minus, Action::Focus)]);
        let _ = status_geometry_frame(
            &ctx,
            doc,
            &menu,
            dimensions,
            scale,
            &mut time,
            vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE), egui::Event::Text(" ".to_owned())],
        );
        let _ = status_geometry_frame(
            &ctx,
            doc,
            &menu,
            dimensions,
            scale,
            &mut time,
            vec![status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)],
        );
        assert!((doc.zoom - 0.9).abs() < 0.001, "focused minus Space activates exactly once");
        tree = dux1a_tree(status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]));
        let (_, plus) = status_input_node(&tree, Role::Button, "Zoom in", &status_input_surface(&ctx, doc));
        status_geometry_click(&ctx, doc, &menu, dimensions, scale, &mut time, plus);
        assert!((doc.zoom - 1.0).abs() < 0.001);
        for label in ["Read Mode", "Print Layout", "Focus", "Print Layout"] {
            tree = dux1a_tree(status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]));
            let (target, _) = status_input_node(&tree, Role::Button, label, &status_input_surface(&ctx, doc));
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![dux1a_at(target, Action::Click)]);
            let output = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
            assert_eq!(status_input_surface(&ctx, doc).rect.height(), 22.0);
            let _ = status_geometry_measure(&ctx, doc, &output, dimensions, tokens, false);
            match label {
                "Read Mode" => assert!(doc.read_only_view),
                "Focus" => assert!(doc.focus_mode),
                "Print Layout" => assert!(!doc.read_only_view && !doc.focus_mode && !doc.outline_view && !doc.draft_view),
                _ => unreachable!(),
            }
        }
        tree = dux1a_tree(status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]));
        let (_, focus_text) = status_input_node(&tree, Role::Button, "Focus", &status_input_surface(&ctx, doc));
        // The centre of the widened control is in the painted label, not
        // just the glyph at its leading 10-point position.
        status_geometry_click(&ctx, doc, &menu, dimensions, scale, &mut time, focus_text);
        assert!(doc.focus_mode, "actual Focus label is actionable");
        assert_eq!(status_input_trace(&trace), before, "status controls forwarded raw document input");
        assert!(!doc.is_dirty());
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    #[test]
    fn status_geometry_reclaimed_strip_never_edits_canvas_and_keeps_real_resize_grip() {
        use egui::accesskit::Role;
        let dir = TestDir::new("status-geometry-strip");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("status-strip.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        theme::apply_preference(&ctx, Some("white"), true);
        let tokens = theme::Tokens::from_theme(theme::ThemeChoice::White, true, false);
        let dimensions = egui::vec2(1920.0, 1032.0);
        let scale = 1.25;
        let mut time = 0.0;
        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
        let out = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
        let (central, page) = status_geometry_measure(&ctx, doc, &out, dimensions, tokens, false);
        let surface = status_input_surface(&ctx, doc);
        let strip = egui::pos2(page.center().x, dimensions.y - 18.0);
        assert!(
            surface.rect.contains(strip) && page.contains(strip) && !central.contains(strip),
            "actual new reclaimed strip is behind the full page"
        );
        assert!(strip.y < dimensions.y - 15.0, "was inside the legacy canvas viewport");
        let hits = ctx.interactive_rects_last_pass();
        assert!(!hits.iter().any(|r| r.contains(strip)), "reclaimed strip must be blank, not another control");
        let canvas = (1..=40)
            .map(|inset| egui::pos2(strip.x, central.bottom() - inset as f32))
            .find(|pos| {
                page.contains(*pos)
                    && central.contains(*pos)
                    && hits.iter().any(|r| r.contains(*pos) && r.width() > 500.0 && r.height() > 100.0)
                    && !hits.iter().any(|r| r.contains(*pos) && (r.width() < 200.0 || r.height() < 40.0))
            })
            .unwrap_or_else(|| panic!("actual visible canvas point above status, outside scroll controls"));
        let before = status_input_trace(&trace);
        let _ = status_geometry_frame(
            &ctx,
            doc,
            &menu,
            dimensions,
            scale,
            &mut time,
            vec![egui::Event::PointerMoved(strip), status_input_button(strip, true)],
        );
        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![egui::Event::PointerMoved(canvas)]);
        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![status_input_button(canvas, false)]);
        assert_eq!(status_input_trace(&trace), before, "reclaimed status-origin gesture leaked");
        let _ = status_geometry_frame(
            &ctx,
            doc,
            &menu,
            dimensions,
            scale,
            &mut time,
            vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, true)],
        );
        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![egui::Event::PointerMoved(strip)]);
        let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![status_input_button(strip, false)]);
        let after = status_input_trace(&trace);
        let actual = &after[before.len()..];
        let (x0, y0) = twips_from_pos(page.min, canvas, 1.0);
        let (x1, y1) = twips_from_pos(page.min, strip, 1.0);
        let start = format!("mouse|button_down||{x0}|{y0}||0|");
        let end = format!("mouse|button_up||{x1}|{y1}||0|");
        assert_eq!(actual.first(), Some(&start), "actual canvas TWIPS start");
        assert_eq!(actual.last(), Some(&end), "actual canvas TWIPS release behind status");
        assert!(actual.iter().any(|line| line == &format!("mouse|move||{x1}|{y1}||0|")), "actual held drag preserved");

        let tree = dux1a_tree(status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]));
        let (slider_id, _) = status_input_node(&tree, Role::Slider, "Zoom", &surface);
        let b = tree.nodes.iter().find(|(id, _)| *id == slider_id).and_then(|(_, n)| n.bounds()).unwrap_or_else(|| panic!("actual slider bounds"));
        let slider = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
        let point = egui::pos2(slider.center().x, slider.bottom() - 1.0);
        assert!(point.y > dimensions.y - 5.0 && slider.contains(point), "slider in actual bottom resize grip");
        let moved = point + egui::vec2(15.0, 0.0);
        let wm = |out: &egui::FullOutput| {
            out.viewport_output.values().flat_map(|v| v.commands.iter()).any(|command| matches!(command, egui::ViewportCommand::BeginResize(_)))
        };
        let press = status_geometry_frame(
            &ctx,
            doc,
            &menu,
            dimensions,
            scale,
            &mut time,
            vec![egui::Event::PointerMoved(point), status_input_button(point, true)],
        );
        let drag = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![egui::Event::PointerMoved(moved)]);
        let release = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![status_input_button(moved, false)]);
        assert!(!wm(&press) && !wm(&drag) && !wm(&release), "actual status slider dispatched window resize");
        assert!((doc.zoom - 1.0).abs() > 0.01, "actual lower-edge zoom drag did not operate");
        assert_eq!(status_input_trace(&trace), after, "actual lower-edge status drag leaked");
        if office::has_integrated_frame(&ctx) {
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![]);
            let own = egui::Id::unique(("pho-docs-resize-own", "doc", Some(doc.viewport_id)));
            let strips = ctx.data(|d| d.get_temp::<Vec<[f32; 4]>>(own)).unwrap_or_else(|| panic!("actual registered resize strips"));
            let segment = strips
                .into_iter()
                .map(|[a, b, c, d]| egui::Rect::from_min_max(egui::pos2(a, b), egui::pos2(c, d)))
                .find(|r| r.top() == dimensions.y - 5.0 && r.bottom() == dimensions.y && r.width() >= 24.0)
                .unwrap_or_else(|| panic!("actual blank bottom resize grip"));
            let p = segment.center();
            let end = p - egui::vec2(0.0, 18.0);
            let press = status_geometry_frame(
                &ctx,
                doc,
                &menu,
                dimensions,
                scale,
                &mut time,
                vec![egui::Event::PointerMoved(p), status_input_button(p, true)],
            );
            let drag = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![egui::Event::PointerMoved(end)]);
            let _ = status_geometry_frame(&ctx, doc, &menu, dimensions, scale, &mut time, vec![status_input_button(end, false)]);
            assert!(
                [&press, &drag]
                    .into_iter()
                    .flat_map(|o| o.viewport_output.values())
                    .flat_map(|v| v.commands.iter())
                    .any(|c| matches!(c, egui::ViewportCommand::BeginResize(egui::ResizeDirection::South))),
                "actual blank grip must still request native south resize"
            );
            assert_eq!(status_input_trace(&trace), after, "window grip input leaked to document");
        }
        assert!(!doc.is_dirty());
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    #[test]
    fn status_geometry_more_popup_language_route_stays_available() {
        use egui::accesskit::{Action, Role};
        let dir = TestDir::new("status-geometry-menu");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("status-menu.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        let before = status_input_trace(&trace);
        for lang in ["en", "vi"] {
            let tree = dux1b_settled_tree(&ctx, doc, &menu, 640.0, &mut time);
            let surface = status_input_surface(&ctx, doc);
            let (_, more) = status_input_node(&tree, Role::Button, i18n::t("Local status and controls"), &surface);
            status_input_click(&ctx, doc, &menu, 640.0, &mut time, more);
            let tree = dux1b_settled_tree(&ctx, doc, &menu, 640.0, &mut time);
            assert!(egui::Popup::is_id_open(&ctx, surface.popup_id), "actual More popup");
            let label = format!("{}: {}", i18n::t("Language"), if lang == "en" { i18n::t("English") } else { i18n::t("Tiếng Việt") });
            let target = tree
                .nodes
                .iter()
                .find_map(|(id, n)| (n.role() == Role::Button && n.label() == Some(label.as_str())).then_some(*id))
                .unwrap_or_else(|| panic!("actual language menu {label}"));
            let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![dux1a_at(target, Action::Click)]);
            assert_eq!(i18n::language(), if lang == "en" { "vi" } else { "en" }, "actual localized status action");
            // AT selection of this legacy menu is retained; close it normally if still open.
            if egui::Popup::is_id_open(&ctx, surface.popup_id) {
                let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
                let _ = dux1b_frame(&ctx, doc, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
            }
            assert_eq!(status_input_surface(&ctx, doc).rect.height(), 22.0);
        }
        assert_eq!(status_input_trace(&trace), before, "status language menu raw input");
        assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    #[test]
    fn status_input_zoom_pointer_numeric_and_text_owned_with_or_without_accesskit() {
        use egui::accesskit::Role;
        for width in [640.0, 1920.0] {
            for accesskit in [true, false] {
                let dir = TestDir::new("status-input-zoom");
                let (config, trace) = status_input_trace_config(&dir);
                let mut ws = Workspace::new(None, Some(config));
                let source = dir.user_doc("status.odt", source_bytes());
                let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
                let menu = ws.window_menu();
                let document = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
                assert!(i18n::set_language("en"));
                let ctx = dux1a_context();
                let mut time = 0.0;
                let tree = dux1b_settled_tree(&ctx, document, &menu, width, &mut time);
                let surface = status_input_surface(&ctx, document);
                let (_, plus) = status_input_node(&tree, Role::Button, "Zoom in", &surface);
                let (_, slider) = status_input_node(&tree, Role::Slider, "Zoom", &surface);
                let (number_node, number) = status_input_node(&tree, Role::SpinButton, "Zoom", &surface);
                if !accesskit {
                    ctx.disable_accesskit();
                }
                let before = status_input_trace(&trace);
                status_input_click(&ctx, document, &menu, width, &mut time, plus);
                assert!((document.zoom - 1.1).abs() < 0.001, "actual Zoom in click at {width} AT={accesskit}: {}", document.zoom);
                assert_eq!(status_input_trace(&trace), before, "zoom click forwarded raw input");
                let slider = slider + egui::vec2(15.0, 0.0);
                let canvas = egui::pos2(width / 2.0, 300.0);
                let _ =
                    dux1b_frame(&ctx, document, &menu, width, &mut time, vec![egui::Event::PointerMoved(slider), status_input_button(slider, true)]);
                let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![egui::Event::PointerMoved(canvas)]);
                let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![status_input_button(canvas, false)]);
                assert!((document.zoom - 1.1).abs() > 0.01, "actual slider did not change zoom");
                assert_eq!(status_input_trace(&trace), before, "status-origin drag/release forwarded mouse");
                if accesskit && width == 1920.0 {
                    let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![dux1a_at(number_node, egui::accesskit::Action::Focus)]);
                } else {
                    status_input_click(&ctx, document, &menu, width, &mut time, number);
                }
                let focus = ctx.memory(|m| m.focused()).unwrap_or_else(|| panic!("actual numeric focus"));
                assert!(status_input_surface(&ctx, document).contains_focus(&ctx, focus), "actual numeric focus belongs to status scope");
                let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![status_input_key(egui::Key::A, true, egui::Modifiers::COMMAND)]);
                let _ = dux1b_frame(
                    &ctx,
                    document,
                    &menu,
                    width,
                    &mut time,
                    vec![status_input_key(egui::Key::A, false, egui::Modifiers::COMMAND), egui::Event::Text("125".to_owned())],
                );
                let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
                assert!((document.zoom - 1.25).abs() < 0.001, "actual numeric commit: {} at {width} AT={accesskit}", document.zoom);
                assert_eq!(status_input_trace(&trace), before, "numeric edit/commit leaked shortcut or text");
                assert!(!document.is_dirty(), "status actions marked document modified");
                // The status Enter up is still owned after focus changes to the actual canvas.
                status_input_click(&ctx, document, &menu, width, &mut time, canvas);
                let after_click = status_input_trace(&trace);
                assert!(
                    after_click.iter().skip(before.len()).any(|line| line.starts_with("mouse|button_down|")),
                    "fresh canvas pointer not delivered"
                );
                let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
                let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
                assert_eq!(status_input_trace(&trace), after_click, "status-origin held repeat or delayed key release forwarded");
                // Genuine text after that canvas click is still delivered.
                let _ = dux1b_frame(&ctx, document, &menu, width, &mut time, vec![egui::Event::Text("x".to_owned())]);
                assert!(
                    status_input_trace(&trace).iter().skip(after_click.len()).any(|line| line.starts_with("ext_text_input|")),
                    "canvas typing did not resume: {width} AT={accesskit}"
                );
                assert_eq!(fs::read(source).unwrap_or_else(|e| panic!("{e}")), source_bytes());
            }
        }
    }

    #[test]
    fn status_input_canvas_origin_release_and_focus_lost_status_release_keep_their_owner() {
        use egui::accesskit::Role;
        let dir = TestDir::new("status-input-gestures");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("status.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let document = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        let tree = dux1b_settled_tree(&ctx, document, &menu, 640.0, &mut time);
        let surface = status_input_surface(&ctx, document);
        let (_, plus) = status_input_node(&tree, Role::Button, "Zoom in", &surface);
        let (_, number) = status_input_node(&tree, Role::SpinButton, "Zoom", &surface);
        let canvas = egui::pos2(320.0, 300.0);
        let end = egui::pos2(canvas.x + 30.0, surface.rect.center().y);
        let before = status_input_trace(&trace);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, true)]);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![egui::Event::PointerMoved(end)]);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_button(end, false)]);
        let after = status_input_trace(&trace);
        let input = &after[before.len()..];
        assert_eq!(input.iter().filter(|line| line.starts_with("mouse|button_down|")).count(), 1);
        assert_eq!(input.iter().filter(|line| line.starts_with("mouse|button_up|")).count(), 1);
        assert!(input.iter().filter(|line| line.starts_with("mouse|move|")).count() >= 2, "canvas drag crossing status lost movement");
        // A key started in the document gets its up even after status focus changes.
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::ArrowLeft, true, egui::Modifiers::NONE)]);
        assert!(status_input_trace(&trace).last().is_some_and(|line| line.starts_with("key|key_input|")));
        status_input_click(&ctx, document, &menu, 640.0, &mut time, number);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::ArrowLeft, false, egui::Modifiers::NONE)]);
        let after = status_input_trace(&trace);
        assert!(after.last().is_some_and(|line| line.starts_with("key|key_up|")), "canvas-origin key release dropped");
        // PointerGone may reset egui's pointer state before delayed up reaches us.
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![egui::Event::PointerMoved(plus), status_input_button(plus, true)]);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![egui::Event::PointerGone]);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, false)]);
        assert_eq!(status_input_trace(&trace), after, "late status release leaked after PointerGone");
        // Two ordered gestures within one batch: status up must not be sent, then fresh
        // canvas down/up must be sent. A final held-mask alone cannot distinguish them.
        let _ = dux1b_frame(
            &ctx,
            document,
            &menu,
            640.0,
            &mut time,
            vec![
                status_input_button(plus, true),
                status_input_button(canvas, false),
                status_input_button(canvas, true),
                status_input_button(canvas, false),
            ],
        );
        // Craft's real input hook admits one press per pass and queues the tail for
        // subsequent repaints. Drain that bounded sequence without bypassing the hook.
        for _ in 0..4 {
            let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![]);
        }
        let final_trace = status_input_trace(&trace);
        let events = &final_trace[after.len()..];
        assert_eq!(events.iter().filter(|line| line.starts_with("mouse|button_down|")).count(), 1, "actual delivered mixed sequence: {events:?}");
        assert_eq!(events.iter().filter(|line| line.starts_with("mouse|button_up|")).count(), 1, "actual delivered mixed sequence: {events:?}");
        let route = ctx.data(|d| d.get_temp::<StatusInputRoute>(status_input_id(document))).unwrap_or_else(|| panic!("status route"));
        assert!(!route.buttons.iter().any(|owned| *owned), "queued release not drained");

        // Independent buttons: the canvas primary drag keeps its down/up while a
        // secondary gesture starting in the status band is withheld through its canvas release.
        let secondary =
            |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![egui::Event::PointerMoved(canvas), status_input_button(canvas, true)]);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![egui::Event::PointerMoved(plus), secondary(plus, true)]);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_button(plus, false)]);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![egui::Event::PointerMoved(canvas), secondary(canvas, false)]);
        let interleaved = status_input_trace(&trace);
        let events = &interleaved[final_trace.len()..];
        assert_eq!(events.iter().filter(|line| line.starts_with("mouse|button_down|")).count(), 1, "actual interleave {events:?}");
        assert_eq!(events.iter().filter(|line| line.starts_with("mouse|button_up|")).count(), 1, "actual interleave {events:?}");
        let transitions = events.iter().filter(|line| line.starts_with("mouse|button_")).collect::<Vec<_>>();
        assert!(transitions[0].starts_with("mouse|button_down|") && transitions[1].starts_with("mouse|button_up|"));
        assert!(transitions.iter().all(|line| line.split('|').nth(6) == Some("0")), "only genuine primary transitions may reach canvas: {events:?}");
        assert!(events.iter().all(|line| line.starts_with("mouse|")), "unexpected non-pointer trace: {events:?}");
    }

    #[test]
    fn status_input_resize_and_modal_priority_retire_only_status_ownership() {
        use egui::accesskit::Role;
        let dir = TestDir::new("status-input-resize-modal");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("status.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let document = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        let tree = dux1b_settled_tree(&ctx, document, &menu, 640.0, &mut time);
        let surface = status_input_surface(&ctx, document);
        let (_, old_button) = status_input_node(&tree, Role::Button, "Zoom in", &surface);
        let before = status_input_trace(&trace);
        // First expanded frame: previous actual status hit is now in the document's
        // viewport; the old hit tester may still activate it, so never forward it raw.
        let _ =
            dux1b_frame(&ctx, document, &menu, 900.0, &mut time, vec![egui::Event::PointerMoved(old_button), status_input_button(old_button, true)]);
        assert!(!status_input_surface(&ctx, document).rect.contains(old_button));
        let _ = dux1b_frame(&ctx, document, &menu, 900.0, &mut time, vec![status_input_button(old_button, false)]);
        assert_eq!(status_input_trace(&trace), before, "previous status hit leaked across resize");
        // After the transition the very same now-visible document point is usable.
        status_input_click(&ctx, document, &menu, 900.0, &mut time, old_button);
        let after = status_input_trace(&trace);
        assert!(after.iter().skip(before.len()).any(|l| l.starts_with("mouse|button_down|")));
        let tree = dux1b_settled_tree(&ctx, document, &menu, 900.0, &mut time);
        let surface = status_input_surface(&ctx, document);
        let (_, number) = status_input_node(&tree, Role::SpinButton, "Zoom", &surface);
        for dialog in ["font", "options", "find"] {
            status_input_click(&ctx, document, &menu, 900.0, &mut time, number);
            assert!(ctx.memory(|m| m.focused()).is_some_and(|focus| status_input_surface(&ctx, document).contains_focus(&ctx, focus)));
            match dialog {
                "font" => document.font_dialog = true,
                "options" => document.open_options_dialog(),
                "find" => document.open_find(false),
                _ => unreachable!(),
            }
            // Render the real route before its Escape. The pinned runtime otherwise still
            // recognizes the previous number editor as the active target of the key.
            let _ = dux1b_settled_tree(&ctx, document, &menu, 900.0, &mut time);
            assert!(
                match dialog {
                    "font" => document.font_dialog,
                    "options" => document.options_dialog,
                    "find" => document.find_open,
                    _ => false,
                },
                "actual visible {dialog}"
            );
            let _ = dux1b_frame(&ctx, document, &menu, 900.0, &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
            for _ in 0..2 {
                let _ = dux1b_frame(&ctx, document, &menu, 900.0, &mut time, vec![]);
            }
            let _ = dux1b_frame(&ctx, document, &menu, 900.0, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
            for _ in 0..2 {
                let _ = dux1b_frame(&ctx, document, &menu, 900.0, &mut time, vec![]);
            }
            assert!(!document.font_dialog && !document.options_dialog && !document.find_open, "real {dialog} dismissal lost to stale status focus");
            assert_eq!(status_input_trace(&trace), after, "status/modal transition leaked raw input");
        }
        // A fresh canvas-origin key after the modal sequence is still delivered once in
        // each direction rather than inheriting the retired status/modal Escape capture.
        status_input_click(&ctx, document, &menu, 900.0, &mut time, egui::pos2(450.0, 300.0));
        let before_key = status_input_trace(&trace);
        let _ = dux1b_frame(&ctx, document, &menu, 900.0, &mut time, vec![status_input_key(egui::Key::ArrowRight, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, document, &menu, 900.0, &mut time, vec![status_input_key(egui::Key::ArrowRight, false, egui::Modifiers::NONE)]);
        let actual = status_input_trace(&trace);
        let events = &actual[before_key.len()..];
        assert_eq!(events.len(), 2, "actual fresh canvas key transitions: {events:?}");
        assert!(events[0].starts_with("key|key_input|") && events[1].starts_with("key|key_up|"));
    }

    #[test]
    fn status_input_paste_ime_and_late_key_release_after_window_focus_loss() {
        use egui::accesskit::Role;
        let dir = TestDir::new("status-input-ime");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("status.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let document = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        let tree = dux1b_settled_tree(&ctx, document, &menu, 640.0, &mut time);
        let surface = status_input_surface(&ctx, document);
        let (_, number) = status_input_node(&tree, Role::SpinButton, "Zoom", &surface);
        let before = status_input_trace(&trace);
        status_input_click(&ctx, document, &menu, 640.0, &mut time, number);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::A, true, egui::Modifiers::COMMAND)]);
        let _ = dux1b_frame(
            &ctx,
            document,
            &menu,
            640.0,
            &mut time,
            vec![status_input_key(egui::Key::A, false, egui::Modifiers::COMMAND), egui::Event::Paste("150".to_owned())],
        );
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
        assert!((document.zoom - 1.5).abs() < 0.001, "local numeric paste did not commit");
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
        status_input_click(&ctx, document, &menu, 640.0, &mut time, number);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::A, true, egui::Modifiers::COMMAND)]);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::A, false, egui::Modifiers::COMMAND)]);
        let _ = dux1b_frame(
            &ctx,
            document,
            &menu,
            640.0,
            &mut time,
            vec![egui::Event::Ime(egui::ImeEvent::Preedit { text: "175".to_owned(), active_range_chars: Some(0..3) })],
        );
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![egui::Event::Ime(egui::ImeEvent::Commit("175".to_owned()))]);
        // Craft's actual IME owner consumes the composition and guards its confirming
        // key for one frame. Wait for that guard, then press Enter to commit the value.
        for _ in 0..2 {
            let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![]);
        }
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
        // The unchanged pinned NumberField prepends this composition to "150" and
        // clamps the resulting 175150 to 300% (verified on the exact merged baseline).
        // Ownership must not change local editing or forward its commit to the document.
        assert!((document.zoom - 3.0).abs() < 0.001, "local IME range clamp changed: {}", document.zoom);
        assert_eq!(status_input_trace(&trace), before, "baseline-parity IME clamp leaked to canvas");
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
        for _ in 0..3 {
            let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![]);
        }
        // A real replacement composition in an empty numeric draft has an exact
        // positive local result rather than just testing the baseline's clamp.
        status_input_click(&ctx, document, &menu, 640.0, &mut time, number);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::End, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::End, false, egui::Modifiers::NONE)]);
        for _ in 0..6 {
            let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Backspace, true, egui::Modifiers::NONE)]);
            let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Backspace, false, egui::Modifiers::NONE)]);
        }
        let _ = dux1b_frame(
            &ctx,
            document,
            &menu,
            640.0,
            &mut time,
            vec![egui::Event::Ime(egui::ImeEvent::Preedit { text: "175".to_owned(), active_range_chars: Some(0..3) })],
        );
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![egui::Event::Ime(egui::ImeEvent::Commit("175".to_owned()))]);
        for _ in 0..2 {
            let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![]);
        }
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
        assert!((document.zoom - 1.75).abs() < 0.001, "actual cleared numeric IME commit: {}", document.zoom);
        let held = ctx.data(|d| d.get_temp::<StatusInputRoute>(status_input_id(document))).unwrap_or_else(|| panic!("status route"));
        assert!(held.keys.contains(&egui::Key::Enter), "actual Enter down must have been delivered before the focus loss");
        assert_eq!(status_input_trace(&trace), before, "status paste/IME/commit forwarded");
        // Simulate operating-system focus loss while a status-owned Enter is held.
        time += 0.045;
        let mut lost = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0))),
                time: Some(time),
                focused: false,
                events: vec![egui::Event::WindowFocused(false)],
                ..Default::default()
            },
            |ui| {
                let _ = show_document(document, ui, &menu);
            },
        );
        lost.textures_delta.clear();
        let route = ctx.data(|data| data.get_temp::<StatusInputRoute>(status_input_id(document))).unwrap_or_else(|| panic!("status route"));
        assert!(route.keys.contains(&egui::Key::Enter), "lost focus prematurely dropped status key ownership");
        let canvas = egui::pos2(320.0, 300.0);
        let _ = dux1b_frame(
            &ctx,
            document,
            &menu,
            640.0,
            &mut time,
            vec![egui::Event::WindowFocused(true), egui::Event::PointerMoved(canvas), status_input_button(canvas, true)],
        );
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_button(canvas, false)]);
        let after = status_input_trace(&trace);
        assert!(after.iter().skip(before.len()).any(|l| l.starts_with("mouse|button_down|")));
        // Egui clears its repeat state on focus loss; a following nonrepeat down is
        // intentionally a fresh gesture. A delayed up alone retains its old ownership.
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
        assert_eq!(status_input_trace(&trace), after, "late status key-up leaked");
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
        assert!(
            status_input_trace(&trace).iter().skip(after.len()).any(|l| l.starts_with("key|key_input|")),
            "fresh canvas Enter did not reclassify"
        );
    }

    #[test]
    fn status_input_menu_owns_dismissal_and_pointer_up_without_stale_action() {
        use egui::accesskit::{Action, Role};
        let dir = TestDir::new("status-input-menu");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("status.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let document = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.0;
        document.focus_mode = true;
        let tree = dux1b_settled_tree(&ctx, document, &menu, 640.0, &mut time);
        let surface = status_input_surface(&ctx, document);
        let (_, more) = status_input_node(&tree, Role::Button, "Local status and controls", &surface);
        let initial = document.autosave_enabled();
        let before = status_input_trace(&trace);
        status_input_click(&ctx, document, &menu, 640.0, &mut time, more);
        let tree = dux1b_settled_tree(&ctx, document, &menu, 640.0, &mut time);
        assert!(egui::Popup::is_id_open(&ctx, surface.popup_id));
        let label = if initial { "AutoSave: On" } else { "AutoSave: Off" };
        let (target, _) = dux1b_named_node(&tree, label).unwrap_or_else(|| panic!("actual AutoSave menu action"));
        let _ = dux1b_frame(
            &ctx,
            document,
            &menu,
            640.0,
            &mut time,
            vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE), dux1a_at(target, Action::Click)],
        );
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
        assert!(document.focus_mode, "status menu Escape must not exit Focus");
        assert!(!egui::Popup::is_id_open(&ctx, surface.popup_id));
        assert_eq!(document.autosave_enabled(), initial, "stale menu action won over Escape");
        assert_eq!(status_input_trace(&trace), before);
        status_input_click(&ctx, document, &menu, 640.0, &mut time, more);
        let tree = dux1b_settled_tree(&ctx, document, &menu, 640.0, &mut time);
        let (target, _) = dux1b_named_node(&tree, label).unwrap_or_else(|| panic!("actual reopened menu action"));
        let popup = status_input_surface(&ctx, document).popup_rect.unwrap_or_else(|| panic!("actual popup bounds"));
        let bounds = tree
            .nodes
            .iter()
            .find_map(|(_, n)| {
                let b = n.bounds()?;
                (n.label().or(n.value()) == Some(i18n::t("Document canvas")))
                    .then_some(egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)))
            })
            .unwrap_or_else(|| panic!("actual canvas"));
        let canvas = [egui::pos2(500., 300.), egui::pos2(120., 300.), egui::pos2(320., 180.)]
            .into_iter()
            .find(|p| bounds.contains(*p) && !popup.contains(*p))
            .unwrap_or_else(|| panic!("actual canvas outside expanded status menu: {bounds:?}/{popup:?}"));
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_button(canvas, true), dux1a_at(target, Action::Click)]);
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![status_input_button(canvas, false)]);
        assert!(!egui::Popup::is_id_open(&ctx, surface.popup_id));
        assert_eq!(document.autosave_enabled(), initial);
        assert_eq!(status_input_trace(&trace), before, "menu click-away/down/up leaked");
        // Actual menu command still works without a competing dismissal.
        status_input_click(&ctx, document, &menu, 640.0, &mut time, more);
        let tree = dux1b_settled_tree(&ctx, document, &menu, 640.0, &mut time);
        let (target, _) = dux1b_named_node(&tree, label).unwrap_or_else(|| panic!("actual positive menu action"));
        let _ = dux1b_frame(&ctx, document, &menu, 640.0, &mut time, vec![dux1a_at(target, Action::Click)]);
        assert_ne!(document.autosave_enabled(), initial, "status action itself broken");
        assert_eq!(status_input_trace(&trace), before);
    }

    #[test]
    fn dux1a_first_resized_frame_never_moves_or_maximizes_from_search() {
        let dir = TestDir::new("dux1a-resize");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let file = dir.user_doc("resize.odt", source_bytes());
        let id = ws.open_path_from_root(&file).unwrap_or_else(|e| panic!("open: {e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        let mut stale_cases = [false; 2];
        for (from, to) in [(1100.0, 1920.0), (1920.0, 1100.0), (1920.0, 640.0), (1615.0, 1616.0), (1616.0, 1615.0)] {
            let ctx = dux1a_context();
            let mut time = 0.0;
            let mut render = |width, events| dux1a_frame(&ctx, doc, &menu, width, &mut time, events);
            let _ = render(to, vec![]);
            let (_, target) = dux1a_search_node(&dux1a_tree(render(to, vec![]))).unwrap_or_else(|| panic!("target at {to}"));
            let press =
                |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            let wm = |o: &egui::FullOutput| {
                o.viewport_output
                    .values()
                    .flat_map(|v| &v.commands)
                    .any(|cmd| matches!(cmd, egui::ViewportCommand::StartDrag | egui::ViewportCommand::Maximized(_)))
            };
            for drag in [true, false] {
                let _ = render(from, vec![]);
                let (_, before) = dux1a_search_node(&dux1a_tree(render(from, vec![]))).unwrap_or_else(|| panic!("before at {from}"));
                // In particular exercise a drag whose press belonged to the *previous* titlebar:
                // its first DragStarted event can land on a Search control after the resize.
                let controls = ctx.interactive_rects_last_pass();
                let blank = (target.left().ceil() as i32 + 2..target.right().floor() as i32 - 2)
                    .map(|x| egui::pos2(x as f32, target.center().y))
                    .find(|p| p.x < from - 8.0 && !before.contains(*p) && !controls.iter().any(|r| r.width() < from * 0.97 && r.contains(*p)));
                let pos = blank.unwrap_or_else(|| target.center());
                let moved = pos + egui::vec2(19.0, 0.0);
                if blank.is_some() && drag {
                    // Positive controls: with no resize, this exact location *does* send both native commands.
                    let _ = render(from, vec![egui::Event::PointerMoved(pos), press(pos, true)]);
                    assert!(wm(&render(from, vec![egui::Event::PointerMoved(moved)])), "blank title drag positive control");
                    let _ = render(from, vec![press(moved, false)]);
                    for _ in 0..12 {
                        let _ = render(from, vec![]);
                    }
                    let mut maximized = false;
                    for down in [true, false, true, false] {
                        let out = render(from, vec![egui::Event::PointerMoved(pos), press(pos, down)]);
                        maximized |=
                            out.viewport_output.values().flat_map(|v| &v.commands).any(|cmd| matches!(cmd, egui::ViewportCommand::Maximized(_)));
                    }
                    assert!(maximized, "blank title double click positive control");
                    for _ in 0..12 {
                        let _ = render(from, vec![]);
                    }
                    stale_cases[usize::from(to < from)] = true;
                    let _ = render(from, vec![egui::Event::PointerMoved(pos), press(pos, true)]);
                    assert!(!wm(&render(to, vec![egui::Event::PointerMoved(moved)])), "stale background DragStarted {from}->{to}");
                    let _ = render(to, vec![press(moved, false)]);
                    let _ = render(from, vec![]);
                }
                let mut frames = vec![vec![egui::Event::PointerMoved(pos), press(pos, true)]];
                if drag {
                    frames.extend([vec![egui::Event::PointerMoved(moved)], vec![press(moved, false)]]);
                } else {
                    frames.extend([vec![press(pos, false)], vec![press(pos, true)], vec![press(pos, false)]]);
                }
                for events in frames {
                    assert!(!wm(&render(to, events)), "Search triggered a WM command, {from}->{to}, drag={drag}");
                }
            }
        }
        assert_eq!(stale_cases, [true, true], "exercise new Search over former drag zone in both resize directions");
        assert_eq!(std::fs::read(file).unwrap_or_else(|e| panic!("{e}")), source_bytes());
    }

    #[test]
    fn dux1a_wide_search_preserves_tab_order_and_escape_beats_at_result() {
        let dir = TestDir::new("dux1a-at");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let f = dir.user_doc("order.odt", source_bytes());
        let id = ws.open_path_from_root(&f).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        let ctx = dux1a_context();
        let mut t = 0.0;
        let mut frame = |doc: &mut DocumentWindow, ev| dux1a_tree(dux1a_frame(&ctx, doc, &menu, 1920.0, &mut t, ev));
        let _ = frame(doc, vec![]);
        let (search, sr) = dux1a_search_node(&frame(doc, vec![])).unwrap_or_else(|| panic!("Search"));
        let _ = frame(doc, vec![dux1a_at(search, egui::accesskit::Action::Focus)]);
        let focused = frame(doc, vec![]);
        assert_eq!(focused.focus, search);
        let _ = frame(doc, vec![dux1a_key(egui::Key::Tab, egui::Modifiers::NONE)]);
        let next = frame(doc, vec![]);
        let n = next.nodes.iter().find(|(id, _)| *id == next.focus).unwrap_or_else(|| panic!("no next focus node"));
        let b = n.1.bounds().unwrap_or_else(|| panic!("no next focus bounds"));
        assert!(b.y0 < 48.0 && b.x0 > sr.right() as f64, "wide Tab must reach right title controls, got {:?} {:?}", n.1.label(), b);
        let _ = frame(
            doc,
            vec![egui::Event::Key { key: egui::Key::Tab, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }],
        );
        let _ = frame(doc, vec![dux1a_key(egui::Key::Tab, egui::Modifiers::SHIFT)]);
        assert_eq!(frame(doc, vec![]).focus, search, "wide Shift+Tab must return to Search");
        let _ = frame(doc, vec![dux1a_at(search, egui::accesskit::Action::Click)]);
        assert!(doc.command_search_open);
        doc.command_search_query = "Word Count".into();
        let result = |tree: egui::accesskit::TreeUpdate| {
            tree.nodes
                .iter()
                .find(|(_, n)| n.role() == egui::accesskit::Role::Button && n.label() == Some(i18n::t("Word Count")))
                .map(|(id, _)| *id)
                .unwrap_or_else(|| panic!("missing actual Word Count result"))
        };
        let target = result(frame(doc, vec![]));
        let _ = frame(doc, vec![dux1a_at(target, egui::accesskit::Action::Click)]);
        assert!(doc.word_count_dialog && !doc.command_search_open, "AT positive control opens Word Count");
        doc.word_count_dialog = false;
        let _ = frame(doc, vec![]);
        let _ = frame(doc, vec![dux1a_at(search, egui::accesskit::Action::Click)]);
        assert!(doc.command_search_open);
        doc.command_search_query = "Word Count".into();
        let target = result(frame(doc, vec![]));
        let _ = frame(doc, vec![dux1a_key(egui::Key::Escape, egui::Modifiers::NONE), dux1a_at(target, egui::accesskit::Action::Click)]);
        assert!(!doc.word_count_dialog && !doc.command_search_open);
        doc.outline_view = true;
        doc.open_command_search();
        let _ = frame(doc, vec![]);
        let _ = frame(doc, vec![dux1a_key(egui::Key::Escape, egui::Modifiers::NONE)]);
        let closed = frame(doc, vec![]);
        assert_ne!(closed.focus, search, "disabled Search must not steal focus");
        let _ = frame(doc, vec![dux1a_at(search, egui::accesskit::Action::Click), dux1a_key(egui::Key::Q, egui::Modifiers::ALT)]);
        assert!(!doc.command_search_open && doc.outline_view && !doc.is_dirty());
    }

    #[test]
    fn dux1a_custom_qat_vi_and_dirty_long_title_stay_clear_of_search() {
        assert!(i18n::set_language("vi"));
        let dir = TestDir::new("dux1a-qat");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let f = dir.user_doc("A very long synthetic document title for a Vietnamese window.odt", source_bytes());
        let id = ws.open_path_from_root(&f).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        {
            let mut prefs = doc.prefs.lock().unwrap_or_else(|e| e.into_inner());
            for spec in crate::commands::COMMAND_SPECS {
                let _ = prefs.add_qat(spec.id);
            }
            assert_eq!(prefs.qat.len(), 12);
        }
        doc.send_key(KeyEventKind::KeyInput, 0x0503, true, 0).unwrap_or_else(|e| panic!("{e}"));
        assert!(doc.is_dirty());
        let qat = doc.qat_commands();
        for width in [640., 900., 1100., 1366., 1615., 1616., 1920., 3200.] {
            let ctx = dux1a_context();
            let mut t = 0.;
            let _ = dux1a_frame(&ctx, doc, &menu, width, &mut t, vec![]);
            let tree = dux1a_tree(dux1a_frame(&ctx, doc, &menu, width, &mut t, vec![]));
            let measured = dux1a_search_node(&tree);
            if width >= 1616.0 {
                assert!(measured.is_some_and(|(_, r)| r.width() > 300.0), "wide Search must remain reachable");
            }
            eprintln!("12-QAT VI {width}pt pointer Search={} Alt+Q exercised", measured.is_some());
            if let Some((search, r)) = measured {
                for (id, n) in &tree.nodes {
                    if *id == search || n.label().is_none() {
                        continue;
                    }
                    if let Some(b) = n.bounds()
                        && b.y0 < 48.0
                        && b.x1 > b.x0
                        && b.y1 > b.y0
                        && (n.role() == egui::accesskit::Role::Button
                            || n.label() == Some(i18n::t("Modified"))
                            || n.label() == Some(doc.name.as_str()))
                    {
                        let other = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
                        assert!(!other.intersects(r), "Search overlaps {:?} at {width}: {other:?}/{r:?}", n.label());
                    }
                }
            }
            let _ = dux1a_frame(&ctx, doc, &menu, width, &mut t, vec![dux1a_key(egui::Key::Q, egui::Modifiers::ALT)]);
            assert!(doc.command_search_open && doc.is_dirty());
            doc.close_command_search();
            assert_eq!(doc.qat_commands(), qat);
        }
        assert_eq!(std::fs::read(&f).unwrap_or_else(|e| panic!("{e}")), source_bytes());
        let _ = i18n::set_language("en");
    }

    #[test]
    fn titlebar_regions_center_search_and_leave_room_at_1100() {
        let small = titlebar_regions(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1100.0, 40.0)), true, 0.0, false);
        assert!(!small.show_search);
        assert!(small.left.width() >= 700.0);
        assert!(small.left.right() < small.right.left());
        let wide = titlebar_regions(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1920.0, 40.0)), true, 0.0, false);
        assert!(wide.show_search);
        assert_eq!(wide.search, egui::Rect::from_min_max(egui::pos2(784.0, 8.0), egui::pos2(1152.0, 39.0)));
        assert_eq!(wide.left.right(), 767.0);
        assert!(wide.left.right() < wide.search.left());
        assert!(wide.search.right() < wide.right.left());
        let mac = titlebar_regions(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1920.0, 40.0)), false, 24.0, false);
        assert!(mac.right.width() >= 244.0);
        let left_only = titlebar_regions(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 40.0)), false, 78.0, false);
        assert!((left_only.right.width() - 298.0).abs() < 0.01);
        for outer_width in [640.0, 900.0, 1100.0, 1366.0, 1615.0, 1616.0, 1920.0, 3200.0] {
            let bar = egui::Rect::from_min_size(egui::pos2(8.0, 0.0), egui::vec2(outer_width - 16.0, 40.0));
            for (captions, inset) in [(true, 0.0), (false, 0.0), (false, 24.0), (false, 78.0), (false, 2000.0)] {
                for colorful in [false, true] {
                    let regions = titlebar_regions(bar, captions, inset, colorful);
                    assert_eq!(regions.show_search, outer_width >= 1616.0);
                    let old_right = (if captions { 290.0 } else { 220.0 } + inset).min(bar.width() * 0.42);
                    let old_left_end = if regions.show_search {
                        bar.center().x - (bar.width() * 0.195).clamp(190.0, 370.0) / 2.0 - theme::spacing::SM
                    } else {
                        bar.right() - old_right - theme::spacing::SM
                    };
                    assert_eq!(regions.right.left(), bar.right() - old_right);
                    assert_eq!(regions.left.right(), old_left_end);
                    if regions.show_search {
                        assert!(regions.search.width() >= 240.0 && bar.contains_rect(regions.search));
                        assert!(regions.left.right() < regions.search.left() && regions.search.right() <= regions.right.left() - theme::spacing::SM);
                        if colorful {
                            assert!(regions.search.bottom() <= bar.bottom() - 3.0);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn caption_plan_preserves_craft_window_family_and_desktop_layout() {
        let windows = pho_ui::shell::Captions {
            family: pho_ui::shell::CaptionFamily::Windows,
            layout: pho_window::Layout {
                left: Vec::new(),
                right: vec![pho_window::Button::Minimize, pho_window::Button::Maximize, pho_window::Button::Close],
            },
        };
        let plan = pho_ui::shell::CaptionPlan::new(&windows, false);
        assert!(plan.left().is_empty());
        assert_eq!(plan.right(), &[pho_ui::shell::Caption::Minimize, pho_ui::shell::Caption::Maximize, pho_ui::shell::Caption::Close]);
        let gnome = pho_ui::shell::Captions {
            family: pho_ui::shell::CaptionFamily::Adwaita,
            layout: pho_window::Layout { left: vec![pho_window::Button::Close], right: Vec::new() },
        };
        let plan = pho_ui::shell::CaptionPlan::new(&gnome, false);
        assert_eq!(plan.left(), &[pho_ui::shell::Caption::Close]);
        assert!(plan.right().is_empty());
    }

    #[test]
    fn ribbon_display_modes_and_office_theme_preferences_are_truthful() {
        assert!(ribbon_visible(RibbonDisplay::Always, false, false, false));
        assert!(!ribbon_visible(RibbonDisplay::Always, true, true, true));
        assert!(!ribbon_visible(RibbonDisplay::TabsOnly, false, true, false), "tabs-only stays hidden until a tab is clicked");
        assert!(ribbon_visible(RibbonDisplay::TabsOnly, false, false, true), "tab click reveals the ribbon temporarily");
        assert!(!ribbon_visible(RibbonDisplay::TabsOnly, true, true, true), "collapsed ribbon stays hidden");
        assert!(ribbon_visible(RibbonDisplay::AutoHide, false, true, false));
        assert!(ribbon_visible(RibbonDisplay::AutoHide, false, false, true));
        assert!(!ribbon_visible(RibbonDisplay::AutoHide, false, false, false));
        assert!(!ribbon_visible(RibbonDisplay::AutoHide, true, true, true));
        assert_eq!(RibbonDisplay::ALL.len(), 3);
        assert_eq!(RibbonDisplay::from_key("tabs"), Some(RibbonDisplay::TabsOnly));
        assert_eq!(RibbonDisplay::from_key("bogus"), None);
    }

    #[test]
    fn canvas_pointer_press_clears_ribbon_reveal() {
        let dir = TestDir::new("ribbon-reveal");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("reveal.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(400.0, 400.0));
        let ctx = egui::Context::default();
        ctx.set_fonts(egui::FontDefinitions::empty());
        let input = egui::RawInput {
            screen_rect: Some(rect),
            events: vec![egui::Event::PointerButton {
                pos: egui::pos2(60.0, 60.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
            document.ribbon_reveal = true;
            let _ = process_canvas_input(document, ui, rect, rect, None, &mut StatusCanvasInput::default());
            assert!(!document.ribbon_reveal, "canvas interaction clears Show tabs only reveal");
        });
        output.textures_delta.clear();
    }

    #[test]
    fn options_dialog_stages_cancel_and_commit_roundtrip() {
        let dir = TestDir::new("options-stage");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("stage.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let ctx = egui::Context::default();
        let prefs_file = dir.path().join("state").join("pho-docs/ui/preferences.txt");
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        let prefs = Arc::clone(&document.prefs);
        let root = document.file_root.clone();
        document.open_options_dialog();
        document.options_draft.as_mut().unwrap_or_else(|| panic!("draft")).ruler_default = true;
        document.cancel_options_dialog();
        assert!(!prefs.lock().unwrap_or_else(|poison| poison.into_inner()).ruler_default);
        assert!(!prefs_file.exists(), "Cancel must not persist staged Options edits");

        document.open_options_dialog();
        document.options_draft.as_mut().unwrap_or_else(|| panic!("draft")).ruler_default = true;
        // Another document window changes AutoSave while this Options dialog is open.
        prefs.lock().unwrap_or_else(|poison| poison.into_inner()).autosave = false;
        let draft = document.options_draft.clone().unwrap_or_else(|| panic!("draft"));
        let mut status = Some("stale error".to_owned());
        assert!(commit_options_draft(document, &prefs, root.as_deref(), &draft, &mut status, &ctx));
        assert!(status.is_none(), "successful commit clears stale error status");
        assert!(document.ruler_open, "OK applies the staged ruler default");
        let after = prefs.lock().unwrap_or_else(|poison| poison.into_inner()).clone();
        assert!(after.ruler_default);
        assert!(!after.autosave, "OK merges only dialog-changed fields, preserving concurrent AutoSave change");
        assert!(prefs_file.is_file(), "OK persists the staged preferences");
        let persisted = state::load_preferences(&dir.path().join("state"));
        assert!(persisted.ruler_default && !persisted.autosave);
        document.cancel_options_dialog();
        assert!(!document.options_dialog && document.options_draft.is_none() && document.options_base.is_none());
        assert_eq!(document.options_error, None);

        // Retry after a failed save clears the captured dialog error on success.
        document.open_options_dialog();
        document.options_draft.as_mut().unwrap_or_else(|| panic!("draft")).ruler_default = false;
        let draft = document.options_draft.clone().unwrap_or_else(|| panic!("draft"));
        let mut error = None;
        assert!(!commit_options_draft(document, &prefs, None, &draft, &mut error, &ctx));
        assert!(error.is_some());
        document.options_error = error;
        let mut error = document.options_error.clone();
        assert!(commit_options_draft(document, &prefs, root.as_deref(), &draft, &mut error, &ctx));
        assert!(error.is_none());
        document.cancel_options_dialog();
        assert!(document.options_error.is_none());
    }

    fn paragraph_modal_members(tree: &egui::accesskit::TreeUpdate) -> std::collections::HashSet<egui::accesskit::NodeId> {
        let roots: Vec<_> =
            tree.nodes.iter().filter(|(_, n)| n.role() == egui::accesskit::Role::Dialog && n.label() == Some(i18n::t("Paragraph"))).collect();
        assert_eq!(roots.len(), 1, "actual Paragraph modal");
        let mut walk = vec![roots[0].0];
        let mut seen = std::collections::HashSet::new();
        while let Some(id) = walk.pop() {
            if seen.insert(id)
                && let Some((_, node)) = tree.nodes.iter().find(|(nid, _)| *nid == id)
            {
                walk.extend(node.children().iter().copied());
            }
        }
        seen
    }

    fn paragraph_modal_button(
        tree: &egui::accesskit::TreeUpdate,
        label: &'static str,
        selected_role: bool,
    ) -> (egui::accesskit::NodeId, egui::Rect, bool, bool) {
        let members = paragraph_modal_members(tree);
        let mut matches = tree.nodes.iter().filter_map(|(id, n)| {
            let b = n.bounds()?;
            let r = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
            // The title X shares the Close name but is not a 74-point text action.
            (members.contains(id)
                && n.role() == egui::accesskit::Role::Button
                && n.label() == Some(i18n::t(label))
                && (!selected_role || n.toggled().is_some())
                && (label != "Close" || r.width() > 60.))
                .then_some((*id, r, n.is_disabled(), n.toggled() == Some(egui::accesskit::Toggled::True)))
        });
        let result = matches.next().unwrap_or_else(|| panic!("missing actual Paragraph button {label}"));
        assert!(matches.next().is_none(), "duplicate Paragraph button {label}");
        result
    }

    #[test]
    fn paragraph_actual_adaptive_roles_geometry_and_scroll() {
        let dir = TestDir::new("paragraph-adaptive");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("paragraph.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        for lang in ["en", "vi"] {
            assert!(i18n::set_language(lang));
            for theme_name in ["white", "black"] {
                for scale in [1., 1.25] {
                    let ctx = dux1a_context();
                    theme::apply_preference(&ctx, Some(theme_name), true);
                    ctx.set_pixels_per_point(scale);
                    doc.paragraph_dialog = true;
                    let mut time = 0.;
                    for (width, height) in [(1920., 1032.), (1366., 768.), (1100., 800.), (900., 600.), (640., 480.)] {
                        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                        let out = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![]);
                        let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
                        let (_, close, disabled, _) = paragraph_modal_button(tree, "Close", false);
                        assert!(
                            !disabled
                                && (close.width() - 74.).abs() < 1.
                                && (close.height() - 24.).abs() < 1.
                                && close.left() > 0.
                                && close.right() < width
                                && close.bottom() < height
                        );
                        let (_, _, inactive, _) = paragraph_modal_button(tree, "Line and Page Breaks", true);
                        assert!(inactive);
                        let mut aligned = Vec::new();
                        let mut selected = 0;
                        for label in ["Left", "Center", "Right", "Justify"] {
                            let (_, rect, disabled, active) = paragraph_modal_button(tree, label, true);
                            assert!(!disabled && (rect.height() - 24.).abs() < 1. && rect.right() < width && rect.bottom() < close.top());
                            selected += usize::from(active);
                            aligned.push(rect);
                        }
                        assert_eq!(selected, 1);
                        assert!(aligned.windows(2).all(|p| p[0].right() <= p[1].left() || p[0].bottom() <= p[1].top()));
                        // Actual painted footer border is present within the modal
                        // clip rather than an offscreen AccessKit-only control.
                        fn border(shape: &egui::Shape, clip: egui::Rect, rect: egui::Rect) -> bool {
                            match shape {
                                egui::Shape::Rect(r) => {
                                    (r.rect.center() - rect.center()).length() < 1.5
                                        && (r.rect.size() - rect.shrink(0.5).size()).length() < 1.5
                                        && r.stroke.width > 0.
                                        && clip.expand(1.0).contains_rect(r.rect)
                                }
                                egui::Shape::Vec(children) => children.iter().any(|s| border(s, clip, rect)),
                                _ => false,
                            }
                        }
                        assert!(out.shapes.iter().any(|clip| border(&clip.shape, clip.clip_rect, close)), "actual full Close paint {width}");
                        let (_, decrease, _, _) = paragraph_modal_button(tree, "Decrease Indent", false);
                        let (_, increase, _, _) = paragraph_modal_button(tree, "Increase Indent", false);
                        let (_, hanging, _, _) = paragraph_modal_button(tree, "Hanging Indent", false);
                        for rect in [decrease, increase, hanging] {
                            assert!(rect.left() > 0. && rect.right() < width && rect.height() >= 24. && rect.bottom() < close.top());
                        }
                        assert!(!decrease.intersects(increase) && !increase.intersects(hanging) && !decrease.intersects(hanging));
                    }
                    let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
                    let pos = paragraph_modal_button(&tree, "Right", true).1.center();
                    let wheel = egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0., -380.),
                        phase: egui::TouchPhase::Move,
                        modifiers: egui::Modifiers::NONE,
                        source: egui::MouseWheelSource::Unknown,
                    };
                    let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::PointerMoved(pos), wheel]);
                    let _ = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
                    let out = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![]);
                    let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
                    let (_, spacing, _, _) = paragraph_modal_button(tree, "Increase paragraph spacing", false);
                    let (_, close, _, _) = paragraph_modal_button(tree, "Close", false);
                    assert!(spacing.top() > 0. && spacing.bottom() < close.top());
                    let label = i18n::tf("Preview line spacing: {value}", &[("value", doc.format.line_spacing.label())]);
                    let mut hits = Vec::new();
                    for shape in &out.shapes {
                        font_modal_painted_text(
                            &shape.shape,
                            shape.clip_rect,
                            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 480.)),
                            &label,
                            &mut hits,
                        );
                    }
                    assert_eq!(hits.len(), 1, "actual preview reachable after scroll");
                    doc.paragraph_dialog = false;
                }
            }
        }
        let _ = i18n::set_language("en");
        assert!(!doc.is_dirty() && fs::read(&source).unwrap_or_default() == source_bytes());
    }

    #[test]
    fn paragraph_actual_immediate_pointer_keyboard_at_and_close() {
        let dir = TestDir::new("paragraph-actions");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("paragraph.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.;
        doc.paragraph_dialog = true;
        let before = status_input_trace(&trace).len();
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let center = paragraph_modal_button(&tree, "Center", true).1.center();
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::PointerMoved(center), status_input_button(center, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_button(center, false)]);
        assert_eq!(doc.format.alignment, Alignment::Center);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        assert!(paragraph_modal_button(&tree, "Center", true).3);
        let inc = paragraph_modal_button(&tree, "Increase Indent", false).0;
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(inc, egui::accesskit::Action::Click)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let hanging = paragraph_modal_button(&tree, "Hanging Indent", false).0;
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(hanging, egui::accesskit::Action::Focus)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        let members = paragraph_modal_members(&tree);
        let combo = tree
            .nodes
            .iter()
            .find_map(|(id, n)| {
                let b = n.bounds()?;
                (members.contains(id) && n.role() == egui::accesskit::Role::ComboBox)
                    .then_some(egui::pos2((b.x0 + b.x1) as f32 / 2., (b.y0 + b.y1) as f32 / 2.))
            })
            .unwrap_or_else(|| panic!("actual Paragraph spacing combo"));
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![egui::Event::PointerMoved(combo), status_input_button(combo, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![status_input_button(combo, false)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        let double = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(i18n::t("Double")) && n.supports_action(egui::accesskit::Action::Click))
            .unwrap_or_else(|| panic!("actual Double option"))
            .0;
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![dux1a_at(double, egui::accesskit::Action::Click)]);
        assert_eq!(doc.format.line_spacing, LineSpacing::Double);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        let spacing = paragraph_modal_button(&tree, "Increase paragraph spacing", false).0;
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![dux1a_at(spacing, egui::accesskit::Action::Click)]);
        let outside = egui::pos2(160., 300.);
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![egui::Event::PointerMoved(outside), status_input_button(outside, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![status_input_button(outside, false)]);
        assert!(doc.paragraph_dialog);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let close = paragraph_modal_button(&tree, "Close", false).1.center();
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::PointerMoved(close), status_input_button(close, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_button(close, false)]);
        assert!(!doc.paragraph_dialog && doc.is_dirty(), "Close preserves immediate edits");
        let rows = status_input_trace(&trace);
        let actual: &[String] = &rows[before..];
        for command in
            [Alignment::Center.command(), ".uno:IncrementIndent", ".uno:HangingIndent", LineSpacing::Double.command(), ".uno:ParaspaceIncrease"]
        {
            assert_eq!(actual.iter().filter(|row| row.contains(command)).count(), 1, "one actual {command}: {actual:?}");
        }
        assert_eq!(actual.len(), 5, "no raw events or duplicate commands: {actual:?}");
        for reverse in [false, true] {
            doc.paragraph_dialog = true;
            let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
            let right = paragraph_modal_button(&tree, "Right", true).0;
            let close = paragraph_modal_button(&tree, "Close", false).0;
            let mut events = vec![dux1a_at(right, egui::accesskit::Action::Click), dux1a_at(close, egui::accesskit::Action::Click)];
            if reverse {
                events.reverse();
            }
            let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, events);
            assert!(!doc.paragraph_dialog && doc.format.alignment == Alignment::Center);
            assert_eq!(status_input_trace(&trace), rows, "same-pass Close wins without rolling back previous commands");
        }
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
    }

    fn replace_modal_members(tree: &egui::accesskit::TreeUpdate) -> std::collections::HashSet<egui::accesskit::NodeId> {
        let roots: Vec<_> =
            tree.nodes.iter().filter(|(_, n)| n.role() == egui::accesskit::Role::Dialog && n.label() == Some(i18n::t("Find and Replace"))).collect();
        assert_eq!(roots.len(), 1, "actual Replace modal");
        let mut stack = vec![roots[0].0];
        let mut seen = std::collections::HashSet::new();
        while let Some(id) = stack.pop() {
            if seen.insert(id)
                && let Some((_, n)) = tree.nodes.iter().find(|(nid, _)| *nid == id)
            {
                stack.extend(n.children().iter().copied());
            }
        }
        seen
    }

    fn replace_modal_button(tree: &egui::accesskit::TreeUpdate, label: &'static str, tab: bool) -> (egui::accesskit::NodeId, egui::Rect, bool, bool) {
        let members = replace_modal_members(tree);
        let mut found = tree.nodes.iter().filter_map(|(id, n)| {
            let b = n.bounds()?;
            let r = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
            (members.contains(id) && n.role() == egui::accesskit::Role::Button && n.label() == Some(i18n::t(label)) && (n.toggled().is_some() == tab))
                .then_some((*id, r, n.is_disabled(), n.toggled() == Some(egui::accesskit::Toggled::True)))
        });
        let result = found.next().unwrap_or_else(|| panic!("actual Replace button {label} tab={tab}"));
        assert!(found.next().is_none(), "duplicate Replace button {label}");
        result
    }

    fn replace_modal_field(tree: &egui::accesskit::TreeUpdate, label: &'static str) -> (egui::accesskit::NodeId, egui::Rect) {
        let members = replace_modal_members(tree);
        let wanted = format!("{}:", i18n::t(label));
        let mut found = tree.nodes.iter().filter_map(|(id, n)| {
            let b = n.bounds()?;
            (members.contains(id)
                && n.role() == egui::accesskit::Role::TextInput
                && n.labelled_by().iter().any(|label_id| {
                    tree.nodes.iter().any(|(nid, label)| nid == label_id && label.label().or(label.value()) == Some(wanted.as_str()))
                }))
            .then_some((*id, egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32))))
        });
        let result = found.next().unwrap_or_else(|| panic!("actual labelled field {wanted}"));
        assert!(found.next().is_none(), "duplicate field");
        result
    }

    #[test]
    fn replace_actual_two_fields_footer_roles_and_disabled_matrix() {
        let dir = TestDir::new("replace-geometry");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("replace.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        for lang in ["en", "vi"] {
            assert!(i18n::set_language(lang));
            for theme_name in ["white", "black"] {
                for scale in [1., 1.25] {
                    let ctx = dux1a_context();
                    theme::apply_preference(&ctx, Some(theme_name), true);
                    ctx.set_pixels_per_point(scale);
                    doc.close_find();
                    doc.open_find(true);
                    let mut time = 0.;
                    for (width, height) in [(1920., 1032.), (1366., 768.), (1100., 800.), (900., 600.), (640., 480.)] {
                        for query in ["", " "] {
                            doc.find_query = query.to_owned();
                            doc.find_replacement.clear();
                            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                            let out = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![]);
                            let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
                            let (_, q) = replace_modal_field(tree, "Find what");
                            let (_, r) = replace_modal_field(tree, "Replace with");
                            assert!(
                                (q.left() - r.left()).abs() < 1. && (q.width() - r.width()).abs() < 1. && q.width() > 300.,
                                "fields {lang}/{theme_name}/{scale}/{width}: {q:?} {r:?}"
                            );
                            assert!(
                                (q.height() - 24.).abs() < 1.
                                    && (r.height() - 24.).abs() < 1.
                                    && q.top() > 0.
                                    && q.right() < width
                                    && r.top() > q.bottom()
                            );
                            let (_, _, go_disabled, _) = replace_modal_button(tree, "Go To", true);
                            assert!(go_disabled && replace_modal_button(tree, "Replace", true).3);
                            let mut prev: Option<egui::Rect> = None;
                            for label in ["More >>", "Replace", "Replace All", "Find Next", "Cancel"] {
                                let (_, rect, disabled, _) = replace_modal_button(tree, label, false);
                                assert_eq!(
                                    disabled,
                                    label == "More >>" || (query.is_empty() && matches!(label, "Replace" | "Replace All" | "Find Next"))
                                );
                                assert!(
                                    (rect.height() - 24.).abs() < 1.
                                        && rect.width() >= 74.
                                        && rect.left() > 0.
                                        && rect.right() < width
                                        && rect.bottom() < height
                                        && rect.top() > r.bottom()
                                );
                                if let Some(p) = prev {
                                    assert!(p.right() < rect.left() && (p.top() - rect.top()).abs() < 1., "footer overlap {label}");
                                }
                                prev = Some(rect);
                                fn border(shape: &egui::Shape, clip: egui::Rect, rect: egui::Rect) -> bool {
                                    match shape {
                                        egui::Shape::Rect(r) => {
                                            (r.rect.center() - rect.center()).length() < 1.5
                                                && (r.rect.size() - rect.shrink(0.5).size()).length() < 1.5
                                                && r.stroke.width > 0.
                                                && clip.expand(1.).contains_rect(r.rect)
                                        }
                                        egui::Shape::Vec(children) => children.iter().any(|s| border(s, clip, rect)),
                                        _ => false,
                                    }
                                }
                                assert!(
                                    out.shapes.iter().any(|clip| border(&clip.shape, clip.clip_rect, rect)),
                                    "actual full painted {label} at {width}"
                                );
                            }
                        }
                    }
                }
            }
        }
        let _ = i18n::set_language("en");
        doc.close_find();
        assert!(!doc.is_dirty() && fs::read(&source).unwrap_or_default() == source_bytes());
    }

    #[test]
    fn replace_actual_query_and_replace_keyboard_at_cancel_routes() {
        let dir = TestDir::new("replace-actions");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("replace.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.;
        doc.open_find(true);
        let before = status_input_trace(&trace).len();
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let q = replace_modal_field(&tree, "Find what").0;
        assert_eq!(tree.focus, q, "actual query initial keyboard focus");
        assert!(replace_modal_button(&tree, "Find Next", false).2);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
        assert_eq!(status_input_trace(&trace).len(), before);
        assert!(doc.dialog.is_none() && doc.replace_dialog);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let query = replace_modal_field(&tree, "Find what").1.center();
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::PointerMoved(query), status_input_button(query, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_button(query, false)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::Text("Hello".to_owned())]);
        assert_eq!(doc.find_query, "Hello");
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
        assert_eq!(doc.find_status.as_deref(), Some("Match found"));
        assert!(!doc.is_dirty());
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let replacement = replace_modal_field(&tree, "Replace with").1.center();
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::PointerMoved(replacement), status_input_button(replacement, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_button(replacement, false)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::Text("Hi".to_owned())]);
        assert_eq!(doc.find_replacement, "Hi");
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
        assert_eq!(doc.find_status.as_deref(), Some("Replaced 1 match"));
        assert!(doc.is_dirty());
        // Empty replacement is a real supported delete-match action.
        doc.find_replacement.clear();
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let (all, _, disabled, _) = replace_modal_button(&tree, "Replace All", false);
        assert!(!disabled);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(all, egui::accesskit::Action::Click)]);
        assert_eq!(doc.find_status.as_deref(), Some("Replaced all matches"));
        let rows = status_input_trace(&trace);
        let actual = &rows[before..];
        assert_eq!(actual.len(), 3, "Find/Replace/Replace All once each, no raw input: {actual:?}");
        assert!(actual.iter().all(|row| row.contains(".uno:ExecuteSearch")));
        for reverse in [false, true] {
            let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
            let all = replace_modal_button(&tree, "Replace All", false).0;
            let cancel = replace_modal_button(&tree, "Cancel", false).0;
            let mut events = vec![dux1a_at(all, egui::accesskit::Action::Click), dux1a_at(cancel, egui::accesskit::Action::Click)];
            if reverse {
                events.reverse();
            }
            let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, events);
            assert!(!doc.replace_dialog && doc.is_dirty());
            assert_eq!(status_input_trace(&trace), rows, "Cancel wins competing replacement");
            doc.open_find(true);
        }
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        let find = replace_modal_button(&tree, "Find", true).0;
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![dux1a_at(find, egui::accesskit::Action::Click)]);
        assert!(!doc.replace_dialog && doc.find_open && doc.find_query == "Hello");
        assert_eq!(status_input_trace(&trace), rows, "actual Find tab opens existing Navigation without a raw event");
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
    }

    fn destination_actual_field(tree: &egui::accesskit::TreeUpdate) -> (egui::accesskit::NodeId, egui::Rect) {
        tree.nodes
            .iter()
            .find_map(|(id, n)| {
                let b = n.bounds()?;
                (n.role() == egui::accesskit::Role::TextInput
                    && n.labelled_by().iter().any(|lid| {
                        tree.nodes.iter().any(|(nid, ln)| nid == lid && ln.label().or(ln.value()) == Some(i18n::t("Absolute destination path")))
                    }))
                .then_some((*id, egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32))))
            })
            .unwrap_or_else(|| panic!("actual labelled destination field"))
    }

    fn destination_actual_button(tree: &egui::accesskit::TreeUpdate, label: &'static str) -> (egui::accesskit::NodeId, egui::Rect, bool) {
        let mut matches = tree.nodes.iter().filter_map(|(id, n)| {
            let b = n.bounds()?;
            (n.role() == egui::accesskit::Role::Button && n.label() == Some(i18n::t(label)) && b.x0 > 180.).then_some((
                *id,
                egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)),
                n.is_disabled(),
            ))
        });
        let one = matches.next().unwrap_or_else(|| panic!("actual destination action {label}"));
        assert!(matches.next().is_none(), "duplicate destination action {label}");
        one
    }

    fn destination_actual_type(ctx: &egui::Context, doc: &mut DocumentWindow, menu: &WindowMenu, time: &mut f64, value: &str) {
        let tree = dux1b_settled_tree(ctx, doc, menu, 640., time);
        let field = destination_actual_field(&tree).1.center();
        status_input_click(ctx, doc, menu, 640., time, field);
        let _ = dux1b_frame(ctx, doc, menu, 640., time, vec![status_input_key(egui::Key::A, true, egui::Modifiers::COMMAND)]);
        let _ = dux1b_frame(ctx, doc, menu, 640., time, vec![status_input_key(egui::Key::A, false, egui::Modifiers::COMMAND)]);
        let _ = dux1b_frame(ctx, doc, menu, 640., time, vec![egui::Event::Text(value.to_owned())]);
        assert!(doc.action_panel.as_ref().is_some_and(|p| p.text == value && p.overwrite.is_none()), "actual typed path {value}");
    }
    fn destination_actual_enter(ctx: &egui::Context, doc: &mut DocumentWindow, menu: &WindowMenu, time: &mut f64) {
        let _ = dux1b_frame(ctx, doc, menu, 640., time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(ctx, doc, menu, 640., time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
    }
    fn destination_actual_notice_dismiss(ctx: &egui::Context, doc: &mut DocumentWindow, menu: &WindowMenu, time: &mut f64) {
        let tree = dux1b_settled_tree(ctx, doc, menu, 640., time);
        assert!(tree.nodes.iter().any(|(_, n)| n.role() == egui::accesskit::Role::AlertDialog), "actual Notice missing: {:?}", doc.dialog);
        let ok = dux1b_named_node(&tree, "OK").unwrap_or_else(|| panic!("actual Notice OK")).0;
        let _ = dux1b_frame(ctx, doc, menu, 640., time, vec![dux1a_at(ok, egui::accesskit::Action::Click)]);
        assert!(doc.dialog.is_none());
    }

    #[test]
    fn destination_actual_geometry_and_paint() {
        let dir = TestDir::new("destination-geometry");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("base.odt", source_bytes());
        let save_target = dir.user_doc("existing.odt", source_bytes());
        let pdf_target = dir.user_doc("existing.pdf", b"%PDF-1.4\nexisting\n");
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        let save_guard = match doc.save_as(&save_target, None) {
            Err(EngineError::OverwriteRequired(g)) => g,
            other => panic!("{other:?}"),
        };
        let pdf_guard = match doc.export_pdf(&pdf_target, None) {
            Err(EngineError::OverwriteRequired(g)) => g,
            other => panic!("{other:?}"),
        };
        fn paint(shape: &egui::Shape, clip: egui::Rect, rect: egui::Rect) -> bool {
            match shape {
                egui::Shape::Rect(r) => {
                    (r.rect.center() - rect.center()).length() < 1.5
                        && (r.rect.size() - rect.shrink(0.5).size()).length() < 1.5
                        && clip.expand(1.).contains_rect(r.rect)
                }
                egui::Shape::Vec(children) => children.iter().any(|s| paint(s, clip, rect)),
                _ => false,
            }
        }
        for lang in ["en", "vi"] {
            assert!(i18n::set_language(lang));
            for tm in ["white", "black"] {
                for scale in [1., 1.25] {
                    let ctx = dux1a_context();
                    theme::apply_preference(&ctx, Some(tm), true);
                    ctx.set_pixels_per_point(scale);
                    let mut time = 0.;
                    for (page, target, guard, submit) in [
                        (BackstagePage::SaveAs, &save_target, &save_guard, "Save"),
                        (BackstagePage::ExportPdf, &pdf_target, &pdf_guard, "Export PDF"),
                    ] {
                        doc.open_backstage(page);
                        for guarded in [false, true] {
                            let panel = doc.action_panel.as_mut().unwrap_or_else(|| panic!("path panel"));
                            panel.text = target.to_string_lossy().into_owned();
                            panel.overwrite = guarded.then(|| (*guard).clone());
                            for width in [1920., 1366., 1100., 900., 640.] {
                                let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                                let out = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![]);
                                let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("actual tree"));
                                let mut buttons = vec![destination_actual_button(tree, "Cancel")];
                                if guarded {
                                    buttons.push(destination_actual_button(tree, "Choose another path"));
                                    buttons.push(destination_actual_button(tree, "Replace file"));
                                } else {
                                    let field = destination_actual_field(tree).1;
                                    buttons.push(destination_actual_button(tree, submit));
                                    let action = buttons[1].1;
                                    assert!(
                                        field.left() >= 180.
                                            && field.right() < width
                                            && field.height() > 24.
                                            && field.height() <= 28.
                                            && field.top() > 50.
                                    );
                                    assert!(
                                        if width >= 900. {
                                            (field.center().y - action.center().y).abs() < 4. && field.right() < action.left()
                                        } else {
                                            field.bottom() <= action.top() + 1.
                                        },
                                        "responsive {width} {field:?} {action:?}"
                                    );
                                }
                                for (_, r, disabled) in &buttons {
                                    assert!(
                                        !disabled
                                            && r.left() > 180.
                                            && r.right() < width
                                            && r.top() > 50.
                                            && r.bottom() < if width <= 640. { 480. } else { 1032. },
                                        "destination {page:?}/{width}/{guarded}: {r:?}"
                                    );
                                    assert!(out.shapes.iter().any(|s| paint(&s.shape, s.clip_rect, *r)), "fully painted destination action {r:?}");
                                }
                                for (i, a) in buttons.iter().enumerate() {
                                    for b in buttons.iter().skip(i + 1) {
                                        assert!(!a.1.intersects(b.1));
                                    }
                                }
                            }
                        }
                        doc.leave_backstage();
                    }
                }
            }
        }
        let _ = i18n::set_language("en");
        assert_eq!(fs::read(&save_target).unwrap_or_default(), source_bytes());
        assert_eq!(fs::read(&pdf_target).unwrap_or_default(), b"%PDF-1.4\nexisting\n");
    }

    #[test]
    fn destination_actual_save_as_error_guard_and_untitled() {
        let dir = TestDir::new("destination-save");
        let (config, trace) = dux1b_traced_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("base.odt", source_bytes());
        let existing = dir.user_doc("exists.odt", b"existing protected bytes");
        let saved = dir.path().join("saved.odt");
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        doc.insert_text("dirty fixture").unwrap_or_else(|e| panic!("{e}"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.;
        let before = dux1b_trace_counts(&trace);
        doc.open_backstage(BackstagePage::SaveAs);
        destination_actual_type(&ctx, doc, &menu, &mut time, "relative.odt");
        destination_actual_enter(&ctx, doc, &menu, &mut time);
        assert!(doc.dialog.is_some() && doc.backstage == Some(BackstagePage::SaveAs) && doc.is_dirty());
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let disabled = destination_actual_button(&tree, "Save");
        assert!(disabled.2);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(disabled.0, egui::accesskit::Action::Click)]);
        assert!(doc.dialog.is_some() && doc.is_dirty());
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let back = dux1b_named_node(&tree, "Back").unwrap_or_else(|| panic!("actual File Back")).0;
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(back, egui::accesskit::Action::Click)]);
        assert!(doc.dialog.is_some() && doc.backstage == Some(BackstagePage::SaveAs), "background rail cannot dismiss pending error");
        destination_actual_notice_dismiss(&ctx, doc, &menu, &mut time);
        for reverse in [false, true] {
            destination_actual_type(&ctx, doc, &menu, &mut time, &existing.to_string_lossy());
            destination_actual_enter(&ctx, doc, &menu, &mut time);
            assert!(doc.action_panel.as_ref().is_some_and(|p| p.overwrite.is_some()));
            assert_eq!(fs::read(&existing).unwrap_or_default(), b"existing protected bytes");
            let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
            let replace = destination_actual_button(&tree, "Replace file").0;
            let choose = destination_actual_button(&tree, "Choose another path").0;
            let mut events = vec![dux1a_at(replace, egui::accesskit::Action::Click), dux1a_at(choose, egui::accesskit::Action::Click)];
            if reverse {
                events.reverse();
            }
            let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, events);
            assert!(doc.action_panel.as_ref().is_some_and(|p| p.overwrite.is_none() && p.text == existing.to_string_lossy()));
            assert_eq!(fs::read(&existing).unwrap_or_default(), b"existing protected bytes");
        }
        destination_actual_type(&ctx, doc, &menu, &mut time, &existing.to_string_lossy());
        destination_actual_enter(&ctx, doc, &menu, &mut time);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let replace = destination_actual_button(&tree, "Replace file").0;
        fs::write(&existing, b"external newer bytes").unwrap_or_else(|e| panic!("{e}"));
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(replace, egui::accesskit::Action::Click)]);
        assert!(doc.dialog.is_some() && doc.action_panel.as_ref().is_some_and(|p| p.overwrite.is_none()) && doc.is_dirty());
        assert_eq!(fs::read(&existing).unwrap_or_default(), b"external newer bytes");
        assert_eq!(doc.destination_path(), source.as_path());
        destination_actual_notice_dismiss(&ctx, doc, &menu, &mut time);
        destination_actual_type(&ctx, doc, &menu, &mut time, &saved.to_string_lossy());
        destination_actual_enter(&ctx, doc, &menu, &mut time);
        assert!(doc.backstage.is_none() && !doc.is_dirty() && doc.destination_path() == saved.as_path() && saved.is_file());
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
        assert_eq!(dux1b_trace_counts(&trace), before, "no raw editor event leaks across destination field/Notice/close");
        let id = ws.open_blank().unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
        let seed = doc.untitled_seed.clone().unwrap_or_else(|| panic!("seed"));
        doc.insert_text("new fixture").unwrap_or_else(|e| panic!("{e}"));
        doc.open_backstage(BackstagePage::SaveAs);
        assert!(doc.action_panel.as_ref().is_some_and(|p| p.text != seed.to_string_lossy()));
        let destination = dir.path().join("new.odt");
        let ctx = dux1a_context();
        destination_actual_type(&ctx, doc, &menu, &mut time, &destination.to_string_lossy());
        destination_actual_enter(&ctx, doc, &menu, &mut time);
        assert!(!doc.is_untitled() && !doc.is_dirty() && !seed.exists() && destination.is_file() && doc.destination_path() == destination.as_path());
    }

    #[test]
    fn destination_actual_export_guard_cancel_and_success() {
        let dir = TestDir::new("destination-export");
        let (config, trace) = dux1b_traced_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("base.odt", source_bytes());
        let existing = dir.user_doc("existing.pdf", b"%PDF-1.4\nprotected\n");
        let output = dir.path().join("export.pdf");
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("doc"));
        doc.insert_text("dirty fixture").unwrap_or_else(|e| panic!("{e}"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.;
        let before = dux1b_trace_counts(&trace);
        doc.open_backstage(BackstagePage::ExportPdf);
        let wrong = dir.path().join("wrong.txt");
        destination_actual_type(&ctx, doc, &menu, &mut time, &wrong.to_string_lossy());
        destination_actual_enter(&ctx, doc, &menu, &mut time);
        assert!(doc.dialog.is_some() && !wrong.exists());
        destination_actual_notice_dismiss(&ctx, doc, &menu, &mut time);
        destination_actual_type(&ctx, doc, &menu, &mut time, &existing.to_string_lossy());
        destination_actual_enter(&ctx, doc, &menu, &mut time);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let replace = destination_actual_button(&tree, "Replace file").0;
        let cancel = destination_actual_button(&tree, "Cancel").0;
        let _ = dux1b_frame(
            &ctx,
            doc,
            &menu,
            640.,
            &mut time,
            vec![dux1a_at(replace, egui::accesskit::Action::Click), dux1a_at(cancel, egui::accesskit::Action::Click)],
        );
        assert!(doc.backstage.is_none());
        assert_eq!(fs::read(&existing).unwrap_or_default(), b"%PDF-1.4\nprotected\n");
        doc.open_backstage(BackstagePage::ExportPdf);
        destination_actual_type(&ctx, doc, &menu, &mut time, &existing.to_string_lossy());
        destination_actual_enter(&ctx, doc, &menu, &mut time);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let replace = destination_actual_button(&tree, "Replace file").0;
        fs::write(&existing, b"%PDF-1.4\nnewer\n").unwrap_or_else(|e| panic!("{e}"));
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(replace, egui::accesskit::Action::Click)]);
        assert!(doc.dialog.is_some());
        assert_eq!(fs::read(&existing).unwrap_or_default(), b"%PDF-1.4\nnewer\n");
        destination_actual_notice_dismiss(&ctx, doc, &menu, &mut time);
        // A fresh deliberate confirmation of the newly observed baseline is
        // allowed. It is not a reuse of the refused overwrite token.
        destination_actual_type(&ctx, doc, &menu, &mut time, &existing.to_string_lossy());
        destination_actual_enter(&ctx, doc, &menu, &mut time);
        assert!(doc.action_panel.as_ref().is_some_and(|p| p.overwrite.is_some()));
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let replace = destination_actual_button(&tree, "Replace file").0;
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(replace, egui::accesskit::Action::Click)]);
        assert!(doc.backstage.is_none() && doc.is_dirty());
        assert_eq!(fs::read(&existing).unwrap_or_default(), b"%PDF-1.4\nfake\n");
        doc.open_backstage(BackstagePage::ExportPdf);
        destination_actual_type(&ctx, doc, &menu, &mut time, &output.to_string_lossy());
        destination_actual_enter(&ctx, doc, &menu, &mut time);
        assert!(doc.backstage.is_none() && doc.is_dirty() && doc.destination_path() == source.as_path());
        assert!(fs::read(&output).unwrap_or_default().starts_with(b"%PDF-"));
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
        assert_eq!(dux1b_trace_counts(&trace), before);
    }

    fn confirmation_actual_buttons(tree: &egui::accesskit::TreeUpdate, recovery: bool) -> [(egui::accesskit::NodeId, egui::Rect); 3] {
        let (title, labels) = if recovery {
            ("Recovery draft available", ["Restore", "Discard recovery draft", "Keep draft"])
        } else {
            ("Unsaved changes", ["Save", "Don't Save", "Cancel"])
        };
        let root = tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == egui::accesskit::Role::Dialog && n.label() == Some(i18n::t(title)))
            .unwrap_or_else(|| panic!("actual {title}"));
        let mut todo = vec![root.0];
        let mut members = std::collections::HashSet::new();
        while let Some(id) = todo.pop() {
            if members.insert(id)
                && let Some((_, n)) = tree.nodes.iter().find(|(nid, _)| *nid == id)
            {
                todo.extend(n.children().iter().copied());
            }
        }
        labels.map(|label| {
            let mut matches = tree.nodes.iter().filter_map(|(id, n)| {
                let bounds = n.bounds()?;
                (members.contains(id) && n.role() == egui::accesskit::Role::Button && n.label() == Some(i18n::t(label)) && !n.is_disabled())
                    .then_some((
                        *id,
                        egui::Rect::from_min_max(egui::pos2(bounds.x0 as f32, bounds.y0 as f32), egui::pos2(bounds.x1 as f32, bounds.y1 as f32)),
                    ))
            });
            let one = matches.next().unwrap_or_else(|| panic!("actual confirmation button {label}"));
            assert!(matches.next().is_none());
            one
        })
    }

    #[test]
    fn confirmation_actual_geometry_states() {
        let dir = TestDir::new("confirmation-geometry");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("A-long-document-name-with-nontrivial-segments-and-an-extra-wide-text.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        for lang in ["en", "vi"] {
            assert!(i18n::set_language(lang));
            for theme_name in ["white", "black"] {
                for scale in [1., 1.25] {
                    let ctx = dux1a_context();
                    theme::apply_preference(&ctx, Some(theme_name), true);
                    ctx.set_pixels_per_point(scale);
                    let mut time = 0.;
                    for recovery in [false, true] {
                        doc.close_dialog = !recovery;
                        doc.recovery_dialog = recovery;
                        for width in [1920., 1366., 1100., 900., 640.] {
                            let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                            let output = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![]);
                            let tree = output.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
                            let buttons = confirmation_actual_buttons(tree, recovery);
                            let [(_, a), (_, b), (_, c)] = buttons;
                            assert!(a.right() < b.left() && b.right() < c.left() && (a.top() - b.top()).abs() < 1. && (b.top() - c.top()).abs() < 1.);
                            for (_, r) in buttons {
                                assert!(
                                    (r.height() - 24.).abs() < 1.
                                        && r.left() > 0.
                                        && r.right() < width
                                        && r.top() > 60.
                                        && r.bottom() < if width <= 640. { 480. } else { 1032. },
                                    "confirmation {lang}/{theme_name}/{scale}/{width}/{recovery}: {r:?}"
                                );
                                fn painted(shape: &egui::Shape, clip: egui::Rect, rect: egui::Rect) -> bool {
                                    match shape {
                                        egui::Shape::Rect(r) => {
                                            (r.rect.center() - rect.center()).length() < 1.5
                                                && (r.rect.size() - rect.shrink(0.5).size()).length() < 1.5
                                                && clip.expand(1.).contains_rect(r.rect)
                                        }
                                        egui::Shape::Vec(children) => children.iter().any(|s| painted(s, clip, rect)),
                                        _ => false,
                                    }
                                }
                                assert!(output.shapes.iter().any(|s| painted(&s.shape, s.clip_rect, r)), "actual visible footer {r:?}");
                            }
                        }
                    }
                }
            }
        }
        let _ = i18n::set_language("en");
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
    }

    #[test]
    fn confirmation_actual_unsaved_cancel_save_discard_and_untitled() {
        let dir = TestDir::new("confirmation-unsaved");
        let (config, trace) = dux1b_traced_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("unsaved.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        doc.insert_text("dirty fixture").unwrap_or_else(|e| panic!("{e}"));
        doc.last_edit = Some(Instant::now() - AUTOSAVE_DELAY);
        assert!(doc.autosave_if_due(Instant::now()).unwrap_or_else(|e| panic!("{e}")));
        let ctx = dux1a_context();
        let mut time = 0.;
        let before = dux1b_trace_counts(&trace);
        doc.close_dialog = true;
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let buttons = confirmation_actual_buttons(&tree, false);
        status_input_click(&ctx, doc, &menu, 640., &mut time, buttons[2].1.center());
        assert!(
            !doc.close_dialog && doc.is_dirty() && doc.recovery_draft_exists(),
            "pointer cancel {:?} open={} dirty={} draft={}",
            buttons[2].1,
            doc.close_dialog,
            doc.is_dirty(),
            doc.recovery_draft_exists()
        );
        doc.close_dialog = true;
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let cancel = confirmation_actual_buttons(&tree, false)[2].0;
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(cancel, egui::accesskit::Action::Focus)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)]);
        assert!(!doc.close_dialog && doc.is_dirty() && doc.recovery_draft_exists(), "keyboard focused Cancel");
        for reverse in [false, true] {
            doc.close_dialog = true;
            let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
            let buttons = confirmation_actual_buttons(&tree, false);
            let mut events = vec![dux1a_at(buttons[1].0, egui::accesskit::Action::Click), dux1a_at(buttons[2].0, egui::accesskit::Action::Click)];
            if reverse {
                events.reverse();
            }
            let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, events);
            assert!(!doc.close_dialog && doc.is_dirty() && doc.recovery_draft_exists());
        }
        doc.close_dialog = true;
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
        assert!(!doc.close_dialog && doc.is_dirty() && doc.recovery_draft_exists());
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
        assert_eq!(dux1b_trace_counts(&trace), before, "modal input must not leak");
        doc.close_dialog = true;
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let buttons = confirmation_actual_buttons(&tree, false);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(buttons[1].0, egui::accesskit::Action::Click)]);
        assert!(!doc.close_dialog && !doc.recovery_draft_exists());
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
        let saves_before = fs::read_to_string(&trace).unwrap_or_default().lines().filter(|l| *l == "save|").count();
        let another = dir.user_doc("save.odt", source_bytes());
        let save_id = ws.open_path_from_root(&another).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(save_id).unwrap_or_else(|| panic!("document"));
        doc.insert_text("save fixture").unwrap_or_else(|e| panic!("{e}"));
        doc.close_dialog = true;
        let ctx = dux1a_context();
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let button = confirmation_actual_buttons(&tree, false)[0].0;
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(button, egui::accesskit::Action::Click)]);
        assert!(!doc.close_dialog && !doc.is_dirty());
        // The synthetic core intentionally copies the same ODT fixture bytes
        // on Save; verify the actual save request and clean state, not fake edits.
        assert_eq!(fs::read(&another).unwrap_or_default(), source_bytes());
        assert_eq!(fs::read_to_string(&trace).unwrap_or_default().lines().filter(|l| *l == "save|").count(), saves_before + 1);
        let id = ws.open_blank().unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        doc.insert_text("untitled fixture").unwrap_or_else(|e| panic!("{e}"));
        doc.close_dialog = true;
        let ctx = dux1a_context();
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let button = confirmation_actual_buttons(&tree, false)[0].0;
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(button, egui::accesskit::Action::Click)]);
        assert!(!doc.close_dialog && doc.is_dirty() && doc.is_untitled() && doc.backstage == Some(BackstagePage::SaveAs));
    }

    #[test]
    fn confirmation_actual_recovery_keep_restore_and_discard() {
        let dir = TestDir::new("confirmation-recovery");
        let (config, trace) = dux1b_traced_config(&dir);
        let source = dir.user_doc("recover.odt", source_bytes());
        let mut ws = Workspace::new(None, Some(config.clone()));
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        doc.insert_text("recover fixture").unwrap_or_else(|e| panic!("{e}"));
        doc.last_edit = Some(Instant::now() - AUTOSAVE_DELAY);
        assert!(doc.autosave_if_due(Instant::now()).unwrap_or_else(|e| panic!("{e}")));
        drop(ws);
        let mut ws = Workspace::new(None, Some(config.clone()));
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(doc.recovery_dialog && doc.recovery_draft_exists() && !doc.is_dirty());
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let mut time = 0.;
        let before = dux1b_trace_counts(&trace);
        for reverse in [false, true] {
            doc.recovery_dialog = true;
            let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
            let buttons = confirmation_actual_buttons(&tree, true);
            let mut events = vec![dux1a_at(buttons[1].0, egui::accesskit::Action::Click), dux1a_at(buttons[2].0, egui::accesskit::Action::Click)];
            if reverse {
                events.reverse();
            }
            let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, events);
            assert!(!doc.recovery_dialog && doc.recovery_draft_exists() && !doc.is_dirty());
        }
        doc.recovery_dialog = true;
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let button = confirmation_actual_buttons(&tree, true)[2].1.center();
        status_input_click(&ctx, doc, &menu, 640., &mut time, button);
        assert!(!doc.recovery_dialog && doc.recovery_draft_exists() && !doc.is_dirty());
        assert_eq!(dux1b_trace_counts(&trace), before);
        drop(ws);
        let mut ws = Workspace::new(None, Some(config.clone()));
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(doc.recovery_dialog);
        let ctx = dux1a_context();
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let button = confirmation_actual_buttons(&tree, true)[0].0;
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(button, egui::accesskit::Action::Click)]);
        assert!(!doc.recovery_dialog && doc.recovery_draft_exists() && doc.is_dirty());
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
        drop(ws);
        let mut ws = Workspace::new(None, Some(config));
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(doc.recovery_dialog);
        let ctx = dux1a_context();
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let button = confirmation_actual_buttons(&tree, true)[1].0;
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(button, egui::accesskit::Action::Click)]);
        assert!(!doc.recovery_dialog && !doc.recovery_draft_exists() && !doc.is_dirty());
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
    }

    #[test]
    fn confirmation_actual_notice_role_button_and_dismissal() {
        let dir = TestDir::new("confirmation-notice");
        let (config, trace) = dux1b_traced_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("notice.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let before = dux1b_trace_counts(&trace);
        for theme_name in ["white", "black"] {
            let ctx = dux1a_context();
            theme::apply_preference(&ctx, Some(theme_name), true);
            let mut time = 0.;
            for key in [None, Some(egui::Key::Enter), Some(egui::Key::Escape)] {
                let notice = doc.handle_error(EngineError::InvalidDocument("table size must be 1..=20".into()));
                let _ = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
                let output = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![]);
                let tree = output.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
                let alerts: Vec<_> = tree.nodes.iter().filter(|(_, n)| n.role() == egui::accesskit::Role::AlertDialog).collect();
                assert_eq!(alerts.len(), 1);
                assert_eq!(alerts[0].1.label(), Some(notice.title.as_str()));
                assert_eq!(alerts[0].1.description(), Some(notice.body.as_str()));
                let b = alerts[0].1.bounds().unwrap_or_else(|| panic!("alert bounds"));
                let modal = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
                let (_, r) = dux1b_named_node(tree, "OK").unwrap_or_else(|| panic!("actual alert OK"));
                assert!(modal.contains_rect(r) && modal.right() - r.right() < 20., "Alert footer should be trailing: {modal:?} {r:?}");
                fn painted(shape: &egui::Shape, clip: egui::Rect, rect: egui::Rect) -> bool {
                    match shape {
                        egui::Shape::Rect(r) => {
                            (r.rect.center() - rect.center()).length() < 2.
                                && (r.rect.size() - rect.size()).length() < 4.
                                && clip.expand(1.).contains_rect(r.rect)
                                && r.corner_radius.nw <= 3
                                && r.corner_radius.ne <= 3
                                && r.corner_radius.sw <= 3
                                && r.corner_radius.se <= 3
                                && r.fill != egui::Color32::TRANSPARENT
                        }
                        egui::Shape::Vec(children) => children.iter().any(|s| painted(s, clip, rect)),
                        _ => false,
                    }
                }
                assert!(output.shapes.iter().any(|s| painted(&s.shape, s.clip_rect, r)), "actual Alert OK rectangular fill {theme_name} {r:?}");
                if let Some(key) = key {
                    let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(key, true, egui::Modifiers::NONE)]);
                    let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(key, false, egui::Modifiers::NONE)]);
                } else {
                    status_input_click(&ctx, doc, &menu, 640., &mut time, r.center());
                }
                assert!(
                    doc.dialog.is_none() && !doc.is_dirty(),
                    "Notice {theme_name} {key:?} rect {r:?} open={} dirty={}",
                    doc.dialog.is_some(),
                    doc.is_dirty()
                );
            }
        }
        assert_eq!(dux1b_trace_counts(&trace), before, "Notice press/release remains local");
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
    }

    fn table_dialog_members(tree: &egui::accesskit::TreeUpdate) -> (std::collections::HashSet<egui::accesskit::NodeId>, egui::Rect) {
        let roots: Vec<_> =
            tree.nodes.iter().filter(|(_, n)| n.role() == egui::accesskit::Role::Dialog && n.label() == Some(i18n::t("Insert Table"))).collect();
        assert_eq!(roots.len(), 1, "actual Table dialog");
        let b = roots[0].1.bounds().unwrap_or_else(|| panic!("dialog bounds"));
        let rect = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
        let mut stack = vec![roots[0].0];
        let mut seen = std::collections::HashSet::new();
        while let Some(id) = stack.pop() {
            if seen.insert(id)
                && let Some((_, n)) = tree.nodes.iter().find(|(nid, _)| *nid == id)
            {
                stack.extend(n.children().iter().copied());
            }
        }
        (seen, rect)
    }

    fn table_dialog_button(tree: &egui::accesskit::TreeUpdate, label: &'static str) -> (egui::accesskit::NodeId, egui::Rect, bool) {
        let (members, _) = table_dialog_members(tree);
        let mut matches = tree.nodes.iter().filter_map(|(id, n)| {
            let b = n.bounds()?;
            (members.contains(id) && n.role() == egui::accesskit::Role::Button && n.label() == Some(i18n::t(label))).then_some((
                *id,
                egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)),
                n.is_disabled(),
            ))
        });
        let result = matches.next().unwrap_or_else(|| panic!("actual Table button {label}"));
        assert!(matches.next().is_none(), "duplicate Table button {label}");
        result
    }

    fn table_dialog_field(tree: &egui::accesskit::TreeUpdate, label: &'static str) -> (egui::accesskit::NodeId, egui::Rect) {
        let (members, _) = table_dialog_members(tree);
        let mut matches = tree.nodes.iter().filter_map(|(id, n)| {
            let b = n.bounds()?;
            (members.contains(id)
                && n.role() == egui::accesskit::Role::TextInput
                && n.labelled_by().iter().any(|label_id| {
                    tree.nodes.iter().any(|(nid, label_node)| nid == label_id && label_node.label().or(label_node.value()) == Some(i18n::t(label)))
                }))
            .then_some((*id, egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32))))
        });
        let result = matches.next().unwrap_or_else(|| panic!("actual Table field {label}"));
        assert!(matches.next().is_none());
        result
    }

    #[test]
    fn insert_table_dialog_actual_geometry_and_bounds_matrix() {
        let mut value = "1".to_owned();
        assert!(!table_dimension_step(&mut value, -1));
        assert!(table_dimension_step(&mut value, 1));
        assert_eq!(value, "2");
        value = "20".to_owned();
        assert!(!table_dimension_step(&mut value, 1));
        assert!(table_dimension_step(&mut value, -1));
        assert_eq!(value, "19");
        for invalid in ["", "abc", "21", "0"] {
            let mut s = invalid.to_owned();
            assert!(!table_dimension_step(&mut s, 1));
            assert_eq!(s, invalid);
        }
        let dir = TestDir::new("table-dialog-geometry");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("table.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        doc.active_tab = RibbonTab::Insert;
        for lang in ["en", "vi"] {
            assert!(i18n::set_language(lang));
            for theme_name in ["white", "black"] {
                for scale in [1., 1.25] {
                    let ctx = dux1a_context();
                    theme::apply_preference(&ctx, Some(theme_name), true);
                    ctx.set_pixels_per_point(scale);
                    doc.open_insert_table();
                    let mut time = 0.;
                    for (width, height) in [(1920., 1032.), (1366., 768.), (1100., 800.), (900., 600.), (640., 480.)] {
                        let _ = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                        let out = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![]);
                        let tree = out.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("tree"));
                        let (_, dialog) = table_dialog_members(tree);
                        assert!(dialog.width() > 220. && dialog.width() < 285., "compact Table role {dialog:?}");
                        let (_, col) = table_dialog_field(tree, "Columns (1-20)");
                        let (_, row) = table_dialog_field(tree, "Rows (1-20)");
                        assert!(
                            (col.width() - 58.).abs() < 1.
                                && (col.height() - 24.).abs() < 1.
                                && (row.width() - col.width()).abs() < 1.
                                && (row.left() - col.left()).abs() < 1.
                                && col.bottom() < row.top()
                        );
                        for (up, down, field) in [("Increase columns", "Decrease columns", col), ("Increase rows", "Decrease rows", row)] {
                            let (_, a, ad) = table_dialog_button(tree, up);
                            let (_, b, bd) = table_dialog_button(tree, down);
                            assert!(!ad && !bd);
                            assert!(
                                (a.width() - 18.).abs() < 1.
                                    && (a.height() - 12.).abs() < 1.
                                    && (b.width() - 18.).abs() < 1.
                                    && (b.height() - 12.).abs() < 1.
                            );
                            assert!(
                                a.left() >= field.right() - 1.
                                    && (a.top() - field.top()).abs() <= 2.
                                    && (a.bottom() - b.top()).abs() < 1.
                                    && (b.bottom() - field.bottom()).abs() <= 2.
                            );
                        }
                        let (_, ok, od) = table_dialog_button(tree, "OK");
                        let (_, cancel, cd) = table_dialog_button(tree, "Cancel");
                        assert!(
                            !od && !cd
                                && ok.right() < cancel.left()
                                && (ok.top() - cancel.top()).abs() < 1.
                                && (ok.width() - 74.).abs() < 1.
                                && (ok.height() - 24.).abs() < 1.
                                && cancel.right() < width
                                && cancel.bottom() < height
                        );
                        fn border(shape: &egui::Shape, clip: egui::Rect, rect: egui::Rect) -> bool {
                            match shape {
                                egui::Shape::Rect(r) => {
                                    (r.rect.center() - rect.center()).length() < 1.5
                                        && (r.rect.size() - rect.shrink(0.5).size()).length() < 1.5
                                        && r.stroke.width > 0.
                                        && clip.expand(1.).contains_rect(r.rect)
                                }
                                egui::Shape::Vec(children) => children.iter().any(|s| border(s, clip, rect)),
                                _ => false,
                            }
                        }
                        for rect in [ok, cancel] {
                            assert!(out.shapes.iter().any(|clip| border(&clip.shape, clip.clip_rect, rect)), "actual footer paint {width}");
                        }
                    }
                    doc.close_insert_panel();
                }
            }
        }
        let _ = i18n::set_language("en");
        assert!(!doc.is_dirty() && fs::read(&source).unwrap_or_default() == source_bytes());
    }

    #[test]
    fn insert_table_dialog_actual_spinner_typed_validation_and_dispatch() {
        let dir = TestDir::new("table-dialog-actions");
        let (config, trace) = dux1b_traced_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("table.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        doc.active_tab = RibbonTab::Insert;
        let ctx = dux1a_context();
        let mut time = 0.;
        let before = dux1b_trace_counts(&trace);
        let args = || {
            fs::read_to_string(&trace)
                .unwrap_or_default()
                .lines()
                .filter_map(|l| l.strip_prefix("table-args|"))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        doc.open_insert_table();
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let up = table_dialog_button(&tree, "Increase columns").1.center();
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::PointerMoved(up), status_input_button(up, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_button(up, false)]);
        assert!(matches!(&doc.insert_panel,Some(InsertPanel::Table{columns,rows})if columns=="4"&&rows=="2"));
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let down = table_dialog_button(&tree, "Decrease rows").0;
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(down, egui::accesskit::Action::Click)]);
        assert!(matches!(&doc.insert_panel,Some(InsertPanel::Table{columns,rows})if columns=="4"&&rows=="1"));
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        assert!(table_dialog_button(&tree, "Decrease rows").2);
        let col = table_dialog_field(&tree, "Columns (1-20)").1.center();
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::PointerMoved(col), status_input_button(col, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_button(col, false)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::ArrowUp, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::ArrowUp, false, egui::Modifiers::NONE)]);
        assert!(matches!(&doc.insert_panel,Some(InsertPanel::Table{columns,rows})if columns=="5"&&rows=="1"));
        assert!(args().is_empty() && !doc.is_dirty());
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Enter, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Enter, false, egui::Modifiers::NONE)]);
        assert!(doc.insert_panel.is_none() && doc.is_dirty());
        assert_eq!(args(), [crate::document::table_args(5, 1)]);
        doc.open_insert_table();
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let col = table_dialog_field(&tree, "Columns (1-20)").1.center();
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::PointerMoved(col), status_input_button(col, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_button(col, false)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::A, true, egui::Modifiers::COMMAND)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::A, false, egui::Modifiers::COMMAND)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::Text("21".to_owned())]);
        assert!(matches!(&doc.insert_panel,Some(InsertPanel::Table{columns,..})if columns=="21"));
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        assert!(table_dialog_button(&tree, "Increase columns").2 && table_dialog_button(&tree, "Decrease columns").2);
        let ok = table_dialog_button(&tree, "OK").0;
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(ok, egui::accesskit::Action::Click)]);
        assert!(doc.dialog.is_some() && doc.insert_panel.is_some());
        assert_eq!(args(), [crate::document::table_args(5, 1)], "invalid typed dimension never dispatches");
        let _ = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Escape, false, egui::Modifiers::NONE)]);
        assert!(doc.dialog.is_none() && doc.insert_panel.is_some(), "dismiss Notice preserves invalid form for correction");
        // Correct through actual focused TextEdit, then deliberately Cancel.
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let col = table_dialog_field(&tree, "Columns (1-20)").1.center();
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::PointerMoved(col), status_input_button(col, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_button(col, false)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::A, true, egui::Modifiers::COMMAND)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::A, false, egui::Modifiers::COMMAND)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::Text("7".to_owned())]);
        assert!(matches!(&doc.insert_panel,Some(InsertPanel::Table{columns,..})if columns=="7"));
        for reverse in [false, true] {
            let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
            let ok = table_dialog_button(&tree, "OK").0;
            let cancel = table_dialog_button(&tree, "Cancel").0;
            let mut events = vec![dux1a_at(ok, egui::accesskit::Action::Click), dux1a_at(cancel, egui::accesskit::Action::Click)];
            if reverse {
                events.reverse();
            }
            let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, events);
            assert!(doc.insert_panel.is_none());
            assert_eq!(args(), [crate::document::table_args(5, 1)], "Cancel wins competing insert");
            doc.open_insert_table();
        }
        doc.close_insert_panel();
        assert_eq!(dux1b_trace_counts(&trace), before, "no raw input leak");
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
    }

    fn options_actual_node(
        tree: &egui::accesskit::TreeUpdate,
        name: &str,
        role: egui::accesskit::Role,
    ) -> (egui::accesskit::NodeId, egui::Rect, bool, bool) {
        tree.nodes
            .iter()
            .find_map(|(id, node)| {
                let bounds = node.bounds()?;
                (node.role() == role && node.label() == Some(name)).then_some((
                    *id,
                    egui::Rect::from_min_max(egui::pos2(bounds.x0 as f32, bounds.y0 as f32), egui::pos2(bounds.x1 as f32, bounds.y1 as f32)),
                    node.is_disabled(),
                    node.toggled() == Some(egui::accesskit::Toggled::True),
                ))
            })
            .unwrap_or_else(|| panic!("Options node missing {name} {role:?}"))
    }

    #[test]
    fn options_actual_adaptive_footer_and_category_geometry() {
        let dir = TestDir::new("options-adaptive");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("options.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        for lang in ["en", "vi"] {
            assert!(i18n::set_language(lang));
            for theme_name in ["white", "black"] {
                for scale in [1., 1.25] {
                    let ctx = dux1a_context();
                    theme::apply_preference(&ctx, Some(theme_name), false);
                    ctx.set_pixels_per_point(scale);
                    doc.cancel_options_dialog();
                    doc.open_options_dialog();
                    doc.options_page = OptionsPage::General;
                    let mut time = 0.;
                    for (width, height) in [(640., 480.), (900., 600.), (1100., 800.), (1366., 768.), (1920., 1032.)] {
                        let tree = dux1b_settled_tree(&ctx, doc, &menu, width, &mut time);
                        let (_, ok, disabled, _) = options_actual_node(&tree, i18n::t("OK"), egui::accesskit::Role::Button);
                        let (_, cancel, cancel_disabled, _) = options_actual_node(&tree, i18n::t("Cancel"), egui::accesskit::Role::Button);
                        assert!(!disabled && !cancel_disabled);
                        assert!((ok.width() - 74.).abs() <= 1. && (ok.height() - 24.).abs() <= 1., "{lang}/{theme_name}/{scale}/{width}: {ok:?}");
                        assert!((cancel.width() - 74.).abs() <= 1. && (cancel.height() - 24.).abs() <= 1.);
                        assert!(ok.right() < cancel.left() && ok.top() == cancel.top());
                        assert!(ok.left() > 0. && cancel.right() < width && cancel.bottom() < height, "footer clipped at {width}: {ok:?} {cancel:?}");
                        let (_, general, general_disabled, selected) =
                            options_actual_node(&tree, OptionsPage::General.label(), egui::accesskit::Role::Button);
                        let (_, _, addins_disabled, _) = options_actual_node(&tree, OptionsPage::AddIns.label(), egui::accesskit::Role::Button);
                        assert!(selected && !general_disabled && addins_disabled);
                        assert!((general.height() - 29.).abs() <= 1. && general.left() >= 0. && general.right() < width && general.top() > 0.);
                        assert!(general.bottom() < ok.top());
                        let mut previous = None;
                        for page in OptionsPage::ALL {
                            // Some labels (e.g. Save) also exist in the
                            // underlying editor. The category itself is a
                            // selected-role node in the modal rail column.
                            let (rect, disabled, active) = tree
                                .nodes
                                .iter()
                                .find_map(|(_, node)| {
                                    let b = node.bounds()?;
                                    let rect = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
                                    (node.role() == egui::accesskit::Role::Button
                                        && node.label() == Some(page.label())
                                        && node.toggled().is_some()
                                        && (rect.left() - general.left()).abs() < 1.)
                                        .then_some((rect, node.is_disabled(), node.toggled() == Some(egui::accesskit::Toggled::True)))
                                })
                                .unwrap_or_else(|| panic!("missing modal category {page:?}"));
                            assert_eq!(disabled, page.disabled_reason().is_some());
                            assert_eq!(active, page == OptionsPage::General);
                            assert!((rect.width() - general.width()).abs() < 1., "category {page:?} {rect:?} vs {general:?}");
                            if let Some(prev) = previous {
                                assert!(rect.top() >= prev, "overlapping category rows: {page:?} {rect:?}");
                            }
                            previous = Some(rect.bottom());
                        }
                    }
                }
            }
        }
        assert!(i18n::set_language("en"));
        doc.cancel_options_dialog();
        assert!(!doc.is_dirty() && fs::read(&source).unwrap_or_default() == source_bytes());
    }

    #[test]
    fn options_actual_pointer_keyboard_at_commit_cancel_and_modal_isolation() {
        let dir = TestDir::new("options-live-actions");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("options.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let before = status_input_trace(&trace);
        let mut time = 0.;
        doc.open_options_dialog();
        doc.options_page = OptionsPage::General;
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let display = options_actual_node(&tree, OptionsPage::Display.label(), egui::accesskit::Role::Button).1.center();
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![egui::Event::PointerMoved(display), status_input_button(display, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_button(display, false)]);
        assert_eq!(doc.options_page, OptionsPage::Display);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let ruler = options_actual_node(&tree, i18n::t("Show ruler by default"), egui::accesskit::Role::CheckBox).0;
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(ruler, egui::accesskit::Action::Click)]);
        assert!(doc.options_draft.as_ref().is_some_and(|d| d.ruler_default));
        assert!(!doc.prefs.lock().unwrap_or_else(|e| e.into_inner()).ruler_default);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let cancel = options_actual_node(&tree, i18n::t("Cancel"), egui::accesskit::Role::Button).0;
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![dux1a_at(cancel, egui::accesskit::Action::Focus)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)]);
        assert!(!doc.options_dialog && !doc.prefs.lock().unwrap_or_else(|e| e.into_inner()).ruler_default);
        // Re-open and exercise real staged setting + final AT OK rather than
        // setting a draft directly; clicking the no-scrim background must not edit.
        doc.open_options_dialog();
        doc.options_page = OptionsPage::Display;
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        let ruler = options_actual_node(&tree, i18n::t("Show ruler by default"), egui::accesskit::Role::CheckBox).0;
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![dux1a_at(ruler, egui::accesskit::Action::Click)]);
        let outside = egui::pos2(25., 250.);
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![egui::Event::PointerMoved(outside), status_input_button(outside, true)]);
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![status_input_button(outside, false)]);
        assert!(doc.options_dialog);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        let ok = options_actual_node(&tree, i18n::t("OK"), egui::accesskit::Role::Button).0;
        let _ = dux1b_frame(&ctx, doc, &menu, 1100., &mut time, vec![dux1a_at(ok, egui::accesskit::Action::Click)]);
        assert!(!doc.options_dialog && doc.ruler_open);
        assert!(doc.prefs.lock().unwrap_or_else(|e| e.into_inner()).ruler_default);
        assert!(state::load_preferences(&dir.path().join("state")).ruler_default);
        assert_eq!(status_input_trace(&trace), before);
        assert!(!doc.is_dirty() && fs::read(&source).unwrap_or_default() == source_bytes());
    }

    fn template_gallery_nodes(tree: &egui::accesskit::TreeUpdate) -> Vec<(egui::accesskit::NodeId, egui::Rect)> {
        LOCAL_TEMPLATES
            .iter()
            .map(|(_, label, _)| {
                tree.nodes
                    .iter()
                    .find_map(|(id, n)| {
                        let b = n.bounds()?;
                        (n.role() == egui::accesskit::Role::Button && n.label() == Some(i18n::t(label)))
                            .then_some((*id, egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32))))
                    })
                    .unwrap_or_else(|| panic!("actual card {label}"))
            })
            .collect()
    }

    #[test]
    fn template_gallery_actual_file_home_new_rows_labels_and_stable_ids() {
        let dir = TestDir::new("template-geometry");
        let mut ws = Workspace::new(None, Some(dir.config()));
        let source = dir.user_doc("gallery.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        for lang in ["en", "vi"] {
            assert!(i18n::set_language(lang));
            for (theme_name, scale) in [("white", 1.), ("black", 1.25)] {
                for page in [BackstagePage::Home, BackstagePage::New] {
                    let ctx = dux1a_context();
                    theme::apply_preference(&ctx, Some(theme_name), false);
                    ctx.set_pixels_per_point(scale);
                    doc.open_backstage(page);
                    let mut time = 0.;
                    let mut before = None;
                    for (width, columns) in [(1920., 8), (1100., 4), (640., 3)] {
                        for _ in 0..2 {
                            let _ = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![]);
                        }
                        let output = dux1b_frame(&ctx, doc, &menu, width, &mut time, vec![]);
                        let tree = output.platform_output.accesskit_update.as_ref().unwrap_or_else(|| panic!("actual AccessKit tree"));
                        let cards = template_gallery_nodes(tree);
                        let ids = cards.iter().map(|(id, _)| *id).collect::<Vec<_>>();
                        assert_eq!(ids.len(), 8);
                        if let Some(old) = &before {
                            assert_eq!(&ids, old, "template IDs survive row reflow");
                        }
                        before = Some(ids);
                        for (index, (id, rect)) in cards.iter().enumerate() {
                            let node = &tree.nodes.iter().find(|(n, _)| n == id).unwrap_or_else(|| panic!("node")).1;
                            assert!(!node.is_disabled() && node.supports_action(egui::accesskit::Action::Click));
                            assert_eq!(node.toggled() == Some(egui::accesskit::Toggled::True), index == 0);
                            assert_eq!(rect.size(), egui::vec2(theme::size::TEMPLATE_CARD_WIDTH, theme::size::TEMPLATE_CARD_HEIGHT));
                            assert!(rect.left() >= theme::size::BACKSTAGE_NAV && rect.right() <= width, "{lang}/{page:?}/{width}: {rect:?}");
                            let first = cards[(index / columns) * columns].1;
                            assert!((rect.top() - first.top()).abs() < 1., "row pitch {index}");
                            if index % columns != 0 {
                                assert!(cards[index - 1].1.right() <= rect.left());
                            }
                            if index >= columns && index % columns == 0 {
                                assert!(cards[index - columns].1.bottom() < rect.top());
                            }
                            let height = if width == 640. {
                                480.
                            } else if width == 1100. {
                                800.
                            } else {
                                1032.
                            };
                            if rect.top() >= 40. && rect.bottom() <= height {
                                let label_rect = egui::Rect::from_min_max(
                                    egui::pos2(rect.left() + 4., rect.top() + 111.),
                                    egui::pos2(rect.right() - 4., rect.bottom() - 4.),
                                );
                                let title = i18n::t(LOCAL_TEMPLATES[index].1);
                                let (paint, rows) = output
                                    .shapes
                                    .iter()
                                    .find_map(|shape| {
                                        if let egui::Shape::Text(text) = &shape.shape {
                                            let drawn = text.galley.rect.translate(text.pos.to_vec2());
                                            (text.galley.text() == title && drawn.intersects(*rect)).then_some((drawn, text.galley.rows.len()))
                                        } else {
                                            None
                                        }
                                    })
                                    .unwrap_or_else(|| panic!("actual painted card label {title}/{lang}/{page:?}/{width}"));
                                assert!(
                                    label_rect.expand(1.).contains_rect(paint) && rows <= 2,
                                    "painted label clipped or overlaps: {title} {paint:?}/{label_rect:?}"
                                );
                            }
                        }
                        if width == 1920. {
                            assert!(
                                (cards[0].1.center().x - 294.).abs() <= 2. && (cards[7].1.center().x - 1722.).abs() <= 2.,
                                "desktop centres: {:?}/{:?}",
                                cards[0].1,
                                cards[7].1
                            );
                            assert!(cards.windows(2).all(|pair| (pair[1].1.center().x - pair[0].1.center().x - 204.).abs() <= 1.));
                        }
                        if width == 1100. {
                            assert!(cards.iter().all(|(_, r)| r.top() >= 40. && r.bottom() <= 800.));
                        }
                        assert!(
                            cards.iter().enumerate().all(|(i, (_, r))| cards.iter().skip(i + 1).all(|(_, other)| !r.intersect(*other).is_positive()))
                        );
                    }
                }
            }
        }
        assert!(!doc.is_dirty());
        assert_eq!(fs::read(source).unwrap_or_default(), source_bytes());
    }

    fn template_gallery_action_frame(
        ctx: &egui::Context,
        doc: &mut DocumentWindow,
        menu: &WindowMenu,
        width: f32,
        time: &mut f64,
        events: Vec<egui::Event>,
    ) -> Option<DocAction> {
        *time += 0.045;
        let height = if width == 640. {
            480.
        } else if width == 1100. {
            800.
        } else {
            1032.
        };
        let mut action = None;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height))),
                time: Some(*time),
                events,
                ..Default::default()
            },
            |ui| action = show_document(doc, ui, menu),
        );
        out.textures_delta.clear();
        action
    }

    #[test]
    fn template_gallery_actual_focus_reflow_keyboard_pointer_at_and_seed_routes() {
        let dir = TestDir::new("template-actions");
        let (config, trace) = status_input_trace_config(&dir);
        let mut ws = Workspace::new(None, Some(config));
        let source = dir.user_doc("gallery.odt", source_bytes());
        let id = ws.open_path_from_root(&source).unwrap_or_else(|e| panic!("{e}"));
        let menu = ws.window_menu();
        let doc = ws.windows.get_mut(id).unwrap_or_else(|| panic!("document"));
        assert!(i18n::set_language("en"));
        let ctx = dux1a_context();
        let before = status_input_trace(&trace);
        let mut time = 0.;
        doc.open_backstage(BackstagePage::Home);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        let report = template_gallery_nodes(&tree)[7].0;
        let _ = template_gallery_action_frame(&ctx, doc, &menu, 1920., &mut time, vec![dux1a_at(report, egui::accesskit::Action::Focus)]);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1920., &mut time);
        assert_eq!(tree.focus, report);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 640., &mut time);
        let (current, rect) = template_gallery_nodes(&tree)[7];
        assert_eq!(current, report);
        assert_eq!(tree.focus, report, "focus stays on same local template after reflow");
        assert!(rect.top() >= 40. && rect.bottom() <= 480., "reflow reveals actual focused report {rect:?}");
        let press = template_gallery_action_frame(
            &ctx,
            doc,
            &menu,
            640.,
            &mut time,
            vec![status_input_key(egui::Key::Space, true, egui::Modifiers::NONE), egui::Event::Text(" ".to_owned())],
        );
        let release =
            template_gallery_action_frame(&ctx, doc, &menu, 640., &mut time, vec![status_input_key(egui::Key::Space, false, egui::Modifiers::NONE)]);
        assert!(press.is_some() ^ release.is_some());
        let report_action = press.or(release).unwrap_or_else(|| panic!("report"));
        assert!(matches!(&report_action, DocAction::NewTemplate("report")));
        doc.open_backstage(BackstagePage::New);
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        let calendar = template_gallery_nodes(&tree)[3].1.center();
        let press = template_gallery_action_frame(
            &ctx,
            doc,
            &menu,
            1100.,
            &mut time,
            vec![egui::Event::PointerMoved(calendar), status_input_button(calendar, true)],
        );
        let release = template_gallery_action_frame(&ctx, doc, &menu, 1100., &mut time, vec![status_input_button(calendar, false)]);
        assert!(press.is_some() ^ release.is_some());
        let calendar_action = press.or(release).unwrap_or_else(|| panic!("calendar"));
        assert!(matches!(&calendar_action, DocAction::NewTemplate("calendar")));
        let tree = dux1b_settled_tree(&ctx, doc, &menu, 1100., &mut time);
        let blank = template_gallery_nodes(&tree)[0].0;
        let blank_action = template_gallery_action_frame(&ctx, doc, &menu, 1100., &mut time, vec![dux1a_at(blank, egui::accesskit::Action::Click)])
            .unwrap_or_else(|| panic!("blank"));
        assert!(matches!(&blank_action, DocAction::NewBlank));
        assert_eq!(status_input_trace(&trace), before, "gallery origin does not enter original document");
        assert!(!doc.is_dirty());
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
        for action in [report_action, calendar_action, blank_action] {
            ws.apply_doc_action(&ctx, id, action);
        }
        assert_eq!(ws.windows.len(), 4, "actual actions create three distinct seeds");
        for new in ws.windows.ids().filter(|other| *other != id) {
            assert!(ws.windows.get(new).is_some_and(|d| d.untitled_seed.is_some()), "new seeds require Save As");
        }
        assert!(ws.root_dialog.is_none());
        assert_eq!(fs::read(&source).unwrap_or_default(), source_bytes());
    }

    #[test]
    fn template_gallery_actual_start_root_reflow_and_open_seed() {
        let dir = TestDir::new("template-start");
        let mut ws = Workspace::new(None, Some(dir.config()));
        assert!(i18n::set_language("vi"));
        let ctx = dux1a_context();
        theme::apply_preference(&ctx, Some("black"), false);
        let mut time = 0.;
        let frame = |ws: &mut Workspace, time: &mut f64, events| {
            *time += 0.045;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640., 480.))),
                    time: Some(*time),
                    events,
                    ..Default::default()
                },
                |ui| ws.show_root(ui),
            );
            out.textures_delta.clear();
            dux1a_tree(out)
        };
        for _ in 0..2 {
            let _ = frame(&mut ws, &mut time, vec![]);
        }
        let tree = frame(&mut ws, &mut time, vec![]);
        let cards = template_gallery_nodes(&tree);
        assert_eq!(cards.len(), 8);
        assert!(cards.iter().all(|(_, r)| r.left() >= theme::size::START_NAV && r.right() <= 640.));
        let report = cards[7].0;
        let _ = frame(&mut ws, &mut time, vec![dux1a_at(report, egui::accesskit::Action::Focus)]);
        for _ in 0..2 {
            let _ = frame(&mut ws, &mut time, vec![]);
        }
        let tree = frame(&mut ws, &mut time, vec![]);
        assert_eq!(tree.focus, report);
        let rect = template_gallery_nodes(&tree)[7].1;
        assert!(rect.top() >= 40. && rect.bottom() <= 480., "actual Start focus scroll {rect:?}");
        let _ = frame(&mut ws, &mut time, vec![dux1a_at(report, egui::accesskit::Action::Click)]);
        let id = ws.root_document.unwrap_or_else(|| panic!("actual Start template creates root document"));
        assert_eq!(ws.windows.len(), 1);
        let doc = ws.windows.get(id).unwrap_or_else(|| panic!("root document"));
        assert_eq!(doc.viewport_id, egui::ViewportId::ROOT);
        assert!(doc.untitled_seed.is_some());
        assert!(ws.root_dialog.is_none());
    }

    #[test]
    fn local_template_gallery_has_eight_originals_and_opens_seeds() {
        assert_eq!(LOCAL_TEMPLATES.len(), 8);
        for (index, (key, label, _)) in LOCAL_TEMPLATES.iter().enumerate() {
            assert!(LOCAL_TEMPLATES[index + 1..].iter().all(|(other, _, _)| other != key));
            assert!(!i18n::t(label).is_empty());
        }
        let dir = TestDir::new("templates");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let id = workspace.open_template(Some("calendar")).unwrap_or_else(|error| panic!("template: {error}"));
        assert_eq!(workspace.root_status.as_deref(), Some("New document: Calendar snapshot"));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        assert!(document.untitled_seed.is_some(), "local templates open as untitled seeds requiring Save As");
        let state = dir.path().join("state");
        assert!(pho_docs_engine::create_template_document(&state, 99, "not-a-template").is_err());
        assert_eq!(modified_label(&dir.user_doc("dated.odt", b"x")), "just now");
    }

    #[test]
    fn text_mode_menu_action_uses_enter_or_leave_label_without_duplicate_wording() {
        assert_eq!(text_mode_menu_label(false), "Enter text mode");
        assert_eq!(text_mode_menu_label(true), "Leave text mode");
        assert_ne!(text_mode_menu_label(false), i18n::t("Text mode"));
    }

    #[test]
    fn font_size_combo_text_preserves_points_and_never_calls_unknown_default() {
        assert_eq!(font_size_text(crate::document::FontSizeState::Points(10.5)), "10.5");
        assert_eq!(font_size_text(crate::document::FontSizeState::Points(12.0)), "12");
        assert_eq!(font_size_text(crate::document::FontSizeState::Default), i18n::t("Default"));
        assert_eq!(font_size_text(crate::document::FontSizeState::Mixed), "—");
        assert_eq!(font_size_text(crate::document::FontSizeState::Unavailable), "—");
        assert!(font_size_accessible(crate::document::FontSizeState::Unavailable).contains(i18n::t("Unavailable")));
    }

    #[test]
    fn font_group_rows_follow_registry_and_active_toggles_cover_bullets() {
        let group = crate::commands::ribbon_groups(RibbonTab::Home).find(|group| group.label == "Font").unwrap_or_else(|| panic!("Font group"));
        let (row1, row2) = font_group_rows(group.commands);
        let rendered: Vec<CommandId> = row1.iter().copied().chain(row2.iter().copied()).collect();
        let mut expected: Vec<CommandId> = group.commands.iter().copied().filter(|id| *id != CommandId::FontDialog).collect();
        let mut actual = rendered.clone();
        expected.sort_by_key(|id| format!("{id:?}"));
        actual.sort_by_key(|id| format!("{id:?}"));
        assert_eq!(actual, expected, "Font group must render each registry command exactly once, except the launcher");
        assert!(row1.contains(&CommandId::FontFamily) && row1.contains(&CommandId::FontSize));
        assert!(row1.contains(&CommandId::ChangeCase) && row1.contains(&CommandId::ClearFormatting));
        assert!(rendered.windows(2).any(|pair| pair == [CommandId::Highlight, CommandId::FontColor]));

        let dir = TestDir::new("active-toggle");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let path = dir.user_doc("active.odt", source_bytes());
        let id = workspace.open_path(&path).unwrap_or_else(|error| panic!("open: {error}"));
        let document = workspace.windows.get(id).unwrap_or_else(|| panic!("window"));
        assert!(!command_active(document, CommandId::Bullet));
        assert!(!command_active(document, CommandId::Numbering));
        let document = workspace.windows.get_mut(id).unwrap_or_else(|| panic!("window"));
        document.format.bullet = true;
        document.format.numbering = true;
        assert!(!command_active(document, CommandId::Bullet), "Bullet is add-only in pinned LOK, not a toggle");
        assert!(!command_active(document, CommandId::Numbering), "Numbering is add-only in pinned LOK, not a toggle");
        assert_eq!(icons::for_command_active(CommandId::Bullet, true), UiIcon::Bullet);
        assert_eq!(icons::for_command_active(CommandId::Numbering, true), UiIcon::Numbering);
    }

    #[test]
    fn start_open_uses_root_viewport_without_extra_window() {
        let dir = TestDir::new("single-window-start");
        let mut workspace = Workspace::new(None, Some(dir.config()));
        let ctx = egui::Context::default();
        let id = workspace.open_template_from_root(None).unwrap_or_else(|error| panic!("blank: {error}"));
        assert_eq!(workspace.root_document, Some(id));
        assert_eq!(workspace.windows.len(), 1, "Start Blank must not open an extra window");
        let document = workspace.windows.get(id).unwrap_or_else(|| panic!("root document"));
        assert_eq!(document.viewport_id, egui::ViewportId::ROOT);
        assert!(document.untitled_seed.is_some());
        workspace.close_window(&ctx, id);
        assert_eq!(workspace.root_document, None);
        assert_eq!(workspace.windows.len(), 0, "closing root document returns to Start");

        let path = dir.user_doc("root-open.odt", source_bytes());
        let id = workspace.open_path_from_root(&path).unwrap_or_else(|error| panic!("open root: {error}"));
        assert_eq!(workspace.root_document, Some(id));
        assert_eq!(workspace.windows.len(), 1);
        assert_eq!(workspace.windows.get(id).unwrap_or_else(|| panic!("document")).viewport_id, egui::ViewportId::ROOT);

        // Startup with a CLI/initial path hosts the first document in the root viewport too.
        let mut startup = Workspace::new_with_paths(vec![path.clone()], Some(dir.config()));
        startup.startup();
        assert_eq!(startup.root_document.map(|id| startup.windows.get(id).map(|doc| doc.viewport_id)), Some(Some(egui::ViewportId::ROOT)));
        assert_eq!(startup.windows.len(), 1);
    }
}
