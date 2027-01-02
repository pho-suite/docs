use crate::bounded_zip::BoundedZip;
use crate::docx_package_validation::validate;
use crate::validation_error::ValidationError::{Invalid, Limit};
use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const DOCX: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../sample/p0/hello.docx"));
const DOCX_REPLACEMENT: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/doc-fidelity/basic-text.docx"));
const RTF: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../sample/p0/hello.rtf"));
const TYPES: &[u8] = br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
const MAIN: &[u8] = br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p/></w:body></w:document>"#;
const DOCUMENT: u64 = 512 * 1024 * 1024;

fn package(types: &[u8], rels: Option<&[u8]>, main: Option<&[u8]>, extra: Option<&[u8]>) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let opt = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, data) in [("[Content_Types].xml", Some(types)), ("_rels/.rels", rels), ("word/document.xml", main), ("word/large.xml", extra)] {
        if let Some(data) = data {
            zip.start_file(name, opt).unwrap_or_else(|e| panic!("ZIP entry: {e}"));
            zip.write_all(data).unwrap_or_else(|e| panic!("ZIP payload: {e}"));
        }
    }
    zip.finish().unwrap_or_else(|e| panic!("ZIP finish: {e}")).into_inner()
}

fn stored_package(extra: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let opt = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, data) in
        [("[Content_Types].xml", TYPES), ("_rels/.rels", RELS.as_bytes()), ("word/document.xml", MAIN)].into_iter().chain(extra.iter().copied())
    {
        zip.start_file(name, opt).unwrap_or_else(|e| panic!("ZIP entry: {e}"));
        zip.write_all(data).unwrap_or_else(|e| panic!("ZIP payload: {e}"));
    }
    zip.finish().unwrap_or_else(|e| panic!("ZIP finish: {e}")).into_inner()
}

#[test]
fn exact_twelve_baseline_faults_refuse_and_positive_control_accepts() {
    let mut local_mismatch = DOCX_REPLACEMENT.to_vec();
    assert_eq!(&local_mismatch[..4], b"PK\x03\x04");
    local_mismatch[30] = b'X';
    let wrong_type = String::from_utf8(TYPES.to_vec()).unwrap_or_else(|e| panic!("types: {e}")).replace(
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
        "application/vnd.ms-word.document.macroEnabled.main+xml",
    );
    let external = RELS.replace("Target=\"word/document.xml\"", "Target=\"https://example.invalid/document.xml\" TargetMode=\"External\"");
    let unsafe_target = RELS.replace("word/document.xml", "../word/document.xml");
    let wrong_rel = RELS.replace("/officeDocument\"", "/styles\"");
    let docx_faults = vec![
        ("empty", Vec::new()),
        ("wrong-format", RTF.to_vec()),
        ("truncated", DOCX_REPLACEMENT[..DOCX_REPLACEMENT.len() - 22].to_vec()),
        ("wrong-main-type", package(wrong_type.as_bytes(), Some(RELS.as_bytes()), Some(MAIN), None)),
        ("missing-root-rels", package(TYPES, None, Some(MAIN), None)),
        ("wrong-root-rel", package(TYPES, Some(wrong_rel.as_bytes()), Some(MAIN), None)),
        ("external-main", package(TYPES, Some(external.as_bytes()), Some(MAIN), None)),
        ("unsafe-main-target", package(TYPES, Some(unsafe_target.as_bytes()), Some(MAIN), None)),
        ("missing-main", package(TYPES, Some(RELS.as_bytes()), None, None)),
        ("malformed-main", package(TYPES, Some(RELS.as_bytes()), Some(b"<bad"), None)),
        ("local-header-mismatch", local_mismatch),
        ("expanded-cap", package(TYPES, Some(RELS.as_bytes()), Some(MAIN), Some(&vec![b' '; 32768]))),
    ];
    assert_eq!(docx_faults.len(), 12);
    for (name, bytes) in docx_faults {
        let result = validate(&bytes, 16 * 1024);
        println!("DOCX_EXACT_BASELINE_FAULT {name} {result:?}");
        if name == "expanded-cap" {
            assert!(matches!(result, Err(Limit(_))));
        } else {
            assert!(matches!(result, Err(Invalid(_))));
        }
    }
    assert_eq!(validate(DOCX, 16 * 1024), Ok(()));
    assert_eq!(validate(DOCX_REPLACEMENT, 16 * 1024), Ok(()));
}

