//! A keep list chosen after find applies to original lines and hits for one check only.
use serde_json::{json, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn workspace() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    (temp, root)
}

fn call(root: &Path, args: &[&str], code: i32) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_sash"))
        .current_dir(root)
        .env("SASH_STATE_DIR", root.parent().unwrap().join("state"))
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
    let data: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(data["cli_exit"], code);
    if code == 3 {
        assert!(data["error"].is_string() && !data["id"].is_string());
    }
    data
}

fn git(root: &Path, args: &[&str]) {
    let mut git = Command::new("git");
    for (key, _) in env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            git.env_remove(key);
        }
    }
    let output = git
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
}

#[test]
fn one_line_review_anchors_an_exception_before_columns_shift() {
    let (_temp, root) = workspace();
    let file = root.join("app");
    fs::write(&file, "🙂 topic topic.v2\r\n").unwrap();
    git(&root, &["init", "-q", "--template="]);
    git(&root, &["add", "--", "app"]);
    let review = call(
        &root,
        &["find", "topic", "--also", "topic.v2", "--review", "--brief"],
        0,
    );
    let id = review["id"].as_str().unwrap();
    assert_eq!(
        review["review"]["files"][0]["rows"],
        json!([[1, [3, 9], "🙂 topic topic.v2"]])
    );
    assert_eq!(review["baseline"]["keep_hit_on_verify"], true);
    assert_ne!(review["baseline"]["keep_on_verify"], true);
    let plan = call(&root, &["plan", id, "--keep-hit", "app:1:9"], 0);
    assert_eq!(plan["files"][0]["ranges"], json!([[5, 10]]));
    assert_eq!(plan["verify_keep_hits"], json!(["app:1:9"]));
    assert_eq!(plan["verify_keep_lines"], json!([]));
    assert_eq!(plan["protected_occurrences"], 1);
    assert_eq!(plan["planned_replacements"], 1);
    let check = |code| {
        call(
            &root,
            &["verify", id, "--receipt", "--keep-hit", "app:1:9"],
            code,
        )
    };
    fs::write(&file, "🙂 topic.v2 topic.v2\r\n").unwrap();
    let ok = check(0);
    assert_eq!(ok["keep_hit_count"], 1);
    assert_eq!(ok["replacement"]["keep_hit_source"], "verify");
    assert_eq!(
        ok["receipt"]["remaining"],
        json!([{"path":"app","positions":[[1,3],[1,12]]}])
    );
    for saved in [id, ok["id"].as_str().unwrap()] {
        let page = call(&root, &["show", saved], 0);
        assert!(page.get("keep_hit_count").is_none());
        assert!(page["query"].get("keep_hits").is_none());
    }
    assert_eq!(
        call(&root, &["verify", id, "--receipt"], 1)["verdict"],
        "failed"
    );
    fs::write(&file, "🙂 topic topic.v2.v2\r\n").unwrap();
    assert_eq!(
        check(1)["replacement"]["mismatches"][0]["reason"],
        "unexpected_bytes"
    );
}

