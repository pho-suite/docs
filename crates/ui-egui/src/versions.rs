//! Local, app-owned document version snapshots under `<state>/pho-docs/versions/`.
//! Snapshots are immutable regular files (0600 on Unix) created only on an explicit user save or
//! explicit request; restore always writes a new sibling copy and never overwrites a user file.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const MAX_SNAPSHOTS_PER_DOC: usize = 10;
pub(crate) const MAX_SNAPSHOTS_TOTAL: usize = 50;
pub(crate) const MAX_SNAPSHOT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_FILE_NAME_BYTES: usize = 255;

static LAST_NANOS: Mutex<u64> = Mutex::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SnapshotInfo {
    pub(crate) file_name: String,
    pub(crate) bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SnapshotOutcome {
    Created { info: SnapshotInfo, cleanup_warning: Option<String> },
    SkippedLarge { bytes: u64 },
}

fn private_dir(path: &Path, create: bool, label: &str) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_dir() && !meta.file_type().is_symlink() => Ok(true),
        Ok(_) => Err(io::Error::new(io::ErrorKind::InvalidInput, format!("{label} is not a real directory"))),
        Err(error) if error.kind() == io::ErrorKind::NotFound && !create => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir(path)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
            }
            Ok(true)
        }
        Err(error) => Err(error),
    }
}

fn versions_dir(state_root: &Path, create: bool) -> io::Result<Option<PathBuf>> {
    if !private_dir(state_root, create, "state root")? {
        return Ok(None);
    }
    let base = state_root.join("pho-docs");
    if !private_dir(&base, create, "state base")? {
        return Ok(None);
    }
    let dir = base.join("versions");
    if !private_dir(&dir, create, "versions directory")? {
        return Ok(None);
    }
    if create {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(Some(dir))
}

fn path_bytes(path: &Path) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().to_vec()
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect()
    }
    #[cfg(not(any(unix, windows)))]
    {
        path.to_string_lossy().into_owned().into_bytes()
    }
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn document_key(document_path: &Path) -> String {
    format!("doc-{:016x}", fnv1a64(&path_bytes(document_path)))
}

fn doc_dir(state_root: &Path, document_path: &Path, create: bool) -> io::Result<Option<PathBuf>> {
    let Some(root) = versions_dir(state_root, create)? else { return Ok(None) };
    let dir = root.join(document_key(document_path));
    if !private_dir(&dir, create, "document versions directory")? {
        return Ok(None);
    }
    if create {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(Some(dir))
}

fn has_control_chars(text: &OsStr) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        text.as_bytes().iter().any(|byte| matches!(byte, b'\n' | b'\r' | 0))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        text.encode_wide().any(|unit| matches!(unit, 0 | 0x0a | 0x0d))
    }
    #[cfg(not(any(unix, windows)))]
    {
        text.to_string_lossy().chars().any(|ch| matches!(ch, '\n' | '\r' | '\0'))
    }
}

fn valid_document_path(path: &Path) -> bool {
    if !path.is_absolute() || path.as_os_str().is_empty() || path_bytes(path).len() > 4096 {
        return false;
    }
    if has_control_chars(path.as_os_str()) {
        return false;
    }
    !path.components().any(|component| matches!(component, Component::CurDir | Component::ParentDir))
}

fn snapshot_extension(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "odt" => Some("odt"),
        "docx" => Some("docx"),
        "rtf" => Some("rtf"),
        "txt" => Some("txt"),
        _ => None,
    }
}

fn valid_snapshot_name(name: &str) -> bool {
    if !name.starts_with("snapshot-") || name.len() > 128 || name.contains("..") || name.contains(['/', '\\', '\n', '\r', '\0']) {
        return false;
    }
    if !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_')) {
        return false;
    }
    snapshot_extension(Path::new(name)).is_some()
}

fn next_nanos() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_nanos().min(u128::from(u64::MAX)) as u64);
    let mut last = LAST_NANOS.lock().unwrap_or_else(|poison| poison.into_inner());
    let next = now.max(last.saturating_add(1));
    *last = next;
    next
}

