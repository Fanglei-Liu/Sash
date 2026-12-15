//! Optional whole-file text from the writer's verification scan. This buffer
//! is transient, separate from the saved snapshot and any search excerpts.
use super::{json_bytes, reserved, MAX_FILES, MAX_PATH_BYTES};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Only explicit write targets can contribute text. The writer must still
/// bind the final receipt to its approved paths before emitting any of it.
pub struct Written {
    files: BTreeMap<String, Option<Value>>,
    remaining: Option<usize>,
}

impl Written {
    /// Maximum complete ASCII JSON response that can include file text.
    pub const MAX_REPLY: usize = 16 * 1024;

    /// Validate before opening any write target. Use the same reserved
    /// components and request budgets as a guarded read.
    pub fn new(paths: &[String]) -> Result<Self, &'static str> {
        if !(1..=MAX_FILES).contains(&paths.len()) {
            return Err("read_written_file_limit");
        }
        let mut files = BTreeMap::new();
        let mut budget = MAX_PATH_BYTES;
        for path in paths {
            if path.len() > budget
                || path.split(['/', '\\']).any(reserved)
                || crate::scope::relative(path).as_deref() != Ok(path.as_str())
                || path.is_empty()
                || files.insert(path.clone(), None).is_some()
            {
                return Err("invalid_read_written_path");
            }
            budget = budget
                .checked_sub(json_bytes(path))
                .ok_or("invalid_read_written_path")?;
        }
        Ok(Self {
            files,
            remaining: Some(Self::MAX_REPLY),
        })
    }

    pub(crate) fn observe(&mut self, path: &str, encoding: &str, sha256: &str, text: &str) {
        let Some(slot) = self.files.get_mut(path) else {
            return;
        };
        // The wire form can only be larger. Avoid copying a large file even
        // temporarily. The writer checks the final escaped size separately.
        self.remaining = self.remaining.and_then(|n| n.checked_sub(text.len()));
        if self.remaining.is_some() {
            *slot = Some(json!({
                "path":path, "encoding":encoding, "sha256":sha256, "text":text,
            }));
        }
    }

    pub(crate) fn finish(self, changed: &[&str], id: &str) -> Result<Value, String> {
        if !self
            .files
            .keys()
            .map(String::as_str)
            .eq(changed.iter().copied())
        {
            return Err("read_written_mismatch".into());
        }
        if self.remaining.is_none() {
            return Ok(json!({"id":id, "complete":false, "reason":"output_limit"}));
        }
        let items = self
            .files
            .into_values()
            .collect::<Option<Vec<_>>>()
            .ok_or("read_written_incomplete")?;
        Ok(json!({"id":id, "complete":true, "items":items}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_text_is_limited_to_literal_readable_names() {
        for name in [
            "",
            "../x",
            "./x",
            ".Git/x",
            "a/.local/x",
            ".Sash/key",
            "a//x",
        ] {
            assert!(Written::new(&[name.into()]).is_err(), "{name}");
        }
        assert!(Written::new(&["x".into(), "x".into()]).is_err());
        assert!(Written::new(&["x".repeat(MAX_PATH_BYTES), "b".into()]).is_err());
        let paths: Vec<_> = (0..=MAX_FILES).map(|n| n.to_string()).collect();
        assert!(Written::new(&paths[..MAX_FILES]).is_ok());
        assert!(Written::new(&paths).is_err());
    }

    #[test]
    fn whole_text_requires_a_matching_set_and_fits_as_a_unit() {
        let new = || Written::new(&["b".into(), "a".into()]).unwrap();
        let changed = ["a", "b"];
        assert!(new().finish(&changed, "id").is_err());
        let mut text = new();
        text.observe("other", "utf-8", "other", &"z".repeat(Written::MAX_REPLY));
        text.observe("a", "utf-8", "one", "hello");
        text.observe("b", "gbk", "two", "世界");
        assert_eq!(
            text.finish(&changed, "id").unwrap(),
            json!({
                "id":"id","complete":true,"items":[
                    {"path":"a","encoding":"utf-8","sha256":"one","text":"hello"},
                    {"path":"b","encoding":"gbk","sha256":"two","text":"世界"}
                ]
            })
        );
        let mut overflow = new();
        overflow.observe("a", "utf-8", "one", "a");
        overflow.observe("b", "utf-8", "two", &"b".repeat(Written::MAX_REPLY));
        assert_eq!(
            overflow.finish(&changed, "id").unwrap(),
            json!({"id":"id","complete":false,"reason":"output_limit"})
        );
        assert!(new().finish(&["a"], "id").is_err());
    }
}
