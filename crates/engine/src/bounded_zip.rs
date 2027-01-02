//! Format-neutral bounded ZIP validator for newly exported ODT/DOCX packages.
//! Shared envelope/member checks include local/central header consistency.
//! No extraction. The complete archive is read-only, never published here.
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};

use zip::read::{ArchiveOffset, Config};
use zip::{CompressionMethod, ZipArchive};

use crate::validation_error::ValidationError;
use ValidationError::{Invalid, Limit};

pub(crate) const MAX_ENTRIES: usize = 4096;
const MAX_DIRECTORY: u64 = 4 * 1024 * 1024;

pub(crate) fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}
fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([bytes[offset], bytes[offset + 1], bytes[offset + 2], bytes[offset + 3]])
}

/// Restrict preallocation before the ZIP library parses the package. Keep
/// the exact existing ordinary single-disk non-ZIP64 envelope checks.
pub(crate) fn preflight(bytes: &[u8]) -> Result<(usize, u64), ValidationError> {
    if !bytes.starts_with(b"PK\x03\x04") || bytes.len() < 22 {
        return Err(Invalid("missing ZIP envelope"));
    }
    let min = bytes.len().saturating_sub(22 + usize::from(u16::MAX));
    let mut eocd = None;
    for pos in (min..=bytes.len() - 22).rev() {
        if bytes[pos..].starts_with(b"PK\x05\x06") && pos + 22 + usize::from(u16_at(bytes, pos + 20)) == bytes.len() && eocd.replace(pos).is_some() {
            return Err(Invalid("ambiguous ZIP end record"));
        }
    }
    let pos = eocd.ok_or(Invalid("missing ZIP end record"))?;
    let disk = u16_at(bytes, pos + 4);
    let directory_disk = u16_at(bytes, pos + 6);
    let disk_count = u16_at(bytes, pos + 8);
    let count = u16_at(bytes, pos + 10);
    let directory_size = u64::from(u32_at(bytes, pos + 12));
    let directory_start = u64::from(u32_at(bytes, pos + 16));
    if disk != 0
        || directory_disk != 0
        || disk_count != count
        || count == u16::MAX
        || directory_size == u64::from(u32::MAX)
        || directory_start == u64::from(u32::MAX)
    {
        return Err(Invalid("split or ZIP64 package is unsupported"));
    }
    if count == 0 || usize::from(count) > MAX_ENTRIES || directory_size > MAX_DIRECTORY {
        return Err(Limit("ZIP metadata limit"));
    }
    if directory_size < u64::from(count) * 46 || directory_start.checked_add(directory_size) != Some(pos as u64) {
        return Err(Invalid("inconsistent ZIP central directory"));
    }
    Ok((usize::from(count), directory_start))
}

pub(crate) fn canonical_name(name: &str, directory: bool) -> bool {
    let path = if directory { name.strip_suffix('/').unwrap_or(name) } else { name };
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains(':')
        && !path.chars().any(char::is_control)
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Entry metadata available before streaming; the ODT adapter can
/// enforce its first stored mimetype/header/extra-field rules here without
/// conflating them with DOCX parsing or changing recovery quotas.
#[derive(Debug)]
pub(crate) struct MemberInfo {
    pub(crate) index: usize,
    pub(crate) name: String,
    pub(crate) directory: bool,
    pub(crate) compression: CompressionMethod,
    pub(crate) header_start: u64,
    pub(crate) data_start: Option<u64>,
    pub(crate) declared: u64,
    pub(crate) has_extra_data: bool,
}

pub(crate) struct BoundedZip<'a> {
    archive: ZipArchive<Cursor<&'a [u8]>>,
    pub(crate) files: BTreeSet<String>,
    pub(crate) members: Vec<MemberInfo>,
    collected: BTreeMap<String, Vec<u8>>,
    max_document: u64,
}

/// Stream to EOF, checking actual length and ZIP library's CRC. Only
/// explicitly requested entries are retained; other payloads are discarded.
fn stream_member(reader: &mut impl Read, declared: u64, max_document: u64, collect_limit: Option<u64>) -> Result<Vec<u8>, ValidationError> {
    if collect_limit.is_some_and(|cap| declared > cap) {
        return Err(Limit("ZIP collected entry limit"));
    }
    let mut collected = Vec::new();
    let mut actual = 0_u64;
    let mut buffer = [0_u8; 8192];
    loop {
        let n = reader.read(&mut buffer).map_err(|_| Invalid("ZIP member decompression or CRC failed"))?;
        if n == 0 {
            break; // Required for actual decompression integrity/CRC.
        }
        actual = actual.checked_add(n as u64).ok_or(Limit("expanded entry overflow"))?;
        if actual > declared || actual > max_document || collect_limit.is_some_and(|cap| actual > cap) {
            return Err(Limit("expanded entry limit"));
        }
        if collect_limit.is_some() {
            collected.extend_from_slice(&buffer[..n]);
        }
    }
    if actual != declared {
        return Err(Invalid("ZIP member length mismatch"));
    }
    Ok(collected)
}