#[test]
fn all_six_tracked_docx_pass_full_zip_xml() {
    for bytes in [
        DOCX,
        DOCX_REPLACEMENT,
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/doc-fidelity/lists.docx")),
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/doc-fidelity/sections-layout.docx")),
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/doc-fidelity/styles.docx")),
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/doc-fidelity/tables.docx")),
    ] {
        validate(bytes, DOCUMENT).unwrap_or_else(|e| panic!("tracked full ZIP: {e:?}"));
    }
}

#[test]
fn crc_is_checked_for_every_member_and_header_consistency_rejects_orphan_overlap_duplicate() {
    let good = stored_package(&[("word/extra.xml", b"unrelated member must be CRC verified")]);
    assert_eq!(validate(&good, DOCUMENT), Ok(()));
    let (start, first_end, extra_data) = {
        let mut zip = ZipArchive::new(Cursor::new(&good)).unwrap_or_else(|e| panic!("ZIP: {e}"));
        let start = zip.central_directory_start() as usize;
        let first = zip.by_index(0).unwrap_or_else(|e| panic!("first: {e}"));
        let first_end = (first.data_start().unwrap_or_else(|| panic!("first data")) + first.compressed_size()) as usize;
        drop(first);
        let extra = zip.by_index(3).unwrap_or_else(|e| panic!("extra: {e}"));
        (start, first_end, extra.data_start().unwrap_or_else(|| panic!("extra data")) as usize)
    };
    let mut crc = good.clone();
    crc[extra_data] ^= 1;
    assert_eq!(validate(&crc, DOCUMENT), Err(Invalid("ZIP member decompression or CRC failed")));
    let orphan = &good[..first_end];
    let mut unlisted = [&good[..start], orphan, &good[start..]].concat();
    let eocd = unlisted.len() - 22;
    unlisted[eocd + 16..eocd + 20].copy_from_slice(&((start + orphan.len()) as u32).to_le_bytes());
    assert_eq!(validate(&unlisted, DOCUMENT), Err(Invalid("inconsistent ZIP local and central headers")));
    let mut overlap = good.clone();
    let second = start
        + 46
        + usize::from(u16::from_le_bytes([good[start + 28], good[start + 29]]))
        + usize::from(u16::from_le_bytes([good[start + 30], good[start + 31]]))
        + usize::from(u16::from_le_bytes([good[start + 32], good[start + 33]]));
    overlap[second + 42..second + 46].copy_from_slice(&0u32.to_le_bytes());
    assert!(matches!(validate(&overlap, DOCUMENT), Err(Invalid(_))));
    let mut duplicate = stored_package(&[("word/extra1.xml", b"a"), ("word/extra2.xml", b"b")]);
    for pos in 0..duplicate.len().saturating_sub(b"word/extra2.xml".len()) {
        if duplicate[pos..].starts_with(b"word/extra2.xml") {
            duplicate[pos + b"word/extra2".len() - 1] = b'1';
        }
    }
    assert!(matches!(validate(&duplicate, DOCUMENT), Err(Invalid(_))));
}

#[test]
fn compressed_expanded_entry_metadata_and_selected_main_caps_are_distinct() {
    let good = stored_package(&[]);
    assert_eq!(validate(&good, DOCUMENT), Ok(()));
    assert_eq!(validate(&good, good.len() as u64 - 1), Err(Limit("compressed package limit")));
    let large = package(TYPES, Some(RELS.as_bytes()), Some(MAIN), Some(&vec![0; 32768]));
    assert!(large.len() < 16384);
    assert_eq!(validate(&large, 16384), Err(Limit("expanded package limit")));
    let mut many = good.clone();
    let eocd = many.len() - 22;
    let over = 4097u16.to_le_bytes();
    many[eocd + 8..eocd + 10].copy_from_slice(&over);
    many[eocd + 10..eocd + 12].copy_from_slice(&over);
    assert_eq!(validate(&many, DOCUMENT), Err(Limit("ZIP metadata limit")));
    let mut dir = good.clone();
    dir[eocd + 12..eocd + 16].copy_from_slice(&(4u32 * 1024 * 1024 + 1).to_le_bytes());
    assert_eq!(validate(&dir, DOCUMENT), Err(Limit("ZIP metadata limit")));
    let mut metadata = TYPES.to_vec();
    metadata.extend(std::iter::repeat_n(b' ', 4 * 1024 * 1024 + 1));
    let large = package(&metadata, Some(RELS.as_bytes()), Some(MAIN), None);
    assert_eq!(validate(&large, DOCUMENT), Err(Limit("ZIP collected entry limit")));
    // The relationship-selected main read must enforce its own collection cap
    // even though every entry was already streamed/CRC-checked in the first pass.
    let mut scan = BoundedZip::scan(&good, DOCUMENT, DOCUMENT, &BTreeMap::new(), |_| Ok(())).unwrap_or_else(|e| panic!("scan: {e:?}"));
    assert_eq!(scan.read_member("word/document.xml", MAIN.len() as u64 - 1), Err(Limit("ZIP collected entry limit")));
    assert_eq!(scan.read_member("word/document.xml", MAIN.len() as u64), Ok(MAIN.to_vec()));
}

