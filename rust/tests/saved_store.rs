//! Part 1B, the one safe store: what it finds, what it keeps, what it tells the person, and the lock.
//!
//! The tests marked `#[cfg(unix)]` need Unix file permissions. Windows therefore leaves untested: a
//! file with no read permission, a folder that cannot be written and has no lock file, and who can read
//! the folder and the files. A file that cannot be opened is still covered there, by a folder that
//! stands where the file goes.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use fix_my_words_poc::core::commands::CommandList;
use fix_my_words_poc::core::document::{Document, Parsed};
use fix_my_words_poc::core::preferences::Preferences;
use fix_my_words_poc::store::{self, Found, Kept, Problem, Store};

#[allow(dead_code)]
mod saved_support;
use saved_support::*;

/// A file of the test's own: "ok:<words>" is good, "new:<words>" is newer, anything else is damaged.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
struct Note(String);

impl Document for Note {
    const FILE: &'static str = "note.json";
    const WHAT: &'static str = "notes";
    fn unread() -> Note {
        Note("unread".into())
    }
    fn parse(text: &str) -> Parsed<Note> {
        if let Some(words) = text.strip_prefix("ok:") {
            Parsed::Good(Note(words.into()))
        } else if let Some(words) = text.strip_prefix("new:") {
            Parsed::Newer(Note(words.into()))
        } else {
            Parsed::Damaged(Note("usable".into()))
        }
    }
    fn text(&self) -> String {
        format!("ok:{}", self.0)
    }
}

/// A name so long that the live file and the writer's second file fit, and a set-aside name does not.
/// So the copy fails while a write over the file would still work.
const LONG: &str = concat!(
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    ".json"
);

#[derive(Clone, Default)]
struct LongName(String);

impl Document for LongName {
    const FILE: &'static str = LONG;
    const WHAT: &'static str = "notes";
    fn parse(_: &str) -> Parsed<LongName> {
        Parsed::Damaged(LongName::default())
    }
    fn text(&self) -> String {
        "repaired".into()
    }
}

fn store(folder: &Path) -> Store {
    Store::open(Some(folder.to_path_buf())).unwrap()
}

// ---- The folder ----

fn usual_folder() -> PathBuf {
    let base = if cfg!(target_os = "windows") {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
    } else {
        std::env::home_dir()
            .unwrap()
            .join("Library/Application Support")
    };
    // The new app's own, never the old app's "FixMyWords".
    base.join("FixMyWordsPOC")
}

#[test]
fn the_folder_is_the_new_apps_own_unless_a_test_build_names_another() {
    let other = folder();
    let other_text = other.to_str().unwrap();
    assert_eq!(store::folder(None, false), Some(usual_folder()));
    assert_eq!(store::folder(None, true), Some(usual_folder()));
    assert_eq!(store::folder(Some(other_text), true), Some(other.clone()));
    for ignored in [other_text, "relative/dir", ""] {
        assert_eq!(store::folder(Some(ignored), false), Some(usual_folder()));
    }
}

/// A mistyped test setting must never reach the person's real folder.
#[test]
fn a_test_folder_that_is_not_a_full_path_gives_no_folder() {
    for variable in ["relative/dir", "dir", ""] {
        assert_eq!(store::folder(Some(variable), true), None, "{variable:?}");
    }
}

// ---- Reading and writing ----

#[test]
fn a_missing_file_a_text_and_a_file_that_is_not_text_are_told_apart() {
    let folder = folder();
    let store = store(&folder);
    assert!(matches!(store.read("note.json"), Found::Missing));
    put(&folder, "note.json", b"words");
    assert!(matches!(store.read("note.json"), Found::Text(text) if text == "words"));
    put(&folder, "note.json", b"\xff\xfe");
    assert!(matches!(store.read("note.json"), Found::NotText));
    fs::create_dir(folder.join("other.json")).unwrap();
    assert!(matches!(store.read("other.json"), Found::Unreadable));
}

#[test]
fn a_write_replaces_the_whole_file_and_leaves_nothing_beside_it() {
    let folder = folder().join("deeper");
    let store = store(&folder);
    for text in ["a long first text", "second"] {
        store.write("note.json", text).unwrap();
        assert_eq!(bytes(&folder, "note.json"), text.as_bytes());
    }
    assert_eq!(names(&folder), ["lock", "note.json"]);
}

