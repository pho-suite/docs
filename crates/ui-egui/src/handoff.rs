//! Local single-instance handoff startup (Unix domain socket; no network/shell).

use std::path::PathBuf;

#[cfg(target_os = "linux")]
use pho_docs_engine::{HandoffError, send_handoff};

/// Handoff handle: real engine server on Linux, inert placeholder elsewhere.
#[cfg(target_os = "linux")]
pub type HandoffServer = pho_docs_engine::HandoffServer;
#[cfg(not(target_os = "linux"))]
#[derive(Debug)]
pub struct HandoffServer;

#[cfg(target_os = "linux")]
use crate::shell::{absolute_path, state_root};

/// What startup should do: exit after handing paths to a running UI, or run with an optional
/// server that receives later handoffs.
pub struct PreparedHandoff {
    pub handed_off: bool,
    pub paths: Vec<PathBuf>,
    pub server: Option<HandoffServer>,
}

#[cfg(target_os = "linux")]
fn normalized_state_root() -> Option<PathBuf> {
    let root = state_root().ok()?;
    if root.is_absolute() { Some(root) } else { std::env::current_dir().ok().map(|cwd| cwd.join(root)) }
}

/// Binds a handoff server for the first UI process, or sends `paths` to an already-running one.
pub fn prepare_handoff(paths: Vec<PathBuf>) -> Result<PreparedHandoff, String> {
    #[cfg(not(target_os = "linux"))]
    {
        let _ = paths;
        return Ok(PreparedHandoff { handed_off: false, paths: Vec::new(), server: None });
    }
    #[cfg(target_os = "linux")]
    {
        let Some(state) = normalized_state_root() else {
            return Ok(PreparedHandoff { handed_off: false, paths, server: None });
        };
        match HandoffServer::bind(&state) {
            Ok(server) => {
                let clean = paths.into_iter().filter_map(|path| absolute_path(&path).ok()).collect();
                Ok(PreparedHandoff { handed_off: false, paths: clean, server: Some(server) })
            }
            Err(HandoffError::AlreadyRunning) => {
                if paths.is_empty() {
                    return Ok(PreparedHandoff { handed_off: true, paths: Vec::new(), server: None });
                }
                let clean: Vec<PathBuf> =
                    paths.into_iter().map(|path| absolute_path(&path).map_err(|error| error.to_string())).collect::<Result<_, _>>()?;
                match send_handoff(&state, &clean) {
                    Ok(()) => Ok(PreparedHandoff { handed_off: true, paths: Vec::new(), server: None }),
                    Err(HandoffError::NoServer) => match HandoffServer::bind(&state) {
                        Ok(server) => Ok(PreparedHandoff { handed_off: false, paths: clean, server: Some(server) }),
                        Err(HandoffError::AlreadyRunning) => match send_handoff(&state, &clean) {
                            Ok(()) => Ok(PreparedHandoff { handed_off: true, paths: Vec::new(), server: None }),
                            Err(error) => Err(error.to_string()),
                        },
                        Err(error) => Err(error.to_string()),
                    },
                    Err(error) => Err(error.to_string()),
                }
            }
            Err(error) => Err(error.to_string()),
        }
    }
}