fn open_regular_stable(path: &Path, limit: u64) -> io::Result<(File, u64)> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "snapshot file is not a regular file"));
    }
    if meta.len() > limit {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "snapshot file exceeds the size cap"));
    }
    let file = File::open(path)?;
    let opened = file.metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if opened.dev() != meta.dev() || opened.ino() != meta.ino() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "snapshot file changed while opening"));
        }
    }
    if !opened.is_file() || opened.len() > limit {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "snapshot file changed while opening"));
    }
    Ok((file, opened.len()))
}

fn copy_bounded(source: &mut File, destination: &mut File, limit: u64) -> io::Result<u64> {
    let mut limited = source.take(limit.saturating_add(1));
    let mut buffer = [0_u8; 64 * 1024];
    let mut total = 0_u64;
    loop {
        let read = limited.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read as u64);
        if total > limit {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "snapshot copy exceeds the size cap"));
        }
        destination.write_all(&buffer[..read])?;
    }
    destination.sync_all()?;
    Ok(total)
}

type SnapshotEntry = (PathBuf, String, SystemTime);

fn snapshot_files_in(dir: &Path) -> io::Result<Vec<SnapshotEntry>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if !valid_snapshot_name(&name) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(entry.path()) else { continue };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let modified = meta.modified().unwrap_or(UNIX_EPOCH);
        files.push((entry.path(), name, modified));
    }
    Ok(files)
}

fn sort_oldest_first(entries: &mut [SnapshotEntry]) {
    entries.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.1.cmp(&b.1)).then_with(|| a.0.cmp(&b.0)));
}

fn collect_snapshot_files(root: &Path) -> Vec<SnapshotEntry> {
    let Ok(entries) = fs::read_dir(root) else { return Vec::new() };
    let mut files = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let Ok(meta) = fs::symlink_metadata(entry.path()) else { continue };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        if let Ok(children) = snapshot_files_in(&entry.path()) {
            files.extend(children);
        }
    }
    files
}

fn prune_snapshots(root: &Path, current_dir: &Path, keep: &Path) -> io::Result<()> {
    let mut per_doc = snapshot_files_in(current_dir)?;
    sort_oldest_first(&mut per_doc);
    while per_doc.len() > MAX_SNAPSHOTS_PER_DOC {
        let Some(index) = per_doc.iter().position(|(path, _, _)| path != keep) else { break };
        let (oldest, _, _) = per_doc.remove(index);
        fs::remove_file(oldest)?;
    }
    let mut all = collect_snapshot_files(root);
    sort_oldest_first(&mut all);
    while all.len() > MAX_SNAPSHOTS_TOTAL {
        let Some(index) = all.iter().position(|(path, _, _)| path != keep) else { break };
        let (oldest, _, _) = all.remove(index);
        fs::remove_file(oldest)?;
    }
    Ok(())
}

fn canonical_copy_parent(state_root: &Path, parent: &Path) -> Result<PathBuf, String> {
    let canonical_root = fs::canonicalize(state_root).map_err(|error| format!("state root cannot be resolved: {error}"))?;
    let canonical_parent = fs::canonicalize(parent).map_err(|error| format!("document directory cannot be resolved: {error}"))?;
    if !canonical_parent.is_dir() {
        return Err("document directory is not a directory".into());
    }
    let protected_base = canonical_root.join("pho-docs");
    let protected_new = canonical_root.join("pho-docs-new");
    if canonical_parent.starts_with(&protected_base) || canonical_parent.starts_with(&protected_new) {
        return Err("restored copy destination is inside the app state directory".into());
    }
    Ok(canonical_parent)
}

