//! Completion-envelope checks for freshly generated PDFs, not a general PDF
//! reader, object/stream validator, renderer, or sanitizer. The pinned native
//! Writer exports tested here all use an ordinary classic cross-reference
//! table. Other cross-reference forms need native compatibility evidence
//! before being adopted as generated-output authority.

use crate::validation_error::ValidationError;
use ValidationError::{Invalid, Limit};

const MAX_XREF_ENTRIES: u64 = 1_000_000;

fn whitespace(byte: u8) -> bool {
    matches!(byte, 0 | b'\t' | b'\n' | b'\r' | b' ' | 0x0c)
}

fn trim_end(mut bytes: &[u8]) -> &[u8] {
    while bytes.last().is_some_and(|b| whitespace(*b)) {
        bytes = &bytes[..bytes.len() - 1];
    }
    bytes
}

fn trim(mut bytes: &[u8]) -> &[u8] {
    while bytes.first().is_some_and(|b| whitespace(*b)) {
        bytes = &bytes[1..];
    }
    trim_end(bytes)
}

fn last_line(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let bytes = trim_end(bytes);
    let index = bytes.iter().rposition(|b| matches!(b, b'\r' | b'\n'))?;
    Some((&bytes[..index], trim(&bytes[index + 1..])))
}

fn next_line<'a>(remaining: &mut &'a [u8]) -> Option<&'a [u8]> {
    while !remaining.is_empty() {
        let end = remaining.iter().position(|b| matches!(b, b'\r' | b'\n')).unwrap_or(remaining.len());
        let line = trim(&remaining[..end]);
        *remaining = if end == remaining.len() { &[] } else { &remaining[end + 1..] };
        if !line.is_empty() {
            return Some(line);
        }
    }
    None
}

fn decimal(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    bytes.iter().try_fold(0_u64, |number, digit| number.checked_mul(10)?.checked_add(u64::from(*digit - b'0')))
}

fn fields(line: &[u8]) -> impl Iterator<Item = &[u8]> {
    line.split(|b| whitespace(*b)).filter(|part| !part.is_empty())
}

