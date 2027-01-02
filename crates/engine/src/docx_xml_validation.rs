//! Narrow structural validation for the known, freshly generated DOCX package.
//! The caller is responsible for bounded ZIP envelope/member/CRC verification.
//! This module does not extract files, resolve external relationships, validate
//! arbitrary OPC relationship graphs, apply schemas, or guarantee document fidelity.
use std::collections::{BTreeMap, BTreeSet};

use roxmltree::{Document, Node, ParsingOptions};

pub(crate) const MAX_METADATA_XML: usize = 4 * 1024 * 1024;
pub(crate) const MAX_MAIN_XML: usize = 64 * 1024 * 1024;
const MAX_METADATA_NODES: u32 = 100_000;
const MAX_MAIN_NODES: u32 = 1_000_000;
const MAX_PARTS: usize = 4096;
const CONTENT_TYPES: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const TRANSITIONAL_OFFICE_DOCUMENT: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
const STRICT_OFFICE_DOCUMENT: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument";
const TRANSITIONAL_WML: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const STRICT_WML: &str = "http://purl.oclc.org/ooxml/wordprocessingml/main";
const MAIN_MIME: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
const ROOT_RELS_MIME: &str = "application/vnd.openxmlformats-package.relationships+xml";
const CONTENT_TYPES_NAME: &str = "[Content_Types].xml";
const ROOT_RELS_NAME: &str = "_rels/.rels";

use crate::validation_error::ValidationError;
use ValidationError::{Invalid, Limit};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MainPart {
    pub(crate) path: String,
    pub(crate) namespace: &'static str,
}

fn parse_xml(bytes: &[u8], byte_cap: usize, node_cap: u32) -> Result<Document<'_>, ValidationError> {
    if bytes.len() > byte_cap {
        return Err(Limit("DOCX XML byte limit"));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Invalid("DOCX XML is not UTF-8"))?;
    let options = ParsingOptions { allow_dtd: false, nodes_limit: node_cap, entity_resolver: None };
    Document::parse_with_options(text, options).map_err(|error| match error {
        roxmltree::Error::NodesLimitReached => Limit("DOCX XML node limit"),
        _ => Invalid("malformed DOCX XML or forbidden DTD"),
    })
}

// Deliberately support plain, unescaped native package part names, never
// reinterpret percent escapes or URI syntax. The caller has rejected ZIP
// directories, symlinks, encryption, overlaps, and other invalid entry kinds.
fn canonical_part(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains(['\\', ':', '%', '?', '#'])
        && !path.chars().any(|ch| ch.is_control() || ch.is_whitespace())
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != ".." && !part.ends_with('.'))
}

fn absolute_part_name(value: &str) -> Result<&str, ValidationError> {
    let path = value.strip_prefix('/').ok_or(Invalid("DOCX Override PartName is not root absolute"))?;
    if !canonical_part(path) {
        return Err(Invalid("invalid DOCX Override PartName"));
    }
    Ok(path)
}

fn root_target(value: &str) -> Result<&str, ValidationError> {
    let path = value.strip_prefix('/').unwrap_or(value);
    if !canonical_part(path) {
        return Err(Invalid("invalid internal DOCX main relationship target"));
    }
    Ok(path)
}

fn attr<'a, 'input: 'a>(node: Node<'a, 'input>, name: &'static str) -> Result<&'a str, ValidationError> {
    node.attribute(name).filter(|value| !value.is_empty()).ok_or(Invalid("missing DOCX metadata attribute"))
}

fn has_non_whitespace_text(node: Node<'_, '_>) -> bool {
    node.children().any(|child| child.is_text() && child.text().is_some_and(|value| !value.trim().is_empty()))
}

fn check_leaf(node: Node<'_, '_>) -> Result<(), ValidationError> {
    if node.children().any(|child| child.is_element()) || has_non_whitespace_text(node) {
        return Err(Invalid("unexpected nested DOCX metadata"));
    }
    Ok(())
}

