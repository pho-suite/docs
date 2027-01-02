#![forbid(unsafe_code)]
//! PHO Docs document engine (P2 slice 3a): safe open/save/publish, session lifecycle,
//! recovery drafts and bridge relay. UI multi-window integration is the next slice.

mod bounded_zip;
mod commands;
mod docx_package_validation;
#[cfg(test)]
mod docx_package_validation_tests;
mod docx_xml_validation;
mod fs_safe;
#[cfg(target_os = "linux")]
mod handoff;
mod hash;
mod odt_validation;
mod pdf_validation;
mod recovery;
mod rtf_validation;
mod session;
mod validation_error;

pub use commands::{Command, CommandResult};
pub use fs_safe::{Baseline, FileIdentity, baseline_for_path, open_nofollow, verify_baseline};
#[cfg(target_os = "linux")]
pub use handoff::{HandoffError, HandoffEvent, HandoffServer, send_handoff, socket_path};
pub use recovery::{CrashBreaker, RecoveryError, RecoveryLimits, RecoveryStore};
pub use session::{
    BridgeReply, DocumentInfo, EngineConfig, EngineError, NativeViewMode, Overwrite, OwnedPrintPreview, OwnedUntitledSeed, Session, TileData,
    create_blank_document, create_owned_blank_document, create_owned_template_document, create_template_document, resolve_state_root,
};