/// Test 14. The new text goes to a second file, so stopping at any point leaves a whole one.
#[test]
fn a_write_that_stops_half_way_leaves_the_old_file_whole() {
    let folder = folder();
    let store = store(&folder);
    store.write("settings.json", "old").unwrap();
    // What a crash leaves behind: it is neither read nor in the way.
    put(&folder, "settings.new", b"half");
    assert!(matches!(store.read("settings.json"), Found::Text(text) if text == "old"));
    store.write("settings.json", "new").unwrap();
    assert_eq!(bytes(&folder, "settings.json"), b"new");

    // Here the second file cannot be written at all.
    fs::create_dir(folder.join("settings.new")).unwrap();
    assert!(store.write("settings.json", "lost").is_err());
    assert_eq!(bytes(&folder, "settings.json"), b"new");
}

/// Test 14.
#[test]
fn a_save_that_fails_keeps_the_change_in_use_and_the_next_save_tries_again() {
    let folder = folder();
    put(&folder, "note.json", b"ok:old");
    let kept = Kept::<Note>::open(Arc::new(store(&folder)));
    let in_the_way = folder.join("note.new");
    fs::create_dir(&in_the_way).unwrap();
    assert!(kept.update(|note| note.0 = "new".into()).is_err());
    assert_eq!(kept.get(), Note("new".into()));
    assert_eq!(bytes(&folder, "note.json"), b"ok:old");
    assert!(kept.save().is_err());

    move_away(&in_the_way);
    assert!(kept.save().is_ok());
    assert_eq!(bytes(&folder, "note.json"), b"ok:new");
}

#[cfg(unix)]
#[test]
fn only_the_user_can_reach_the_folder_and_its_files() {
    let folder = folder().join("new");
    let store = store(&folder);
    store.write("note.json", "words").unwrap();
    store.set_aside("note.json").unwrap();
    assert_eq!(mode(&folder), 0o700);
    for name in names(&folder) {
        if name != "lock" {
            assert_eq!(mode(&folder.join(&name)), 0o600, "{name}");
        }
    }
}

// ---- A change and a save ----

#[test]
fn a_change_is_in_memory_until_it_is_saved() {
    let folder = folder();
    let kept = Kept::<Note>::open(Arc::new(store(&folder)));
    assert_eq!(kept.problem(), None);
    assert_eq!(kept.get(), Note::default());
    kept.change(|note| note.0 = "typed".into());
    assert_eq!(kept.get(), Note("typed".into()));
    assert!(!folder.join("note.json").exists());
    assert!(kept.save().is_ok());
    assert_eq!(bytes(&folder, "note.json"), b"ok:typed");
}

#[test]
fn nothing_is_written_when_nothing_changed() {
    let folder = folder();
    put(&folder, "note.json", b"ok:as it was");
    let kept = Kept::<Note>::open(Arc::new(store(&folder)));
    put(&folder, "note.json", b"ok:from elsewhere");
    assert!(kept.save().is_ok());
    assert_eq!(bytes(&folder, "note.json"), b"ok:from elsewhere");

    kept.update(|note| note.0 = "mine".into()).unwrap();
    put(&folder, "note.json", b"ok:from elsewhere again");
    assert!(kept.save().is_ok());
    assert_eq!(bytes(&folder, "note.json"), b"ok:from elsewhere again");
}

/// Test 27, the owner's lock. The sleep sits between reading and writing the live copy, where a second
/// thread would slip in if the two were not under one lock.
#[test]
fn updates_from_two_threads_are_all_kept() {
    let folder = folder();
    let kept = Kept::<Note>::open(Arc::new(store(&folder)));
    std::thread::scope(|scope| {
        for letter in ['a', 'b'] {
            let kept = &kept;
            scope.spawn(move || {
                for _ in 0..40 {
                    kept.update(|note| {
                        std::thread::sleep(std::time::Duration::from_millis(2));
                        note.0.push(letter);
                    })
                    .unwrap();
                }
            });
        }
    });
    let words = kept.get().0;
    for letter in ['a', 'b'] {
        assert_eq!(words.matches(letter).count(), 40, "{letter}");
    }
    assert_eq!(
        bytes(&folder, "note.json"),
        format!("ok:{words}").as_bytes()
    );
}

// ---- A file that cannot be used ----

/// A real change to each file, so that "nothing changed" cannot pass for "refused".
fn settings_change(preferences: &mut Preferences) {
    preferences.main_shortcut = Some("changed".into());
}

