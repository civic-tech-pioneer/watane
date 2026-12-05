//! Isolated folder path and quota checks before S390-dependent runtime wiring (TECHNICAL 6.12).

#[path = "../../src/picked_folder.rs"]
mod picked_folder;
use picked_folder::*;

#[test]
fn rejects_escape_and_windows_aliases() {
    for path in ["../x", "a//b", "/a", "a/", "a\\b", "a:b", "CON.txt", "com¹.bin", "x. ", "x\0y"] {
        assert_eq!(components(path, false), Err(FolderError::BadPath), "{path:?}");
    }
    assert_eq!(components("", true), Ok(vec![]));
    assert_eq!(components("one/two", false), Ok(vec!["one", "two"]));
}

#[test]
fn total_root_quota_counts_replacement_and_entries() {
    let nearly_full = Usage { bytes: MAX_BYTES, entries: MAX_ENTRIES };
    assert_eq!(nearly_full.replacing(1, 2, 0), Err(FolderError::TooLarge));
    assert_eq!(nearly_full.replacing(1, 1, 1), Err(FolderError::TooLarge));
    assert_eq!(nearly_full.replacing(1, 1, 0), Ok(nearly_full));
    assert_eq!(Usage::default().replacing(0, (MAX_OPERATION_BYTES + 1) as u64, 1), Err(FolderError::TooLarge));
}

#[test]
fn operation_limit_is_per_call() {
    let mut budget = OperationBudget::default();
    for _ in 0..MAX_OPERATIONS { budget.charge().unwrap(); }
    assert_eq!(budget.charge(), Err(FolderError::TooLarge));
}
