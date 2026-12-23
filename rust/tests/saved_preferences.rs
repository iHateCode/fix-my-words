//! Part 1B, `settings.json`: what an unusable part does, the history switch, names this build does not
//! know, and the Settings window's rules on top of the new owner.
//!
//! The test marked `#[cfg(unix)]` needs Unix file permissions, so Windows leaves untested that history
//! is off when the settings file may not be read. A folder standing where the file goes covers the
//! same rule there.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use fix_my_words_poc::core::catalogue::{Choices, ModelChoice};
use fix_my_words_poc::core::commands::CommandId;
use fix_my_words_poc::core::document::{Document, Parsed};
use fix_my_words_poc::core::preferences::Preferences;
use fix_my_words_poc::core::resources;
use fix_my_words_poc::settings::{Keep, Part, Settings};
use fix_my_words_poc::store::{Kept, Problem, Store};
use fix_my_words_poc::types::Models;
use serde_json::{Value, json};

#[allow(dead_code)]
mod saved_support;
use saved_support::*;
#[allow(dead_code)]
mod support;
use support::key_store::FakeKeyStore;

const FILE: &str = "settings.json";
const FIRST: &str = "AAAAAAAA-0000-4000-8000-000000000001";

fn choice(id: &str, effort: Option<&str>) -> ModelChoice {
    ModelChoice {
        id: id.into(),
        effort: effort.map(Into::into),
    }
}

fn mine() -> Choices {
    Choices {
        main: choice("a/main", None),
        backup: choice("c/backup", Some("low")),
    }
}

/// Exactly what the Settings piece writes: no version, only the two models.
fn from_the_settings_piece() -> String {
    fix_my_words_poc::core::catalogue::write_choices(&mine())
}

fn usual_shortcut() -> Option<String> {
    let text = if cfg!(target_os = "windows") {
        "shift+control+F9"
    } else {
        "shift+meta+KeyW"
    };
    Some(text.into())
}

fn id(text: &str) -> CommandId {
    CommandId(uuid::Uuid::parse_str(text).unwrap())
}

fn good(text: &str) -> Preferences {
    match Preferences::parse(text) {
        Parsed::Good(preferences) => preferences,
        Parsed::Damaged(_) => panic!("damaged: {text}"),
        Parsed::Newer(_) => panic!("newer: {text}"),
    }
}

fn damaged(text: &str) -> Preferences {
    match Preferences::parse(text) {
        Parsed::Damaged(preferences) => preferences,
        Parsed::Good(_) => panic!("good: {text}"),
        Parsed::Newer(_) => panic!("newer: {text}"),
    }
}

/// One start of the app.
fn start(folder: &Path) -> Kept<Preferences> {
    Kept::open(Arc::new(Store::open(Some(folder.to_path_buf())).unwrap()))
}

fn on_disk(folder: &Path) -> Value {
    serde_json::from_slice(&bytes(folder, FILE)).unwrap()
}

/// The Settings window's rules on the settings in a folder, and the models the next fix uses.
fn window(folder: &Path) -> (Settings<FakeKeyStore>, Arc<Mutex<Models>>) {
    let models = Arc::new(Mutex::new(resources::models()));
    let keep = Keep {
        preferences: Arc::new(start(folder)),
        models: models.clone(),
    };
    (Settings::new(FakeKeyStore::default(), false, keep), models)
}

// ---- What `parse` gives ----

#[test]
fn no_file_gives_the_defaults() {
    let preferences = Preferences::default();
    assert_eq!(preferences.choices, Choices::default());
    assert!(preferences.keep_history);
    assert_eq!(preferences.main_shortcut, usual_shortcut());
    assert!(preferences.command_shortcuts.is_empty());
    assert!(preferences.unknown.is_empty());
    assert_eq!(start(&folder()).get(), preferences);
}

#[test]
fn a_file_that_cannot_be_used_at_all_gives_the_defaults_with_history_off() {
    let unread = Preferences {
        keep_history: false,
        ..Preferences::default()
    };
    assert_eq!(Preferences::unread(), unread);
    for text in ["", "{ nope", "[]", "7", "\"text\"", r#"{"main":{},}"#] {
        assert_eq!(damaged(text), unread, "{text:?}");
    }
}

