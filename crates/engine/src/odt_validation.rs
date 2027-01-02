//! Bounded read-only package validation for newly exported ODT packages.
//! This is not general ODF import, extraction, or a guarantee of editing fidelity.
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};

use roxmltree::{Document, ParsingOptions};
use zip::read::{ArchiveOffset, Config};
use zip::{CompressionMethod, ZipArchive};

use crate::session::EngineError;

const MIME: &[u8] = b"application/vnd.oasis.opendocument.text";
const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";
const MANIFEST: &str = "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0";
const MAX_ENTRIES: usize = 4096;
const MAX_DIRECTORY: u64 = 4 * 1024 * 1024;
const MAX_MANIFEST: u64 = 4 * 1024 * 1024;
const MAX_CONTENT: u64 = 64 * 1024 * 1024;

fn invalid(reason: &'static str) -> EngineError {
    EngineError::InvalidRecoveryPackage(reason)
}
fn limit(reason: &'static str) -> EngineError {
    EngineError::RecoveryValidationLimit(reason)
}

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}
fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([bytes[offset], bytes[offset + 1], bytes[offset + 2], bytes[offset + 3]])
}

/// Restrict preallocation before handing the actual archive parsing to zip. Native ODT
/// recovery exports use an ordinary single-disk non-ZIP64 archive.
fn preflight(bytes: &[u8]) -> Result<(usize, u64), EngineError> {
    if !bytes.starts_with(b"PK\x03\x04") || bytes.len() < 22 {
        return Err(invalid("missing ZIP envelope"));
    }
    let min = bytes.len().saturating_sub(22 + usize::from(u16::MAX));
    let mut eocd = None;
    for pos in (min..=bytes.len() - 22).rev() {
        if bytes[pos..].starts_with(b"PK\x05\x06") && pos + 22 + usize::from(u16_at(bytes, pos + 20)) == bytes.len() && eocd.replace(pos).is_some() {
            return Err(invalid("ambiguous ZIP end record"));
        }
    }
    let pos = eocd.ok_or_else(|| invalid("missing ZIP end record"))?;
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
        return Err(invalid("split or ZIP64 package is unsupported"));
    }
    if count == 0 || usize::from(count) > MAX_ENTRIES || directory_size > MAX_DIRECTORY {
        return Err(limit("ZIP metadata limit"));
    }
    if directory_size < u64::from(count) * 46 || directory_start.checked_add(directory_size) != Some(pos as u64) {
        return Err(invalid("inconsistent ZIP central directory"));
    }
    Ok((usize::from(count), directory_start))
}

fn canonical_name(name: &str, directory: bool) -> bool {
    let path = if directory { name.strip_suffix('/').unwrap_or(name) } else { name };
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains(':')
        && !path.chars().any(char::is_control)
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

fn parse_xml(bytes: &[u8], nodes_limit: u32) -> Result<Document<'_>, EngineError> {
    let text = std::str::from_utf8(bytes).map_err(|_| invalid("ODT XML is not UTF-8"))?;
    let options = ParsingOptions { allow_dtd: false, nodes_limit, entity_resolver: None };
    Document::parse_with_options(text, options).map_err(|error| match error {
        roxmltree::Error::NodesLimitReached => limit("XML node limit"),
        _ => invalid("malformed ODT XML or forbidden DTD"),
    })
}

fn check_content(bytes: &[u8]) -> Result<(), EngineError> {
    let doc = parse_xml(bytes, 1_000_000)?;
    let root = doc.root_element();
    if !root.has_tag_name((OFFICE, "document-content")) {
        return Err(invalid("unexpected ODT content root"));
    }
    let mut bodies = root.children().filter(|n| n.has_tag_name((OFFICE, "body")));
    let body = bodies.next().ok_or_else(|| invalid("missing ODT body"))?;
    if bodies.next().is_some()
        || body.children().filter(|n| n.is_element()).count() != 1
        || !body.children().any(|n| n.has_tag_name((OFFICE, "text")))
    {
        return Err(invalid("unexpected ODT body type"));
    }
    Ok(())
}

