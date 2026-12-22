#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use egui::Ui;
use pho_window::Prefix;
use pho_window::policy::{self, Backend, Decision, TitleBarPref};
use pho_window::restore::Store;

mod commands;
mod document;
mod handoff;
mod i18n;
mod icons;
mod office;
mod shell;
mod state;
mod theme;
mod versions;

/// Technical application id used by the window and the craft-ui runtime.
pub const APP_ID: &str = "pho-docs";

pub use handoff::{HandoffServer, PreparedHandoff, prepare_handoff};

/// The craft-window prefix for the per-app title bar override (`PHO_DOCS_TITLEBAR`).
pub fn decide_frame() -> Decision {
    // Keep OS decorations in P1: the shell does not yet draw craft-ui caption buttons/drag regions,
    // so an integrated frame would leave the window unmovable/unclosable. PHO_DOCS_TITLEBAR can
    // explicitly force `app`/`system`; drawing captions is follow-up P1/P3 work.
    policy::decide_for(Prefix::new("PHO_DOCS"), Backend::from_env(), TitleBarPref::System)
}

/// Optional fixed reference-capture window size (`PHO_DOCS_WINDOW_SIZE=1920x1032`).
pub(crate) fn window_size(default: [f32; 2]) -> [f32; 2] {
    std::env::var("PHO_DOCS_WINDOW_SIZE")
        .ok()
        .and_then(|value| {
            let (width, height) = value.split_once('x')?;
            let width: f32 = width.parse().ok()?;
            let height: f32 = height.parse().ok()?;
            (width.is_finite() && height.is_finite() && width >= 640.0 && height >= 480.0 && width <= 7680.0 && height <= 4320.0)
                .then_some([width, height])
        })
        .unwrap_or(default)
}

/// Applies the A7 frame policy to the root viewport builder.
pub fn viewport(decision: &Decision) -> egui::ViewportBuilder {
    let builder = egui::ViewportBuilder::default()
        .with_app_id(APP_ID)
        .with_title("PHO Docs")
        .with_inner_size(window_size([1280.0, 820.0]))
        .with_min_inner_size([900.0, 600.0]);
    policy::apply(builder, &decision.frame)
}

fn install_runtime(ctx: &egui::Context, decision: Decision, language: &str) {
    // P1 placement store is deliberately in-memory: the hardened no-follow/bounded Store is an
    // upstream craft-libs R3 prerequisite, so no window.json is read or written in this scaffold.
    let placement = Arc::new(Mutex::new(Store::in_memory()));
    let shell_info = pho_host::target::ShellInfo::default().backend(pho_host::target::Backend::from_env());
    let spec = pho_ui::runtime::InstallSpec::new(shell_info, Arc::new(pho_window::system::SystemWindows))
        .app_id(APP_ID)
        .frame(decision)
        .placement(placement);
    let fonts = pho_ui::fonts::UiFonts::new(&pho_ui::fonts::I18nScripts).ui_language(language);
    if let Err(error) = pho_ui::shell::embed::install(ctx, spec, &fonts) {
        eprintln!("craft-ui runtime was not installed: {error}");
    }
}

pub(crate) fn install_ui_fonts(ctx: &egui::Context, language: &str) {
    let fonts = pho_ui::fonts::UiFonts::new(&pho_ui::fonts::I18nScripts).ui_language(language);
    let _ = fonts.install(ctx);
}

/// The PHO Docs desktop shell.
pub struct PhoDocsApp {
    workspace: shell::Workspace,
}

impl PhoDocsApp {
    /// Creates the shell and installs theme, runtime and the system language.
    pub fn new(cc: &eframe::CreationContext<'_>, decision: Decision, initial_paths: Vec<PathBuf>, handoff: Option<HandoffServer>) -> Self {
        let saved = shell::state_root().ok().map(|root| state::load_preferences(&root)).unwrap_or_default();
        match saved.language.as_deref() {
            Some(language) => {
                if !i18n::set_language(language) {
                    i18n::use_system_language();
                }
            }
            None => i18n::use_system_language(),
        }
        install_runtime(&cc.egui_ctx, decision, i18n::language());
        icons::install();
        theme::install(&cc.egui_ctx);
        theme::apply_preference(&cc.egui_ctx, saved.theme.as_deref(), saved.never_change_page_color);
        let mut workspace = shell::Workspace::new_with_paths(initial_paths, None);
        workspace.attach_handoff(handoff);
        Self { workspace }
    }
}

impl eframe::App for PhoDocsApp {
    fn raw_input_hook(&mut self, ctx: &egui::Context, _raw_input: &mut egui::RawInput) {
        pho_ui::shell::embed::before_input(ctx, |_output| {
            let mode = if ctx.global_style().visuals.dark_mode { pho_theme::Mode::Dark } else { pho_theme::Mode::Light };
            pho_ui::runtime::frame::FrameInput::new(theme::root_env(theme::active_theme(ctx), mode))
        });
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let workspace = &mut self.workspace;
        pho_ui::shell::embed::logic(ctx, || workspace.root_close_decision());
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        pho_ui::shell::embed::before_ui(ui.ctx(), frame);
        self.workspace.show(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_store_stays_in_memory() {
        let mut store = Store::in_memory();
        assert!(store.path().is_none());
        assert!(matches!(store.save(), Ok(false)));
    }

    #[test]
    fn app_id_is_stable() {
        assert_eq!(APP_ID, "pho-docs");
    }
}