#[test]
fn a_file_from_the_settings_piece_is_good_and_keeps_history_on() {
    let expected = Preferences {
        choices: mine(),
        ..Preferences::default()
    };
    assert_eq!(good(&from_the_settings_piece()), expected);
    assert_eq!(good("{}"), Preferences::default());
}

#[test]
fn every_setting_is_written_and_read_back() {
    let preferences = Preferences {
        choices: mine(),
        keep_history: false,
        main_shortcut: Some("alt+KeyK".into()),
        command_shortcuts: BTreeMap::from([(id(FIRST), "alt+Digit1".to_string())]),
        unknown: serde_json::Map::from_iter([("later".to_string(), json!([1, { "a": null }]))]),
    };
    let text = preferences.text();
    let written: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        written,
        json!({
            "version": 1,
            "main": { "id": "a/main", "effort": null },
            "backup": { "id": "c/backup", "effort": "low" },
            "keepHistory": false,
            "mainShortcut": "alt+KeyK",
            "commandShortcuts": { FIRST: "alt+Digit1" },
            "later": [1, { "a": null }],
        })
    );
    assert_eq!(good(&text), preferences);
}

/// History that is on is written too, and a shortcut that was cleared stays cleared.
#[test]
fn history_on_and_a_cleared_shortcut_are_written() {
    let preferences = Preferences {
        main_shortcut: None,
        ..Preferences::default()
    };
    let written: Value = serde_json::from_str(&preferences.text()).unwrap();
    assert_eq!(written["keepHistory"], json!(true));
    assert_eq!(written.get("mainShortcut"), Some(&Value::Null));
    assert_eq!(good(&preferences.text()).main_shortcut, None);
}

#[test]
fn an_unusable_value_is_damage_and_resets_only_its_own_setting() {
    let whole = json!({
        "main": { "id": "a/main", "effort": null },
        "backup": { "id": "c/backup", "effort": "low" },
        "keepHistory": true,
        "mainShortcut": "alt+KeyK",
        "commandShortcuts": { FIRST: "alt+Digit1" },
    });
    let all = good(&whole.to_string());
    let with = |name: &str, value: Value| {
        let mut file = whole.clone();
        file[name] = value;
        damaged(&file.to_string())
    };
    let default = Preferences::default();
    for unusable in [
        json!(7),
        json!({}),
        json!({ "id": "" }),
        json!({ "id": 7, "effort": null }),
        json!({ "id": "a/main", "effort": 7 }),
    ] {
        let mut expected = all.clone();
        expected.choices.main = default.choices.main.clone();
        assert_eq!(with("main", unusable.clone()), expected, "{unusable}");
        let mut expected = all.clone();
        expected.choices.backup = default.choices.backup.clone();
        assert_eq!(with("backup", unusable.clone()), expected, "{unusable}");
    }

    let expected = Preferences {
        main_shortcut: usual_shortcut(),
        ..all.clone()
    };
    assert_eq!(with("mainShortcut", json!(7)), expected);

    let expected = Preferences {
        command_shortcuts: BTreeMap::new(),
        ..all.clone()
    };
    assert_eq!(with("commandShortcuts", json!("alt+Digit1")), expected);

    for unusable in [json!("true"), json!(1), json!(null)] {
        let expected = Preferences {
            keep_history: false,
            ..all.clone()
        };
        assert_eq!(
            with("keepHistory", unusable.clone()),
            expected,
            "{unusable}"
        );
    }
}

