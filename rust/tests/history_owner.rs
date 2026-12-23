//! Piece 4, the owner of `history.json`: the shared cases, the switch, files that cannot be used, deleting
//! everything, and the 30 days. Windows keeps no history, so none of this runs there.
#![cfg(not(target_os = "windows"))]

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use fix_my_words_poc::history::{AVAILABLE, NOT_DELETED, SWITCH_NOT_SAVED};
use fix_my_words_poc::store::Problem;
use serde_json::{Value, json};

#[allow(dead_code)]
mod history_support;
use history_support::*;

#[test]
fn the_mac_keeps_a_history_and_the_two_messages_read_as_written() {
    const { assert!(AVAILABLE) };
    assert_eq!(NOT_DELETED, "Couldn't delete all your saved fixes.");
    assert_eq!(SWITCH_NOT_SAVED, "Couldn't save your settings.");
}

/// Test 15.
#[test]
fn every_case_in_the_shared_history_file() {
    let suite: Value =
        serde_json::from_str(include_str!("../../shared/tests/history.json")).unwrap();
    let text = |value: &Value| value.as_str().unwrap().to_string();
    let wanted = |list: &Value| -> Vec<(String, String, String)> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    text(&e["commandName"]),
                    text(&e["original"]),
                    text(&e["result"]),
                )
            })
            .collect()
    };
    let mut ran = 0;
    for key in ["load_cases", "add_cases", "clear_cases", "search_cases"] {
        for case in suite[key].as_array().unwrap() {
            ran += 1;
            let id = case["id"].as_str().unwrap();
            let (input, expected) = (&case["input"], &case["expected"]);
            // Each case runs with the file in both forms.
            for form in [versioned, bare] {
                let folder = folder();
                if let Some(raw) = input["file_raw"].as_str() {
                    put(&folder, FILE, raw.as_bytes());
                } else if let Some(list) = input["file"].as_array() {
                    let list: Vec<Value> = list
                        .iter()
                        .map(|e| {
                            made(
                                e["age_seconds"].as_u64().unwrap(),
                                e["commandName"].as_str().unwrap(),
                                e["original"].as_str().unwrap(),
                                e["result"].as_str().unwrap(),
                            )
                        })
                        .collect();
                    put(&folder, FILE, form(&list).as_bytes());
                }
                let rig = start_on(&folder);
                if input["enabled"] == json!(false) {
                    rig.switch(false);
                }
                let add = &input["add"];
                if !add.is_null() {
                    rig.add(
                        add["commandName"].as_str().unwrap(),
                        add["original"].as_str().unwrap(),
                        add["result"].as_str().unwrap(),
                    );
                }
                if key == "clear_cases" {
                    rig.history.clear().unwrap();
                }
                let entries = rig.history.entries();
                if let Some(query) = input["query"].as_str() {
                    let found: Vec<&str> =
                        fix_my_words_poc::core::history::search(&entries.0, query)
                            .iter()
                            .map(|e| e.original.as_str())
                            .collect();
                    assert_eq!(json!(found), expected["originals"], "{id}");
                }
                if !expected["visible"].is_null() {
                    assert_eq!(texts(&entries.0), wanted(&expected["visible"]), "{id}");
                }
                // Loading alone does not rewrite, so the file may still be a bare list.
                for name in ["file_entries_after_load", "file_entries_after"] {
                    if let Some(count) = expected[name].as_u64() {
                        let length = match fs::read(folder.join(FILE)) {
                            Ok(bytes) => {
                                let file: Value = serde_json::from_slice(&bytes).unwrap();
                                let list = file.get("entries").unwrap_or(&file);
                                list.as_array().unwrap().len()
                            }
                            Err(_) => 0,
                        };
                        assert_eq!(length as u64, count, "{id}");
                    }
                }
                if let Some(seconds) = expected["newest_age_seconds_at_most"].as_u64() {
                    let age = swift_now() - entries.0[0].date;
                    assert!(age.abs() <= seconds as f64, "{id}: {age}");
                }
            }
        }
    }
    assert_eq!(ran, 19);
}

