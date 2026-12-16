use super::*;
use std::fs;

const REQUEST: &[&str] = &[
    "sash-edit",
    "R123456789012345678901234",
    "--old",
    "A",
    "--new",
    "B",
    "--scope",
    "tracked",
    "--expect",
    "2",
    "--receipt",
    "--write",
    "a",
    "b",
];

fn parse(argv: &[&str]) -> Result<Args, clap::Error> {
    Cli::try_parse_from(argv)?.selection()
}

#[test]
fn original_hits_require_one_rule_and_explicit_paths() {
    let flags = ["--keep-hit", "a:1:3", "--keep-hit", "a:1:5"];
    let full = [&REQUEST[..11], &flags, &REQUEST[11..]].concat();
    assert_eq!(parse(&full).unwrap().keep_hit, ["a:1:3", "a:1:5"]);
    let piped = [&REQUEST[..2], &["--terms-stdin"], &full[6..]].concat();
    assert_eq!(
        Cli::try_parse_from(&piped).unwrap().keep_hit,
        ["a:1:3", "a:1:5"]
    );
    let short = ["--replace", "A", "B", "tracked", "2"];
    for extra in [
        &["--write-files", "1"][..],
        &["--keep-row", "2:1", "--write-files", "1"],
        &["--numbered", "--write", "a"],
        &[],
    ] {
        assert!(parse(&[&REQUEST[..2], &short, &flags, extra].concat()).is_err());
    }
    let pairs = ["--pair", "A", "B", "--pair", "C", "D"];
    assert!(parse(&[&REQUEST[..2], &pairs, &full[6..]].concat()).is_err());
}

#[test]
fn piped_terms_need_the_rest_of_the_approval_on_the_command_line() {
    // Parse only, before reading any stdin or opening the checkout.
    let args = [&REQUEST[..2], &["--terms-stdin"], &REQUEST[6..]].concat();
    assert!(Cli::try_parse_from(&args).is_ok());
    for missing in [
        &["--scope", "tracked"][..],
        &["--expect", "2"],
        &["--receipt"],
        &["--write", "a", "b"],
    ] {
        let partial = args.iter().filter(|x| !missing.contains(x));
        assert!(Cli::try_parse_from(partial).is_err(), "{missing:?}");
    }
    for extra in [
        &["--terms-stdin"][..],
        &["--old", "A"],
        &["--new", "B"],
        &["--replace", "A", "B", "tracked", "2"],
        &["--pair", "A", "B", "--pair", "C", "D"],
        &["--keep-row", "1:2"],
        &["--write-files", "1"],
        &["--numbered"],
    ] {
        let mixed = [&args[..3], extra, &args[3..]].concat();
        assert!(Cli::try_parse_from(&mixed).is_err(), "{extra:?}");
    }
}

#[test]
fn a_short_reply_does_not_authorize_a_different_edit() {
    let flags = ["--brief", "--read-written", "--keep-line", "b:3"];
    let request = [&REQUEST[..11], &flags, &REQUEST[11..]].concat();
    let short = parse(&request).unwrap();
    let original = parse(REQUEST).unwrap();
    assert!(short.brief && short.read_written);
    assert_eq!(short.keep_line, ["b:3"]);
    assert_eq!(short.terms, original.terms);
    assert_eq!(short.write, original.write);
    assert_eq!(
        (short.scope, short.expect),
        (original.scope, original.expect)
    );
    let piped = [&REQUEST[..2], &["--terms-stdin"], &request[6..]].concat();
    assert!(Cli::try_parse_from(&piped).unwrap().brief);
    for args in [&request, &piped] {
        for missing in [
            &["--scope", "tracked"][..],
            &["--expect", "2"],
            &["--receipt"],
            &["--write", "a", "b"],
        ] {
            let partial = args.iter().copied().filter(|x| !missing.contains(x));
            // Check the parser first for stdin requests to avoid a blocking read.
            if args == &piped {
                assert!(Cli::try_parse_from(partial).is_err(), "{missing:?}");
            } else {
                assert!(parse(&partial.collect::<Vec<_>>()).is_err(), "{missing:?}");
            }
        }
        assert!(Cli::try_parse_from([args.as_slice(), &["--brief"]].concat()).is_err());
    }
    for args in [
        &["--replace", "A", "B", "tracked", "2", "--write", "a"][..],
        &[
            "--pair",
            "A",
            "B",
            "--pair",
            "C",
            "D",
            "--scope",
            "tracked",
            "--expect",
            "2",
            "--receipt",
            "--write",
            "a",
        ],
        &[
            "--terms-stdin",
            "--scope",
            "tracked",
            "--expect",
            "2",
            "--receipt",
            "--write-files",
            "1",
        ],
    ] {
        let mixed = [&REQUEST[..2], &["--brief"], args].concat();
        assert!(Cli::try_parse_from(&mixed).is_err(), "{args:?}");
    }
}