fn commands_change(commands: &mut CommandList) {
    commands.0.truncate(1);
}

#[test]
fn only_a_kept_damaged_file_leaves_saving_on() {
    assert!(!Problem::DamagedKept.stops_saving());
    for problem in [
        Problem::DamagedNotKept,
        Problem::Unreadable,
        Problem::Newer,
        Problem::NoLock,
    ] {
        assert!(problem.stops_saving(), "{problem:?}");
    }
}

#[test]
fn each_kind_of_file_gives_its_value_and_its_problem() {
    let folder = folder();
    let store = store(&folder);
    let load = || store.load::<Note>();
    assert_eq!(load(), (Note::default(), None));
    assert!(!folder.join("note.json").exists());

    put(&folder, "note.json", b"ok:mine");
    assert_eq!(load(), (Note("mine".into()), None));

    put(&folder, "note.json", b"new:later");
    assert_eq!(load(), (Note("later".into()), Some(Problem::Newer)));
    assert_eq!(bytes(&folder, "note.json"), b"new:later");

    // Damaged: what `parse` gave is used, and written over the file.
    put(&folder, "note.json", b"junk");
    assert_eq!(load(), (Note("usable".into()), Some(Problem::DamagedKept)));
    assert_eq!(bytes(&folder, "note.json"), b"ok:usable");

    // Not text: there is nothing to parse.
    put(&folder, "note.json", b"\xff");
    assert_eq!(load(), (Note("unread".into()), Some(Problem::DamagedKept)));
    assert_eq!(bytes(&folder, "note.json"), b"ok:unread");
}

/// A folder stands where the file goes, so it is there and cannot be read, on Windows too.
#[test]
fn a_file_that_cannot_be_opened_is_left_and_never_written() {
    let folder = folder();
    fs::create_dir_all(folder.join("note.json")).unwrap();
    let kept = Kept::<Note>::open(Arc::new(store(&folder)));
    assert_eq!(kept.problem(), Some(Problem::Unreadable));
    assert_eq!(kept.get(), Note("unread".into()));
    assert!(kept.update(|note| note.0 = "mine".into()).is_err());
    assert!(folder.join("note.json").is_dir());
    assert_eq!(names(&folder), ["lock", "note.json"]);
}

#[test]
fn a_newer_file_is_never_written_by_its_owner() {
    let folder = folder();
    put(&folder, "note.json", b"new:later");
    let kept = Kept::<Note>::open(Arc::new(store(&folder)));
    assert_eq!(kept.problem(), Some(Problem::Newer));
    assert!(kept.update(|note| note.0 = "mine".into()).is_err());
    assert_eq!(kept.get(), Note("mine".into()));
    assert_eq!(bytes(&folder, "note.json"), b"new:later");
    assert_eq!(names(&folder), ["lock", "note.json"]);
}

/// Test 24, a damaged byte that is not text: every byte is kept, and saving works.
#[test]
fn a_damaged_byte_is_set_aside_with_every_byte_kept() {
    fn check<T: Document>(stem: &str, good: &str, change: fn(&mut T)) {
        let folder = folder();
        let mut damaged = good.as_bytes().to_vec();
        damaged[good.len() / 2] = 0xff;
        put(&folder, T::FILE, &damaged);
        let kept = Kept::<T>::open(Arc::new(store(&folder)));
        assert_eq!(kept.problem(), Some(Problem::DamagedKept), "{stem}");
        let copies = copies(&folder, stem);
        assert_eq!(copies.len(), 1, "{stem}: {copies:?}");
        assert_eq!(bytes(&folder, &copies[0]), damaged, "{stem}");
        assert!(kept.update(change).is_ok(), "{stem}");
        let repaired = String::from_utf8(bytes(&folder, T::FILE)).unwrap();
        assert!(matches!(T::parse(&repaired), Parsed::Good(_)), "{stem}");
    }
    check("settings", &Preferences::default().text(), settings_change);
    check("commands", &CommandList::default().text(), commands_change);
}

