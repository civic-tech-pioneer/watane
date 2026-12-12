//! Isolated folder path and quota checks before S390-dependent runtime wiring (TECHNICAL 6.13).

use watane_host::picked_folder::*;

#[test]
fn rejects_escape_and_windows_aliases() {
    for path in [
        "../x",
        "a//b",
        "/a",
        "a/",
        "a\\b",
        "a:b",
        "CON.txt",
        "com¹.bin",
        "x. ",
        "x\0y",
    ] {
        assert_eq!(
            components(path, false),
            Err(FolderError::BadPath),
            "{path:?}"
        );
    }
    assert_eq!(components("", true), Ok(vec![]));
    assert_eq!(components("one/two", false), Ok(vec!["one", "two"]));
}

#[test]
fn total_root_quota_counts_replacement_and_entries() {
    let nearly_full = Usage {
        bytes: MAX_BYTES,
        entries: MAX_ENTRIES,
    };
    assert_eq!(nearly_full.replacing(1, 2, 0), Err(FolderError::TooLarge));
    assert_eq!(nearly_full.replacing(1, 1, 1), Err(FolderError::TooLarge));
    assert_eq!(nearly_full.replacing(1, 1, 0), Ok(nearly_full));
    assert_eq!(
        Usage::default().replacing(0, (MAX_OPERATION_BYTES + 1) as u64, 1),
        Err(FolderError::TooLarge)
    );
}

#[test]
fn operation_limit_is_per_call() {
    let mut budget = OperationBudget::default();
    for _ in 0..MAX_OPERATIONS {
        budget.charge().unwrap();
    }
    assert_eq!(budget.charge(), Err(FolderError::TooLarge));
}

#[cfg(windows)]
#[test]
fn windows_root_round_trip_keeps_operations_inside_host_folder() {
    let home = tempfile::tempdir().unwrap();
    let store = FolderStore::new(home.path()).unwrap();
    let binding = store.create().unwrap();
    let root = store.root(&binding).unwrap();
    root.write("nested/note.txt", b"hello").unwrap();
    assert_eq!(root.read("nested/note.txt").unwrap(), b"hello");
    assert_eq!(root.list("nested").unwrap(), ["note.txt"]);
    root.rename("nested/note.txt", "nested/renamed.txt")
        .unwrap();
    root.remove("nested/renamed.txt").unwrap();
    drop(root);
    store.delete(&binding).unwrap();
    assert!(matches!(store.root(&binding), Err(StoreError::OutsideRoot)));
}

#[cfg(windows)]
#[test]
#[ignore = "slow: S457 creates 10000 Windows files to check the folder entry quota"]
fn windows_parent_creation_obeys_entry_quota() {
    let home = tempfile::tempdir().unwrap();
    let store = FolderStore::new(home.path()).unwrap();
    let binding = store.create().unwrap();
    let path = home.path().join("folders").join(&binding.name);
    for i in 0..MAX_ENTRIES {
        std::fs::write(path.join(format!("{i:05}")), b"").unwrap();
    }
    let root = store.root(&binding).unwrap();
    assert!(matches!(
        root.write("new/note", b"x"),
        Err(StoreError::TooLarge)
    ));
    assert!(!path.join("new").exists());
}

#[cfg(windows)]
#[test]
fn windows_overdeep_directory_is_too_large() {
    let home = tempfile::tempdir().unwrap();
    let store = FolderStore::new(home.path()).unwrap();
    let binding = store.create().unwrap();
    let path = home.path().join("folders").join(&binding.name);
    std::fs::create_dir_all(path.join(vec!["a"; MAX_DEPTH + 1].join("/"))).unwrap();
    let root = store.root(&binding).unwrap();
    assert!(matches!(
        root.write("note", b"x"),
        Err(StoreError::TooLarge)
    ));
}

#[cfg(unix)]
#[test]
fn host_created_root_rejects_replacement_and_confines_read_write() {
    let home = tempfile::tempdir().unwrap();
    let store = FolderStore::new(home.path()).unwrap();
    let binding = store.create().unwrap();
    let root = store.root(&binding).unwrap();
    root.write("note.txt", b"hello").unwrap();
    assert_eq!(root.read("note.txt").unwrap(), b"hello");
    assert_eq!(root.list("").unwrap(), ["note.txt"]);
    assert!(matches!(root.read("../note.txt"), Err(StoreError::BadPath)));
    std::fs::rename(
        home.path().join("folders").join(&binding.name),
        home.path().join("moved"),
    )
    .unwrap();
    std::fs::create_dir(home.path().join("folders").join(&binding.name)).unwrap();
    assert!(matches!(store.root(&binding), Err(StoreError::OutsideRoot)));
}

#[cfg(unix)]
#[test]
fn link_is_refused_and_total_root_usage_is_counted() {
    let home = tempfile::tempdir().unwrap();
    let store = FolderStore::new(home.path()).unwrap();
    let binding = store.create().unwrap();
    let root = store.root(&binding).unwrap();
    let path = home.path().join("folders").join(&binding.name);
    std::os::unix::fs::symlink("/etc/passwd", path.join("link")).unwrap();
    assert!(matches!(root.read("link"), Err(StoreError::OutsideRoot)));
    assert!(matches!(
        root.write("link", b"x"),
        Err(StoreError::OutsideRoot)
    ));
    assert!(matches!(root.remove("link"), Err(StoreError::OutsideRoot)));
    assert!(matches!(
        root.rename("link", "moved"),
        Err(StoreError::OutsideRoot)
    ));
}

#[cfg(unix)]
#[test]
fn rename_remove_and_delete_do_not_follow_links() {
    let home = tempfile::tempdir().unwrap();
    let store = FolderStore::new(home.path()).unwrap();
    let binding = store.create().unwrap();
    let root = store.root(&binding).unwrap();
    root.write("from", b"hello").unwrap();
    root.rename("from", "to").unwrap();
    assert_eq!(root.read("to").unwrap(), b"hello");
    assert!(matches!(root.rename("to", "to"), Err(StoreError::Exists)));
    root.remove("to").unwrap();
    std::os::unix::fs::symlink(
        "/etc/passwd",
        home.path().join("folders").join(&binding.name).join("link"),
    )
    .unwrap();
    store.delete(&binding).unwrap();
    assert!(!home.path().join("folders").join(&binding.name).exists());
    assert!(home.path().join("folders").exists());
}

#[cfg(unix)]
#[test]
fn full_root_byte_and_entry_quota_refuse_new_writes() {
    use std::fs::OpenOptions;
    let home = tempfile::tempdir().unwrap();
    let store = FolderStore::new(home.path()).unwrap();
    let binding = store.create().unwrap();
    let root = store.root(&binding).unwrap();
    let dir = home.path().join("folders").join(&binding.name);
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(dir.join("large"))
        .unwrap()
        .set_len(MAX_BYTES)
        .unwrap();
    assert!(matches!(
        root.write("small", b"x"),
        Err(StoreError::TooLarge)
    ));
    std::fs::remove_file(dir.join("large")).unwrap();
    for i in 0..MAX_ENTRIES {
        std::fs::File::create(dir.join(format!("entry-{i}"))).unwrap();
    }
    assert!(matches!(
        root.write("extra", b""),
        Err(StoreError::TooLarge)
    ));
}
