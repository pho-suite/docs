//! File-oriented command catalog for the engine slice.

use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Save,
    SaveAs(PathBuf),
    ExportPdf(PathBuf),
    Autosave,
    DiscardDraft,
    Close,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandResult {
    Saved(PathBuf),
    Exported(PathBuf),
    DraftSaved(bool),
    DraftDiscarded,
    Closed,
}
