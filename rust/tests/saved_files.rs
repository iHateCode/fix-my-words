//! Small rules of the saved files: what counts as damage, and the lock.

use fix_my_words_poc::core::commands::{self, CommandFileError, CommandList};
use fix_my_words_poc::core::document::{Document, Parsed};
use fix_my_words_poc::core::preferences::Preferences;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};

#[cfg(unix)]
#[test]
fn only_the_user_can_open_the_lock_file() {
    use fix_my_words_poc::store::Store;
    use std::os::unix::fs::PermissionsExt;
    // Left for the system to clear.
    let folder = std::env::temp_dir().join(format!("fmw-lock-{}", std::process::id()));
    let _store = Store::open(Some(folder.clone())).expect("nobody else has the folder");
    let lock = std::fs::metadata(folder.join("lock")).unwrap();
    assert_eq!(lock.permissions().mode() & 0o777, 0o600);
}

#[test]
fn a_folder_that_a_quitting_copy_still_has_is_waited_for() {
    use fix_my_words_poc::store::Store;
    use std::time::{Duration, Instant};
    let folder = std::env::temp_dir().join(format!("fmw-wait-{}", std::process::id()));
    let open = |patience| Store::open_within(Some(folder.clone()), patience);
    let first = open(Duration::ZERO).expect("nobody else has the folder");

    let start = Instant::now();
    assert!(open(Duration::from_millis(200)).is_err(), "still in use");
    assert!(start.elapsed() >= Duration::from_millis(200));

    let quitting = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(first);
    });
    assert!(open(Duration::from_secs(30)).is_ok());
    assert!(start.elapsed() < Duration::from_secs(20), "it waited on");
    quitting.join().unwrap();
}

/// Its disk may be back tomorrow, so the link is not written over.
#[cfg(unix)]
#[test]
fn a_link_to_a_missing_place_is_not_a_missing_file() {
    use fix_my_words_poc::store::{Found, Problem, Store};
    let folder = std::env::temp_dir().join(format!("fmw-link-{}", std::process::id()));
    let store = Store::open(Some(folder.clone())).expect("nobody else has the folder");
    assert!(matches!(store.read("settings.json"), Found::Missing));
    let link = folder.join("settings.json");
    // The second one goes through a file as if it were a folder.
    for place in [
        folder.join("gone/settings.json"),
        folder.join("lock/settings.json"),
    ] {
        std::os::unix::fs::symlink(&place, &link).unwrap();
        let (read, problem) = store.load::<Preferences>();
        assert_eq!(problem, Some(Problem::Unreadable), "{place:?}");
        assert!(!read.keep_history);
        std::fs::rename(&link, folder.join("moved")).unwrap();
    }
}

// ---- The settings ----

fn damaged(text: &str) -> Preferences {
    match Preferences::parse(text) {
        Parsed::Damaged(preferences) => preferences,
        Parsed::Good(_) => panic!("good: {text}"),
        Parsed::Newer(_) => panic!("newer: {text}"),
    }
}

#[test]
fn the_default_shortcut_is_the_text_form_of_the_one_in_use() {
    let shortcut = if cfg!(target_os = "macos") {
        HotKey::new(Some(Modifiers::META | Modifiers::SHIFT), Code::KeyW)
    } else {
        HotKey::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::F9)
    };
    let default = Preferences::default().main_shortcut;
    assert_eq!(default, Some(shortcut.into_string()));
}

#[test]
fn one_bad_command_shortcut_does_not_take_the_others_along() {
    let good = "AAAAAAAA-0000-4000-8000-000000000001";
    for bad in [
        r#""not-an-id":"F5""#,
        r#""AAAAAAAA-0000-4000-8000-000000000002":7"#,
        // Another way to write an id, which this app never does.
        r#""AAAAAAAA000040008000000000000002":"F5""#,
        // The same id again, so that one of the two is lost.
        r#""aaaaaaaa-0000-4000-8000-000000000001":"F6""#,
    ] {
        let read = damaged(&format!(
            r#"{{"commandShortcuts":{{"{good}":"F6",{bad}}}}}"#
        ));
        let ids: Vec<_> = read.command_shortcuts.iter().collect();
        assert_eq!(ids.len(), 1);
        assert_eq!(
            (ids[0].0.to_string().as_str(), ids[0].1.as_str()),
            (good, "F6")
        );
    }
}

#[test]
fn a_strange_version_is_damage_and_a_higher_one_is_newer() {
    for version in ["\"1\"", "null", "0", "-1", "0.5", "1.5"] {
        let main = r#""main":{"id":"a/mine","effort":null}"#;
        let read = damaged(&format!(r#"{{"version":{version},{main}}}"#));
        assert_eq!(read.choices.main.id, "a/mine", "{version}");
        assert!(!read.keep_history);
    }
    let today = Preferences::parse(r#"{"main":{"id":"a/mine","effort":null}}"#);
    assert!(matches!(today, Parsed::Good(_)));
    for version in ["2", "2.0", "99999999999999999999"] {
        let text = format!(r#"{{"version":{version}}}"#);
        let Parsed::Newer(read) = Preferences::parse(&text) else {
            panic!("not newer: {version}");
        };
        assert!(!read.keep_history, "the file does not say that it is on");
    }
}

/// This app writes the two together, so the switch's name was damaged, and it may have said "off".
#[test]
fn a_file_with_a_version_but_no_history_switch_is_damaged() {
    for text in [r#"{"version":1}"#, r#"{"version":1,"jeepHistory":false}"#] {
        assert!(!damaged(text).keep_history, "{text}");
    }
}

#[test]
fn an_unknown_number_is_written_back_as_it_was() {
    let text = r#""later":[90.42225290942383,1.7976931348623157e+308,18446744073709551615]"#;
    let Parsed::Good(read) = Preferences::parse(&format!("{{{text}}}")) else {
        panic!("not good");
    };
    assert!(read.text().contains(text), "{}", read.text());
}

// ---- The commands ----

#[test]
fn a_command_needs_the_right_shape() {
    let id = "AAAAAAAA-0000-4000-8000-000000000001";
    for command in [
        // A list with the right values in the right order is no command.
        format!(r#"["{id}","n","i",false,null]"#),
        format!(r#"{{"id":"{{{id}}}","name":"n","instruction":"i","applyInstantly":false}}"#),
        format!(
            r#"{{"id":"{id}","name":"n","instruction":"i","applyInstantly":false,"builtInID":1}}"#
        ),
    ] {
        let text = format!(r#"{{"version":1,"commands":[{command}]}}"#);
        let refused = commands::import(&text) == Err(CommandFileError::Unreadable);
        assert!(refused, "{command}");
        let read = CommandList::parse(&text);
        assert!(matches!(read, Parsed::Damaged(list) if list.0 == commands::built_in()));
    }
}