/// Test 24, no read permission: left in place and never written.
#[cfg(unix)]
#[test]
fn a_file_with_no_read_permission_is_left_and_never_written() {
    fn check<T: Document>(stem: &str, change: fn(&mut T)) {
        let folder = folder();
        let text = T::default().text();
        put(&folder, T::FILE, text.as_bytes());
        set_mode(&folder.join(T::FILE), 0o000);
        let kept = Kept::<T>::open(Arc::new(store(&folder)));
        assert_eq!(kept.problem(), Some(Problem::Unreadable), "{stem}");
        assert!(kept.update(change).is_err(), "{stem}");
        set_mode(&folder.join(T::FILE), 0o600);
        assert_eq!(bytes(&folder, T::FILE), text.as_bytes(), "{stem}");
        let mut only = [T::FILE, "lock"];
        only.sort();
        assert_eq!(names(&folder), only);
    }
    check("settings", settings_change);
    check("commands", commands_change);
}

/// Test 24, a damaged file in a folder that cannot be written and has no lock file yet.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_gives_no_lock_and_keeps_the_damaged_file() {
    fn check<T: Document>(stem: &str, change: fn(&mut T)) {
        let folder = folder();
        put(&folder, T::FILE, b"{ damaged");
        set_mode(&folder, 0o500);
        let kept = Kept::<T>::open(Arc::new(store(&folder)));
        let problem = kept.problem();
        let saved = kept.update(change);
        set_mode(&folder, 0o700);
        assert_eq!(problem, Some(Problem::NoLock), "{stem}");
        assert!(saved.is_err(), "{stem}");
        assert_eq!(bytes(&folder, T::FILE), b"{ damaged", "{stem}");
        assert_eq!(names(&folder), [T::FILE]);
    }
    check("settings", settings_change);
    check("commands", commands_change);
}

/// The copy is a second name for the file, and the file stays where it is.
#[test]
fn setting_aside_gives_the_file_a_second_name() {
    let folder = folder();
    put(&folder, "commands.json", b"first");
    let store = store(&folder);
    let before = now();
    store.set_aside("commands.json").unwrap();
    let after = now();
    let copies = copies(&folder, "commands");
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert!(
        (before..=after).any(|second| copies[0] == format!("commands.broken-{second}.json")),
        "{copies:?}"
    );
    assert_eq!(bytes(&folder, "commands.json"), b"first");
    // Written in place, so that only a second name, not a copy of the bytes, sees it.
    put(&folder, "commands.json", b"later");
    assert_eq!(bytes(&folder, &copies[0]), b"later");
}

/// Test 28.
#[test]
fn a_taken_set_aside_name_gets_a_two_and_replaces_nothing() {
    let folder = folder();
    put(&folder, "settings.json", b"mine");
    let store = store(&folder);
    // Every name of the next few seconds is taken.
    let start = now();
    let taken: Vec<String> = (start..start + 30)
        .map(|second| format!("settings.broken-{second}.json"))
        .collect();
    for name in &taken {
        put(&folder, name, b"earlier");
    }
    store.set_aside("settings.json").unwrap();
    for name in &taken {
        assert_eq!(bytes(&folder, name), b"earlier", "{name}");
    }
    let new: Vec<String> = copies(&folder, "settings")
        .into_iter()
        .filter(|name| !taken.contains(name))
        .collect();
    assert_eq!(new.len(), 1, "{new:?}");
    assert!(
        (start..start + 30).any(|second| new[0] == format!("settings.broken-{second}-2.json")),
        "{new:?}"
    );
    assert_eq!(bytes(&folder, &new[0]), b"mine");
}

/// Test 28.
#[test]
fn two_damaged_files_set_aside_one_after_the_other_are_both_kept() {
    let folder = folder();
    let store = store(&folder);
    for damaged in ["first junk", "second junk"] {
        put(&folder, "note.json", damaged.as_bytes());
        assert_eq!(store.load::<Note>().1, Some(Problem::DamagedKept));
    }
    let mut kept: Vec<Vec<u8>> = copies(&folder, "note")
        .iter()
        .map(|name| bytes(&folder, name))
        .collect();
    kept.sort();
    assert_eq!(kept, [b"first junk".to_vec(), b"second junk".to_vec()]);
}

/// No copy, no write over the file.
#[test]
fn a_damaged_file_that_cannot_be_copied_is_not_written_over() {
    let folder = folder();
    put(&folder, LONG, b"junk");
    let store = Arc::new(store(&folder));
    // The write itself would work.
    store.write(LONG, "junk").unwrap();
    let kept = Kept::<LongName>::open(store);
    assert_eq!(kept.problem(), Some(Problem::DamagedNotKept));
    assert!(kept.update(|value| value.0 = "mine".into()).is_err());
    assert_eq!(bytes(&folder, LONG), b"junk");
}