fn extension_key(value: &str) -> Option<String> {
    if value.is_empty() || value.contains(['.', '/', '\\', ':', '%', '?', '#']) || value.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return None;
    }
    Some(value.to_ascii_lowercase())
}

fn valid_content_type(value: &str) -> bool {
    // Check the MIME essence, without pretending to validate all possible
    // parameters. The two authoritative types below must match exactly.
    let essence = value.split(';').next().unwrap_or("");
    let Some((kind, subtype)) = essence.split_once('/') else { return false };
    fn token(value: &str) -> bool {
        !value.is_empty() && value.bytes().all(|ch| ch.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&ch))
    }
    token(kind) && token(subtype) && !value.chars().any(char::is_control)
}

fn check_file_names(files: &BTreeSet<String>) -> Result<(), ValidationError> {
    if files.len() > MAX_PARTS {
        return Err(Limit("DOCX part count limit"));
    }
    if !files.contains(CONTENT_TYPES_NAME) || !files.contains(ROOT_RELS_NAME) {
        return Err(Invalid("missing DOCX package metadata part"));
    }
    let mut folded = BTreeSet::new();
    for name in files {
        if !canonical_part(name) || !folded.insert(name.to_ascii_lowercase()) {
            return Err(Invalid("invalid or ASCII-case ambiguous DOCX part name"));
        }
    }
    Ok(())
}

fn find_main(rels: &[u8], files: &BTreeSet<String>) -> Result<MainPart, ValidationError> {
    let doc = parse_xml(rels, MAX_METADATA_XML, MAX_METADATA_NODES)?;
    let root = doc.root_element();
    if !root.has_tag_name((RELATIONSHIPS, "Relationships")) || has_non_whitespace_text(root) {
        return Err(Invalid("unexpected DOCX root relationships element"));
    }
    let mut ids = BTreeSet::new();
    let mut main = None;
    for entry in root.children().filter(Node::is_element) {
        if !entry.has_tag_name((RELATIONSHIPS, "Relationship")) {
            return Err(Invalid("unexpected DOCX relationship element"));
        }
        check_leaf(entry)?;
        let id = attr(entry, "Id")?;
        if id.chars().any(|ch| ch.is_control() || ch.is_whitespace()) || !ids.insert(id) {
            return Err(Invalid("invalid or duplicate DOCX relationship Id"));
        }
        let kind = attr(entry, "Type")?;
        let target = attr(entry, "Target")?;
        let mode = entry.attribute("TargetMode").unwrap_or("Internal");
        if !matches!(mode, "Internal" | "External") {
            return Err(Invalid("invalid DOCX relationship TargetMode"));
        }
        let namespace = match kind {
            TRANSITIONAL_OFFICE_DOCUMENT => TRANSITIONAL_WML,
            STRICT_OFFICE_DOCUMENT => STRICT_WML,
            // Other relationships, including harmless external links, do not
            // authorize the main part. Never follow or fetch their targets.
            _ => continue,
        };
        if main.is_some() || mode != "Internal" {
            return Err(Invalid("ambiguous or external DOCX main relationship"));
        }
        let path = root_target(target)?;
        if path == CONTENT_TYPES_NAME || path == ROOT_RELS_NAME || !files.contains(path) {
            return Err(Invalid("DOCX main relationship target is absent or invalid"));
        }
        main = Some(MainPart { path: path.to_owned(), namespace });
    }
    main.ok_or(Invalid("missing DOCX main relationship"))
}

