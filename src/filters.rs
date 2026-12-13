//! File selection is independent of shell expansion and Git pathspecs.
//! Only canonical workspace-relative names reach the matcher.
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};

#[derive(Default)]
pub(crate) struct Globs {
    files: Option<GlobSet>,
    // The literal directory prefix and maximum directory depth let us
    // rule out unrelated directories before inspecting their metadata.
    roots: Vec<(String, usize)>,
}

impl Globs {
    pub(crate) fn compile(patterns: &[String]) -> Result<Self, String> {
        if patterns.is_empty() {
            return Ok(Self::default());
        }
        if patterns.len() > 64 || patterns.iter().map(String::len).sum::<usize>() > 16384 {
            return Err("query_out_of_bounds".into());
        }
        let mut roots = vec![];
        let mut builder = GlobSetBuilder::new();
        for item in patterns {
            let pattern = item.strip_prefix("./").unwrap_or(item);
            if item.len() > 4096
                || pattern.starts_with('!')
                || pattern.contains(['\\', ':', '\0'])
                || pattern.split('/').any(|s| matches!(s, "" | "." | ".."))
            {
                return Err("invalid_glob".into());
            }
            let glob = if item.contains('/') {
                pattern.to_owned()
            } else {
                format!("**/{pattern}")
            };
            let mut prefix = Vec::new();
            if let Some((dir, _)) = glob.rsplit_once('/') {
                for part in dir.split('/') {
                    if part.contains(['*', '?', '[', '{']) {
                        break;
                    }
                    prefix.push(part);
                }
            }
            // A negated character class can also consume a separator.
            let depth = if glob.contains("**") || glob.contains('[') {
                usize::MAX
            } else {
                glob.matches('/').count()
            };
            roots.push((prefix.join("/"), depth));
            builder.add(
                GlobBuilder::new(&glob)
                    .literal_separator(true)
                    .backslash_escape(false)
                    .build()
                    .map_err(|_| "invalid_glob")?,
            );
        }
        Ok(Self {
            files: Some(builder.build().map_err(|_| "invalid_glob")?),
            roots,
        })
    }

    pub(crate) fn matches(&self, path: &str) -> bool {
        self.files.as_ref().is_none_or(|set| set.is_match(path))
    }

    // A directory need not match a file glob. Prune only when we can
    // prove that none of its descendants could match.
    pub(crate) fn can_descend(&self, path: &str) -> bool {
        if self.files.is_none() {
            return true;
        }
        let depth = path.matches('/').count() + 1;
        self.roots.iter().any(|(prefix, max)| {
            depth <= *max
                && (prefix.is_empty()
                    || path == prefix
                    || path
                        .strip_prefix(prefix)
                        .is_some_and(|s| s.starts_with('/'))
                    || prefix
                        .strip_prefix(path)
                        .is_some_and(|s| s.starts_with('/')))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basename_and_rooted_patterns_have_distinct_depths() {
        let f = Globs::compile(&["*.rs".into(), "docs/agent*.txt".into()]).unwrap();
        for name in [
            "src/main.rs",
            ".hidden.rs",
            "docs/agent-cli.txt",
            "中文/a.rs",
        ] {
            assert!(f.matches(name), "{name}");
        }
        for name in ["main.RS", "docs/sub/agent.txt", "other/agent.txt"] {
            assert!(!f.matches(name), "{name}");
        }
        let f = Globs::compile(&["./*.txt".into(), "docs/a/**/*.rs".into()]).unwrap();
        assert!(f.matches("one.txt") && !f.matches("docs/one.txt"));
        assert!(f.matches("docs/a/file.rs") && f.matches("docs/a/b/file.rs"));
        assert!(f.can_descend("docs") && f.can_descend("docs/a/b"));
        assert!(!f.can_descend("docs/a2") && !f.can_descend("other"));
        let f = Globs::compile(&["docs/*.txt".into()]).unwrap();
        assert!(f.can_descend("docs") && !f.can_descend("docs/archive"));
    }

    #[test]
    fn invalid_globs_are_errors_not_wider_searches() {
        for bad in [
            "", "/", "../x", "src/../x", "C:/src/*", r"src\*", "!*.rs", "a//b", "[", ".",
        ] {
            assert!(Globs::compile(&[bad.into()]).is_err(), "{bad}");
        }
        assert!(Globs::compile(&vec!["*.rs".into(); 65]).is_err());
        assert!(Globs::compile(&vec!["a".repeat(4096); 5]).is_err());
    }
}