impl<'a> BoundedZip<'a> {
    pub(crate) fn scan(
        bytes: &'a [u8],
        compressed_cap: u64,
        max_document: u64,
        collect_limits: &BTreeMap<&str, u64>,
        check_member: impl FnMut(&MemberInfo) -> Result<(), ValidationError>,
    ) -> Result<Self, ValidationError> {
        Self::scan_with_collected_check(bytes, compressed_cap, max_document, collect_limits, check_member, |_, _| Ok(()))
    }

    /// An optional format-specific check immediately after an entry's
    /// bounded decompression/CRC/length verification, before later entries.
    /// Only entries with requested collection caps have their payload here.
    pub(crate) fn scan_with_collected_check(
        bytes: &'a [u8],
        compressed_cap: u64,
        max_document: u64,
        collect_limits: &BTreeMap<&str, u64>,
        mut check_member: impl FnMut(&MemberInfo) -> Result<(), ValidationError>,
        mut check_collected: impl FnMut(&MemberInfo, &[u8]) -> Result<(), ValidationError>,
    ) -> Result<Self, ValidationError> {
        if bytes.len() as u64 > compressed_cap.min(max_document) {
            return Err(Limit("compressed package limit"));
        }
        let (count, directory_start) = preflight(bytes)?;
        let mut archive = ZipArchive::with_config(Config { archive_offset: ArchiveOffset::Known(0) }, Cursor::new(bytes))
            .map_err(|_| Invalid("unreadable ZIP package"))?;
        if archive.len() != count
            || archive.offset() != 0
            || archive.central_directory_start() != directory_start
            || archive.has_duplicate_names()
            || archive.has_overlapping_entries().map_err(|_| Invalid("invalid ZIP entry range"))?
        {
            return Err(Invalid("inconsistent or overlapping ZIP entries"));
        }
        // Exact validated P0.1b header check, including orphan local headers.
        archive.validate_header_consistency().map_err(|_| Invalid("inconsistent ZIP local and central headers"))?;
        let mut files = BTreeSet::new();
        let mut names = BTreeSet::new();
        let mut members = Vec::new();
        let mut collected = BTreeMap::new();
        let mut total = 0_u64;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|_| Invalid("unreadable or encrypted ZIP entry"))?;
            let name = entry.name().map_err(|_| Invalid("invalid ZIP entry name"))?.into_owned();
            let directory = entry.is_dir();
            let mode_kind = entry.unix_mode().unwrap_or(0) & 0o170000;
            if !canonical_name(&name, directory)
                || !names.insert(name.clone())
                || entry.is_symlink()
                || entry.encrypted()
                || (mode_kind != 0 && mode_kind != if directory { 0o040000 } else { 0o100000 })
                || !matches!(entry.compression(), CompressionMethod::Stored | CompressionMethod::Deflated)
            {
                return Err(Invalid("unsupported ZIP entry"));
            }
            if !directory {
                files.insert(name.clone());
            }
            let declared = entry.size();
            let info = MemberInfo {
                index,
                name,
                directory,
                compression: entry.compression(),
                header_start: entry.header_start(),
                data_start: entry.data_start(),
                declared,
                has_extra_data: entry.extra_data().is_some(),
            };
            check_member(&info)?;
            if directory && declared != 0 {
                return Err(Invalid("nonempty ZIP directory entry"));
            }
            total = total.checked_add(declared).ok_or(Limit("expanded package overflow"))?;
            if total > max_document {
                return Err(Limit("expanded package limit"));
            }
            // The caller supplies exact per-member caps (e.g. ODT
            // MIME, content, manifest and recovery per_draft limits).
            let cap = collect_limits.get(info.name.as_str()).copied();
            let data = stream_member(&mut entry, declared, max_document, cap)?;
            if cap.is_some() {
                check_collected(&info, &data)?;
            }
            if cap.is_some() && !directory {
                collected.insert(info.name.clone(), data);
            }
            members.push(info);
        }
        Ok(Self { archive, files, members, collected, max_document })
    }

    pub(crate) fn collected(&self, name: &str) -> Option<&[u8]> {
        self.collected.get(name).map(Vec::as_slice)
    }

    /// The immutable in-memory archive was already fully verified. A second
    /// bounded member read is useful for DOCX's relationship-selected main
    /// part, without collecting unrelated content or extracting paths.
    pub(crate) fn read_member(&mut self, name: &str, cap: u64) -> Result<Vec<u8>, ValidationError> {
        let info = self.members.iter().find(|entry| !entry.directory && entry.name == name).ok_or(Invalid("missing ZIP part"))?;
        let limit = cap.min(self.max_document);
        let mut entry = self.archive.by_index(info.index).map_err(|_| Invalid("unreadable ZIP part"))?;
        stream_member(&mut entry, info.declared, self.max_document, Some(limit))
    }
}
