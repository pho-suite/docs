//! Local, app-owned document version snapshots under `<state>/pho-docs/versions/`.
//! Snapshots are immutable regular files (0600 on Unix) created only on an explicit user save or
//! explicit request; restore always writes a new sibling copy and never overwrites a user file.

use std::collections::hash_map::DefaultHasher;
use std::fs::{self, File, OpenOptions};
use std::hash::{Hash, Hasher};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const MAX_SNAPSHOTS_PER_DOC: usize = 10;
pub(crate) const MAX_SNAPSHOTS_TOTAL: usize = 50;
pub(crate) const MAX_SNAPSHOT_BYTES: u64 = 64 * 1024 * 1024;

static LAST_NANOS: Mutex<u64> = Mutex::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SnapshotInfo {
    pub(crate) file_name: String,
    pub(crate) bytes: u64,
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

fn document_key(document_path: &Path) -> String {
    let mut hasher = DefaultHasher::new();
    document_path.to_string_lossy().hash(&mut hasher);
    format!("doc-{:016x}", hasher.finish())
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

fn valid_document_path(path: &Path) -> bool {
    let Some(text) = path.to_str() else { return false };
    if !path.is_absolute() || text.is_empty() || text.contains(['\n', '\r', '\0']) {
        return false;
    }
    !path.components().any(|component| matches!(component, Component::CurDir | Component::ParentDir))
}

fn snapshot_extension(path: &Path) -> Option<&'static str> {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("odt") => Some("odt"),
        Some("docx") => Some("docx"),
        Some("rtf") => Some("rtf"),
        Some("txt") => Some("txt"),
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
        return Err(io::Error::new(io::ErrorKind::InvalidData, "snapshot source is not a regular file"));
    }
    if meta.len() == 0 || meta.len() > limit {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "snapshot source size is invalid or exceeds the cap"));
    }
    let file = File::open(path)?;
    let opened = file.metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if opened.dev() != meta.dev() || opened.ino() != meta.ino() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "snapshot source changed while opening"));
        }
    }
    if !opened.is_file() || opened.len() == 0 || opened.len() > limit {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "snapshot source changed while opening"));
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

fn collect_snapshot_files(root: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(root) else { return Vec::new() };
    let mut files = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("doc-") {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(entry.path()) else { continue };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        let Ok(children) = fs::read_dir(entry.path()) else { continue };
        for child in children.filter_map(Result::ok) {
            let file_name = child.file_name().to_string_lossy().into_owned();
            if !valid_snapshot_name(&file_name) {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(child.path()) else { continue };
            if meta.file_type().is_symlink() || !meta.is_file() {
                continue;
            }
            files.push((file_name, child.path()));
        }
    }
    files
}

fn prune_snapshots(root: &Path, current_dir: &Path) -> io::Result<()> {
    let mut per_doc: Vec<PathBuf> = fs::read_dir(current_dir)?
        .filter_map(Result::ok)
        .filter(|entry| valid_snapshot_name(&entry.file_name().to_string_lossy()))
        .filter_map(|entry| {
            let meta = fs::symlink_metadata(entry.path()).ok()?;
            (!meta.file_type().is_symlink() && meta.is_file()).then(|| entry.path())
        })
        .collect();
    per_doc.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    while per_doc.len() > MAX_SNAPSHOTS_PER_DOC {
        let oldest = per_doc.remove(0);
        fs::remove_file(oldest)?;
    }
    let mut all = collect_snapshot_files(root);
    all.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    while all.len() > MAX_SNAPSHOTS_TOTAL {
        let (_, oldest) = all.remove(0);
        fs::remove_file(oldest)?;
    }
    Ok(())
}

pub(crate) fn create_snapshot(state_root: &Path, document_path: &Path) -> Result<SnapshotInfo, String> {
    if !valid_document_path(document_path) {
        return Err("snapshot document path is not a valid absolute path".into());
    }
    let Some(extension) = snapshot_extension(document_path) else {
        return Err("snapshot format is not one of ODT, DOCX, RTF or TXT".into());
    };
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
        return Err("versions directory unavailable".into());
    };
    if let Err(error) = prune_snapshots(&root, &dir) {
        return Err(format!("snapshot created but cleanup failed: {error}"));
    }
    Ok(SnapshotInfo { file_name: name, bytes: copied })
}

pub(crate) fn list_snapshots(state_root: &Path, document_path: &Path) -> Vec<SnapshotInfo> {
    if !valid_document_path(document_path) {
        return Vec::new();
    }
    let Ok(Some(dir)) = doc_dir(state_root, document_path, false) else { return Vec::new() };
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut snapshots: Vec<SnapshotInfo> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !valid_snapshot_name(&name) {
                return None;
            }
            let meta = fs::symlink_metadata(entry.path()).ok()?;
            if meta.file_type().is_symlink() || !meta.is_file() || meta.len() == 0 || meta.len() > MAX_SNAPSHOT_BYTES {
                return None;
            }
            Some(SnapshotInfo { file_name: name, bytes: meta.len() })
        })
        .collect();
    snapshots.sort_by(|a, b| b.file_name.cmp(&a.file_name));
    snapshots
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
    let stem = document_path.file_stem().and_then(|stem| stem.to_str()).filter(|stem| !stem.is_empty()).unwrap_or("document");
    let extension = snapshot_extension(Path::new(snapshot_file)).ok_or_else(|| "invalid snapshot extension".to_owned())?;
    let protected_base = state_root.join("pho-docs");
    let protected_new = state_root.join("pho-docs-new");
    let nanos = next_nanos();
    for attempt in 0..1000_u32 {
        let name =
            if attempt == 0 { format!("{stem}-restored-{nanos}.{extension}") } else { format!("{stem}-restored-{nanos}-{attempt}.{extension}") };
        let destination = parent.join(name);
        if destination.starts_with(&protected_base) || destination.starts_with(&protected_new) {
            return Err("restored copy destination is inside the app state directory".into());
        }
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

    #[test]
    fn snapshot_roundtrip_permissions_cap_prune_and_restore_copy_no_overwrite() {
        let root = temp_dir("state");
        let docs = temp_dir("docs");
        let doc = docs.join("report.odt");
        fs::write(&doc, b"original-v1").unwrap_or_else(|error| panic!("{error}"));
        let first = create_snapshot(&root, &doc).unwrap_or_else(|error| panic!("snapshot: {error}"));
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
        for _ in 0..(MAX_SNAPSHOTS_PER_DOC + 3) {
            create_snapshot(&root, &doc).unwrap_or_else(|error| panic!("snapshot cap: {error}"));
        }
        assert_eq!(list_snapshots(&root, &doc).len(), MAX_SNAPSHOTS_PER_DOC);
        assert!(unrelated.exists());

        // Restore writes a new sibling copy and never modifies or overwrites the original,
        // including when the user file changed after the snapshot (SourceChanged scenario).
        let newest = list_snapshots(&root, &doc).remove(0);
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
        let first = create_snapshot(&root, &doc).unwrap_or_else(|error| panic!("{error}"));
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
                create_snapshot(&root, &other).unwrap_or_else(|error| panic!("{error}"));
            }
        }
        let versions = root.join("pho-docs/versions");
        let total = collect_snapshot_files(&versions).len();
        assert!(total <= MAX_SNAPSHOTS_TOTAL, "total snapshots {total}");
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(docs);
    }
}