#[test]
fn require_one_explicit_selection() {
    Cli::command().debug_assert();
    let mut args = parse(REQUEST).unwrap();
    assert!(!args.brief);
    validate(&args).unwrap();
    for flag in ["--receipt", "--write"] {
        let without = REQUEST
            .iter()
            .copied()
            .filter(|&s| s != flag)
            .collect::<Vec<_>>();
        assert!(parse(&without).is_err());
    }
    assert!(parse(&[REQUEST, &["--write", "c"]].concat()).is_err());
    args.write[0] = "b".to_owned();
    assert!(validate(&args).is_err());
    for name in [
        "../b",
        "/b",
        "a//b",
        ".Git/config",
        "x:y",
        "con.in",
        "a./b",
        "src/Lpt³.txt",
        "a\u{202e}b",
    ] {
        args.write[0] = name.to_string();
        assert_eq!(validate(&args), Err("invalid_path"), "{name}");
    }
    args.write[0] = "a".to_owned();
    args.terms[1] = "B\u{7}".to_owned();
    assert!(validate(&args).is_err());
}

#[test]
fn whole_file_exceptions_require_exact_disjoint_paths_and_a_named_write() {
    let named = |flags: &[&str]| parse(&[&REQUEST[..11], flags, &REQUEST[11..]].concat());
    let args = named(&[
        "--keep-file",
        "1",
        "--keep-file",
        "legacy/旧 [1].ini",
        "--keep-line",
        "a:2",
    ])
    .unwrap();
    validate(&args).unwrap();
    assert_eq!(args.keep_file, ["1", "legacy/旧 [1].ini"]);
    assert_eq!(args.keep_line, ["a:2"]);
    assert_eq!(args.write, ["a", "b"]);
    for path in [
        "a",
        "b",
        "../c",
        "./c",
        "*.ini",
        "a\\b",
        "a:1",
        "aux.ini",
        "c.",
        ".git/config",
        "x\u{202e}y",
    ] {
        assert_eq!(
            validate(&named(&["--keep-file", path]).unwrap()),
            Err("invalid_keep_file"),
            "{path}"
        );
    }
    assert!(validate(&named(&["--keep-file", "c", "--keep-file", "c"]).unwrap()).is_err());
    let change = ["--replace", "A", "B", "tracked", "2", "--keep-file", "a"];
    for flags in [
        &["--write-files", "1"][..],
        &["--keep-row", "1:1", "--write-files", "2"],
        &[],
    ] {
        assert!(parse(&[&REQUEST[..2], &change, flags].concat()).is_err());
    }
}

