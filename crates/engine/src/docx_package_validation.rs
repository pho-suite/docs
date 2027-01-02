//! Private bounded ZIP + OPC + actual main WordprocessingML proof.
use crate::bounded_zip::BoundedZip;
use crate::docx_xml_validation::{self, MAX_MAIN_XML, MAX_METADATA_XML};
use crate::validation_error::ValidationError;
use ValidationError::Invalid;
use std::collections::BTreeMap;

pub(crate) fn validate(bytes: &[u8], max_document: u64) -> Result<(), ValidationError> {
    let cap = (MAX_METADATA_XML as u64).min(max_document);
    let collect = BTreeMap::from([("[Content_Types].xml", cap), ("_rels/.rels", cap)]);
    let mut package = BoundedZip::scan(bytes, max_document, max_document, &collect, |_| Ok(()))?;
    let types = package.collected("[Content_Types].xml").ok_or(Invalid("missing DOCX content types"))?;
    let rels = package.collected("_rels/.rels").ok_or(Invalid("missing DOCX root relationships"))?;
    let main = docx_xml_validation::validate_metadata(types, rels, &package.files)?;
    let main_xml = package.read_member(&main.path, MAX_MAIN_XML as u64)?;
    docx_xml_validation::validate_main_xml(&main_xml, main.namespace)
}
