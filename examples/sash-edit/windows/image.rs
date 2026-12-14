//! Check the authorized intervals against the original byte stream.
//! Never transcode an unchanged span or normalize a line ending.
use encoding_rs::{Encoding, GBK, UTF_16BE, UTF_16LE, UTF_8};
use sash_agent::search::{hash, MAX_FILE};
use std::borrow::Cow;

#[derive(serde::Deserialize)]
pub(super) struct Target {
    pub(super) path: String,
    pub(super) before_sha256: String,
    pub(super) ranges: Vec<[usize; 2]>,
    encoding: String,
    replacement_hex: String,
    after_sha256: String,
}

fn decode<'a>(codec: &'static Encoding, bytes: &'a [u8]) -> Result<Cow<'a, str>, &'static str> {
    // encoding_rs also accepts GB18030 four-byte sequences in its GBK decoder.
    if codec == GBK {
        let mut rest = bytes;
        while !rest.is_empty() {
            rest = match rest {
                [0..=0x80, tail @ ..] => tail,
                [0x81..=0xfe, 0x40..=0x7e | 0x80..=0xfe, tail @ ..] => tail,
                _ => return Err("invalid_gbk"),
            };
        }
    }
    codec
        .decode_without_bom_handling_and_without_replacement(bytes)
        .ok_or("invalid_encoding")
}

impl Target {
    pub(super) fn project(
        &self,
        source: &[u8],
        old: &str,
        new: &str,
    ) -> Result<Vec<u8>, &'static str> {
        let codec = match self.encoding.as_str() {
            "utf-8" => UTF_8,
            "gbk" => GBK,
            "utf-16le" => UTF_16LE,
            "utf-16be" => UTF_16BE,
            _ => return Err("unsupported_encoding"),
        };
        let hex = &self.replacement_hex;
        if hex.is_empty()
            || !hex.len().is_multiple_of(2)
            || !hex
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        {
            return Err("replacement_encoding");
        }
        let replacement = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| "replacement_encoding"))
            .collect::<Result<Vec<_>, _>>()?;
        if decode(codec, &replacement)? != new {
            return Err("replacement_encoding");
        }
        if self.ranges.is_empty() {
            return Err("empty_target");
        }

        let mut output = Vec::with_capacity(source.len());
        let mut cursor = 0;
        for &[start, end] in &self.ranges {
            if start < cursor || end <= start || end > source.len() {
                return Err("invalid_range");
            }
            let gap = &source[cursor..start];
            decode(codec, gap)?;
            if decode(codec, &source[start..end])? != old {
                return Err("old_literal_mismatch");
            }
            if output.len() + gap.len() + replacement.len() > MAX_FILE as usize {
                return Err("result_too_large");
            }
            output.extend_from_slice(gap);
            output.extend_from_slice(&replacement);
            cursor = end;
        }
        let tail = &source[cursor..];
        decode(codec, tail)?;
        if output.len() + tail.len() > MAX_FILE as usize {
            return Err("result_too_large");
        }
        output.extend_from_slice(tail);
        if hash(&output) != self.after_sha256 {
            return Err("projection_mismatch");
        }
        Ok(output)
    }
}
