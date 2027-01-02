//! Bounded RTF envelope verification for newly exported bytes.
//! Not an RTF reader, sanitizer, charset/Unicode decoder, or object validator.
//! No allocations, recursion, extraction, or execution: scan each byte once.
const ROOT: &[u8] = b"{\\rtf1";
pub(crate) const MAX_DEPTH: usize = 1024;

use crate::validation_error::ValidationError;

fn whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// Accept the RTF1 root and structurally balanced groups/control tokens.
/// Exact lowercase `bin` controls use a nonnegative decimal length; their
/// payload is raw bytes, not a nested RTF stream. All other control words,
/// symbols, and ordinary bytes remain opaque to this validator.
pub(crate) fn validate(bytes: &[u8], max_document: u64) -> Result<(), ValidationError> {
    use ValidationError::{Invalid, Limit};
    if bytes.len() as u64 > max_document {
        return Err(Limit("RTF byte limit"));
    }
    if !bytes.starts_with(ROOT) || bytes.get(ROOT.len()).is_none_or(|b| b.is_ascii_alphanumeric()) {
        return Err(Invalid("missing exact RTF1 root header"));
    }
    let mut i = ROOT.len();
    let mut depth = 1_usize;
    while let Some(&byte) = bytes.get(i) {
        i += 1;
        match byte {
            b'{' => {
                if depth == MAX_DEPTH {
                    return Err(Limit("RTF group depth limit"));
                }
                depth += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return if bytes[i..].iter().copied().all(whitespace) { Ok(()) } else { Err(Invalid("trailing data after RTF root")) };
                }
            }
            b'\\' => {
                let next = *bytes.get(i).ok_or(Invalid("truncated RTF control"))?;
                if next == b'\'' {
                    // Exactly two hexadecimal digits after the quote.
                    if !bytes.get(i + 1..i + 3).is_some_and(|s| s.iter().all(u8::is_ascii_hexdigit)) {
                        return Err(Invalid("malformed RTF hexadecimal escape"));
                    }
                    i += 3;
                } else if next.is_ascii_alphabetic() {
                    let start = i;
                    while bytes.get(i).is_some_and(u8::is_ascii_alphabetic) {
                        i += 1;
                    }
                    let binary = &bytes[start..i] == b"bin";
                    // A minus is a numeric sign only when a digit follows.
                    // Other delimiters remain opaque text, except one ASCII
                    // space, which is consumed by the control word.
                    let negative = bytes.get(i) == Some(&b'-') && bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
                    if binary && negative {
                        return Err(Invalid("invalid RTF binary length"));
                    }
                    if negative {
                        i += 1;
                    }
                    let digits = i;
                    let mut length = 0_usize;
                    while let Some(&d) = bytes.get(i).filter(|b| b.is_ascii_digit()) {
                        if binary {
                            length = length
                                .checked_mul(10)
                                .and_then(|n| n.checked_add(usize::from(d - b'0')))
                                .ok_or(Limit("RTF binary length overflow"))?;
                        }
                        i += 1;
                    }
                    if binary && i == digits {
                        return Err(Invalid("invalid RTF binary length"));
                    }
                    if bytes.get(i) == Some(&b' ') {
                        i += 1;
                    }
                    if binary {
                        if length as u64 > max_document {
                            return Err(Limit("RTF binary length limit"));
                        }
                        i = i.checked_add(length).filter(|&end| end <= bytes.len()).ok_or(Invalid("truncated RTF binary payload"))?;
                    }
                } else {
                    // Escaped braces/backslashes and all other non-word control
                    // symbols consume exactly one byte; not group delimiters.
                    i += 1;
                }
            }
            _ => {}
        }
    }
    Err(Invalid("unterminated RTF root"))
}

