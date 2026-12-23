//! Piece 4, the three things the store does for history: delete every copy, delete old copies, say whether
//! there is one. Also on Windows.

use std::fs;
use std::path::Path;
use std::time::Duration;

use fix_my_words_poc::store::Store;

#[allow(dead_code)]
mod history_support;
use history_support::*;

/// Files that are not the history's copies, and must stay through everything.
const OTHERS: [&str; 5] = [
    "commands.broken-1.json",
    "commands.json",
    "historyx.json",
    "settings.broken-1.json",
    "settings.json",
];

fn filled(names: &[&str]) -> std::path::PathBuf {
    let folder = folder();
    for name in OTHERS.iter().chain(names) {
        put(&folder, name, b"words");
    }
    folder
}

fn store(folder: &Path) -> Store {
    Store::open(Some(folder.to_path_buf())).unwrap()
}

/// The names without the lock.
fn left(folder: &Path) -> Vec<String> {
    names(folder).into_iter().filter(|n| n != "lock").collect()
}

const EVERY: [&str; 5] = [
    "history.broken-1.json",
    "history.broken-1700000000-2.json",
    "history.broken-1700000000.json",
    "history.json",
    "history.new",
];

#[test]
fn delete_all_takes_the_file_the_half_written_one_and_every_copy() {
    let folder = filled(&EVERY);
    let store = store(&folder);
    store.delete_all(FILE).unwrap();
    assert_eq!(left(&folder), OTHERS);
    // Nothing there is not a failure.
    store.delete_all(FILE).unwrap();
}

#[test]
fn delete_all_also_works_without_the_lock() {
    let folder = filled(&EVERY);
    fs::create_dir(folder.join("lock")).unwrap();
    let store = store(&folder);
    assert!(store.write(FILE, "x").is_err(), "there is no lock");
    store.delete_all(FILE).unwrap();
    assert_eq!(left(&folder), OTHERS);
}

#[test]
fn delete_all_goes_on_after_a_failure_and_says_so() {
    for stuck in ["history.json", "history.new", "history.broken-5.json"] {
        let others: Vec<&str> = EVERY.iter().copied().filter(|n| *n != stuck).collect();
        let folder = filled(&others);
        // A folder that stands there cannot be deleted as a file.
        fs::create_dir(folder.join(stuck)).unwrap();
        put(&folder.join(stuck), "inside", b"words");
        assert!(store(&folder).delete_all(FILE).is_err(), "{stuck}");
        let mut expected: Vec<&str> = OTHERS.to_vec();
        expected.push(stuck);
        expected.sort();
        assert_eq!(left(&folder), expected, "{stuck}");
    }
}

#[test]
fn only_the_copies_whose_name_says_old_are_deleted() {
    let now = unix_now();
    let copy = |age: u64, end: &str| format!("history.broken-{}{end}.json", now - age);
    let old = [
        copy(31 * DAY, ""),
        copy(31 * DAY, "-2"),
        copy(MONTH + 60, ""),
    ];
    let young = [
        copy(29 * DAY, ""),
        copy(29 * DAY, "-2"),
        copy(MONTH - 60, ""),
        copy(0, ""),
    ];
    let folder = filled(&["history.json", "history.new"]);
    for name in old.iter().chain(&young) {
        put(&folder, name, b"words");
    }
    // The age is in the name: these files were all written just now.
    store(&folder)
        .delete_old_copies(FILE, Duration::from_secs(MONTH))
        .unwrap();
    let mut expected: Vec<String> = OTHERS.iter().map(|n| n.to_string()).collect();
    expected.extend(young.iter().cloned());
    expected.extend(["history.json".into(), "history.new".into()]);
    expected.sort();
    assert_eq!(left(&folder), expected);
}

#[test]
fn a_half_written_file_or_a_copy_counts_as_a_copy_and_nothing_else_does() {
    let folder = filled(&["history.json"]);
    let store = store(&folder);
    assert!(!store.has_copies(FILE));
    for name in [
        "history.new",
        "history.broken-1700000000.json",
        "history.broken-9-2.json",
    ] {
        put(&folder, name, b"words");
        assert!(store.has_copies(FILE), "{name}");
        fs::rename(folder.join(name), folder.join("moved")).unwrap();
        assert!(!store.has_copies(FILE), "{name}");
    }
}
