//! What the review of the history asked for.

#[allow(dead_code)]
mod history_support;

use std::fs;

use fix_my_words_poc::core::document::{Document, Parsed};
use fix_my_words_poc::core::history::{Entries, Entry};
use history_support::*;

#[test]
fn a_start_deletes_a_half_written_file_only_with_the_lock() {
    let dir = folder();
    put(&dir, "history.new", b"words");
    drop(start_on(&dir));
    assert!(!dir.join("history.new").exists());

    // A folder where the lock's file should be: no lock, so another copy may be writing.
    let dir = folder();
    fs::create_dir(dir.join("lock")).unwrap();
    put(&dir, "history.new", b"words");
    drop(start_on(&dir));
    assert!(dir.join("history.new").exists());
}

#[cfg(unix)]
#[test]
fn the_temporary_file_is_the_owners_alone_before_the_rename() {
    use fix_my_words_poc::store::Store;
    use std::os::unix::fs::PermissionsExt;

    let dir = folder();
    // A folder where the file should be: the rename fails, and the temporary file stays to be looked at.
    fs::create_dir(dir.join(FILE)).unwrap();
    let store = Store::open(Some(dir.clone())).unwrap();
    assert!(store.write(FILE, "words").is_err());
    let mode = fs::metadata(dir.join("history.new")).unwrap().permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
}

#[test]
fn the_files_form_is_unchanged() {
    let entries = Entries(vec![Entry {
        id: "A".into(),
        date: 1.5,
        command_name: "n".into(),
        original: "o\n\"é\u{1}".into(),
        result: "r".into(),
    }]);
    let text = r#"{"entries":[{"commandName":"n","date":1.5,"id":"A","original":"o\n\"é\u0001","result":"r"}],"version":1}"#;
    assert_eq!(entries.text(), text);

    let kept = |text: &str| match Entries::parse(text) {
        Parsed::Good(e) => ("good", e.0.len()),
        Parsed::Newer(e) => ("newer", e.0.len()),
        Parsed::Damaged(e) => ("damaged", e.0.len()),
    };
    let entry = r#"{"id":"A","date":1,"commandName":"n","original":"o","result":"r","more":[1]}"#;
    let with = |file: &str| file.replace('E', entry);
    assert_eq!(
        kept(&with(r#"{"other":{"a":[]},"entries":[E],"version":0}"#)),
        ("good", 1)
    );
    assert_eq!(kept(&with("[E, 5]")), ("damaged", 1));
    assert_eq!(
        kept(&with(r#"{"version":1,"entries":[E]} x"#)),
        ("damaged", 0)
    );
    assert_eq!(
        kept(&with(r#"{"version":1.5,"entries":[E]}"#)),
        ("damaged", 1)
    );
    assert_eq!(
        kept(&with(r#"{"version":"1","entries":[E]}"#)),
        ("damaged", 1)
    );
    assert_eq!(kept(r#"{"version":1,"entries":{"a":1}}"#), ("damaged", 0));
    assert_eq!(kept(r#"{"version":2,"entries":"later"}"#), ("newer", 0));
    assert_eq!(kept(r#""words""#), ("damaged", 0));
}