#[test]
fn a_missing_setting_is_not_damage() {
    let preferences = good(r#"{"backup":{"id":"c/backup","effort":"low"}}"#);
    assert_eq!(preferences.choices.main, Choices::default().main);
    assert_eq!(preferences.choices.backup, mine().backup);
    assert!(preferences.keep_history);
}

/// Damage elsewhere must not switch history back on, nor off when the file says it is on.
#[test]
fn a_damaged_file_keeps_history_on_only_when_it_says_so() {
    assert!(damaged(r#"{"main":7,"keepHistory":true}"#).keep_history);
    assert!(!damaged(r#"{"main":7,"keepHistory":false}"#).keep_history);
    assert!(!damaged(r#"{"main":7}"#).keep_history);
}

#[test]
fn a_newer_file_gives_what_is_understood() {
    let newer = |text: &str| match Preferences::parse(text) {
        Parsed::Newer(preferences) => preferences,
        _ => panic!("not newer: {text}"),
    };
    let text = r#"{"version":2,"keepHistory":true,"main":{"id":"a/main","effort":null}}"#;
    assert!(newer(text).keep_history);
    assert_eq!(newer(text).choices.main, mine().main);
    // It is not a good file without the switch, so history is off.
    assert!(!newer(r#"{"version":2}"#).keep_history);
}

// ---- On disk ----

/// Test 7.
#[test]
fn only_the_unusable_part_is_reset_also_after_a_second_start() {
    let folder = folder();
    let text = r#"{"main":{"id":""},"backup":{"id":"c/backup","effort":"low"}}"#;
    put(&folder, FILE, text.as_bytes());
    let expected = Preferences {
        choices: Choices {
            backup: mine().backup,
            ..Choices::default()
        },
        keep_history: false,
        ..Preferences::default()
    };
    let first = start(&folder);
    assert_eq!(first.problem(), Some(Problem::DamagedKept));
    assert_eq!(first.get(), expected);
    let copies = copies(&folder, "settings");
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert_eq!(bytes(&folder, &copies[0]), text.as_bytes());
    drop(first);

    let second = start(&folder);
    assert_eq!(second.problem(), None);
    assert_eq!(second.get(), expected);
}

/// Test 7.
#[test]
fn the_file_from_the_settings_piece_is_read_and_left_alone() {
    let folder = folder();
    put(&folder, FILE, from_the_settings_piece().as_bytes());
    for _ in 0..2 {
        let kept = start(&folder);
        assert_eq!(kept.problem(), None);
        assert_eq!(kept.get().choices, mine());
        assert!(kept.get().keep_history);
    }
    assert_eq!(bytes(&folder, FILE), from_the_settings_piece().as_bytes());
    assert_eq!(names(&folder), ["lock", FILE]);
}

/// Test 25.
#[test]
fn a_newer_settings_file_is_the_same_byte_for_byte_after_a_change() {
    let folder = folder();
    let text = br#"{ "version": 2, "main": {"id": "a/main", "effort": null}, "later": 1 }"#;
    put(&folder, FILE, text);
    let kept = start(&folder);
    assert_eq!(kept.problem(), Some(Problem::Newer));
    assert!(
        kept.update(|preferences| preferences.choices = Choices::default())
            .is_err()
    );
    assert_eq!(bytes(&folder, FILE), text);
    assert_eq!(names(&folder), ["lock", FILE]);
}

/// Test 26.
#[test]
fn a_name_this_build_does_not_know_survives_a_changed_model() {
    let folder = folder();
    let later = json!({ "deep": [1, "two", null] });
    put(
        &folder,
        FILE,
        json!({ "later": later }).to_string().as_bytes(),
    );
    let (mut settings, _) = window(&folder);
    settings.type_model(Part::Main, "a/new");
    let file = on_disk(&folder);
    assert_eq!(file["main"]["id"], json!("a/new"));
    assert_eq!(file["later"], later);
}

/// Test 27: each call to another setting.
#[test]
fn many_updates_from_two_threads_each_to_another_setting_are_all_kept() {
    let folder = folder();
    let kept = start(&folder);
    let other = |number: u32| id(&format!("BBBBBBBB-0000-4000-8000-{number:012}"));
    // The sleep sits between reading and writing the live copy, where the other thread would slip in.
    let pause = || std::thread::sleep(std::time::Duration::from_millis(2));
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for number in 0..40 {
                kept.update(|preferences| {
                    pause();
                    preferences
                        .command_shortcuts
                        .insert(other(number), number.to_string());
                })
                .unwrap();
            }
        });
        scope.spawn(|| {
            for number in 0..40 {
                kept.update(|preferences| {
                    pause();
                    preferences
                        .unknown
                        .insert(format!("name{number}"), json!(number));
                })
                .unwrap();
            }
        });
    });
    let all = kept.get();
    assert_eq!(all.command_shortcuts.len(), 40);
    assert_eq!(all.unknown.len(), 40);
    drop(kept);
    assert_eq!(start(&folder).get(), all);
}

/// Test 37: a bad value, a file that is not text, and a file that cannot be opened.
#[test]
fn history_stays_off_when_the_file_cannot_be_read_also_after_a_second_start() {
    for damaged in [
        &br#"{"keepHistory":"no"}"#[..],
        br#"{"keepHistory":false,"main":7}"#,
        b"\xff\xfe",
        b"{ nope",
    ] {
        let folder = folder();
        put(&folder, FILE, damaged);
        for _ in 0..2 {
            assert!(!start(&folder).get().keep_history, "{damaged:?}");
        }
        assert_eq!(on_disk(&folder)["keepHistory"], json!(false));
    }
    let folder = folder();
    fs::create_dir(folder.join(FILE)).unwrap();
    for _ in 0..2 {
        let kept = start(&folder);
        assert_eq!(kept.problem(), Some(Problem::Unreadable));
        assert!(!kept.get().keep_history);
    }
}

/// Test 37.
#[cfg(unix)]
#[test]
fn history_stays_off_when_the_file_may_not_be_read() {
    let folder = folder();
    let text = br#"{"keepHistory":false}"#;
    put(&folder, FILE, text);
    set_mode(&folder.join(FILE), 0o000);
    for _ in 0..2 {
        let kept = start(&folder);
        assert_eq!(kept.problem(), Some(Problem::Unreadable));
        assert!(!kept.get().keep_history);
    }
    set_mode(&folder.join(FILE), 0o600);
    assert_eq!(bytes(&folder, FILE), text);
}

/// Test 38: the write fails after the copy was made.
#[test]
fn a_repair_that_fails_leaves_the_damaged_file_and_the_next_start_repairs_it() {
    let folder = folder();
    let text = br#"{"main":7,"keepHistory":true}"#;
    put(&folder, FILE, text);
    let in_the_way = folder.join("settings.new");
    fs::create_dir(&in_the_way).unwrap();
    let first = start(&folder);
    assert_eq!(first.problem(), Some(Problem::DamagedNotKept));
    assert!(first.get().keep_history);
    assert!(
        first
            .update(|preferences| preferences.keep_history = false)
            .is_err()
    );
    assert_eq!(bytes(&folder, FILE), text);
    let made = copies(&folder, "settings");
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!(bytes(&folder, &made[0]), text);
    drop(first);

    move_away(&in_the_way);
    let second = start(&folder);
    assert_eq!(second.problem(), Some(Problem::DamagedKept));
    assert_eq!(on_disk(&folder)["keepHistory"], json!(true));
    for name in copies(&folder, "settings") {
        assert_eq!(bytes(&folder, &name), text, "{name}");
    }
}

/// Test 38: the app stopped between the copy and the write.
#[test]
fn a_start_after_a_stop_between_the_two_steps_repairs_the_file() {
    let folder = folder();
    let text = br#"{"main":7}"#;
    put(&folder, FILE, text);
    let earlier = "settings.broken-100.json";
    fs::hard_link(folder.join(FILE), folder.join(earlier)).unwrap();
    let kept = start(&folder);
    assert_eq!(kept.problem(), Some(Problem::DamagedKept));
    assert_eq!(on_disk(&folder)["keepHistory"], json!(false));
    assert_eq!(bytes(&folder, earlier), text);
    assert!(
        kept.update(|preferences| preferences.choices = mine())
            .is_ok()
    );
}

// ---- The Settings window on top ----

#[test]
fn the_window_starts_from_the_kept_choices_and_a_change_is_saved() {
    let folder = folder();
    put(
        &folder,
        FILE,
        br#"{"main":{"id":"a/main","effort":null},"keepHistory":false}"#,
    );
    let (mut settings, models) = window(&folder);
    let used = |models: &Arc<Mutex<Models>>| models.lock().unwrap().clone();
    assert_eq!(used(&models).primary.id, "a/main");
    assert_eq!(settings.choice(Part::Main), &mine().main);

    settings.type_model(Part::Backup, "c/typed");
    assert_eq!(used(&models).backup.id, "c/typed");
    let file = on_disk(&folder);
    assert_eq!(file["backup"]["id"], json!("c/typed"));
    assert_eq!(file["main"]["id"], json!("a/main"));
    // The other settings are not the window's to change.
    assert_eq!(file["keepHistory"], json!(false));
}