/// No allocations or recursion. Check a complete version header, final
/// completion record, and the classic table it names. Never repair or infer
/// a different table in the generated output.
pub(crate) fn validate(bytes: &[u8], max_document: u64) -> Result<(), ValidationError> {
    if bytes.len() as u64 > max_document {
        return Err(Limit("PDF byte limit"));
    }
    let header = bytes.get(..9).ok_or(Invalid("missing complete PDF header"))?;
    if !header.starts_with(b"%PDF-")
        || !(header[5] == b'1' && header[6] == b'.' && (b'0'..=b'7').contains(&header[7]) || &header[5..8] == b"2.0")
        || !matches!(header[8], b'\r' | b'\n')
    {
        return Err(Invalid("missing complete PDF header"));
    }
    let (before_eof, eof) = last_line(bytes).ok_or(Invalid("missing final PDF completion record"))?;
    let (before_offset, offset) = last_line(before_eof).ok_or(Invalid("missing final PDF completion record"))?;
    let (before_keyword, keyword) = last_line(before_offset).ok_or(Invalid("missing final PDF completion record"))?;
    if eof != b"%%EOF" || keyword != b"startxref" {
        return Err(Invalid("missing final PDF completion record"));
    }
    let offset = decimal(offset)
        .and_then(|value| usize::try_from(value).ok())
        .filter(|offset| *offset >= header.len() && *offset < before_keyword.len())
        .ok_or(Invalid("invalid PDF cross-reference offset"))?;
    let mut table = &bytes[offset..before_keyword.len()];
    if !table.starts_with(b"xref") || next_line(&mut table) != Some(b"xref") {
        return Err(Invalid("unsupported or misplaced generated PDF cross-reference table"));
    }
    let mut entries = 0_u64;
    let mut in_use = false;
    loop {
        let line = next_line(&mut table).ok_or(Invalid("missing PDF trailer"))?;
        if line == b"trailer" {
            let trailer = trim(table);
            if entries == 0 || !in_use || trailer.len() <= 4 || !trailer.starts_with(b"<<") || !trailer.ends_with(b">>") {
                return Err(Invalid("incomplete PDF cross-reference trailer"));
            }
            return Ok(());
        }
        let mut subsection = fields(line);
        let first = subsection.next().and_then(decimal).ok_or(Invalid("invalid PDF cross-reference subsection"))?;
        let count = subsection.next().and_then(decimal).filter(|count| *count > 0).ok_or(Invalid("invalid PDF cross-reference subsection"))?;
        if subsection.next().is_some() || first.checked_add(count).is_none() {
            return Err(Invalid("invalid PDF cross-reference subsection"));
        }
        entries = entries.checked_add(count).filter(|total| *total <= MAX_XREF_ENTRIES).ok_or(Limit("PDF cross-reference entry limit"))?;
        for _ in 0..count {
            let row = next_line(&mut table).ok_or(Invalid("truncated PDF cross-reference table"))?;
            let mut entry = fields(row);
            let position = entry.next().filter(|value| value.len() == 10).and_then(decimal).ok_or(Invalid("invalid PDF cross-reference entry"))?;
            let _generation = entry
                .next()
                .filter(|value| value.len() == 5)
                .and_then(decimal)
                .filter(|generation| *generation <= 65535)
                .ok_or(Invalid("invalid PDF cross-reference entry"))?;
            match entry.next() {
                Some(b"n") if position > 0 && position < offset as u64 => in_use = true,
                Some(b"f") => {}
                _ => return Err(Invalid("invalid PDF cross-reference entry")),
            }
            if entry.next().is_some() {
                return Err(Invalid("invalid PDF cross-reference entry"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIMPLE: &[u8] = include_bytes!("../tests/fixtures/native-simple.pdf");

    #[test]
    fn actual_native_writer_completion_envelopes() {
        for pdf in [
            SIMPLE,
            include_bytes!("../tests/fixtures/native-tables.pdf").as_slice(),
            include_bytes!("../tests/fixtures/native-sections.pdf").as_slice(),
            include_bytes!("../tests/fixtures/fake-simple.pdf").as_slice(),
        ] {
            assert_eq!(validate(pdf, pdf.len() as u64), Ok(()));
            assert!(matches!(validate(pdf, pdf.len() as u64 - 1), Err(Limit(_))));
            for prefix in [0, 8, pdf.len() / 2, pdf.len() - 6] {
                assert!(matches!(validate(&pdf[..prefix], pdf.len() as u64), Err(Invalid(_))));
            }
        }
    }

    #[test]
    fn ordinary_completion_record_offset_and_line_ending() {
        let (before_eof, _) = last_line(SIMPLE).expect("EOF");
        let (before_offset, old) = last_line(before_eof).expect("offset");
        let offset = decimal(old).expect("native offset");
        let mut changed = before_offset.to_vec();
        changed.extend_from_slice(format!("\n{}\n%%EOF\n", offset + 1).as_bytes());
        assert!(matches!(validate(&changed, changed.len() as u64), Err(Invalid(_))));

        // The table starts at the same offset and the referenced object body
        // bytes are unchanged. CRLF rows omit the optional space before LF.
        let offset = usize::try_from(offset).expect("native offset fits");
        let mut crlf = SIMPLE[..offset].to_vec();
        for line in SIMPLE[offset..].strip_suffix(b"\n").expect("final LF").split(|b| *b == b'\n') {
            crlf.extend_from_slice(line.strip_suffix(b" ").unwrap_or(line));
            crlf.extend_from_slice(b"\r\n");
        }
        crlf.extend_from_slice(b" \t\r\n");
        assert_eq!(validate(&crlf, crlf.len() as u64), Ok(()));
    }
}