pub(crate) fn create_snapshot(state_root: &Path, document_path: &Path) -> Result<SnapshotOutcome, String> {
    if !valid_document_path(document_path) {
        return Err("snapshot document path is not a valid absolute path".into());
    }
    let Some(extension) = snapshot_extension(document_path) else {
        return Err("snapshot format is not one of ODT, DOCX, RTF or TXT".into());
    };
    let initial_meta = fs::symlink_metadata(document_path).map_err(|error| error.to_string())?;
    if initial_meta.file_type().is_symlink() || !initial_meta.is_file() {
        return Err("snapshot source is not a regular file".into());
    }
    if initial_meta.len() > MAX_SNAPSHOT_BYTES {
        return Ok(SnapshotOutcome::SkippedLarge { bytes: initial_meta.len() });
    }
    let (mut source, source_len) = open_regular_stable(document_path, MAX_SNAPSHOT_BYTES).map_err(|error| error.to_string())?;
    let dir =
        doc_dir(state_root, document_path, true).map_err(|error| error.to_string())?.ok_or_else(|| "versions directory unavailable".to_owned())?;
    let name = format!("snapshot-{:020}.{extension}", next_nanos());
    let final_path = dir.join(&name);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut destination = options.open(&final_path).map_err(|error| error.to_string())?;
    let copy_result = copy_bounded(&mut source, &mut destination, MAX_SNAPSHOT_BYTES);
    drop(destination);
    let copied = match copy_result {
        Ok(copied) if copied == source_len => copied,
        Ok(_) => {
            let _ = fs::remove_file(&final_path);
            return Err("snapshot source changed while copying".into());
        }
        Err(error) => {
            let _ = fs::remove_file(&final_path);
            return Err(error.to_string());
        }
    };
    let Some(root) = versions_dir(state_root, false).map_err(|error| error.to_string())? else {
        let _ = fs::remove_file(&final_path);
        return Err("versions directory unavailable".into());
    };
    let cleanup_warning = match prune_snapshots(&root, &dir, &final_path) {
        Ok(()) => None,
        Err(error) => Some(format!("snapshot cleanup failed: {error}")),
    };
    let kept = fs::symlink_metadata(&final_path).is_ok_and(|meta| meta.is_file() && !meta.file_type().is_symlink());
    if !kept {
        return Err("snapshot file disappeared during cleanup".into());
    }
    Ok(SnapshotOutcome::Created { info: SnapshotInfo { file_name: name, bytes: copied }, cleanup_warning })
}

pub(crate) fn list_snapshots(state_root: &Path, document_path: &Path) -> Vec<SnapshotInfo> {
    if !valid_document_path(document_path) {
        return Vec::new();
    }
    let Ok(Some(dir)) = doc_dir(state_root, document_path, false) else { return Vec::new() };
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut snapshots: Vec<(SystemTime, SnapshotInfo)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !valid_snapshot_name(&name) {
                return None;
            }
            let meta = fs::symlink_metadata(entry.path()).ok()?;
            if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_SNAPSHOT_BYTES {
                return None;
            }
            Some((meta.modified().unwrap_or(UNIX_EPOCH), SnapshotInfo { file_name: name, bytes: meta.len() }))
        })
        .collect();
    snapshots.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.file_name.cmp(&a.1.file_name)));
    snapshots.into_iter().map(|(_, info)| info).collect()
}