// ---- The lock ----

/// Test 29.
#[test]
fn a_second_copy_of_the_app_cannot_open_the_folder_until_the_first_is_gone() {
    let folder = folder();
    let first = store(&folder);
    assert!(Store::open(Some(folder.clone())).is_err());
    drop(first);
    assert!(Store::open(Some(folder)).is_ok());
}

#[test]
fn a_kept_file_holds_the_folder_as_long_as_it_lives() {
    let folder = folder();
    let kept = Kept::<Note>::open(Arc::new(store(&folder)));
    assert!(Store::open(Some(folder.clone())).is_err());
    drop(kept);
    assert!(Store::open(Some(folder)).is_ok());
}

/// Test 39. A folder stands where the lock file goes.
#[test]
fn without_the_lock_nothing_is_written() {
    for (before, value) in [
        (Some(&b"ok:mine"[..]), "mine"),
        (None, ""),
        (Some(&b"junk"[..]), "usable"),
        (Some(&b"new:later"[..]), "later"),
    ] {
        let folder = folder();
        fs::create_dir_all(folder.join("lock")).unwrap();
        if let Some(text) = before {
            put(&folder, "note.json", text);
        }
        let listing = names(&folder);
        let store = Arc::new(store(&folder));
        assert!(store.write("note.json", "ok:written").is_err());
        assert!(before.is_none() || store.set_aside("note.json").is_err());
        let kept = Kept::<Note>::open(store);
        assert_eq!(kept.problem(), Some(Problem::NoLock), "{value:?}");
        assert_eq!(kept.get(), Note(value.into()));
        assert!(kept.update(|note| note.0 = "changed".into()).is_err());
        assert_eq!(names(&folder), listing);
        if let Some(text) = before {
            assert_eq!(bytes(&folder, "note.json"), text);
        }
    }
}

#[test]
fn with_no_folder_the_defaults_are_used_and_nothing_is_saved() {
    let store = Arc::new(Store::open(None).unwrap());
    assert!(store.write("note.json", "words").is_err());
    let kept = Kept::<Note>::open(store.clone());
    assert_eq!(kept.problem(), Some(Problem::NoLock));
    assert_eq!(kept.get(), Note::default());
    assert!(kept.update(|note| note.0 = "mine".into()).is_err());
    let (preferences, problem) = store.load::<Preferences>();
    assert_eq!(problem, Some(Problem::NoLock));
    assert!(preferences == Preferences::default());
}

// ---- Telling the person ----

#[test]
fn each_problem_has_its_sentence() {
    let folder = folder();
    let file = folder.join("commands.json").display().to_string();
    let say = |problem, folder| store::message::<CommandList>(problem, folder);
    let kept = "Your saved commands couldn't be read. A copy was kept.";
    let not_kept = "Your saved commands couldn't be read, and Fix My Words couldn't repair the file. Changes won't be saved.";
    let unreadable = "Your saved commands couldn't be opened. Changes won't be saved.";
    let newer =
        "Your saved commands are from a newer version of Fix My Words. Changes won't be saved.";
    let no_lock =
        "Fix My Words couldn't lock its folder, so changes to your saved commands won't be saved.";

    assert_eq!(say(Problem::DamagedKept, Some(&folder)), kept);
    assert_eq!(say(Problem::Newer, Some(&folder)), newer);
    for (problem, words) in [
        (Problem::DamagedNotKept, not_kept),
        (Problem::Unreadable, unreadable),
        (Problem::NoLock, no_lock),
    ] {
        assert_eq!(
            say(problem, Some(&folder)),
            format!("{words} The file is {file}.")
        );
    }
    for (problem, words) in [
        (Problem::DamagedKept, kept),
        (Problem::DamagedNotKept, not_kept),
        (Problem::Unreadable, unreadable),
        (Problem::Newer, newer),
        (Problem::NoLock, no_lock),
    ] {
        assert_eq!(say(problem, None), words);
    }
}

#[test]
fn the_sentence_names_the_settings_file_for_the_settings() {
    let folder = folder();
    assert_eq!(
        store::message::<Preferences>(Problem::Unreadable, Some(&folder)),
        format!(
            "Your saved settings couldn't be opened. Changes won't be saved. The file is {}.",
            folder.join("settings.json").display()
        )
    );
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
