use super::{enumerate_with, git_command, Access, FirstRead, Globs, Issue, Listing, Scope};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn checkout() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let git = |args: &[&str]| {
        let output = git_command(&root)
            .unwrap()
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "NUL")
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    };
    git(&["init", "-q", "--template="]);
    fs::create_dir(root.join("first")).unwrap();
    fs::create_dir(root.join("last")).unwrap();
    for i in 0..256 {
        let dir = if i < 248 { "first" } else { "last" };
        fs::write(root.join(dir).join(format!("item{i:03}")), b"ok").unwrap();
    }
    git(&["add", "-f", "--", "first", "last"]);
    (temp, root)
}

// All read budgets stop long before this directory. No outstanding leaf
// read can prevent a rename and give a false positive for parent protection.
fn can_move_tail(root: &Path) -> bool {
    let last = root.join("last");
    let moved = root.join("moved");
    match fs::rename(&last, &moved) {
        Ok(()) => {
            fs::rename(moved, last).unwrap();
            true
        }
        Err(error) => {
            assert!(matches!(error.raw_os_error(), Some(5 | 32)), "{error}");
            false
        }
    }
}

fn scan(
    root: &Path,
    access: Access,
    max_file: u64,
    limit: usize,
    mut inspect: impl FnMut(usize, &str, Result<Vec<u8>, String>),
) -> Listing {
    let mut accepted = 0;
    let read = FirstRead {
        max_files: 256,
        max_file,
        allowance: limit,
        accept: &mut |path, result| {
            accepted += 1;
            inspect(accepted, path, result);
            limit - accepted
        },
    };
    let listing = enumerate_with(
        root,
        Scope::Tracked,
        &[],
        &Globs::default(),
        Some(read),
        access,
    )
    .unwrap();
    assert_eq!(accepted, limit);
    assert!(listing.index_sha256.is_some());
    assert!(can_move_tail(root));
    listing
}

#[test]
fn only_writer_holds_parents_after_24_small_reads_and_releases_at_budget_stop() {
    let (_temp, root) = checkout();
    fs::remove_file(root.join("last/item255")).unwrap();
    for access in [Access::Shared, Access::Writer] {
        let listing = scan(&root, access, 2, 30, |n, path, result| {
            assert_eq!(path, format!("first/item{:03}", n - 1));
            assert_eq!(result.unwrap(), b"ok");
            if matches!(n, 1 | 23..=25 | 30) {
                assert_eq!(can_move_tail(&root), access == Access::Shared || n < 24);
            }
        });
        assert_eq!(listing.files.len(), 255);
        assert_eq!(
            listing.issues,
            [Issue {
                path: "last/item255".into(),
                reason: "not_found".into(),
            }]
        );
    }
}

#[test]
fn large_read_or_read_error_ends_parent_reuse_for_the_entire_scan() {
    let (_temp, root) = checkout();
    // Interrupt the warmup or put the interruption beyond the largest
    // outstanding group. Leave at least 24 successful small reads after it.
    for (at, size, max) in [(1, 3, 2), (65, 65536, 65536), (65, 3, 2)] {
        let target = root.join(format!("first/item{:03}", at - 1));
        let data = vec![b'x'; size];
        fs::write(&target, &data).unwrap();
        let listing = scan(&root, Access::Writer, max, 100, |n, path, result| {
            assert_eq!(path, format!("first/item{:03}", n - 1));
            if n == at {
                if max == 2 {
                    assert_eq!(result.unwrap_err(), "too_large");
                } else {
                    assert_eq!(result.unwrap(), data);
                }
            } else {
                assert_eq!(result.unwrap(), b"ok");
            }
            if matches!(n, 24 | 25 | 65 | 89 | 100) {
                assert_eq!(can_move_tail(&root), n >= at);
            }
        });
        assert!(listing.issues.is_empty());
        assert_eq!(listing.files.len(), 256);
        fs::write(target, b"ok").unwrap();
    }
}

#[test]
fn wrong_case_and_directory_remain_listing_errors_during_writer_scan() {
    let (_temp, root) = checkout();
    let original = root.join("first/item064");
    let middle = root.join("middle");
    fs::rename(&original, &middle).unwrap();
    fs::rename(middle, root.join("first/ITEM064")).unwrap();
    let reason = if original.is_file() {
        "ambiguous_git_path"
    } else {
        "not_found"
    };
    let directory = root.join("first/item065");
    fs::remove_file(&directory).unwrap();
    fs::create_dir(directory).unwrap();
    let listing = scan(&root, Access::Writer, 2, 100, |n, path, result| {
        let index = if n <= 64 { n - 1 } else { n + 1 };
        assert_eq!(path, format!("first/item{index:03}"));
        assert_eq!(result.unwrap(), b"ok");
        if matches!(n, 24 | 65 | 89 | 100) {
            assert_eq!(can_move_tail(&root), n >= 65);
        }
    });
    assert_eq!(listing.files.len(), 254);
    assert_eq!(
        listing.issues,
        [
            Issue {
                path: "first/item064".into(),
                reason: reason.into(),
            },
            Issue {
                path: "first/item065".into(),
                reason: "not_regular_file".into(),
            },
        ]
    );
}