#[test]
fn keep_hit_requires_an_original_match_and_a_nonempty_plan() {
    let (_temp, root) = workspace();
    fs::write(root.join("app"), "aaa\naa\n").unwrap();
    git(&root, &["init", "-q", "--template="]);
    git(&root, &["add", "--", "app"]);
    let find = ["find", "aa", "--also", "xyz"];
    for flags in [["--review", "--numbered"], ["--hit-pattern", "0"]] {
        let complete = call(&root, &[&find[..], &flags].concat(), 0);
        assert_eq!(complete["baseline"]["keep_hit_on_verify"], true);
        let id = complete["id"].as_str().unwrap();
        assert_eq!(
            call(&root, &["plan", id, "--keep-hit", "app:1:1"], 0)["planned_replacements"],
            1
        );
    }
    let bare = call(&root, &find, 0);
    let bare_id = bare["id"].as_str().unwrap();
    assert_eq!(
        call(&root, &["plan", bare_id, "--keep-hit", "app:1:1"], 3)["error"],
        "keep_hit_on_verify_unavailable"
    );
    let review = call(&root, &[&find[..], &["--review"]].concat(), 0);
    let id = review["id"].as_str().unwrap();
    let refuse = |args: &[&str], reason: &str| {
        assert_eq!(
            call(&root, &[&["plan", id][..], args].concat(), 3)["error"],
            reason
        );
    };
    for bad in [
        "app:1",
        "app:1:01",
        "app:0:1",
        "app:1:+1",
        "../app:1:1",
        "app:1:1:1",
        "app:1:18446744073709551616",
    ] {
        refuse(&["--keep-hit", bad], "invalid_keep_hit");
    }
    for missing in ["app:1:2", "other:1:1", "app:3:1"] {
        refuse(&["--keep-hit", missing], "keep_hit_without_match");
    }
    refuse(
        &["--keep-hit", "app:1:1", "--keep-hit", "app:1:1"],
        "duplicate_keep_hit",
    );
    refuse(
        &["--keep-hit", "app:1:1", "--keep-line", "app:1"],
        "overlapping_keep_hit",
    );
    refuse(
        &["--keep-hit", "app:1:1", "--keep-line", "app:2"],
        "no_planned_replacements",
    );
    refuse(&["--keep-line", "app:1:1"], "invalid_keep_line");

    // Changing a saved column must not move a hit to an overlapping substring.
    let record = root
        .parent()
        .unwrap()
        .join("state/results-v1")
        .join(format!("{id}.json"));
    let mut state: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    let column = &mut state["value"]["focused"]["hits"][0]["column"];
    assert_eq!(*column, 1);
    *column = json!(2);
    fs::write(record, serde_json::to_vec(&state).unwrap()).unwrap();
    assert_ne!(
        call(&root, &["plan", id, "--keep-hit", "app:1:2"], 2)["complete"],
        true
    );
    fs::write(root.join("app"), "aaa\nxyz\n").unwrap();
    assert_eq!(
        call(
            &root,
            &["verify", id, "--exact-replacement", "--keep-hit", "app:1:2"],
            1
        )["verdict"],
        "failed"
    );
}

#[test]
fn a_saved_column_must_agree_with_the_original_decoder_and_hit_order() {
    let (_temp, root) = workspace();
    let file = root.join("app");
    fs::write(&file, "🙂AA").unwrap();
    git(&root, &["init", "-q", "--template="]);
    git(&root, &["add", "--", "app"]);
    let review = call(&root, &["find", "A", "--also", "AA", "--review"], 0);
    let id = review["id"].as_str().unwrap();
    let record = root
        .parent()
        .unwrap()
        .join("state/results-v1")
        .join(format!("{id}.json"));
    let saved: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    let mut swapped = saved.clone();
    let hits = &mut swapped["value"]["focused"]["hits"];
    hits[0]["column"] = json!(3);
    hits[1]["column"] = json!(2);
    fs::write(&record, serde_json::to_vec(&swapped).unwrap()).unwrap();
    // Even the unprotected position must agree on replay.
    assert_eq!(
        call(&root, &["plan", id, "--keep-hit", "app:1:3"], 2)["reason"],
        "incompatible_result"
    );
    fs::write(&file, "🙂AAA").unwrap();
    let check = |code| {
        call(
            &root,
            &["verify", id, "--receipt", "--keep-hit", "app:1:3"],
            code,
        )
    };
    assert_eq!(check(1)["verdict"], "failed");
    // Same original bytes but a different decoder can move the first A to column 3.
    let mut changed = saved.clone();
    let snapshot = &mut changed["value"]["focused"];
    snapshot["files"]["app"]["gbk_old_roundtrips"] = json!(true);
    for i in 0..2 {
        snapshot["hits"][i]["encoding"] = json!("gbk");
        snapshot["hits"][i]["column"] = json!(i + 3);
    }
    fs::write(&record, serde_json::to_vec(&changed).unwrap()).unwrap();
    assert_eq!(check(1)["verdict"], "failed");
    fs::write(&record, serde_json::to_vec(&saved).unwrap()).unwrap();
    assert_eq!(check(0)["verdict"], "passed");
}