#[cfg(test)]
mod tests {
    use super::*;
    const CAP: u64 = 512 * 1024 * 1024;
    fn valid(bytes: &[u8]) {
        assert_eq!(validate(bytes, CAP), Ok(()), "{bytes:?}");
    }
    fn invalid(bytes: &[u8]) {
        assert!(matches!(validate(bytes, CAP), Err(ValidationError::Invalid(_))), "{bytes:?}");
    }

    #[test]
    fn tracked_rtf_and_opaque_controls() {
        valid(include_bytes!("../../../sample/p0/hello.rtf"));
        valid(include_bytes!("../../../fixtures/doc-fidelity/basic-text.rtf"));
        for bytes in [
            br"{\rtf1}".as_slice(),
            br"{\rtf1\ansi\uc1\u-32768?\u65?\'e9\'Ff\unknown123\unknown-45{\*\future data}\{\}\\\~\_\-}",
            b"{\\rtf1 raw \x80\xff} \t\r\n\x0b\x0c",
            br"{\rtf1\unknown9999999999999999999999999999999\unknown-0\BIN7 x}",
            br"{\rtf1\foo-opaque}",
        ] {
            valid(bytes);
        }
    }

    #[test]
    fn binary_payload_is_exact_opaque_bytes() {
        // Payload includes close/open, backslash and malformed hex-looking bytes.
        let raw = b"}{\\'Z!\0\xff";
        assert_eq!(raw.len(), 8);
        let document = [br"{\rtf1\bin8 ".as_slice(), raw, br"{\bin0}\bin3abc}"].concat();
        valid(&document);
        valid(br"{\rtf1\bin3  x }"); // one delimiter space, then three data bytes.
        valid(br"{\rtf1\bin0}");
        // The apparent close is inside the one-byte payload, so root is unclosed.
        invalid(br"{\rtf1\bin1}");
        invalid(br"{\rtf1\bin5 abc}");
        invalid(br"{\rtf1\bin}");
        invalid(br"{\rtf1\bin-1 x}");
        invalid(br"{\rtf1\bin-0 }");
        invalid(br"{\rtf1\bin+2 ab}");
        assert!(matches!(validate(br"{\rtf1\bin9999999999999999999999999999999}", CAP), Err(ValidationError::Limit(_))));
        assert!(matches!(validate(br"{\rtf1\bin513}", 512), Err(ValidationError::Limit("RTF binary length limit"))));
    }

    #[test]
    fn exact_root_and_escape_errors() {
        for bytes in [
            b"".as_slice(),
            b"{",
            br"{\rtf",
            br"{\rtf0}",
            br"{\rtf10}",
            br"{\rtf1evil}",
            br"{\RTF1}",
            br" {\rtf1}",
            b"\xef\xbb\xbf{\\rtf1}",
            br"{\rtf1",
            br"{\rtf1{}}}",
            br"{\rtf1}{\rtf1}",
            br"{\rtf1}oops",
            br"{\rtf1}\par",
            b"{\\rtf1\\",
            br"{\rtf1\}",
            br"{\rtf1\'A}",
            br"{\rtf1\'XY}",
            br"{\rtf1\'0G}",
            b"{\\rtf1}\0",
            br"{\rtf1{\{}}}",
        ] {
            invalid(bytes);
        }
        valid(br"{\rtf1{\{}}");
    }

    #[test]
    fn byte_and_depth_caps() {
        let good = br"{\rtf1 x}";
        assert_eq!(validate(good, good.len() as u64), Ok(()));
        assert_eq!(validate(good, good.len() as u64 - 1), Err(ValidationError::Limit("RTF byte limit")));
        let mut deep = ROOT.to_vec();
        deep.extend(std::iter::repeat_n(b'{', MAX_DEPTH - 1));
        deep.extend(std::iter::repeat_n(b'}', MAX_DEPTH));
        valid(&deep);
        deep.insert(ROOT.len(), b'{');
        deep.push(b'}');
        assert_eq!(validate(&deep, CAP), Err(ValidationError::Limit("RTF group depth limit")));
    }
}