#[test]
fn a_fix_is_kept_whole_with_a_new_id_newest_first_in_the_versioned_file() {
    let rig = start_empty();
    assert!(rig.history.entries().0.is_empty());
    assert!(!rig.folder.join(FILE).exists(), "a start writes nothing");
    rig.add("Shorter", "  two\nwords é🙂 \n", "  one \n");
    rig.add("Shorter", "  two\nwords é🙂 \n", "  one \n");
    rig.add("Rewrite", "last", "newest");
    let file = on_disk(&rig.folder);
    assert_eq!(file.len(), 3);
    assert_eq!(file[0]["commandName"], json!("Rewrite"));
    assert_eq!(file[2]["original"], json!("  two\nwords é🙂 \n"));
    assert_eq!(file[2]["result"], json!("  one \n"));
    let ids: Vec<&str> = file.iter().map(|e| e["id"].as_str().unwrap()).collect();
    for id in &ids {
        assert!(uuid::Uuid::parse_str(id).is_ok() && id.len() == 36, "{id}");
        assert_eq!(*id, id.to_uppercase(), "capitals, as Swift writes it");
    }
    assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2]);
    assert_eq!(mode(&rig.folder.join(FILE)), 0o600);
    assert_eq!(
        rig.originals(),
        ["last", "  two\nwords é🙂 \n", "  two\nwords é🙂 \n"]
    );
}

#[test]
fn every_call_reads_the_file_again() {
    let rig = start_empty();
    rig.add("n", "mine", "r");
    put(
        &rig.folder,
        FILE,
        versioned(&[made(5, "n", "changed", "r")]).as_bytes(),
    );
    assert_eq!(rig.originals(), ["changed"]);
    rig.add("n", "next", "r");
    assert_eq!(rig.originals(), ["next", "changed"]);
    move_away(&rig.folder.join(FILE));
    assert!(
        rig.history.entries().0.is_empty(),
        "nothing is held in memory"
    );
}

#[test]
fn a_fix_over_thirty_days_is_not_shown_and_leaves_the_disk_with_the_next_one() {
    let text = bare(&[
        made(MONTH - 60, "n", "just young enough", "r"),
        made(MONTH + 60, "n", "just too old", "r"),
    ]);
    let rig = start_with(&text);
    assert_eq!(rig.originals(), ["just young enough"]);
    assert_eq!(
        bytes(&rig.folder, FILE),
        text.as_bytes(),
        "a good file is not rewritten"
    );
    rig.add("n", "new", "r");
    let kept: Vec<Value> = on_disk(&rig.folder)
        .iter()
        .map(|e| e["original"].clone())
        .collect();
    assert_eq!(kept, [json!("new"), json!("just young enough")]);
}

#[test]
fn off_means_that_nothing_is_written_and_what_is_stored_stays_visible() {
    let empty = start_empty();
    empty.switch(false);
    empty.add("n", "secret", "r");
    assert!(history_names(&empty.folder).is_empty());

    let text = bare(&[made(5, "n", "stored", "r")]);
    let rig = start_with(&text);
    // In memory only: what counts is the switch as it is now.
    rig.preferences.change(|p| p.keep_history = false);
    rig.add("n", "secret", "r");
    assert_eq!(bytes(&rig.folder, FILE), text.as_bytes());
    assert_eq!(history_names(&rig.folder), [FILE]);
    assert_eq!(rig.originals(), ["stored"]);
    rig.switch(true);
    rig.add("n", "after", "r");
    assert_eq!(rig.originals(), ["after", "stored"]);
}

