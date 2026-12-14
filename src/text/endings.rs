//! Diagnostic only. Converting the observed file in memory must reproduce
//! the expected digest for the entire file, including BOM and final newline.
use super::Encoding;
use sha2::{Digest, Sha256};

pub(crate) fn matches_after_conversion(
    raw: &[u8],
    requested: &str,
    expected: &str,
) -> Option<&'static str> {
    // The scan already validated these bytes. Match complete code units so
    // a 0D 0A pair inside a single UTF-16 character is never a line break.
    match Encoding::detect(raw, requested).ok()?.0 {
        Encoding::Utf8 | Encoding::Gbk => compare(raw, [13], [10], expected),
        Encoding::Utf16Le => compare(raw, [13, 0], [10, 0], expected),
        Encoding::Utf16Be => compare(raw, [0, 13], [0, 10], expected),
    }
}

fn compare<const N: usize>(
    raw: &[u8],
    cr: [u8; N],
    lf: [u8; N],
    expected: &str,
) -> Option<&'static str> {
    let (units, remainder) = raw.as_chunks::<N>();
    if !remainder.is_empty() {
        return None;
    }
    let mut to_lf = Sha256::new();
    let mut to_crlf = Sha256::new();
    let (mut lf_start, mut crlf_start) = (0, 0);
    for (i, unit) in units.iter().enumerate() {
        if *unit != lf {
            continue;
        }
        let offset = i * N;
        if i > 0 && units[i - 1] == cr {
            to_lf.update(&raw[lf_start..offset - N]);
            lf_start = offset;
        } else {
            to_crlf.update(&raw[crlf_start..offset]);
            to_crlf.update(cr);
            // Advance past LF so a leading LF also marks a change.
            to_crlf.update(lf);
            crlf_start = offset + N;
        }
    }
    let matches = |mut hash: Sha256, start: usize| {
        if start == 0 {
            return false;
        }
        hash.update(&raw[start..]);
        format!("{:x}", hash.finalize()) == expected
    };
    if matches(to_lf, lf_start) {
        Some("crlf_to_lf")
    } else if matches(to_crlf, crlf_start) {
        Some("lf_to_crlf")
    } else {
        None
    }
}

#[test]
fn compare_in_whole_code_units_and_preserve_arbitrary_octets() {
    use crate::search::hash;
    let check =
        |raw: &[u8], codec: &str, goal: &[u8]| matches_after_conversion(raw, codec, &hash(goal));
    assert_eq!(
        check(b"\xd6\xd0\r\n", "gbk", b"\xd6\xd0\n"),
        Some("crlf_to_lf")
    );
    assert_eq!(
        check(b"\n\0A\0", "utf-16le", b"\r\0\n\0A\0"),
        Some("lf_to_crlf")
    );
    assert_eq!(check(b"\r\nA\0", "utf-16le", b"\nA\0"), None);
    assert_eq!(check(b"\r\n\r", "auto", b"\n"), None);
    assert_eq!(check(b"\n\r\n", "auto", b"\r\n\r\n"), Some("lf_to_crlf"));
    assert_eq!(check(b"\r\n\r\n", "auto", b"\n\r\n"), None);
    assert_eq!(check(b"\n\n", "auto", b"\n\n"), None);
}