fn check_manifest(bytes: &[u8], files: &BTreeSet<String>) -> Result<(), EngineError> {
    let doc = parse_xml(bytes, 100_000)?;
    let root = doc.root_element();
    if !root.has_tag_name((MANIFEST, "manifest")) || root.descendants().any(|n| n.has_tag_name((MANIFEST, "encryption-data"))) {
        return Err(invalid("invalid or encrypted ODT manifest"));
    }
    let mut entries = BTreeMap::new();
    for entry in root.children().filter(|n| n.has_tag_name((MANIFEST, "file-entry"))) {
        let path = entry.attribute((MANIFEST, "full-path")).ok_or_else(|| invalid("manifest entry has no path"))?;
        if path != "/" && !canonical_name(path, path.ends_with('/')) {
            return Err(invalid("invalid manifest path"));
        }
        if entries.insert(path, entry.attribute((MANIFEST, "media-type"))).is_some() {
            return Err(invalid("duplicate manifest entry"));
        }
    }
    if entries.get("/").copied().flatten().map(str::as_bytes) != Some(MIME) {
        return Err(invalid("manifest media type mismatch"));
    }
    // Logical directory entries need not have physical ZIP directory records. META-INF files
    // and mimetype are exempt from ordinary manifest coverage by the ODF package specification.
    for path in files {
        if path != "mimetype" && !path.starts_with("META-INF/") && !entries.contains_key(path.as_str()) {
            return Err(invalid("missing file manifest entry"));
        }
    }
    Ok(())
}

