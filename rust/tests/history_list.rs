//! Piece 4, the rules of the History window and of the history switch, with no window.
#![cfg(not(target_os = "windows"))]

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use fix_my_words_poc::history::{
    HistoryList, HistorySwitch, NOT_DELETED, Question, SWITCH_NOT_SAVED, Side, copy_kept,
};
use fix_my_words_poc::platform::Desktop;
use fix_my_words_poc::types::*;

#[allow(dead_code)]
mod history_support;
use history_support::*;

fn three() -> Rig {
    start_with(&versioned(&[
        made(5, "Proofread", "teh cat", "the cat"),
        made(DAY, "Rewrite", "hello\none\ntwo\nthree\nfour\nfive", "hi"),
        made(2 * DAY, "Shorter", "long text", "short cat"),
        made(31 * DAY, "Proofread", "ancient cat", "Ancient"),
    ]))
}

fn rows(list: &HistoryList) -> Vec<&str> {
    list.rows().iter().map(|e| e.original.as_str()).collect()
}

#[test]
fn the_window_shows_the_recent_fixes_and_copies_all_of_a_text_in_the_row_it_shows() {
    let rig = three();
    let mut list = HistoryList::new(rig.history.clone());
    assert_eq!(
        rows(&list),
        ["teh cat", "hello\none\ntwo\nthree\nfour\nfive", "long text"]
    );
    assert_eq!(list.empty_line(), None);
    assert_eq!(list.problem_line(), None);
    assert_eq!(
        list.text(1, Side::Original),
        Some("hello\none\ntwo\nthree\nfour\nfive")
    );
    assert_eq!(list.text(1, Side::Result), Some("hi"));
    assert_eq!(list.text(3, Side::Result), None);

    list.set_search("CAT");
    assert_eq!(rows(&list), ["teh cat", "long text"]);
    assert_eq!(
        list.text(1, Side::Original),
        Some("long text"),
        "rows count what is shown"
    );
    assert_eq!(list.text(1, Side::Result), Some("short cat"));
    assert_eq!(list.text(2, Side::Original), None);
    assert_eq!(list.text(usize::MAX, Side::Original), None);

    rig.add("Proofread", "new cat", "New cat");
    list.refresh();
    assert_eq!(
        rows(&list),
        ["new cat", "teh cat", "long text"],
        "the search stays"
    );
    list.set_search("");
    assert_eq!(rows(&list).len(), 4);
}

#[test]
fn an_empty_window_says_why() {
    let rig = start_empty();
    let mut list = HistoryList::new(rig.history.clone());
    assert_eq!(list.empty_line(), Some("No fixes yet"));
    list.set_search("zzz");
    assert_eq!(list.empty_line(), Some("No fixes yet"), "nothing is stored");
    rig.add("n", "one", "r");
    list.refresh();
    assert_eq!(list.empty_line(), Some("No matches"));
    list.set_search("one");
    assert_eq!(list.empty_line(), None);
    rig.history.clear().unwrap();
    list.refresh();
    assert_eq!(list.empty_line(), Some("No fixes yet"));
    assert!(list.rows().is_empty() && list.text(0, Side::Original).is_none());
}