#[test]
fn gbk_hit_exception_preserves_unrelated_byte_spellings() {
    let (_temp, root) = workspace();
    let file = root.join("app");
    fs::write(&file, b"\xa2\xe3\xd6\xd0 \xd6\xd0\r\n").unwrap();
    git(&root, &["init", "-q", "--template="]);
    git(&root, &["add", "--", "app"]);
    let find = |term| {
        call(
            &root,
            &[
                "find",
                term,
                "--also",
                "中国",
                "--encoding",
                "app=gbk",
                "--review",
            ],
            0,
        )
    };
    let review = find("中");
    assert_eq!(review["baseline"]["keep_hit_on_verify"], true);
    let id = review["id"].as_str().unwrap();
    assert_eq!(
        call(&root, &["plan", id, "--keep-hit", "app:1:4"], 0)["files"][0]["ranges"],
        json!([[2, 4]])
    );
    let check = |code| {
        call(
            &root,
            &["verify", id, "--receipt", "--keep-hit", "app:1:4"],
            code,
        )
    };
    fs::write(&file, b"\xa2\xe3\xd6\xd0\xb9\xfa \xd6\xd0\r\n").unwrap();
    let good = check(0);
    fs::write(&file, b"\x80\xd6\xd0\xb9\xfa \xd6\xd0\r\n").unwrap();
    assert_eq!(check(1)["counts"], good["counts"]);
    fs::write(&file, b"\x80 \xa2\xe3").unwrap();
    let ambiguous = find("€");
    assert_ne!(ambiguous["baseline"]["keep_hit_on_verify"], true);
    assert_eq!(
        call(
            &root,
            &[
                "plan",
                ambiguous["id"].as_str().unwrap(),
                "--keep-hit",
                "app:1:3"
            ],
            3
        )["error"],
        "keep_hit_on_verify_unavailable"
    );
}

#[test]
fn overlapping_terms_across_pages_use_the_original_positions_once() {
    let (_temp, root) = workspace();
    let file = root.join("app");
    fs::write(&file, "🙂 abc\r\nab ab\r\nab\r\nab").unwrap();
    git(&root, &["init", "-q", "--template="]);
    git(&root, &["add", "--", "app"]);
    let first = call(&root, &["find", "ab", "--also", "abc", "--limit", "1"], 0);
    assert_eq!(first["baseline"]["keep_on_verify"], true);
    assert_eq!(first["counts"], json!([5, 1]));
    assert_eq!(first["has_more"], true);
    let id = first["id"].as_str().unwrap();
    let results = root.parent().unwrap().join("state/results-v1");
    let record = results.join(format!("{id}.json"));
    let saved = fs::read(&record).unwrap();
    let check = |code| {
        call(
            &root,
            &[
                "verify",
                id,
                "--exact-replacement",
                "--keep-line",
                "app:1",
                "--keep-line",
                "app:2",
                "--same-index",
                "--compact",
            ],
            code,
        )
    };
    let expected = "🙂 abc\r\nab ab\r\nabc\r\nabc";
    fs::write(&file, expected).unwrap();
    let ok = check(0);
    assert_eq!(ok["replacement"]["keep_line_source"], "verify");
    assert_eq!(ok["replacement"]["planned_replacements"], 2);
    assert_eq!(ok["replacement"]["verified_replacements"], 2);
    assert_eq!(ok["keep_line_count"], 2);
    assert_eq!(ok["edit_summary"]["protected_occurrences"], 3);
    assert_eq!(ok["edit_summary"]["old_count"], 5);
    assert_eq!(ok["edit_summary"]["changed_paths"], json!(["app"]));
    assert_eq!(ok["index_entries"]["verdict"], "passed");
    assert_eq!(fs::read_to_string(&file).unwrap(), expected);
    assert_eq!(fs::read_dir(&results).unwrap().count(), 2);

    let next = ok["id"].as_str().unwrap();
    assert_ne!(id, next);
    let page = call(&root, &["show", next], 0);
    assert_eq!(page["query"], first["query"]);
    assert!(page.get("keep_line_count").is_none());
    // Neither saved ID inherits the temporary exceptions.
    for source in [id, next] {
        let plain = call(
            &root,
            &["verify", source, "--exact-replacement", "--no-store"],
            1,
        );
        assert!(plain.get("edit_summary").is_none());
    }
    assert_eq!(fs::read_dir(&results).unwrap().count(), 2);

    fs::write(&file, "🙂 abc\r\nab abc\r\nab\r\nabc").unwrap();
    let wrong = check(1);
    assert_eq!(wrong["counts"], ok["counts"]);
    assert_eq!(wrong["replacement"]["verdict"], "failed");
    assert!(wrong.get("edit_summary").is_none());

    fs::write(&file, expected).unwrap();
    git(&root, &["add", "--", "app"]);
    let staged = check(1);
    assert_eq!(staged["replacement"]["verdict"], "passed");
    assert_eq!(staged["index_entries"]["verdict"], "failed");
    assert_eq!(staged["edit_summary"], ok["edit_summary"]);
    assert_eq!(fs::read(record).unwrap(), saved);
}