#[test]
fn a_switch_that_cannot_be_read_counts_as_off() {
    let settings: [&[u8]; 6] = [
        br#"{"keepHistory":"yes"}"#,
        br#"{"version":1}"#,
        br#"{"version":1,"keepHistory":null}"#,
        br#"{"version":9}"#,
        b"\xff\xfe",
        b"{ nope",
    ];
    let stays_off = |folder: &std::path::Path, what: &str| {
        for _ in 0..2 {
            let rig = start_on(folder);
            rig.add("n", "secret", "r");
            assert!(history_names(folder).is_empty(), "{what}");
        }
    };
    for text in settings {
        let folder = folder();
        put(&folder, "settings.json", text);
        stays_off(&folder, &String::from_utf8_lossy(text));
    }
    let blocked = folder();
    fs::create_dir(blocked.join("settings.json")).unwrap();
    stays_off(&blocked, "a folder in the way");
    let closed = folder();
    put(&closed, "settings.json", br#"{"keepHistory":true}"#);
    set_mode(&closed.join("settings.json"), 0o000);
    stays_off(&closed, "no permission");
}

/// Test 14.
#[test]
fn a_write_that_fails_half_way_leaves_the_old_file_whole() {
    let text = versioned(&[made(5, "n", "old", "r")]);
    let rig = start_with(&text);
    put(&rig.folder, "history.new", b"half");
    assert_eq!(rig.originals(), ["old"]);
    move_away(&rig.folder.join("history.new"));
    fs::create_dir(rig.folder.join("history.new")).unwrap();
    rig.add("n", "lost", "r");
    assert_eq!(bytes(&rig.folder, FILE), text.as_bytes());
    assert_eq!(rig.originals(), ["old"]);
}

/// Test 24: one byte that is not text.
#[test]
fn a_file_that_is_not_text_is_set_aside_with_every_byte_and_saving_works() {
    let mut damaged = versioned(&[made(5, "n", "old", "r")]).into_bytes();
    damaged[2] = 0xff;
    let folder = folder();
    put(&folder, FILE, &damaged);
    let rig = start_on(&folder);
    assert_eq!(rig.history.problem(), Some(Problem::DamagedKept));
    assert_eq!(
        rig.history.sentence().as_deref(),
        Some("Your saved fixes couldn't be read. A copy was kept.")
    );
    let made_copies = copies(&folder, "history");
    assert_eq!(made_copies.len(), 1);
    assert_eq!(bytes(&folder, &made_copies[0]), damaged);
    rig.add("n", "new", "r");
    assert_eq!(rig.originals(), ["new"]);
    assert_eq!(copies(&folder, "history"), made_copies);
}

#[test]
fn a_file_with_one_bad_entry_keeps_the_others_and_the_whole_file_as_a_copy() {
    let text = versioned(&[
        made(5, "n", "good", "r"),
        json!({"id": 1}),
        made(9, "n", "also", "r"),
    ]);
    let rig = start_with(&text);
    assert_eq!(rig.history.problem(), Some(Problem::DamagedKept));
    let names = copies(&rig.folder, "history");
    assert_eq!(names.len(), 1);
    assert_eq!(bytes(&rig.folder, &names[0]), text.as_bytes());
    assert_eq!(on_disk(&rig.folder).len(), 2);
    assert_eq!(rig.originals(), ["good", "also"]);
}

/// A file damaged while the app runs is kept too, before `add` writes over it.
#[test]
fn a_file_damaged_after_the_start_is_copied_before_a_fix_is_saved() {
    let rig = start_empty();
    rig.add("n", "first", "r");
    put(&rig.folder, FILE, b"{ nope");
    rig.add("n", "next", "r");
    let names = copies(&rig.folder, "history");
    assert_eq!(names.len(), 1);
    assert_eq!(bytes(&rig.folder, &names[0]), b"{ nope");
    assert_eq!(rig.originals(), ["next"]);
}

#[test]
fn a_repair_that_fails_leaves_the_damaged_file_and_saves_nothing() {
    let folder = folder();
    put(&folder, FILE, b"{ nope");
    fs::create_dir(folder.join("history.new")).unwrap();
    let rig = start_on(&folder);
    assert_eq!(rig.history.problem(), Some(Problem::DamagedNotKept));
    rig.add("n", "new", "r");
    assert_eq!(bytes(&folder, FILE), b"{ nope");
    assert!(rig.history.holds_fixes());
}

/// Test 24: no read permission.
#[test]
fn a_file_that_cannot_be_opened_is_never_written() {
    let text = versioned(&[made(5, "n", "old", "r")]);
    let folder = folder();
    put(&folder, FILE, text.as_bytes());
    set_mode(&folder.join(FILE), 0o000);
    let rig = start_on(&folder);
    assert_eq!(rig.history.problem(), Some(Problem::Unreadable));
    assert_eq!(
        rig.history.sentence(),
        Some(format!(
            "Your saved fixes couldn't be opened. Changes won't be saved. The file is {}.",
            folder.join(FILE).display()
        ))
    );
    assert!(rig.history.entries().0.is_empty());
    assert!(rig.history.holds_fixes());
    rig.add("n", "new", "r");
    assert_eq!(history_names(&folder), [FILE]);
    assert_eq!(mode(&folder.join(FILE)), 0o000);
    set_mode(&folder.join(FILE), 0o600);
    assert_eq!(bytes(&folder, FILE), text.as_bytes());
    // What was found wrong is what was found at the last read.
    assert_eq!(rig.originals(), ["old"]);
    assert_eq!(rig.history.problem(), None);
    assert_eq!(rig.history.sentence(), None);
}

/// Test 24: a folder that cannot be written and has no lock file yet.
#[test]
fn without_the_lock_nothing_is_written() {
    let folder = folder();
    put(&folder, FILE, b"{ nope");
    set_mode(&folder, 0o500);
    let rig = start_on(&folder);
    assert_eq!(rig.history.problem(), Some(Problem::NoLock));
    rig.add("n", "new", "r");
    set_mode(&folder, 0o700);
    assert_eq!(names(&folder), [FILE]);
    assert_eq!(bytes(&folder, FILE), b"{ nope");
}

#[test]
fn without_the_lock_clear_still_deletes_and_no_fix_is_saved_after_it() {
    let folder = folder();
    put(
        &folder,
        FILE,
        versioned(&[made(5, "n", "old", "r")]).as_bytes(),
    );
    fs::create_dir(folder.join("lock")).unwrap();
    let rig = start_on(&folder);
    assert_eq!(rig.history.problem(), Some(Problem::NoLock));
    assert_eq!(rig.originals(), ["old"]);
    rig.history.clear().unwrap();
    assert_eq!(rig.history.problem(), Some(Problem::NoLock));
    rig.add("n", "new", "r");
    assert!(history_names(&folder).is_empty());
}

/// Test 25.
#[test]
fn a_file_from_a_newer_version_stays_the_same_byte_for_byte() {
    let text =
        json!({"version": 2, "entries": [made(5, "n", "theirs", "r")], "more": 1}).to_string();
    let rig = start_with(&text);
    assert_eq!(rig.history.problem(), Some(Problem::Newer));
    assert_eq!(
        rig.history.sentence().as_deref(),
        Some("Your saved fixes are from a newer version of Fix My Words. Changes won't be saved.")
    );
    assert_eq!(rig.originals(), ["theirs"]);
    assert!(rig.history.holds_fixes());
    rig.add("n", "mine", "r");
    assert_eq!(bytes(&rig.folder, FILE), text.as_bytes());
    assert_eq!(history_names(&rig.folder), [FILE]);
    rig.history.clear().unwrap();
    assert_eq!(rig.history.problem(), None);
    rig.add("n", "mine", "r");
    assert_eq!(rig.originals(), ["mine"]);
}

#[test]
fn something_that_may_be_deleted_is_a_recent_fix_an_unreadable_file_or_a_copy() {
    let rig = start_empty();
    assert!(!rig.history.holds_fixes());
    put(&rig.folder, FILE, versioned(&[]).as_bytes());
    assert!(!rig.history.holds_fixes());
    put(
        &rig.folder,
        FILE,
        versioned(&[made(MONTH + 60, "n", "old", "r")]).as_bytes(),
    );
    assert!(!rig.history.holds_fixes());
    put(
        &rig.folder,
        FILE,
        versioned(&[made(5, "n", "new", "r")]).as_bytes(),
    );
    assert!(rig.history.holds_fixes());
    move_away(&rig.folder.join(FILE));
    assert!(!rig.history.holds_fixes());
    for name in ["history.new", "history.broken-1700000000.json"] {
        put(&rig.folder, name, b"words");
        assert!(rig.history.holds_fixes(), "{name}");
        move_away(&rig.folder.join(name));
    }
    fs::create_dir(rig.folder.join(FILE)).unwrap();
    assert!(rig.history.holds_fixes());
}

/// Test 34.
#[test]
fn clear_leaves_no_copy_of_any_kind_and_the_next_fix_is_saved() {
    let good = versioned(&[made(5, "n", "old", "r")]);
    for state in ["good", "damaged", "closed", "newer"] {
        let folder = folder();
        let text = match state {
            "damaged" => "{ nope".to_string(),
            "newer" => r#"{"version":3}"#.to_string(),
            _ => good.clone(),
        };
        put(&folder, FILE, text.as_bytes());
        put(&folder, "history.new", b"half");
        for age in [0, DAY] {
            let name = format!("history.broken-{}.json", unix_now() - age);
            put(&folder, &name, good.as_bytes());
            if state == "closed" {
                set_mode(&folder.join(name), 0o000);
            }
        }
        if state == "closed" {
            set_mode(&folder.join(FILE), 0o000);
        }
        let rig = start_on(&folder);
        rig.history.clear().unwrap();
        assert!(
            history_names(&folder).is_empty(),
            "{state}: {:?}",
            names(&folder)
        );
        assert_eq!(rig.history.problem(), None, "{state}");
        assert_eq!(rig.history.sentence(), None, "{state}");
        assert!(!rig.history.holds_fixes(), "{state}");
        rig.add("n", "next", "r");
        assert_eq!(rig.originals(), ["next"], "{state}");
    }
}

#[test]
fn a_clear_that_cannot_delete_everything_says_so_and_deletes_the_rest() {
    let rig = start_empty();
    rig.add("n", "old", "r");
    put(&rig.folder, "history.broken-1700000000.json", b"words");
    fs::create_dir(rig.folder.join("history.new")).unwrap();
    assert!(rig.history.clear().is_err());
    assert_eq!(history_names(&rig.folder), ["history.new"]);
}

/// Test 36.
#[test]
fn a_start_deletes_the_set_aside_copies_over_thirty_days_and_no_others() {
    let now = unix_now();
    let young = format!("history.broken-{}.json", now - 29 * DAY);
    let old = format!("history.broken-{}.json", now - 31 * DAY);
    let other = format!("settings.broken-{}.json", now - 31 * DAY);
    for keep_history in [true, false] {
        let folder = folder();
        let settings = json!({"version": 1, "keepHistory": keep_history}).to_string();
        put(&folder, "settings.json", settings.as_bytes());
        for name in [&young, &old, &other] {
            put(&folder, name, b"words");
        }
        let _rig = start_on(&folder);
        assert_eq!(history_names(&folder), [young.as_str()]);
        assert!(folder.join(&other).exists());
    }
}

#[test]
fn a_change_is_told_after_a_fix_was_written_and_after_a_clear() {
    let rig = start_empty();
    let first = Arc::new(AtomicUsize::new(0));
    let count = first.clone();
    rig.history.on_changed(move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    rig.add("n", "one", "r");
    assert_eq!(first.load(Ordering::SeqCst), 1);
    rig.history.entries();
    rig.history.holds_fixes();
    rig.switch(false);
    rig.add("n", "off", "r");
    assert_eq!(first.load(Ordering::SeqCst), 1, "nothing was written");
    rig.history.clear().unwrap();
    assert_eq!(first.load(Ordering::SeqCst), 2);
    rig.switch(true);
    fs::create_dir(rig.folder.join("history.new")).unwrap();
    rig.add("n", "fails", "r");
    assert_eq!(first.load(Ordering::SeqCst), 2, "the write failed");
    fs::remove_dir(rig.folder.join("history.new")).unwrap();

    let second = Arc::new(AtomicUsize::new(0));
    let count = second.clone();
    rig.history.on_changed(move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    rig.add("n", "two", "r");
    assert_eq!(
        first.load(Ordering::SeqCst),
        2,
        "the first one was replaced"
    );
    assert_eq!(second.load(Ordering::SeqCst), 1);
}

#[test]
fn the_change_is_told_on_the_callers_thread_with_no_lock_held() {
    let (told, heard) = mpsc::channel();
    std::thread::spawn(move || {
        let rig = start_empty();
        let history = Arc::downgrade(&rig.history);
        let preferences = rig.preferences.clone();
        let caller = std::thread::current().id();
        let told_too = told.clone();
        rig.history.on_changed(move || {
            let history = history.upgrade().unwrap();
            let count = history.entries().0.len();
            history.holds_fixes();
            preferences.change(|_| {});
            let same = std::thread::current().id() == caller;
            told_too.send((same, count)).unwrap();
        });
        rig.add("n", "one", "r");
        rig.history.clear().unwrap();
    });
    let wait = Duration::from_secs(5);
    assert_eq!(heard.recv_timeout(wait), Ok((true, 1)), "after add");
    assert_eq!(heard.recv_timeout(wait), Ok((true, 0)), "after clear");
}