fn validate_types(types: &[u8], files: &BTreeSet<String>, main: &MainPart) -> Result<(), ValidationError> {
    let doc = parse_xml(types, MAX_METADATA_XML, MAX_METADATA_NODES)?;
    let root = doc.root_element();
    if !root.has_tag_name((CONTENT_TYPES, "Types")) || has_non_whitespace_text(root) {
        return Err(Invalid("unexpected DOCX content types element"));
    }
    let mut defaults: BTreeMap<String, &str> = BTreeMap::new();
    let mut overrides: BTreeMap<&str, &str> = BTreeMap::new();
    let mut override_case = BTreeSet::new();
    for entry in root.children().filter(Node::is_element) {
        check_leaf(entry)?;
        let content_type = attr(entry, "ContentType")?;
        if !valid_content_type(content_type) {
            return Err(Invalid("invalid DOCX content type"));
        }
        if entry.has_tag_name((CONTENT_TYPES, "Default")) {
            let extension = extension_key(attr(entry, "Extension")?).ok_or(Invalid("invalid DOCX Default extension"))?;
            if defaults.insert(extension, content_type).is_some() {
                return Err(Invalid("duplicate DOCX Default extension"));
            }
        } else if entry.has_tag_name((CONTENT_TYPES, "Override")) {
            let path = absolute_part_name(attr(entry, "PartName")?)?;
            if path == CONTENT_TYPES_NAME || !files.contains(path) {
                return Err(Invalid("DOCX Override names an absent or invalid part"));
            }
            if !override_case.insert(path.to_ascii_lowercase()) || overrides.insert(path, content_type).is_some() {
                return Err(Invalid("duplicate DOCX Override part"));
            }
        } else {
            return Err(Invalid("unexpected DOCX content types child"));
        }
    }
    for path in files {
        if path == CONTENT_TYPES_NAME {
            continue;
        }
        let content_type = overrides
            .get(path.as_str())
            .copied()
            .or_else(|| {
                let name = path.rsplit('/').next()?;
                let (_, extension) = name.rsplit_once('.')?;
                let key = extension_key(extension)?;
                defaults.get(&key).copied()
            })
            .ok_or(Invalid("missing content type for DOCX part"))?;
        if path == ROOT_RELS_NAME && content_type != ROOT_RELS_MIME {
            return Err(Invalid("wrong DOCX root relationships content type"));
        }
        if path == &main.path && content_type != MAIN_MIME {
            return Err(Invalid("main part is not an ordinary DOCX document"));
        }
    }
    Ok(())
}

/// `files` contains the canonical actual non-directory ZIP part names, with
/// no initial slash. Match exact names and reject ASCII-case collisions in
/// the archive; never guess a path through normalization or external I/O.
pub(crate) fn validate_metadata(content_types_xml: &[u8], root_rels_xml: &[u8], files: &BTreeSet<String>) -> Result<MainPart, ValidationError> {
    check_file_names(files)?;
    let main = find_main(root_rels_xml, files)?;
    validate_types(content_types_xml, files, &main)?;
    Ok(main)
}