#[test]
fn numbered_files_are_explicit_and_disjoint_from_literal_paths() {
    let fields: &[&str] = &["--replace", "A", "B", "tracked", "2"];
    let numbered = |args: &[&str]| parse(&[&REQUEST[..2], fields, args].concat());
    let ok = numbered(&[
        "--keep-row",
        "2:8",
        "--keep-row",
        "2:11",
        "--write-files",
        "3",
        "1",
    ])
    .unwrap();
    assert_eq!(ok.write_files, [3, 1]);
    assert_eq!(ok.keep_row, [(2, 8), (2, 11)]);
    assert!(ok.write.is_empty() && ok.keep_line.is_empty());
    let literal = numbered(&["--keep-line", "1:9", "--write", "1"]).unwrap();
    assert_eq!(literal.write, ["1"]);
    assert!(literal.write_files.is_empty());
    for malformed in [
        "",
        "0",
        "-1",
        "01",
        "+1",
        "１",
        "1,2",
        "1.0",
        "18446744073709551616",
    ] {
        assert!(
            numbered(&["--write-files", malformed]).is_err(),
            "{malformed}"
        );
        for pair in [format!("1:{malformed}"), format!("{malformed}:1")] {
            assert!(
                numbered(&["--keep-row", &pair, "--write-files", "1"]).is_err(),
                "{pair}"
            );
        }
    }
    for conflict in [
        &["--write-files"][..],
        &["--keep-row", "1:2", "--write", "1"],
        &["--write-files", "1", "--keep-line", "a:3"],
        &["--write-files", "1", "--write", "a"],
        &["--write-files", "1", "--write-files", "2"],
        &["--keep-row", "1:2:3", "--write-files", "1"],
        &["--keep-row", "1", "--write-files", "1"],
    ] {
        assert!(numbered(conflict).is_err(), "{conflict:?}");
    }
    assert!(parse(&[&REQUEST[..11], &["--write-files", "1"]].concat()).is_err());
}

#[test]
fn read_written_requires_explicit_paths() {
    let short = [&REQUEST[..2], &["--replace", "A", "B", "tracked", "1"]].concat();
    let parse_with = |tail: &[&str]| parse(&[short.as_slice(), tail].concat());
    assert!(!parse_with(&["--write", "a"]).unwrap().read_written);
    assert!(
        parse_with(&["--read-written", "--write", "a"])
            .unwrap()
            .read_written
    );
    assert!(parse_with(&["--read-written", "--write-files", "1"]).is_err());
    assert!(parse_with(&["--read-written"]).is_err());
}

#[test]
fn escaped_text_fits_exactly_or_leaves_the_whole_receipt() {
    let mut doc = json!({
        "id":"after", "verdict":"passed", "remaining":[{"path":"a","positions":[[2,1]]}],
        "readback":{"id":"after","complete":true,"items":[{"text":"🙂"}]},
    });
    let padding = Written::MAX_REPLY - wire(doc.clone()).len();
    doc["readback"]["items"][0]["text"] = json!(format!("🙂{}", "x".repeat(padding)));
    let full = wire(doc.clone());
    assert_eq!(full.len(), Written::MAX_REPLY);
    assert!(full.is_ascii() && full.find("\"verdict\"") < full.find("\"readback\""));
    assert_eq!(serde_json::from_str::<Value>(&full).unwrap(), doc);
    doc["readback"]["items"][0]["text"] = json!(format!("🙂x{}", "x".repeat(padding)));
    let limited = wire(doc.clone());
    doc["readback"] = json!({"id":"after","complete":false,"reason":"output_limit"});
    assert_eq!(serde_json::from_str::<Value>(&limited).unwrap(), doc);
}

#[test]
fn short_approval_preserves_the_original_selection() {
    let keep: &[&str] = &["--keep-line", "c:1", "--keep-line", "c:2"];
    let full = parse(&[REQUEST, keep].concat()).unwrap();
    let short = parse(
        &[
            &REQUEST[..2],
            &["--replace", "A", "B", "tracked", "2"],
            keep,
            &REQUEST[11..],
        ]
        .concat(),
    )
    .unwrap();
    assert!(short.brief);
    validate(&short).unwrap();
    assert_eq!(short.id, full.id);
    assert_eq!(short.terms, full.terms);
    assert_eq!(short.scope, full.scope);
    assert_eq!(short.expect, full.expect);
    assert_eq!(short.write, full.write);
    assert_eq!(short.keep_line, full.keep_line);
}