#[test]
fn changing_width_keeps_boms_endianness_and_multibyte_offsets() {
    let (_temp, root) = workspace();
    let write = |text: &str| {
        fs::write(root.join("a"), text).unwrap();
        for (name, le) in [("b", true), ("c", false)] {
            let raw: Vec<u8> = text
                .encode_utf16()
                .flat_map(|n| if le { n.to_le_bytes() } else { n.to_be_bytes() })
                .collect();
            fs::write(root.join(name), raw).unwrap();
        }
    };
    write("\u{feff}🙂钟钟\r\n保留钟\r\n钟");
    let first = call(
        &root,
        &[
            "find",
            "钟",
            "--also",
            "🔔铃声",
            "--scope",
            "directory",
            "--hit-pattern",
            "0",
        ],
        0,
    );
    assert_eq!(first["baseline"]["keep_on_verify"], true);
    let check = |code| {
        call(
            &root,
            &[
                "verify",
                first["id"].as_str().unwrap(),
                "--exact-replacement",
                "--keep-line",
                "a:2",
                "--keep-line",
                "b:2",
                "--keep-line",
                "c:2",
                "--no-store",
            ],
            code,
        )
    };
    write("\u{feff}🙂🔔铃声🔔铃声\r\n保留钟\r\n🔔铃声");
    let ok = check(0);
    assert_eq!(ok["counts"], json!([3, 9]));
    assert_eq!(ok["replacement"]["verified_replacements"], 9);
    assert_eq!(ok["edit_summary"]["changed_paths"], json!(["a", "b", "c"]));
    assert_eq!(ok["edit_summary"]["old_locations"][2]["column"], 3);
    fs::remove_file(root.join("c")).unwrap();
    let missing = check(2);
    assert_eq!(missing["verdict"], "unknown");
    assert!(missing.get("edit_summary").is_none());
    // Both UTF-16 files decode to the same text, but their bytes are different.
    fs::copy(root.join("b"), root.join("c")).unwrap();
    let wrong = check(1);
    assert_eq!(wrong["counts"], ok["counts"]);
    assert!(wrong.get("edit_summary").is_none());
}

#[test]
fn shortened_replacements_can_leave_new_old_matches_at_boundaries() {
    let (_temp, root) = workspace();
    let frozen = root.join("frozen");
    fs::write(&frozen, "ab\r\n").unwrap();
    fs::write(root.join("src"), "abb\nab").unwrap();
    fs::write(root.join("other"), "ab").unwrap();
    let first = call(
        &root,
        &[
            "find",
            "ab",
            "--also",
            "a",
            "--scope",
            "directory",
            "--hit-pattern",
            "0",
        ],
        0,
    );
    assert_eq!(first["capture_complete"], false);
    assert_eq!(first["baseline"]["keep_on_verify"], true);
    let args = [
        "verify",
        first["id"].as_str().unwrap(),
        "--exact-replacement",
        "--keep-line",
        "frozen:1",
        "--keep-line",
        "src:2",
    ];
    fs::write(root.join("src"), "ab\nab").unwrap();
    fs::write(root.join("other"), "a").unwrap();
    let ok = call(&root, &args, 0);
    assert_eq!(ok["edit_summary"]["changed_paths"], json!(["other", "src"]));
    assert_eq!(ok["edit_summary"]["protected_occurrences"], 2);
    assert_eq!(ok["edit_summary"]["old_count"], 3);
    fs::write(&frozen, "ab\n").unwrap();
    assert!(call(&root, &args, 1).get("edit_summary").is_none());
}

