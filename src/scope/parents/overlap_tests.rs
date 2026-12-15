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