#[test]
fn short_approval_cannot_supply_missing_or_conflicting_fields() {
    let pair: &[&str] = &["--replace", "漏", "漏2", "working", "65536"];
    let approval = |fields: &[&str]| parse(&[&REQUEST[..2], fields, &REQUEST[11..]].concat());
    validate(&approval(pair).unwrap()).unwrap();
    for n in 0..pair.len() {
        assert!(approval(&pair[..n]).is_err());
    }
    for other in [
        pair,
        &["--old", "漏"],
        &["--new", "漏2"],
        &["--scope", "working"],
        &["--expect", "65536"],
        &["--receipt"],
        &["--write", "a"],
        &["--unknown"],
    ] {
        assert!(approval(&[pair, other].concat()).is_err(), "{other:?}");
        assert!(approval(&[other, pair].concat()).is_err(), "{other:?}");
    }
    for count in ["", "0", "01", "+1", "-2", " 2", "２", "1e3", "123456"] {
        assert!(
            approval(&[&pair[..4], &[count]].concat()).is_err(),
            "{count}"
        );
    }
    let excessive = approval(&[&pair[..4], &["65537"]].concat()).unwrap();
    assert_eq!(validate(&excessive), Err("invalid_selection"));
    assert!(approval(&["--replace", "A", "B", "directory", "2"]).is_err());
    for new in ["A", "", "B\u{7}", "B\u{202e}"] {
        let args = approval(&["--replace", "A", new, "working", "2"]).unwrap();
        assert_eq!(validate(&args), Err("invalid_selection"));
    }
    let ignore = parse(&[&REQUEST[..2], pair, &["--write", "a/.gitignore"]].concat()).unwrap();
    assert_eq!(validate(&ignore), Err("invalid_path"));
}

#[test]
fn simultaneous_approval_requires_every_rule_and_the_full_receipt() {
    let rules = &["--pair", "a", "b", "--pair", "b", "a"];
    let required = &[
        "--scope",
        "working",
        "--expect",
        "2",
        "--receipt",
        "--write",
        "x",
    ];
    let approve = |a: &[&str], b: &[&str]| parse(&[&REQUEST[..2], a, b].concat());
    let approved = approve(rules, required).unwrap();
    assert_eq!(approved.terms, ["a", "b", "b", "a"]);
    assert!(!approved.brief);
    validate(&approved).unwrap();
    assert!(approve(&rules[..3], required).is_err());
    assert!(approve(&rules.repeat(5), required).is_err());
    for n in 0..required.len() {
        let mut subset = required.to_vec();
        subset.remove(n);
        assert!(approve(rules, &subset).is_err());
    }
    for extra in [
        &["--replace", "a", "b", "tracked", "2"][..],
        &["--old", "a"],
        &["--new", "b"],
        &["--write-files", "1"],
        &["--keep-row", "1:1"],
    ] {
        assert!(approve(rules, &[extra, required].concat()).is_err());
    }
    for (old, new) in [("a", "x"), ("b", "b"), ("b", "x\u{202e}"), ("b", "")] {
        let args = approve(&["--pair", "a", "b", "--pair", old, new], required).unwrap();
        assert_eq!(validate(&args), Err("invalid_selection"));
    }
}

