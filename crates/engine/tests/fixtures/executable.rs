//! Linux test-only executable fixture creation.
//!
//! Avoid opening a writable executable inode in the parallel Rust test process.
//! A sibling fork can inherit that descriptor before exec and make the actual
//! bridge launch fail with ETXTBSY even after the original writer is closed.

use std::fs::{self, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::process::Command;

pub fn copy_executable(source: &Path, target: &Path) -> io::Result<()> {
    let status = Command::new("/bin/cp").args(["-T", "--"]).arg(source).arg(target).status()?;
    if !status.success() {
        return Err(io::Error::other(format!("copy executable fixture: {status}")));
    }
    fs::set_permissions(target, Permissions::from_mode(0o700))
}

pub fn write_executable(target: &Path, content: impl AsRef<[u8]>) -> io::Result<()> {
    // The containing test directory is private and this staging name is never
    // executable. Only the awaited cp child opens the bridge for writing,
    // including when replacing the original fixture before Session::open.
    let input = target.with_extension("fixture-input");
    let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&input)?;
    let written = file.set_permissions(Permissions::from_mode(0o600)).and_then(|()| file.write_all(content.as_ref()));
    drop(file);
    let result = written.and_then(|()| copy_executable(&input, target));
    let cleanup = fs::remove_file(&input);
    result.and(cleanup)
}
