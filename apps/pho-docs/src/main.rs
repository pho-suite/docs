#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;

fn main() -> eframe::Result {
    let initial_paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let decision = pho_docs_ui_egui::decide_frame();
    let options = eframe::NativeOptions { viewport: pho_docs_ui_egui::viewport(&decision), ..Default::default() };
    eframe::run_native("PHO Docs", options, Box::new(move |cc| Ok(Box::new(pho_docs_ui_egui::PhoDocsApp::new(cc, decision, initial_paths)))))
}