#[test]
fn paired_numbers_require_a_separate_complete_approval() {
    let rules = [
        "--pair",
        "A",
        "B",
        "--pair",
        "B",
        "C",
        "--scope",
        "working",
        "--expect",
        "2",
        "--receipt",
    ];
    let select = |tail: &[&str]| parse(&[&REQUEST[..2], &rules, tail].concat());
    let valid = select(&["--keep-row", "1:5", "--write-files", "2", "3"]).unwrap();
    assert_eq!(valid.write_files, [2, 3]);
    assert_eq!(valid.keep_row, [(1, 5)]);
    assert!(!valid.brief);
    assert_eq!(valid.terms, ["A", "B", "B", "C"]);
    for bad in [
        &["--write-files", "0"][..],
        &["--write-files", "01"],
        &["--keep-row", "1:0", "--write-files", "2"],
        &["--keep-line", "a:1", "--write-files", "2"],
        &["--keep-row", "1:1", "--write", "a"],
        &["--write-files", "1", "--write", "2"],
        &["--write-files", "1", "--write-files", "2"],
        &["--keep-row", "1:1"],
    ] {
        assert!(select(bad).is_err(), "{bad:?}");
    }
    assert!(parse(&[&REQUEST[..2], &rules[..10], &["--write-files", "2"]].concat()).is_err());
}

#[test]
fn numbered_receipt_requires_the_existing_approval_and_original_map() {
    let rules: &[&str] = &[
        "--pair", "A", "B", "--pair", "B", "C", "--scope", "tracked", "--expect", "4",
    ];
    let approve = |tail: &[&str]| parse(&[&REQUEST[..2], rules, tail].concat());
    for tail in [
        &["--numbered", "--write-files", "1"][..],
        &["--receipt", "--numbered", "--write", "a"],
        &[
            "--receipt",
            "--numbered",
            "--numbered",
            "--write-files",
            "1",
        ],
        &["--receipt", "--numbered"],
    ] {
        assert!(approve(tail).is_err(), "{tail:?}");
    }
    assert!(parse(&[REQUEST, &["--numbered"]].concat()).is_err());
    let single: &[&str] = &[
        "--replace",
        "A",
        "B",
        "tracked",
        "1",
        "--numbered",
        "--write-files",
        "1",
    ];
    assert!(parse(&[&REQUEST[..2], single].concat()).is_err());

    let mut args = approve(&[
        "--receipt",
        "--numbered",
        "--keep-row",
        "1:2",
        "--keep-row",
        "3:3",
        "--write-files",
        "3",
        "2",
    ])
    .unwrap();
    assert!(args.numbered);
    assert!(!args.brief);
    assert!(receipt::file_numbers(&args).is_err());
    args.write = vec!["c.ini".into(), "b.ini".into()];
    args.keep_line = vec!["a.ini:2".into(), "c.ini:3".into()];
    let numbers = receipt::file_numbers(&args).unwrap();
    assert_eq!(numbers["a.ini"], 1);
    assert_eq!(numbers["b.ini"], 2);
    assert_eq!(numbers["c.ini"], 3);
    let mut v = json!({
        "verdict":"passed", "baseline_id":args.id, "id":"R234567890123456789012345",
        "index_entries":{"verdict":"passed"}, "counts":[2,3,3,2],
        "replacement":{"checked_files":6,"verified_replacements":4},
        "receipt":{"changed":["b.ini","c.ini"],"remaining":[
            {"path":"a.ini","pattern":0,"positions":[[2,1],[2,3]]},
            {"path":"c.ini","pattern":2,"positions":[[1,1],[3,2]]}
        ]},
    });
    let got = receipt::numbered(&v, "tracked", &numbers).unwrap();
    assert_eq!(
        got,
        json!({
            "schema_version":1, "kind":"numbered_pair_receipt", "verdict":"passed",
            "baseline_id":args.id, "id":"R234567890123456789012345", "scope":"tracked",
            "checked_files":6,"edits":4,"counts":[2,3,3,2],"index_entries":"passed",
            "changed":[2,3],"remaining":[[1,0,[[2,1],[2,3]]],[3,2,[[1,1],[3,2]]]]
        })
    );
    v["receipt"]["remaining"][0]["path"] = json!("unknown");
    assert_eq!(
        receipt::numbered(&v, "tracked", &numbers),
        Err("receipt_paths")
    );
    args.keep_row[1].0 = 1;
    assert!(receipt::file_numbers(&args).is_err());
    args.keep_row[1].0 = 3;
    args.write_files[1] = 4;
    assert!(receipt::file_numbers(&args).is_err());
}