#[test]
fn rejects_unsafe_names_encryption_symlink_and_unsupported_compression() {
    let good = stored_package(&[]);
    for name in ["../word/extra.xml", "word/../extra.xml", "word\\extra.xml", "/word/extra.xml", "word//extra.xml", "word/extra:part.xml"] {
        let bad = stored_package(&[(name, b"payload")]);
        assert!(matches!(validate(&bad, DOCUMENT), Err(Invalid(_))), "unsafe {name}");
    }
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let opt = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, data) in [("[Content_Types].xml", TYPES), ("_rels/.rels", RELS.as_bytes()), ("word/document.xml", MAIN)] {
        zip.start_file(name, opt).unwrap_or_else(|e| panic!("file: {e}"));
        zip.write_all(data).unwrap_or_else(|e| panic!("data: {e}"));
    }
    zip.add_symlink("word/link.xml", "word/document.xml", opt).unwrap_or_else(|e| panic!("symlink: {e}"));
    let symlink = zip.finish().unwrap_or_else(|e| panic!("ZIP: {e}")).into_inner();
    assert!(matches!(validate(&symlink, DOCUMENT), Err(Invalid(_))));
    let start = ZipArchive::new(Cursor::new(&good)).unwrap_or_else(|e| panic!("ZIP: {e}")).central_directory_start() as usize;
    let mut encrypted = good.clone();
    encrypted[6] |= 1;
    encrypted[start + 8] |= 1;
    assert!(matches!(validate(&encrypted, DOCUMENT), Err(Invalid(_))));
    let mut unsupported = good.clone();
    unsupported[8..10].copy_from_slice(&99u16.to_le_bytes());
    unsupported[start + 10..start + 12].copy_from_slice(&99u16.to_le_bytes());
    assert!(matches!(validate(&unsupported, DOCUMENT), Err(Invalid(_))));
}

#[test]
fn future_odt_adapter_can_enforce_exact_mimetype_metadata_and_recovery_cap() {
    const MIME: &[u8] = b"application/vnd.oasis.opendocument.text";
    let bytes = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../sample/p0/hello.odt"));
    let draft = 2048u64;
    let collect = BTreeMap::from([("mimetype", MIME.len() as u64), ("content.xml", draft), ("META-INF/manifest.xml", draft)]);
    let scan = BoundedZip::scan(bytes, draft, DOCUMENT, &collect, |member| {
        if member.index == 0 {
            assert_eq!(member.name, "mimetype");
            assert!(!member.directory);
            assert_eq!(member.compression, CompressionMethod::Stored);
            assert_eq!(member.header_start, 0);
            assert_eq!(member.data_start, Some(38));
            assert_eq!(member.declared, MIME.len() as u64);
            assert!(!member.has_extra_data);
        }
        Ok(())
    })
    .unwrap_or_else(|e| panic!("ODT metadata shape: {e:?}"));
    assert_eq!(scan.collected("mimetype"), Some(MIME));
    assert!(scan.collected("content.xml").is_some());
    assert!(scan.collected("META-INF/manifest.xml").is_some());
    assert_eq!(scan.members.len(), 5);
    assert_eq!(scan.files.len(), 5);
    let bigger = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/doc-fidelity/basic-text.odt"));
    assert!(matches!(BoundedZip::scan(bigger, draft, DOCUMENT, &collect, |_| Ok(())), Err(Limit("compressed package limit"))));
}