/// Validate only the actual main part chosen by the exact root relationship.
pub(crate) fn validate_main_xml(bytes: &[u8], namespace: &str) -> Result<(), ValidationError> {
    if !matches!(namespace, TRANSITIONAL_WML | STRICT_WML) {
        return Err(Invalid("unsupported WordprocessingML namespace"));
    }
    let doc = parse_xml(bytes, MAX_MAIN_XML, MAX_MAIN_NODES)?;
    let root = doc.root_element();
    if !root.has_tag_name((namespace, "document")) {
        return Err(Invalid("unexpected DOCX main document root"));
    }
    if root.children().filter(|node| node.has_tag_name((namespace, "body"))).count() != 1 {
        return Err(Invalid("missing or duplicate DOCX main document body"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read};
    use zip::ZipArchive;

    fn names(extra: &[&str]) -> BTreeSet<String> {
        [CONTENT_TYPES_NAME, ROOT_RELS_NAME, "word/document.xml"].into_iter().chain(extra.iter().copied()).map(str::to_owned).collect()
    }
    fn ct(parts: &str) -> String {
        format!(
            r#"<Types xmlns="{CONTENT_TYPES}"><Default Extension="rels" ContentType="{ROOT_RELS_MIME}"/><Default Extension="xml" ContentType="application/xml"/>{parts}</Types>"#
        )
    }
    fn main_override(path: &str, mime: &str) -> String {
        format!(r#"<Override PartName="/{path}" ContentType="{mime}"/>"#)
    }
    fn relationship(id: &str, kind: &str, target: &str, mode: &str) -> String {
        format!(r#"<Relationship Id="{id}" Type="{kind}" Target="{target}"{mode}/>"#)
    }
    fn rels(children: &str) -> String {
        format!(r#"<Relationships xmlns="{RELATIONSHIPS}">{children}</Relationships>"#)
    }
    fn one_main(target: &str) -> String {
        rels(&relationship("rId1", TRANSITIONAL_OFFICE_DOCUMENT, target, ""))
    }
    fn document(namespace: &str, body: &str) -> String {
        format!(r#"<w:document xmlns:w="{namespace}">{body}</w:document>"#)
    }
    fn valid_types() -> String {
        ct(&main_override("word/document.xml", MAIN_MIME))
    }
    fn check(types: &str, rels: &str, files: &BTreeSet<String>) -> Result<MainPart, ValidationError> {
        validate_metadata(types.as_bytes(), rels.as_bytes(), files)
    }
    fn reject(types: &str, rels: &str, files: &BTreeSet<String>) {
        assert!(matches!(check(types, rels, files), Err(Invalid(_))), "types={types} rels={rels}");
    }

    #[test]
    fn accepts_transitional_strict_and_alternate_canonical_main_targets() {
        for target in ["word/document.xml", "/word/document.xml"] {
            let part = check(&valid_types(), &one_main(target), &names(&[])).unwrap_or_else(|e| panic!("valid main: {e:?}"));
            assert_eq!(part, MainPart { path: "word/document.xml".into(), namespace: TRANSITIONAL_WML });
            assert_eq!(validate_main_xml(document(part.namespace, "<w:body/>").as_bytes(), part.namespace), Ok(()));
        }
        let files = [CONTENT_TYPES_NAME, ROOT_RELS_NAME, "custom/main.XML", "word/picture.PNG"].into_iter().map(str::to_owned).collect();
        let types = ct(&format!(r#"{}<Default Extension="png" ContentType="image/png"/>"#, main_override("custom/main.XML", MAIN_MIME)));
        let strict = rels(&format!(
            "{}{}",
            relationship("rId1", STRICT_OFFICE_DOCUMENT, "/custom/main.XML", " TargetMode=\"Internal\""),
            relationship("rId2", "http://example.test/hyperlink", "https://example.test/path?query=one#fragment", " TargetMode=\"External\"")
        ));
        let part = check(&types, &strict, &files).unwrap_or_else(|e| panic!("strict alternate target: {e:?}"));
        assert_eq!(part, MainPart { path: "custom/main.XML".into(), namespace: STRICT_WML });
        assert_eq!(validate_main_xml(document(part.namespace, "<w:body><w:p/></w:body>").as_bytes(), part.namespace), Ok(()));
        assert!(matches!(validate_main_xml(document(TRANSITIONAL_WML, "<w:body/>").as_bytes(), part.namespace), Err(Invalid(_))));
        // Main MIME can be supplied by a Default where the extension is unique.
        let files = [CONTENT_TYPES_NAME, ROOT_RELS_NAME, "document.wml"].into_iter().map(str::to_owned).collect();
        let types = ct(&format!(r#"<Default Extension="WML" ContentType="{MAIN_MIME}"/>"#));
        assert_eq!(check(&types, &one_main("document.wml"), &files).map(|part| part.path), Ok("document.wml".into()));
    }

    #[test]
    fn rejects_wrong_missing_external_duplicate_and_ambiguous_main_relationships() {
        let files = names(&[]);
        for target in [
            "https://example.test/document.xml",
            "//host/main.xml",
            "../word/document.xml",
            "word/../word/document.xml",
            "word//document.xml",
            "word/./document.xml",
            "word\\document.xml",
            "word/document.xml?x",
            "word/document.xml#x",
            "word/%64ocument.xml",
            "word/document.xml.",
            "/",
            "word/missing.xml",
            "WORD/document.xml",
        ] {
            reject(&valid_types(), &one_main(target), &files);
        }
        let main = relationship("rId1", TRANSITIONAL_OFFICE_DOCUMENT, "word/document.xml", "");
        let external = rels(&relationship("rId1", TRANSITIONAL_OFFICE_DOCUMENT, "word/document.xml", " TargetMode=\"External\""));
        reject(&valid_types(), &external, &files);
        reject(&valid_types(), &rels(""), &files);
        reject(&valid_types(), &rels(&relationship("rId1", "http://example.test/officeDocument", "word/document.xml", "")), &files);
        reject(&valid_types(), &rels(&format!("{main}{}", relationship("rId2", STRICT_OFFICE_DOCUMENT, "word/document.xml", ""))), &files);
        reject(
            &valid_types(),
            &rels(&format!("{main}{}", relationship("rId1", "http://example.test/hyperlink", "https://example.test", " TargetMode=\"External\""))),
            &files,
        );
        reject(&valid_types(), &rels(&relationship("rId1", TRANSITIONAL_OFFICE_DOCUMENT, "word/document.xml", " TargetMode=\"external\"")), &files);
        reject(&valid_types(), &rels(&format!("{main}<Relationship Target=\"x\"/>")), &files);
        reject(&valid_types(), &one_main("word/document.xml"), &names(&["WORD/document.xml"]));
        reject(&valid_types(), &one_main("word/document.xml"), &names(&["word/space part.xml"]));
    }

    #[test]
    fn rejects_wrong_content_types_duplicates_uncovered_parts_and_dangling_overrides() {
        for mime in [
            "application/vnd.ms-word.document.macroEnabled.main+xml",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml",
            "application/xml",
            "text/plain",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml",
        ] {
            reject(&ct(&main_override("word/document.xml", mime)), &one_main("word/document.xml"), &names(&[]));
        }
        reject(
            &ct(&format!("{}{}", main_override("word/document.xml", MAIN_MIME), main_override("word/document.xml", MAIN_MIME))),
            &one_main("word/document.xml"),
            &names(&[]),
        );
        reject(
            &ct(&format!(r#"{}<Default Extension="XML" ContentType="application/xml"/>"#, main_override("word/document.xml", MAIN_MIME))),
            &one_main("word/document.xml"),
            &names(&[]),
        );
        reject(
            &ct(&format!("{}{}", main_override("word/document.xml", MAIN_MIME), main_override("word/missing.xml", "application/xml"))),
            &one_main("word/document.xml"),
            &names(&[]),
        );
        reject(&valid_types().replace("/word/document.xml", "word/document.xml"), &one_main("word/document.xml"), &names(&[]));
        reject(&valid_types().replace(ROOT_RELS_MIME, "application/xml"), &one_main("word/document.xml"), &names(&[]));
        reject(&valid_types(), &one_main("word/document.xml"), &names(&["word/media/image.png"]));
        reject(&valid_types(), &one_main("word/document.xml"), &names(&["word/uncovered"]));
        reject(
            &ct(&format!(
                r#"{}<Override PartName="/word/media/image.png" ContentType="not-a-mime"/>"#,
                main_override("word/document.xml", MAIN_MIME)
            )),
            &one_main("word/document.xml"),
            &names(&["word/media/image.png"]),
        );
        for missing in [CONTENT_TYPES_NAME, ROOT_RELS_NAME, "word/document.xml"] {
            let mut files = names(&[]);
            files.remove(missing);
            reject(&valid_types(), &one_main("word/document.xml"), &files);
        }
    }

    #[test]
    fn rejects_malformed_dtd_wrong_namespace_nested_metadata_and_document_body() {
        let good_rels = one_main("word/document.xml");
        let files = names(&[]);
        for types in ["<Types", "<!DOCTYPE Types><Types/>", "<Types xmlns=\"wrong\"/>", "<Types/>"] {
            reject(types, &good_rels, &files);
        }
        reject(&valid_types(), "<!DOCTYPE Relationships><Relationships/>", &files);
        reject(&valid_types(), &good_rels.replace(RELATIONSHIPS, "wrong"), &files);
        reject(&valid_types(), &good_rels.replace("/>", "><nested/></Relationship>"), &files);
        reject(&valid_types().replace("/>", "><nested/></Default>"), &good_rels, &files);
        for body in ["", "<w:body/><w:body/>", "<w:p><w:body/></w:p>", "<body/>"] {
            assert!(matches!(validate_main_xml(document(TRANSITIONAL_WML, body).as_bytes(), TRANSITIONAL_WML), Err(Invalid(_))));
        }
        for bytes in [b"<broken".as_slice(), b"<!DOCTYPE document><document/>", b"\xff"] {
            assert!(matches!(validate_main_xml(bytes, TRANSITIONAL_WML), Err(Invalid(_))));
        }
        assert!(matches!(validate_main_xml(document(TRANSITIONAL_WML, "<w:body/>").as_bytes(), STRICT_WML), Err(Invalid(_))));
    }

    #[test]
    fn enforces_xml_byte_node_and_part_limits() {
        assert!(matches!(parse_xml(b"<root/>", 3, 50), Err(Limit(_))));
        assert!(matches!(parse_xml(b"<root><a/><b/></root>", 1000, 2), Err(Limit(_))));
        let over = vec![b' '; MAX_METADATA_XML + 1];
        assert_eq!(validate_metadata(&over, one_main("word/document.xml").as_bytes(), &names(&[])), Err(Limit("DOCX XML byte limit")));
        let over = vec![b' '; MAX_MAIN_XML + 1];
        assert_eq!(validate_main_xml(&over, TRANSITIONAL_WML), Err(Limit("DOCX XML byte limit")));
        let many = (0..=MAX_PARTS).map(|i| format!("part{i}.xml")).collect();
        assert_eq!(check(&valid_types(), &one_main("word/document.xml"), &many), Err(Limit("DOCX part count limit")));
    }

    // Intended integration location: crates/engine/src/docx_xml_validation.rs.
    // This test uses only repository synthetic native-export fixtures.
    #[test]
    fn validates_all_tracked_docx_metadata_and_actual_main_xml() {
        for bytes in [
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../sample/p0/hello.docx")).as_slice(),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/doc-fidelity/basic-text.docx")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/doc-fidelity/lists.docx")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/doc-fidelity/sections-layout.docx")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/doc-fidelity/styles.docx")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/doc-fidelity/tables.docx")),
        ] {
            let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap_or_else(|e| panic!("fixture ZIP: {e}"));
            let mut parts = BTreeMap::new();
            for i in 0..archive.len() {
                let mut entry = archive.by_index(i).unwrap_or_else(|e| panic!("fixture member: {e}"));
                if entry.is_dir() {
                    continue;
                }
                let name = entry.name().unwrap_or_else(|e| panic!("fixture name: {e}")).into_owned();
                let mut content = Vec::new();
                entry.read_to_end(&mut content).unwrap_or_else(|e| panic!("fixture bytes: {e}"));
                assert!(parts.insert(name, content).is_none());
            }
            let names = parts.keys().cloned().collect();
            let main =
                validate_metadata(&parts[CONTENT_TYPES_NAME], &parts[ROOT_RELS_NAME], &names).unwrap_or_else(|e| panic!("fixture metadata: {e:?}"));
            assert_eq!(main.path, "word/document.xml");
            assert_eq!(main.namespace, TRANSITIONAL_WML);
            validate_main_xml(&parts[&main.path], main.namespace).unwrap_or_else(|e| panic!("fixture main: {e:?}"));
        }
    }
}
