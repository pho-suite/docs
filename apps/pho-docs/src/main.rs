#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;

fn main() {
    let initial_paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let prepared = match pho_docs_ui_egui::prepare_handoff(initial_paths) {
        Ok(prepared) => prepared,
        Err(error) => {
            eprintln!("PHO Docs handoff failed: {error}");
            std::process::exit(2);
        }
    };
    if prepared.handed_off {
        return;
    }
    let decision = pho_docs_ui_egui::decide_frame();
    let options = eframe::NativeOptions { viewport: pho_docs_ui_egui::viewport(&decision), ..Default::default() };
    let paths = prepared.paths;
    let server = prepared.server;
    if let Err(error) =
        eframe::run_native("PHO Docs", options, Box::new(move |cc| Ok(Box::new(pho_docs_ui_egui::PhoDocsApp::new(cc, decision, paths, server)))))
    {
        eprintln!("PHO Docs failed to start: {error}");
        std::process::exit(1);
    }
}
