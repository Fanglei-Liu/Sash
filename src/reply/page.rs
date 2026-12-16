//! Choose the same number of lines on each path, including the full
//! review and Git inventory in the wire budget. No second filesystem read.
use super::CliJson;
use sash_agent::read;
use serde_json::{json, Value};

impl CliJson {
    // Count the contents of a JSON string, without its surrounding quotes.
    fn text_len(self, s: &str) -> usize {
        let utf8 = read::json_bytes(s);
        if matches!(self, Self::Ascii) && !s.is_ascii() {
            utf8 + s
                .chars()
                .filter(|c| !c.is_ascii())
                .map(|c| 6 * c.len_utf16() - c.len_utf8())
                .sum::<usize>()
        } else {
            utf8
        }
    }

    pub(crate) fn page(self, mut data: Value, exit: u8, limit: usize) -> (String, u8) {
        data["cli_exit"] = json!(exit);
        let mut wire = self.encode(&data);
        if wire.len() > limit && super::omit_text_check(&mut data) {
            wire = self.encode(&data);
        }
        if wire.len() <= limit {
            return (wire, exit);
        }
        let mut required = wire.len();
        let read = if data.get("read").is_some() {
            &mut data["read"]
        } else {
            &mut data
        };
        if let Some(items) = read.get_mut("items").and_then(Value::as_array_mut) {
            // Remove the last row from the longest paths together. Only the
            // text, end and next_line change. A final null can be shorter
            // than a large line number, so do not assume monotone wire sizes.
            let height = items.iter().map(lines).max().unwrap_or(0);
            for n in (2..=height).rev() {
                for item in items.iter_mut().filter(|v| lines(v) == n) {
                    required = self.pop_line(item, required);
                }
                if required <= limit {
                    break;
                }
            }
        }
        let wire = self.encode(&data);
        debug_assert_eq!(wire.len(), required);
        if wire.len() <= limit {
            return (wire, exit);
        }

        // Never send a partial proposal, drop Git rows or claim that an
        // empty first page made progress. Errors take precedence over gaps.
        let code = exit.max(2);
        let mut error = json!({
            "schema_version":1, "cli_exit":code, "complete":false,
            "error":"page_too_small", "required_bytes":wire.len(),
            "source_cli_exit":exit,
            "hint":"Increase --page-bytes or request fewer paths. Stop before writing."
        });
        for part in ["read", "changes"] {
            if let Some(n) = data[part]["cli_exit"].as_u64() {
                error[format!("{part}_cli_exit")] = json!(n);
            }
        }
        let id = [&data["proposal"]["id"], &data["id"], &data["baseline_id"]]
            .into_iter()
            .find_map(Value::as_str);
        if let Some(id) =
            id.filter(|id| id.len() == 25 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
        {
            error["baseline_id"] = json!(id);
        }
        let wire = self.encode(&error);
        debug_assert!(wire.len() <= limit);
        (wire, code)
    }

    fn pop_line(self, item: &mut Value, bytes: usize) -> usize {
        let end = item["end"].as_u64().unwrap();
        let next = item["next_line"].as_u64().map_or(4, digits); // null
        let Value::String(text) = &mut item["text"] else {
            unreachable!()
        };
        // Keep CRLF intact. An unterminated last line can end in any UTF-8 byte.
        let split = text.as_bytes()[..text.len() - 1]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
        let removed = self.text_len(&text[split..]);
        text.truncate(split);
        item["end"] = json!(end - 1);
        item["next_line"] = json!(end);
        // The previous end is now the continuation, so its digit count cancels.
        bytes - removed - next + digits(end - 1)
    }
}

fn digits(n: u64) -> usize {
    n.ilog10() as usize + 1
}

fn lines(item: &Value) -> u64 {
    item["end"].as_u64().unwrap() - (item["start"].as_u64().unwrap() - 1)
}
