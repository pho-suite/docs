#![forbid(unsafe_code)]
//! PHO Docs document engine (P2 slice 3a): safe open/save/publish, session lifecycle,
//! recovery drafts and bridge relay. UI multi-window integration is the next slice.

mod commands;
mod fs_safe;
#[cfg(target_os = "linux")]
mod handoff;
mod hash;
mod recovery;
mod session;
mod worker;

pub use commands::{Command, CommandResult};
pub use fs_safe::{Baseline, FileIdentity, baseline_for_path, open_nofollow, verify_baseline};
#[cfg(target_os = "linux")]
pub use handoff::{HandoffError, HandoffEvent, HandoffServer, send_handoff, socket_path};
pub use recovery::{CrashBreaker, RecoveryError, RecoveryLimits, RecoveryStore};
pub use session::{
    BridgeReply, DocumentInfo, EngineConfig, EngineError, Overwrite, Session, TileData, create_blank_document, create_template_document,
    resolve_state_root,
};

pub use worker::{PaintRequest, Pending, PendingPaint, SessionWorker, WorkerError};