#[test]
fn the_window_shows_the_same_sentence_as_the_start() {
    let rig = start_with(r#"{"version":2}"#);
    let list = HistoryList::new(rig.history.clone());
    assert!(list.problem_line().is_some());
    assert_eq!(list.problem_line(), rig.history.sentence());
}

/// A desktop of which only the clipboard write is used. It notes whether the clipboard was marked in use.
struct Clipboard {
    in_use: Arc<AtomicBool>,
    busy: bool,
    /// The text, whether it was private, and whether `in_use` was set.
    written: std::sync::Mutex<Vec<(String, bool, bool)>>,
}

impl Desktop for Clipboard {
    fn set_clipboard_text(&self, text: &str, private: bool) -> Result<(), SetTextError> {
        if self.busy {
            return Err(SetTextError::Busy);
        }
        let held = self.in_use.load(Ordering::SeqCst);
        self.written
            .lock()
            .unwrap()
            .push((text.into(), private, held));
        Ok(())
    }
    fn front_target(&self) -> Option<Target> {
        None
    }
    fn access(&self, _: Target) -> Access {
        Access::Blocked
    }
    fn anchor(&self, _: Target) -> Rect {
        unreachable!("a copy asks for nothing else")
    }
    fn read_direct(&self, _: Target) -> DirectRead {
        unreachable!("a copy reads nothing")
    }
    fn bring_to_front(&self, _: Target) {
        unreachable!("a copy moves nothing")
    }
    fn is_focused(&self, _: Target) -> bool {
        false
    }
    fn modifiers_down(&self) -> bool {
        false
    }
    fn send(&self, _: Chord) -> Sent {
        unreachable!("a copy sends no keys")
    }
    fn clipboard_count(&self) -> u64 {
        0
    }
    fn save_clipboard(&self) -> Saved {
        unreachable!("a copy puts nothing back")
    }
    fn clipboard_text(&self) -> Result<Option<String>, Busy> {
        Ok(None)
    }
    fn restore_clipboard(&self, _: &Snapshot) -> Result<(), Busy> {
        unreachable!("a copy puts nothing back")
    }
    fn clear_clipboard(&self) -> Result<(), Busy> {
        unreachable!("a copy clears nothing by itself")
    }
    fn forget_copy(&self, _: &str) {
        unreachable!("the copy is the person's own")
    }
    fn pause(&self, _: Duration) {}
}

#[test]
fn a_copy_is_ordinary_holds_the_clipboard_and_never_cuts_into_a_fix() {
    let in_use = Arc::new(AtomicBool::new(false));
    let mut desktop = Clipboard {
        in_use: in_use.clone(),
        busy: false,
        written: Default::default(),
    };
    assert!(copy_kept(&desktop, &in_use, " kept \n"));
    assert_eq!(
        *desktop.written.lock().unwrap(),
        [(" kept \n".to_string(), false, true)]
    );
    assert!(!in_use.load(Ordering::SeqCst), "given back");

    in_use.store(true, Ordering::SeqCst);
    assert!(!copy_kept(&desktop, &in_use, "not now"));
    assert_eq!(desktop.written.lock().unwrap().len(), 1);
    assert!(in_use.load(Ordering::SeqCst), "it is still the fix's");

    in_use.store(false, Ordering::SeqCst);
    desktop.busy = true;
    assert!(!copy_kept(&desktop, &in_use, "busy"));
    assert_eq!(desktop.written.lock().unwrap().len(), 1);
    assert!(
        !in_use.load(Ordering::SeqCst),
        "given back also after a failure"
    );
}

#[test]
fn the_two_questions_read_as_on_the_mac() {
    let clear = Question::Clear;
    assert_eq!(
        (clear.title(), clear.yes(), clear.no()),
        ("Delete every saved fix?", "Clear history", "Cancel")
    );
    let stored = Question::DeleteStored;
    assert_eq!(
        (stored.title(), stored.yes(), stored.no()),
        (
            "History is now off. Delete the fixes already stored?",
            "Delete stored fixes",
            "Keep them"
        )
    );
}

fn switch(rig: &Rig) -> HistorySwitch {
    HistorySwitch::new(rig.history.clone(), rig.preferences.clone())
}

fn saved_switch(rig: &Rig) -> serde_json::Value {
    let settings: serde_json::Value =
        serde_json::from_slice(&bytes(&rig.folder, "settings.json")).unwrap();
    settings["keepHistory"].clone()
}

#[test]
fn turning_off_saves_at_once_asks_about_stored_fixes_and_deletes_nothing() {
    let rig = three();
    let mut switch = switch(&rig);
    assert!(switch.is_on());
    assert_eq!((switch.question(), switch.alert()), (None, None));
    let before = bytes(&rig.folder, FILE);
    switch.turn(false);
    assert!(!switch.is_on());
    assert_eq!(saved_switch(&rig), false);
    assert_eq!(switch.question(), Some(Question::DeleteStored));
    assert_eq!(switch.alert(), None);
    assert_eq!(bytes(&rig.folder, FILE), before);
    switch.cancel();
    assert_eq!(switch.question(), None);
    assert_eq!(bytes(&rig.folder, FILE), before);
    switch.turn(true);
    assert!(switch.is_on());
    assert_eq!(saved_switch(&rig), true);
    assert_eq!(switch.question(), None);
}

#[test]
fn turning_off_with_nothing_stored_asks_nothing() {
    let rig = start_empty();
    let mut switch = switch(&rig);
    switch.turn(false);
    assert_eq!((switch.is_on(), switch.question()), (false, None));
}

#[test]
fn turning_off_also_asks_when_only_a_copy_or_an_unreadable_file_is_left() {
    let copy = folder();
    put(&copy, "history.broken-1700000000.json", b"words");
    // Young enough to outlive the start.
    put(
        &copy,
        &format!("history.broken-{}.json", unix_now()),
        b"words",
    );
    let blocked = folder();
    fs::create_dir(blocked.join(FILE)).unwrap();
    for folder in [copy, blocked] {
        let rig = start_on(&folder);
        let mut switch = switch(&rig);
        switch.turn(false);
        assert_eq!(switch.question(), Some(Question::DeleteStored));
    }
}

#[test]
fn the_switch_shows_what_the_settings_say_now() {
    let rig = start_empty();
    let switch = switch(&rig);
    rig.switch(false);
    assert!(!switch.is_on());
}

#[test]
fn a_switch_that_cannot_be_saved_still_counts_until_the_app_quits_and_says_so() {
    for setting in [
        r#"{"version":2,"keepHistory":true}"#,
        r#"{"keepHistory":true}"#,
    ] {
        let folder = folder();
        put(&folder, "settings.json", setting.as_bytes());
        let rig = start_on(&folder);
        if !setting.contains("version") {
            fs::create_dir(folder.join("settings.new")).unwrap();
        }
        let mut switch = switch(&rig);
        switch.turn(false);
        assert!(!switch.is_on());
        assert_eq!(switch.alert(), Some(SWITCH_NOT_SAVED));
        rig.add("n", "secret", "r");
        assert!(history_names(&folder).is_empty());
        assert_eq!(bytes(&folder, "settings.json"), setting.as_bytes());
        switch.close_alert();
        assert_eq!(switch.alert(), None);
    }
}

#[test]
fn clear_history_always_asks_first_and_only_yes_deletes() {
    let empty = start_empty();
    let mut nothing = switch(&empty);
    nothing.ask_clear();
    assert_eq!(nothing.question(), Some(Question::Clear));

    let rig = three();
    let mut switch = switch(&rig);
    switch.confirm();
    assert_eq!(
        rig.originals().len(),
        3,
        "no question, so nothing to say yes to"
    );
    switch.ask_clear();
    assert_eq!(switch.question(), Some(Question::Clear));
    switch.cancel();
    assert_eq!(switch.question(), None);
    switch.confirm();
    assert_eq!(
        rig.originals().len(),
        3,
        "the question was answered with no"
    );
    switch.ask_clear();
    switch.confirm();
    assert_eq!((switch.question(), switch.alert()), (None, None));
    assert!(history_names(&rig.folder).is_empty());
    assert!(switch.is_on(), "clearing does not switch history off");
}

#[test]
fn yes_to_delete_stored_fixes_deletes_every_copy() {
    let rig = three();
    put(&rig.folder, "history.new", b"half");
    let mut switch = switch(&rig);
    switch.turn(false);
    switch.confirm();
    assert!(history_names(&rig.folder).is_empty());
    assert!(!switch.is_on());
    assert_eq!((switch.question(), switch.alert()), (None, None));
}

#[test]
fn a_delete_that_fails_says_so() {
    let rig = three();
    fs::create_dir(rig.folder.join("history.new")).unwrap();
    let mut switch = switch(&rig);
    switch.ask_clear();
    switch.confirm();
    assert_eq!(switch.question(), None);
    assert_eq!(switch.alert(), Some(NOT_DELETED));
    switch.close_alert();
    assert_eq!(switch.alert(), None);
}