pub(crate) fn validate(bytes: &[u8], per_draft: u64, max_document: u64) -> Result<(), EngineError> {
    if bytes.len() as u64 > per_draft.min(max_document) {
        return Err(limit("compressed package limit"));
    }
    let (count, directory_start) = preflight(bytes)?;
    let mut zip = ZipArchive::with_config(Config { archive_offset: ArchiveOffset::Known(0) }, Cursor::new(bytes))
        .map_err(|_| invalid("unreadable ZIP package"))?;
    if zip.len() != count
        || zip.offset() != 0
        || zip.central_directory_start() != directory_start
        || zip.has_duplicate_names()
        || zip.has_overlapping_entries().map_err(|_| invalid("invalid ZIP entry range"))?
    {
        return Err(invalid("inconsistent or overlapping ZIP entries"));
    }
    zip.validate_header_consistency().map_err(|_| invalid("inconsistent ZIP local and central headers"))?;
    let mut files = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut total = 0_u64;
    let mut content = None;
    let mut manifest = None;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|_| invalid("unreadable or encrypted ZIP entry"))?;
        let name = entry.name().map_err(|_| invalid("invalid ZIP entry name"))?.into_owned();
        let directory = entry.is_dir();
        let mode_kind = entry.unix_mode().unwrap_or(0) & 0o170000;
        if !canonical_name(&name, directory)
            || !names.insert(name.clone())
            || entry.is_symlink()
            || entry.encrypted()
            || (mode_kind != 0 && mode_kind != if directory { 0o040000 } else { 0o100000 })
            || !matches!(entry.compression(), CompressionMethod::Stored | CompressionMethod::Deflated)
        {
            return Err(invalid("unsupported ZIP entry"));
        }
        if !directory {
            files.insert(name.clone());
        }
        let declared = entry.size();
        if index == 0
            && (name != "mimetype"
                || directory
                || entry.compression() != CompressionMethod::Stored
                || entry.header_start() != 0
                || entry.data_start() != Some(38)
                || declared != MIME.len() as u64
                || entry.extra_data().is_some())
        {
            return Err(invalid("ODT mimetype is not the first stored entry"));
        }
        if directory && declared != 0 {
            return Err(invalid("nonempty ZIP directory entry"));
        }
        total = total.checked_add(declared).ok_or_else(|| limit("expanded package overflow"))?;
        if total > max_document {
            return Err(limit("expanded package limit"));
        }
        let collect_limit = match name.as_str() {
            "mimetype" => Some(MIME.len() as u64),
            "content.xml" => Some(MAX_CONTENT.min(per_draft).min(max_document)),
            "META-INF/manifest.xml" => Some(MAX_MANIFEST.min(per_draft).min(max_document)),
            _ => None,
        };
        if collect_limit.is_some_and(|cap| declared > cap) {
            return Err(limit("ODT XML limit"));
        }
        let mut collected = Vec::new();
        let mut actual = 0_u64;
        let mut buffer = [0_u8; 8192];
        loop {
            let n = entry.read(&mut buffer).map_err(|_| invalid("ZIP member decompression or CRC failed"))?;
            if n == 0 {
                break;
            } // EOF check is necessary for ZIP CRC verification.
            actual = actual.checked_add(n as u64).ok_or_else(|| limit("expanded entry overflow"))?;
            if actual > declared || actual > max_document || collect_limit.is_some_and(|cap| actual > cap) {
                return Err(limit("expanded entry limit"));
            }
            if collect_limit.is_some() {
                collected.extend_from_slice(&buffer[..n]);
            }
        }
        if actual != declared {
            return Err(invalid("ZIP member length mismatch"));
        }
        match name.as_str() {
            "mimetype" if collected != MIME => return Err(invalid("wrong ODT media type")),
            "content.xml" if !directory => content = Some(collected),
            "META-INF/manifest.xml" if !directory => manifest = Some(collected),
            _ => {}
        }
    }
    check_content(&content.ok_or_else(|| invalid("missing ODT content.xml"))?)?;
    check_manifest(&manifest.ok_or_else(|| invalid("missing ODT manifest.xml"))?, &files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    const CONTENT: &[u8] = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"><office:body><office:text/></office:body></office:document-content>"#;
    const MANIFEST_XML: &[u8] = br#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="Pictures/" manifest:media-type=""/></manifest:manifest>"#;
    const DRAFT: u64 = 64 * 1024 * 1024;
    const DOCUMENT: u64 = 512 * 1024 * 1024;

    fn make_package(entries: &[(&str, &[u8], CompressionMethod)]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes, method) in entries {
            let options = SimpleFileOptions::default().compression_method(*method);
            if name.ends_with('/') {
                zip.add_directory(*name, options).unwrap_or_else(|error| panic!("directory: {error}"));
            } else {
                zip.start_file(*name, options).unwrap_or_else(|error| panic!("file: {error}"));
                zip.write_all(bytes).unwrap_or_else(|error| panic!("write: {error}"));
            }
        }
        zip.finish().unwrap_or_else(|error| panic!("finish ZIP: {error}")).into_inner()
    }

    fn package(mime: &[u8], content: &[u8], manifest: &[u8]) -> Vec<u8> {
        make_package(&[
            ("mimetype", mime, CompressionMethod::Stored),
            ("content.xml", content, CompressionMethod::Deflated),
            ("META-INF/manifest.xml", manifest, CompressionMethod::Deflated),
            ("Pictures/", b"", CompressionMethod::Stored),
        ])
    }

    fn rejects(bytes: &[u8]) {
        assert!(validate(bytes, DRAFT, DOCUMENT).is_err());
    }

    #[test]
    fn validates_existing_real_odt_fixtures_and_directory_entries() {
        for bytes in [
            include_bytes!("../../../sample/p0/hello.odt").as_slice(),
            include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt"),
            include_bytes!("../../../fixtures/doc-fidelity/lists.odt"),
            include_bytes!("../../../fixtures/doc-fidelity/sections-layout.odt"),
            include_bytes!("../../../fixtures/doc-fidelity/styles.odt"),
            include_bytes!("../../../fixtures/doc-fidelity/tables.odt"),
        ] {
            validate(bytes, DRAFT, DOCUMENT).unwrap_or_else(|error| panic!("valid ODT: {error}"));
        }
        validate(&package(MIME, CONTENT, MANIFEST_XML), DRAFT, DOCUMENT).unwrap_or_else(|error| panic!("directory and logical manifest: {error}"));
    }

    #[test]
    fn validates_native_data_descriptors_but_rejects_local_header_disagreement_and_unlisted_entries() {
        let native = include_bytes!("../../../fixtures/doc-fidelity/basic-text.odt");
        let (_, central) = preflight(native).unwrap_or_else(|e| panic!("native envelope: {e}"));
        let archive = ZipArchive::new(Cursor::new(native)).unwrap_or_else(|e| panic!("native ZIP: {e}"));
        // LibreOffice emits actual bit-3 data descriptors on regular members.
        assert!(archive.file_names().any(|name| name.is_ok_and(|name| name == "styles.xml")));
        let mut cursor = central as usize;
        let mut descriptors = 0;
        while native[cursor..].starts_with(b"PK\x01\x02") {
            descriptors += usize::from(u16_at(native, cursor + 8) & 8 != 0);
            cursor +=
                46 + usize::from(u16_at(native, cursor + 28)) + usize::from(u16_at(native, cursor + 30)) + usize::from(u16_at(native, cursor + 32));
        }
        assert!(descriptors > 0);
        validate(native, DOCUMENT, DOCUMENT).unwrap_or_else(|e| panic!("native descriptor package: {e}"));

        let good = package(MIME, CONTENT, MANIFEST_XML);
        let mut mismatch = good.clone();
        mismatch[30] = b'x';
        assert!(matches!(
            validate(&mismatch, DRAFT, DOCUMENT),
            Err(EngineError::InvalidRecoveryPackage("inconsistent ZIP local and central headers"))
        ));

        // Append a whole valid local mime header+stored data to the gap before
        // the central directory, without any matching central entry.
        let (_, central) = preflight(&good).unwrap_or_else(|e| panic!("fixture envelope: {e}"));
        let start = central as usize;
        let orphan = &good[..38 + MIME.len()];
        let mut unlisted = [&good[..start], orphan, &good[start..]].concat();
        let eocd = unlisted.len() - 22;
        unlisted[eocd + 16..eocd + 20].copy_from_slice(&(central as u32 + orphan.len() as u32).to_le_bytes());
        assert!(matches!(
            validate(&unlisted, DRAFT, DOCUMENT),
            Err(EngineError::InvalidRecoveryPackage("inconsistent ZIP local and central headers"))
        ));
    }

    #[test]
    fn rejects_incomplete_invalid_mime_manifest_and_xml() {
        rejects(b"PK\x03\x04invalid synthetic ODT package");
        rejects(&package(b"application/zip", CONTENT, MANIFEST_XML));
        rejects(&package(MIME, b"<broken>", MANIFEST_XML));
        rejects(&package(MIME, b"<!DOCTYPE root><root/>", MANIFEST_XML));
        rejects(&package(MIME, br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"><office:body><office:spreadsheet/></office:body></office:document-content>"#, MANIFEST_XML));
        rejects(&package(MIME, CONTENT, b"<manifest/>"));
        rejects(&package(MIME, CONTENT, b"<!DOCTYPE manifest><manifest/>"));
        rejects(&package(MIME, CONTENT, br#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/></manifest:manifest>"#));
        rejects(&package(MIME, CONTENT, br#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/zip"/><manifest:file-entry manifest:full-path="content.xml"/></manifest:manifest>"#));
        let missing_content =
            make_package(&[("mimetype", MIME, CompressionMethod::Stored), ("META-INF/manifest.xml", MANIFEST_XML, CompressionMethod::Deflated)]);
        rejects(&missing_content);
    }

    #[test]
    fn rejects_bounded_xml_and_duplicate_manifest_entries() {
        let doc = b"<root><a/><b/><c/></root>";
        assert!(matches!(parse_xml(doc, 2), Err(EngineError::RecoveryValidationLimit(_))));
        let mut content = CONTENT.to_vec();
        content.extend(std::iter::repeat_n(b' ', 4096));
        let larger = package(MIME, &content, MANIFEST_XML);
        let cap = larger.len() as u64;
        assert!(cap < content.len() as u64);
        assert!(matches!(validate(&larger, cap, DOCUMENT), Err(EngineError::RecoveryValidationLimit(_))));
        let duplicate = br#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/><manifest:file-entry manifest:full-path="content.xml"/><manifest:file-entry manifest:full-path="content.xml"/></manifest:manifest>"#;
        rejects(&package(MIME, CONTENT, duplicate));
    }

    #[test]
    fn rejects_bad_crc_duplicate_overlap_and_envelope_limits() {
        let good = package(MIME, CONTENT, MANIFEST_XML);
        let mut crc = good.clone();
        // The known stored mimetype data starts at byte 38. Keep the archive envelope
        // intact and let the library's CRC check reject the changed content.
        crc[38] ^= 1;
        rejects(&crc);
        let mut trailing = good.clone();
        trailing.push(0);
        rejects(&trailing);
        let mut prepended = vec![0];
        prepended.extend_from_slice(&good);
        rejects(&prepended);
        let mut split = good.clone();
        let eocd = split.len() - 22;
        split[eocd + 4] = 1;
        rejects(&split);
        let mut zip64 = good.clone();
        let eocd = zip64.len() - 22;
        zip64[eocd + 10..eocd + 12].copy_from_slice(&u16::MAX.to_le_bytes());
        rejects(&zip64);
        let mut count = good.clone();
        let eocd = count.len() - 22;
        let over = (MAX_ENTRIES as u16 + 1).to_le_bytes();
        count[eocd + 8..eocd + 10].copy_from_slice(&over);
        count[eocd + 10..eocd + 12].copy_from_slice(&over);
        assert!(matches!(validate(&count, DRAFT, DOCUMENT), Err(EngineError::RecoveryValidationLimit(_))));
        assert!(matches!(validate(&good, good.len() as u64 - 1, DOCUMENT), Err(EngineError::RecoveryValidationLimit(_))));
        // The small normal fixture has more ZIP metadata than expanded payload. Use
        // a bounded compressible synthetic META-INF member to exercise expansion.
        let expanded = vec![0_u8; 64 * 1024];
        let compressed = make_package(&[
            ("mimetype", MIME, CompressionMethod::Stored),
            ("content.xml", CONTENT, CompressionMethod::Deflated),
            ("META-INF/manifest.xml", MANIFEST_XML, CompressionMethod::Deflated),
            ("META-INF/extra", &expanded, CompressionMethod::Deflated),
        ]);
        assert!(compressed.len() < expanded.len());
        assert!(matches!(validate(&compressed, DRAFT, compressed.len() as u64), Err(EngineError::RecoveryValidationLimit(_))));
        let mut duplicate = make_package(&[
            ("mimetype", MIME, CompressionMethod::Stored),
            ("content.xml", CONTENT, CompressionMethod::Deflated),
            ("META-INF/manifest.xml", MANIFEST_XML, CompressionMethod::Deflated),
            ("META-INF/extra1", b"a", CompressionMethod::Stored),
            ("META-INF/extra2", b"b", CompressionMethod::Stored),
        ]);
        for pos in 0..duplicate.len().saturating_sub(b"META-INF/extra2".len()) {
            if duplicate[pos..].starts_with(b"META-INF/extra2") {
                duplicate[pos + b"META-INF/extra2".len() - 1] = b'1';
            }
        }
        rejects(&duplicate);
        let mut overlap = good.clone();
        let (_, central) = preflight(&overlap).unwrap_or_else(|error| panic!("fixture: {error}"));
        let first = central as usize;
        let second = first
            + 46
            + usize::from(u16_at(&overlap, first + 28))
            + usize::from(u16_at(&overlap, first + 30))
            + usize::from(u16_at(&overlap, first + 32));
        overlap[second + 42..second + 46].copy_from_slice(&0u32.to_le_bytes());
        rejects(&overlap);
    }
}
