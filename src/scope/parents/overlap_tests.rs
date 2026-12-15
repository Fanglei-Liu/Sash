use super::{Access, Concurrent, Flight};
use std::{fs, thread};

#[test]
fn only_requests_already_waiting_can_share_a_success() {
    let flight = Flight::default();
    let early = flight.register();
    let mut late = None;
    flight
        .check(flight.register(), || {
            late = Some(thread::scope(|s| {
                s.spawn(|| flight.register()).join().unwrap()
            }));
            Ok(())
        })
        .unwrap();
    flight.check(early, || panic!("already checked")).unwrap();
    let result = flight.check(late.unwrap(), || Err("late".into()));
    assert_eq!(result.unwrap_err(), "late");
}

#[test]
fn a_newer_failure_revokes_permission_for_a_delayed_waiter() {
    let flight = Flight::default();
    let early = flight.register();
    flight.check(flight.register(), || Ok(())).unwrap();
    let newer = flight.check(flight.register(), || Err("missing".into()));
    assert_eq!(newer.unwrap_err(), "missing");
    let old = flight.check(early, || Err("replaced".into()));
    assert_eq!(old.unwrap_err(), "replaced");
    flight.check(flight.register(), || Ok(())).unwrap();
    assert!(flight
        .check(flight.register(), || Err("later".into()))
        .is_err());
}

#[test]
fn shared_git_checks_distinguish_spelling_and_release_directories() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let names: Vec<_> = (0..256)
        .map(|i| format!("{}/模块/{i}", if i % 2 == 0 { "src" } else { "SRC" }))
        .collect();
    let checks = Concurrent::new(&root, Access::Shared, &names);
    assert_eq!(checks.dirs.len(), 2);
    let folder = root.join("src").join("模块");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("0");
    fs::write(&file, b"old").unwrap();
    assert_eq!(checks.git_path(&names[0]).unwrap(), file);

    // Leave a request waiting while the parent disappears, then reuse its name.
    let flight = &checks.dirs["src/模块"];
    let delayed = flight.register();
    checks.git_path(&names[0]).unwrap();
    fs::rename(&folder, root.join("moved")).unwrap();
    assert_eq!(checks.git_path(&names[0]).unwrap_err(), "not_found");
    let again = flight.check(delayed, || {
        super::checked_parent(&root, &names[0]).map(drop)
    });
    assert_eq!(again.unwrap_err(), "not_found");
    fs::create_dir(&folder).unwrap();
    fs::write(&file, b"new").unwrap();
    let reopened = checks.git_path(&names[0]).unwrap();
    let checked = super::named_file(&root, &reopened).unwrap().unwrap();
    assert_eq!(checked.read(3).unwrap(), b"new");
}

#[test]
fn small_sparse_deep_and_writer_lists_do_not_share_checks() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let flat: Vec<_> = (0..256).map(|i| i.to_string()).collect();
    let sparse: Vec<_> = (0..256).map(|i| format!("{i}/item")).collect();
    let deep: Vec<_> = (0..256).map(|i| format!("a/b/c/d/e/f/g/h/{i}")).collect();
    for names in [&flat[..255], &sparse, &deep] {
        assert!(Concurrent::new(&root, Access::Shared, names)
            .dirs
            .is_empty());
    }
    assert!(Concurrent::new(&root, Access::Writer, &flat)
        .dirs
        .is_empty());
    let checks = Concurrent::new(&root, Access::Shared, &flat);
    assert_eq!(checks.dirs.len(), 1);
    assert_eq!(checks.git_path("0").unwrap(), root.join("0"));
}

#[test]
fn a_deep_outlier_does_not_disable_an_eligible_parent() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let deep = "a/b/c/d/e/f/g/h/file";
    let mut names = vec![deep.to_owned()];
    names.extend((0..255).map(|i| format!("src/{i}")));
    let checks = Concurrent::new(&root, Access::Shared, &names);
    assert_eq!(checks.dirs.len(), 1);
    assert!(checks.dirs.contains_key("src"));
    assert_eq!(checks.git_path(deep).unwrap_err(), "not_found");
    assert_eq!(checks.git_path("src/1").unwrap_err(), "not_found");
    fs::create_dir(root.join("src")).unwrap();
    assert_eq!(checks.git_path("src/1").unwrap(), root.join("src/1"));
    let flight = &checks.dirs["src"];
    let delayed = flight.register();
    checks.git_path("src/2").unwrap();
    fs::rename(root.join("src"), root.join("moved")).unwrap();
    assert_eq!(checks.git_path("src/1").unwrap_err(), "not_found");
    let again = flight.check(delayed, || super::checked_parent(&root, "src/1").map(drop));
    assert_eq!(again.unwrap_err(), "not_found");
    assert!(Concurrent::new(&root, Access::Writer, &names)
        .dirs
        .is_empty());
}

#[test]
fn mixed_directories_keep_bounded_runs_with_exact_spelling() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let mut names = Vec::new();
    for parent in ["src", "SRC", "a/b/c/d/e/f/g", "a/b/c/d/e/f/g/h"] {
        names.extend((0..super::FULL_ROUND).map(|i| format!("{parent}/{i}")));
    }
    for n in 0..super::MAX_PARENTS {
        names.extend((0..super::FULL_ROUND).map(|i| format!("other{n}/{i}")));
    }
    let checks = Concurrent::new(&root, Access::Shared, &names);
    assert_eq!(checks.dirs.len(), super::MAX_PARENTS);
    for parent in ["src", "SRC", "a/b/c/d/e/f/g"] {
        assert!(checks.dirs.contains_key(parent));
    }
    let last = format!("other{}", super::MAX_PARENTS - 1);
    for parent in ["a/b/c/d/e/f/g/h", &last] {
        assert!(!checks.dirs.contains_key(parent));
        assert_eq!(
            checks.git_path(&format!("{parent}/1")).unwrap_err(),
            "not_found"
        );
    }
}

#[test]
fn crossing_the_parent_limit_retains_only_full_contiguous_runs() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let mut names: Vec<_> = (0..super::FULL_ROUND - 1)
        .map(|i| format!("split/{i}"))
        .collect();
    // Untracked and tracked Git records can split the same parent.
    names.push("separator/foo".to_owned());
    names.push("split/last".to_owned());
    names.extend((0..256).map(|i| format!("dense/{i}")));
    names.extend((3..super::MAX_PARENTS).map(|i| format!("dir{i}/file")));
    let usual = Concurrent::new(&root, Access::Shared, &names);
    assert_eq!(usual.dirs.len(), super::MAX_PARENTS);
    names.push("extra/file".to_owned());
    let mixed = Concurrent::new(&root, Access::Shared, &names);
    assert_eq!(mixed.dirs.len(), 1);
    assert!(mixed.dirs.contains_key("dense"));
    assert_eq!(mixed.git_path("split/last").unwrap_err(), "not_found");
}