#[test]
fn selection_requires_saved_complete_eligible_old_locations() {
    let (_temp, root) = workspace();
    let file = root.join("app");
    fs::write(&file, "OLD\nNEW\nOLD\n").unwrap();
    let reject = |extra: &[&str], code| {
        let mut args = vec!["find", "OLD", "--also", "NEW", "--scope", "directory"];
        args.extend_from_slice(extra);
        let first = call(&root, &args, code);
        assert_ne!(first["baseline"]["keep_on_verify"], true);
        if let Some(id) = first["id"].as_str() {
            call(
                &root,
                &["verify", id, "--exact-replacement", "--keep-line", "app:3"],
                3,
            );
        } else {
            assert!(extra.contains(&"--no-store"));
        }
    };
    reject(&["--no-store"], 0);
    reject(&["--keep-line", "app:1"], 0);
    reject(&["--hit-pattern", "1"], 0);
    fs::write(&file, "OLD OLD\n").unwrap();
    reject(&[], 0);
    fs::write(&file, b"\xd6\xd0OLD\nNEW\nOLD\n").unwrap();
    reject(&["--encoding", "app=gbk", "--hit-pattern", "1"], 0);
    fs::write(&file, "OLD\n".repeat(2050)).unwrap();
    reject(&[], 0);
    fs::write(&file, "OLD\nNEW\nOLD\n").unwrap();
    fs::write(root.join("broken"), [0xff]).unwrap();
    reject(&[], 2);
}

#[test]
fn gbk_line_choice_requires_evidence_for_old_only() {
    let (_temp, root) = workspace();
    let file = root.join("app");
    // Both euro spellings are outside OLD. Only the two unprotected 中 become 中国.
    let before = b"\x80\xd6\xd0\r\n\xa2\xe3\xd6\xd0\r\n\xd6\xd0";
    let after = b"\x80\xd6\xd0\xb9\xfa\r\n\xa2\xe3\xd6\xd0\r\n\xd6\xd0\xb9\xfa";
    fs::write(&file, before).unwrap();
    let first = call(
        &root,
        &[
            "find",
            "中",
            "--also",
            "中国",
            "--scope",
            "directory",
            "--encoding",
            "app=gbk",
        ],
        0,
    );
    assert_eq!(first["baseline"]["keep_on_verify"], true);
    let id = first["id"].as_str().unwrap();
    let check = |code| {
        call(
            &root,
            &["verify", id, "--exact-replacement", "--keep-line", "app:2"],
            code,
        )
    };
    fs::write(&file, after).unwrap();
    let ok = check(0);
    assert_eq!(ok["counts"], json!([3, 2]));
    assert_eq!(ok["edit_summary"]["protected_occurrences"], 1);
    assert_eq!(ok["replacement"]["verified_replacements"], 2);
    // Swapping the euro spellings preserves decoded text, counts and byte length.
    fs::write(
        &file,
        b"\xa2\xe3\xd6\xd0\xb9\xfa\r\n\x80\xd6\xd0\r\n\xd6\xd0\xb9\xfa",
    )
    .unwrap();
    let wrong = check(1);
    assert_eq!(wrong["counts"], ok["counts"]);
    assert!(wrong.get("edit_summary").is_none());

    // Simulate a saved search from before the round-trip check existed.
    fs::write(&file, after).unwrap();
    let record = root
        .parent()
        .unwrap()
        .join("state/results-v1")
        .join(format!("{id}.json"));
    let mut state: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    let saved = state["value"]["extended"]["files"]["app"]
        .as_object_mut()
        .unwrap();
    assert_eq!(saved.remove("gbk_old_roundtrips"), Some(json!(true)));
    fs::write(record, serde_json::to_vec(&state).unwrap()).unwrap();
    assert_eq!(check(3)["error"], "keep_on_verify_unavailable");
    // Ordinary exact verification still has the full projected digest.
    fs::write(
        &file,
        b"\x80\xd6\xd0\xb9\xfa\r\n\xa2\xe3\xd6\xd0\xb9\xfa\r\n\xd6\xd0\xb9\xfa",
    )
    .unwrap();
    assert_eq!(
        call(&root, &["verify", id, "--exact-replacement"], 0)["verdict"],
        "passed"
    );
}

