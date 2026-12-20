#![forbid(unsafe_code)]

use std::sync::{Arc, Mutex};

use egui::Ui;
use pho_window::Prefix;
use pho_window::policy::{self, Backend, Decision, TitleBarPref};
use pho_window::restore::Store;

mod i18n;
mod shell;
mod theme;

/// Technical application id used by the window and the craft-ui runtime.
pub const APP_ID: &str = "pho-docs";

/// The craft-window prefix for the per-app title bar override (`PHO_DOCS_TITLEBAR`).
pub fn decide_frame() -> Decision {
    policy::decide_for(Prefix::new("PHO_DOCS"), Backend::from_env(), TitleBarPref::Integrated)
}

/// Applies the A7 frame policy to the root viewport builder.
pub fn viewport(decision: &Decision) -> egui::ViewportBuilder {
    let builder = egui::ViewportBuilder::default()
        .with_app_id(APP_ID)
        .with_title("PHO Docs")
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([900.0, 600.0]);
    policy::apply(builder, &decision.frame)
}

fn install_runtime(ctx: &egui::Context, decision: Decision) {
    // P1 placement store is deliberately in-memory: the hardened no-follow/bounded Store is an
    // upstream craft-libs R3 prerequisite, so no window.json is read or written in this scaffold.
    let placement = Arc::new(Mutex::new(Store::in_memory()));
    let spec = pho_ui::runtime::InstallSpec::new(pho_host::target::ShellInfo::default(), Arc::new(pho_window::system::SystemWindows))
        .app_id(APP_ID)
        .frame(decision)
        .placement(placement);
    if let Err(error) = pho_ui::install(ctx, spec) {
        eprintln!("craft-ui runtime was not installed: {error}");
    }
}

/// The PHO Docs desktop shell.
pub struct PhoDocsApp {
    shell: shell::Shell,
}

impl PhoDocsApp {
    /// Creates the shell and installs theme, runtime and the system language.
    pub fn new(cc: &eframe::CreationContext<'_>, decision: Decision) -> Self {
        install_runtime(&cc.egui_ctx, decision);
        i18n::use_system_language();
        theme::install(&cc.egui_ctx);
        Self { shell: shell::Shell::new() }
    }
}

impl eframe::App for PhoDocsApp {
    fn raw_input_hook(&mut self, ctx: &egui::Context, _raw_input: &mut egui::RawInput) {
        pho_ui::shell::embed::before_input(ctx, |_output| {
            let mode = if ctx.global_style().visuals.dark_mode { pho_theme::Mode::Dark } else { pho_theme::Mode::Light };
            pho_ui::runtime::frame::FrameInput::new(theme::root_env(mode))
        });
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        pho_ui::shell::embed::before_ui(ui.ctx(), frame);
        self.shell.show(ui);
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