#[test]
fn short_receipt_keeps_full_positions_and_only_the_checked_fields() {
    let mut verified = json!({
        "verdict":"passed", "baseline_id":REQUEST[1], "id":"R234567890123456789012345",
        "index_entries":{"verdict":"passed"}, "counts":[2,5],
        "replacement":{"checked_files":4,"verified_replacements":3},
        "receipt":{"changed":["a"],"remaining":[{"path":"保留","positions":[[5,2],[5,7]]}]},
        "edit_summary":{"old_locations":[],"old_locations_truncated":true},
        "query":"never forward",
    });
    let got = receipt::brief(&mut verified, "working");
    assert_eq!(
        got,
        json!({
            "schema_version":1, "kind":"edit_receipt", "verdict":"passed",
            "baseline_id":REQUEST[1], "id":"R234567890123456789012345",
            "scope":"working","checked_files":4,"edits":3,"counts":[2,5],"index_entries":"passed",
            "changed":["a"],"remaining":[{"path":"保留","positions":[[5,2],[5,7]]}],
        })
    );
    assert!(ascii(&got).is_ascii());
}

#[test]
fn ascii_wire_keeps_paths_and_escapes() {
    let doc = json!({"path":"🚢/票.txt","escape":"\\u8d39"});
    let encoded = ascii(&doc);
    assert!(encoded.is_ascii());
    assert_eq!(serde_json::from_str::<Value>(&encoded).unwrap(), doc);
}

fn target(path: &str) -> Value {
    json!({"path":path,"encoding":"utf-8","ranges":[[0,1]],"replacement_hex":"42",
        "before_sha256":search::hash(b"A"),"after_sha256":search::hash(b"B")})
}

#[test]
fn reject_inconsistent_bytes_before_writing() {
    let mut doc = target("test");
    let project = |data: Value, bytes: &[u8]| {
        let item: image::Target = serde_json::from_value(data).unwrap();
        item.project(bytes, "A", "B")
    };
    assert_eq!(project(doc.clone(), b"A").unwrap(), b"B");
    assert_eq!(project(doc.clone(), b"X"), Err("old_literal_mismatch"));
    assert_eq!(project(doc.clone(), b"AA"), Err("projection_mismatch"));
    doc["ranges"] = json!([[0, 1], [0, 1]]);
    assert_eq!(project(doc.clone(), b"A"), Err("invalid_range"));
    doc["ranges"] = json!([[1, 2]]);
    doc["encoding"] = json!("gbk");
    // The second byte of this character looks like ASCII A.
    assert_eq!(project(doc.clone(), b"\x81A"), Err("invalid_gbk"));
    doc["encoding"] = json!("utf-16le");
    doc["replacement_hex"] = json!("4200");
    assert_eq!(project(doc, b"\xffA\0"), Err("invalid_encoding"));
}

#[test]
fn report_partial_write_on_sync_failure() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for name in ["a", "b"] {
        fs::write(root.join(name), b"A").unwrap();
    }
    let args = parse(REQUEST).unwrap();
    let plan: Plan = serde_json::from_value(json!({
        "files":[target("a"),target("b")],"files_checked":2,"protected_occurrences":0,
        "planned_replacements":2,"counts":[2,0]
    }))
    .unwrap();
    let mut calls = 0;
    let mut report = json!({});
    let mut written = Vec::new();
    let result = apply(
        &root,
        &args,
        Batch::Single(plan),
        &mut report,
        &mut written,
        |file| {
            calls += 1;
            if calls == 1 {
                file.sync_all()
            } else {
                Err(std::io::Error::other("test failure"))
            }
        },
    );
    assert_eq!(result, Err("sync_failed"));
    assert_eq!(calls, 2);
    assert_eq!(written, ["a"]);
    assert_eq!(report["phase"], "write");
    assert_eq!(report["partial_path"], "b");
    assert_eq!(fs::read(root.join("b")).unwrap(), b"B");
}
