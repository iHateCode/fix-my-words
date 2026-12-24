//! The version of a build: with git, with changed files, and without git.

use std::fs;
use std::path::PathBuf;

use fix_my_words_poc::VERSION;

#[allow(dead_code)]
#[path = "../build_version.rs"]
mod build_version;
use build_version::{git, read};

fn folder() -> PathBuf {
    let folder = std::env::temp_dir().join(format!("fmw-version-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn without_git_the_version_is_the_crates_own() {
    assert_eq!(
        read(&folder(), "0.1.0", &["a"]),
        ("0.1.0".into(), "1".into())
    );
}

#[test]
fn a_commit_is_named_and_changed_files_are_marked() {
    let folder = folder();
    let run = |arguments: &[&str]| git(&folder, arguments).expect("git");
    run(&["init", "-q"]);
    fs::write(folder.join("a"), "one").unwrap();
    run(&["add", "a"]);
    let who = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
    let commit = ["commit", "-q", "--no-gpg-sign", "-m", "one"];
    run(&[&who[..], &commit[..]].concat());
    let short = run(&["rev-parse", "--short", "HEAD"]);
    assert_eq!(
        read(&folder, "0.1.0", &["a", "b"]),
        (format!("0.1.0+{short}"), "1".into())
    );
    // A test or a document does not go into the app.
    fs::write(folder.join("notes"), "one").unwrap();
    assert_eq!(
        read(&folder, "0.1.0", &["a", "b"]).0,
        format!("0.1.0+{short}")
    );
    fs::write(folder.join("b"), "new").unwrap();
    assert_eq!(
        read(&folder, "0.1.0", &["a", "b"]).0,
        format!("0.1.0+{short}.changed")
    );
    fs::remove_file(folder.join("b")).unwrap();
    fs::write(folder.join("a"), "two").unwrap();
    assert_eq!(
        read(&folder, "0.1.0", &["a", "b"]).0,
        format!("0.1.0+{short}.changed")
    );
}

#[test]
fn this_build_is_version_0_1_0() {
    assert!(
        VERSION == "0.1.0" || VERSION.starts_with("0.1.0+"),
        "{VERSION}"
    );
}