#[test]
fn one_noncanonical_gbk_old_disables_late_selection_in_either_order() {
    let (_temp, root) = workspace();
    for raw in [b"\x80\n\xa2\xe3", b"\xa2\xe3\n\x80"] {
        fs::write(root.join("app"), raw).unwrap();
        let first = call(
            &root,
            &[
                "find",
                "€",
                "--also",
                "x",
                "--scope",
                "directory",
                "--encoding",
                "app=gbk",
            ],
            0,
        );
        assert_eq!(first["counts"], json!([2, 0]));
        assert_eq!(first["baseline"]["exact_ready"], true);
        assert_ne!(first["baseline"]["keep_on_verify"], true);
        let id = first["id"].as_str().unwrap();
        let err = call(
            &root,
            &["verify", id, "--exact-replacement", "--keep-line", "app:1"],
            3,
        );
        assert_eq!(err["error"], "keep_on_verify_unavailable");
    }
}

#[test]
fn protected_file_digest_alone_cannot_confirm_a_damaged_line_number() {
    let (_temp, root) = workspace();
    fs::write(root.join("a"), "OLD\nother\n").unwrap();
    fs::write(root.join("b"), "OLD\n").unwrap();
    let first = call(
        &root,
        &["find", "OLD", "--also", "NEW", "--scope", "directory"],
        0,
    );
    assert_eq!(first["baseline"]["keep_on_verify"], true);
    let id = first["id"].as_str().unwrap();
    let record = root
        .parent()
        .unwrap()
        .join("state/results-v1")
        .join(format!("{id}.json"));
    fs::write(root.join("b"), "NEW\n").unwrap();
    let check = |line, code| {
        call(
            &root,
            &["verify", id, "--exact-replacement", "--keep-line", line],
            code,
        )
    };
    assert_eq!(check("a:1", 0)["verdict"], "passed");
    let mut state: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    let hit = &mut state["value"]["extended"]["hits"][0];
    assert_eq!(hit["path"], "a");
    hit["line"] = json!(2);
    fs::write(record, serde_json::to_vec(&state).unwrap()).unwrap();
    assert_eq!(check("a:2", 1)["verdict"], "failed");
}

#[test]
fn invalid_choices_and_presence_flags_never_fall_back_to_another_check() {
    let (_temp, root) = workspace();
    fs::write(root.join("app"), "OLD\nother\nOLD").unwrap();
    let first = call(
        &root,
        &["find", "OLD", "--also", "NEW", "--scope", "directory"],
        0,
    );
    let id = first["id"].as_str().unwrap();
    // A line that now contains OLD did not necessarily contain it at find time.
    fs::write(root.join("app"), "NEW\nOLD\nNEW").unwrap();
    for bad in ["app", "app:0", "app:2", "app:4", "missing:1", "../app:1"] {
        call(
            &root,
            &["verify", id, "--exact-replacement", "--keep-line", bad],
            3,
        );
    }
    for extra in [
        &[][..],
        &["--expect", "present"],
        &["--pattern", "0"],
        &["--expect-all", "absent,present"],
        &["--exact-replacement", "--expect", "absent"],
        &["--exact-replacement", "--pattern", "0"],
        &["--exact-replacement", "--expect-all", "present,present"],
        &["--exact-replacement", "--keep-line", "app:1"],
        &["--exact-replacement", "--keep-line", "app:3"],
    ] {
        let mut args = vec!["verify", id, "--keep-line", "app:1"];
        args.extend_from_slice(extra);
        call(&root, &args, 3);
    }
}