pub(crate) fn restore_copy(state_root: &Path, document_path: &Path, snapshot_file: &str) -> Result<PathBuf, String> {
    if !valid_document_path(document_path) || !valid_snapshot_name(snapshot_file) {
        return Err("invalid snapshot or document path".into());
    }
    let Some(dir) = doc_dir(state_root, document_path, false).map_err(|error| error.to_string())? else {
        return Err("no snapshot directory exists for this document".into());
    };
    let source_path = dir.join(snapshot_file);
    let (mut source, _) = open_regular_stable(&source_path, MAX_SNAPSHOT_BYTES).map_err(|error| error.to_string())?;
    let parent = document_path.parent().ok_or_else(|| "document path has no parent directory".to_owned())?;
    let destination_parent = canonical_copy_parent(state_root, parent)?;
    let raw_stem = document_path.file_stem().and_then(|stem| stem.to_str()).filter(|stem| !stem.is_empty()).unwrap_or("document");
    let extension = snapshot_extension(Path::new(snapshot_file)).ok_or_else(|| "invalid snapshot extension".to_owned())?;
    let nanos = next_nanos();
    for attempt in 0..1000_u32 {
        let suffix = if attempt == 0 { format!("-restored-{nanos}") } else { format!("-restored-{nanos}-{attempt}") };
        let budget = MAX_FILE_NAME_BYTES.saturating_sub(1 + extension.len() + suffix.len());
        let mut end = raw_stem.len().min(budget);
        while end > 0 && !raw_stem.is_char_boundary(end) {
            end -= 1;
        }
        let name = format!("{}{suffix}.{extension}", &raw_stem[..end]);
        let destination = destination_parent.join(name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&destination) {
            Ok(mut output) => {
                let result = copy_bounded(&mut source, &mut output, MAX_SNAPSHOT_BYTES);
                drop(output);
                if result.is_err() {
                    let _ = fs::remove_file(&destination);
                }
                return result.map(|_| destination).map_err(|error| error.to_string());
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("could not allocate a new restored-copy path".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_nanos());
        let dir = std::env::temp_dir().join(format!("pho-docs-versions-{name}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap_or_else(|error| panic!("{error}"));
        dir
    }

    fn created(outcome: SnapshotOutcome) -> SnapshotInfo {
        match outcome {
            SnapshotOutcome::Created { info, cleanup_warning } => {
                assert!(cleanup_warning.is_none(), "unexpected cleanup warning: {cleanup_warning:?}");
                info
            }
            SnapshotOutcome::SkippedLarge { bytes } => panic!("snapshot skipped as large ({bytes} bytes)"),
        }
    }

    #[test]
    fn document_key_is_stable_fnv_vector_and_extension_is_case_insensitive() {
        assert_eq!(document_key(Path::new("/docs/Report.ODT")), "doc-1e9cd634e18efa07");
        assert_eq!(snapshot_extension(Path::new("Report.ODT")), Some("odt"));
        assert_eq!(snapshot_extension(Path::new("Report.Docx")), Some("docx"));
        assert_eq!(snapshot_extension(Path::new("Report.TXT")), Some("txt"));
        assert_eq!(snapshot_extension(Path::new("Report.bin")), None);
    }

    #[test]
    fn snapshot_roundtrip_permissions_cap_prune_and_restore_copy_no_overwrite() {
        let root = temp_dir("state");
        let docs = temp_dir("docs");
        let doc = docs.join("report.odt");
        fs::write(&doc, b"original-v1").unwrap_or_else(|error| panic!("{error}"));
        let first = created(create_snapshot(&root, &doc).unwrap_or_else(|error| panic!("snapshot: {error}")));
        assert_eq!(first.bytes, 11);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(root.join("pho-docs/versions")).unwrap_or_else(|e| panic!("{e}")).permissions().mode() & 0o777, 0o700);
            let dir = doc_dir(&root, &doc, false).unwrap_or_else(|e| panic!("{e}")).unwrap_or_else(|| panic!("dir"));
            assert_eq!(fs::metadata(&dir).unwrap_or_else(|e| panic!("{e}")).permissions().mode() & 0o777, 0o700);
            assert_eq!(fs::metadata(dir.join(&first.file_name)).unwrap_or_else(|e| panic!("{e}")).permissions().mode() & 0o777, 0o600);
        }
        let listed = list_snapshots(&root, &doc);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].file_name, first.file_name);

        // Cap per document and keep unrelated files untouched.
        let doc_dir_path = doc_dir(&root, &doc, false).unwrap_or_else(|e| panic!("{e}")).unwrap_or_else(|| panic!("dir"));
        let unrelated = doc_dir_path.join("notes.txt");
        fs::write(&unrelated, b"keep").unwrap_or_else(|error| panic!("{error}"));
        let mut newest = first.clone();
        for _ in 0..(MAX_SNAPSHOTS_PER_DOC + 3) {
            newest = created(create_snapshot(&root, &doc).unwrap_or_else(|error| panic!("snapshot cap: {error}")));
        }
        let capped = list_snapshots(&root, &doc);
        assert_eq!(capped.len(), MAX_SNAPSHOTS_PER_DOC);
        assert!(capped.iter().any(|item| item.file_name == newest.file_name), "newest snapshot must survive pruning");
        assert!(unrelated.exists());

        // Restore writes a new sibling copy and never modifies or overwrites the original,
        // including when the user file changed after the snapshot (SourceChanged scenario).
        fs::write(&doc, b"external-change").unwrap_or_else(|error| panic!("{error}"));
        let restored = restore_copy(&root, &doc, &newest.file_name).unwrap_or_else(|error| panic!("restore: {error}"));
        assert_ne!(restored, doc);
        assert_eq!(restored.parent(), doc.parent());
        assert_eq!(fs::read(&restored).unwrap_or_default(), b"original-v1");
        assert_eq!(fs::read(&doc).unwrap_or_default(), b"external-change");
        let restored_again = restore_copy(&root, &doc, &newest.file_name).unwrap_or_else(|error| panic!("restore 2: {error}"));
        assert_ne!(restored_again, restored);
        assert!(restored.exists() && restored_again.exists());
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(docs);
    }

    #[test]
    fn snapshot_rejects_symlinks_traversal_and_total_cap_prunes_app_owned_only() {
        let root = temp_dir("state2");
        let docs = temp_dir("docs2");
        let doc = docs.join("doc.odt");
        fs::write(&doc, b"content").unwrap_or_else(|error| panic!("{error}"));
        let first = created(create_snapshot(&root, &doc).unwrap_or_else(|error| panic!("{error}")));
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let target = docs.join("outside.odt");
            fs::write(&target, b"outside").unwrap_or_else(|error| panic!("{error}"));
            let link_doc = docs.join("link.odt");
            symlink(&target, &link_doc).unwrap_or_else(|error| panic!("{error}"));
            assert!(create_snapshot(&root, &link_doc).is_err(), "symlink source must be rejected");
            let dir = doc_dir(&root, &doc, false).unwrap_or_else(|e| panic!("{e}")).unwrap_or_else(|| panic!("dir"));
            symlink(&target, dir.join("snapshot-00000000000000000000.odt")).unwrap_or_else(|error| panic!("{error}"));
            assert!(!list_snapshots(&root, &doc).iter().any(|item| item.file_name.contains("00000000000000000000")));
            assert!(restore_copy(&root, &doc, "../snapshot.odt").is_err());
            assert!(restore_copy(&root, &doc, "snapshot-00000000000000000000.odt").is_err());
        }
        assert_ne!(first.file_name, "");
        // Total cap prunes oldest app-owned snapshots across documents, leaving the newest total.
        for index in 0..6 {
            let other = docs.join(format!("doc-{index}.odt"));
            fs::write(&other, b"x").unwrap_or_else(|error| panic!("{error}"));
            for _ in 0..MAX_SNAPSHOTS_PER_DOC {
                let _ = created(create_snapshot(&root, &other).unwrap_or_else(|error| panic!("{error}")));
            }
        }
        let versions = root.join("pho-docs/versions");
        let total = collect_snapshot_files(&versions).len();
        assert!(total <= MAX_SNAPSHOTS_TOTAL, "total snapshots {total}");
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(docs);
    }

    #[test]
    fn mixed_case_empty_non_utf8_long_names_and_large_skip_are_handled() {
        let root = temp_dir("state3");
        let docs = temp_dir("docs3");
        let mixed = docs.join("Report.ODT");
        fs::write(&mixed, b"mixed").unwrap_or_else(|error| panic!("{error}"));
        let mixed_info = created(create_snapshot(&root, &mixed).unwrap_or_else(|error| panic!("mixed: {error}")));
        assert!(mixed_info.file_name.ends_with(".odt"));
        assert_eq!(list_snapshots(&root, &mixed).len(), 1);

        let empty = docs.join("empty.txt");
        fs::write(&empty, b"").unwrap_or_else(|error| panic!("{error}"));
        let empty_info = created(create_snapshot(&root, &empty).unwrap_or_else(|error| panic!("empty: {error}")));
        assert_eq!(empty_info.bytes, 0);
        let restored_empty = restore_copy(&root, &empty, &empty_info.file_name).unwrap_or_else(|error| panic!("restore empty: {error}"));
        assert_eq!(fs::read(&restored_empty).unwrap_or_default(), b"");

        let long_doc = docs.join(format!("{}.odt", "a".repeat(240)));
        fs::write(&long_doc, b"long").unwrap_or_else(|error| panic!("{error}"));
        let long_info = created(create_snapshot(&root, &long_doc).unwrap_or_else(|error| panic!("long: {error}")));
        let restored_long = restore_copy(&root, &long_doc, &long_info.file_name).unwrap_or_else(|error| panic!("restore long: {error}"));
        let restored_name = restored_long.file_name().and_then(|name| name.to_str()).unwrap_or("").to_owned();
        assert!(!restored_name.is_empty() && restored_name.len() <= MAX_FILE_NAME_BYTES, "name length {}", restored_name.len());
        assert!(restored_long.exists());

        let large = docs.join("large.odt");
        File::create(&large).and_then(|file| file.set_len(MAX_SNAPSHOT_BYTES + 1)).unwrap_or_else(|error| panic!("{error}"));
        let skipped = create_snapshot(&root, &large).unwrap_or_else(|error| panic!("large: {error}"));
        assert_eq!(skipped, SnapshotOutcome::SkippedLarge { bytes: MAX_SNAPSHOT_BYTES + 1 });
        assert!(list_snapshots(&root, &large).is_empty());

        #[cfg(unix)]
        {
            use std::ffi::OsString;
            use std::os::unix::ffi::OsStringExt;
            let mut raw = b"caf\xff.odt".to_vec();
            let non_utf8 = docs.join(OsString::from_vec(std::mem::take(&mut raw)));
            fs::write(&non_utf8, b"bytes").unwrap_or_else(|error| panic!("{error}"));
            let info = created(create_snapshot(&root, &non_utf8).unwrap_or_else(|error| panic!("non-utf8: {error}")));
            let listed = list_snapshots(&root, &non_utf8);
            assert_eq!(listed.len(), 1);
            let restored = restore_copy(&root, &non_utf8, &info.file_name).unwrap_or_else(|error| panic!("restore non-utf8: {error}"));
            assert!(restored.exists());
        }
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(docs);
    }

    #[test]
    fn prune_orders_by_mtime_keeps_new_and_reports_errors() {
        let root = temp_dir("state4");
        let docs = temp_dir("docs4");
        let doc = docs.join("doc.odt");
        fs::write(&doc, b"v").unwrap_or_else(|error| panic!("{error}"));
        let dir = doc_dir(&root, &doc, true).unwrap_or_else(|e| panic!("{e}")).unwrap_or_else(|| panic!("dir"));
        for index in 0..(MAX_SNAPSHOTS_PER_DOC + 1) {
            fs::write(dir.join(format!("snapshot-{:020}.odt", index + 1)), b"old").unwrap_or_else(|error| panic!("{error}"));
        }
        let newest = dir.join("snapshot-00000000000000000000.odt");
        fs::write(&newest, b"new").unwrap_or_else(|error| panic!("{error}"));
        let versions = root.join("pho-docs/versions");
        prune_snapshots(&versions, &dir, &newest).unwrap_or_else(|error| panic!("prune: {error}"));
        assert!(newest.exists(), "just-created snapshot is never pruned even with an older timestamp");
        assert_eq!(snapshot_files_in(&dir).unwrap_or_default().len(), MAX_SNAPSHOTS_PER_DOC);
        let missing = root.join("does-not-exist");
        assert!(prune_snapshots(&versions, &missing, &newest).is_err());
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(docs);
    }

    #[test]
    fn restore_copy_rejects_protected_state_parents_even_through_symlinks() {
        let root = temp_dir("state5");
        let docs = temp_dir("docs5");
        let protected = root.join("pho-docs");
        fs::create_dir_all(&protected).unwrap_or_else(|error| panic!("{error}"));
        assert!(canonical_copy_parent(&root, &docs).is_ok());
        let rel = PathBuf::from(".");
        let canonical_rel = canonical_copy_parent(&root, &rel).unwrap_or_else(|error| panic!("relative parent: {error}"));
        assert!(canonical_rel.is_absolute());
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let link = docs.join("state-link");
            symlink(&protected, &link).unwrap_or_else(|error| panic!("{error}"));
            assert!(canonical_copy_parent(&root, &link).is_err(), "symlinked parent into state must be rejected");
        }
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(docs);
    }
}
