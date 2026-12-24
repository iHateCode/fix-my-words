//! Piece 4, the two screens without a screen: the History window and the history part of General.
#![cfg(not(target_os = "windows"))]

use std::cell::RefCell;
use std::fs;
use std::rc::Rc;

use fix_my_words_poc::history::{HistorySwitch, NOT_DELETED};
use fix_my_words_poc::history_window::{HistoryScreen, SwitchScreen};
use fix_my_words_poc::platform::short_date;
use fix_my_words_poc::ui::{HistoryWindow, SettingsWindow};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model, SharedString};

#[allow(dead_code)]
mod history_support;
use history_support::*;

fn platform() {
    thread_local!(static STARTED: std::cell::OnceCell<()> = const { std::cell::OnceCell::new() });
    STARTED.with(|started| {
        started.get_or_init(i_slint_backend_testing::init_no_event_loop);
    });
}

fn show(window: &slint::Window, width: f32, height: f32) {
    window.set_size(slint::LogicalSize::new(width, height));
    window.dispatch_event(WindowEvent::WindowActiveChanged(true));
}

fn key(window: &slint::Window, key: impl Into<SharedString>) {
    let text = key.into();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
}

/// What a screen reader can reach under this label.
fn labelled<C: ComponentHandle>(window: &C, label: &str) -> Vec<ElementHandle> {
    ElementHandle::find_by_accessible_label(window, label)
        .filter(|element| !matches!(element.accessible_role(), None | Some(AccessibleRole::None)))
        .collect()
}

fn press<C: ComponentHandle>(window: &C, label: &str) {
    labelled(window, label)
        .pop()
        .unwrap_or_else(|| panic!("no {label}"))
        .invoke_accessible_default_action();
}

struct Shown {
    window: HistoryWindow,
    screen: Rc<HistoryScreen>,
    copied: Rc<RefCell<Vec<String>>>,
}

fn history_window(rig: &Rig) -> Shown {
    platform();
    let window = HistoryWindow::new().unwrap();
    let copied: Rc<RefCell<Vec<String>>> = Rc::default();
    let note = copied.clone();
    let screen = HistoryScreen::new(&window, rig.history.clone(), move |text| {
        note.borrow_mut().push(text.to_string())
    });
    window.show().unwrap();
    show(window.window(), 640., 600.);
    Shown {
        window,
        screen,
        copied,
    }
}

impl Shown {
    fn originals(&self) -> Vec<String> {
        let rows = self.window.get_rows();
        rows.iter().map(|row| row.original.to_string()).collect()
    }
}

#[test]
fn the_history_window_fills_searches_and_copies() {
    let long = "one\ntwo\nthree\nfour\nfive\nsix";
    let list = [
        made(5, "Proofread", "teh cat", "the cat"),
        made(DAY, "Rewrite", long, "six lines"),
    ];
    let dates: Vec<f64> = list.iter().map(|e| e["date"].as_f64().unwrap()).collect();
    let rig = start_with(&versioned(&list));
    let shown = history_window(&rig);
    let rows = shown.window.get_rows();
    assert_eq!(rows.row_count(), 2);
    let first = rows.row_data(0).unwrap();
    assert_eq!(first.name, "Proofread");
    assert_eq!(first.original, "teh cat");
    assert_eq!(first.result, "the cat");
    assert_eq!(first.time, short_date(dates[0]).as_str());
    assert_eq!(
        rows.row_data(1).unwrap().time,
        short_date(dates[1]).as_str()
    );
    assert_eq!(shown.window.get_empty_line(), "");
    assert_eq!(shown.window.get_problem(), "");

    shown.window.invoke_search_edited("SIX".into());
    assert_eq!(shown.originals(), [long]);
    shown.window.invoke_copy_original(0);
    shown.window.invoke_copy_result(0);
    assert_eq!(*shown.copied.borrow(), [long, "six lines"]);
    for row in [1, 7, -1] {
        shown.window.invoke_copy_original(row);
        shown.window.invoke_copy_result(row);
    }
    assert_eq!(shown.copied.borrow().len(), 2, "there is no such row");

    shown.window.invoke_search_edited("zzz".into());
    assert!(shown.originals().is_empty());
    assert_eq!(shown.window.get_empty_line(), "No matches");

    shown.window.invoke_search_edited("".into());
    rig.add("Shorter", "made while open", "r");
    shown.screen.refresh();
    assert_eq!(shown.originals(), ["made while open", "teh cat", long]);
    rig.history.clear().unwrap();
    shown.screen.refresh();
    assert!(shown.originals().is_empty());
    assert_eq!(shown.window.get_empty_line(), "No fixes yet");
}

#[test]
fn the_history_window_says_what_is_wrong_with_the_file() {
    let rig = start_with(r#"{"version":2}"#);
    let shown = history_window(&rig);
    assert_eq!(
        shown.window.get_problem(),
        rig.history.sentence().unwrap().as_str()
    );
}

#[test]
fn the_copy_buttons_have_the_macs_names() {
    let rig = start_with(&versioned(&[made(5, "Proofread", "teh cat", "the cat")]));
    let shown = history_window(&rig);
    press(&shown.window, "Copy original");
    press(&shown.window, "Copy result");
    assert_eq!(*shown.copied.borrow(), ["teh cat", "the cat"]);
}

#[test]
fn escape_and_command_w_ask_to_close_the_history_window() {
    let rig = start_empty();
    let shown = history_window(&rig);
    let asked: Rc<RefCell<u32>> = Rc::default();
    let count = asked.clone();
    shown
        .window
        .on_close_wanted(move || *count.borrow_mut() += 1);
    let window = shown.window.window();
    key(window, Key::Escape);
    assert_eq!(*asked.borrow(), 1);
    // Slint gives Cmd as its "control" on a Mac.
    let held = SharedString::from(Key::Control);
    window.dispatch_event(WindowEvent::KeyPressed { text: held.clone() });
    key(window, "w");
    window.dispatch_event(WindowEvent::KeyReleased { text: held });
    assert_eq!(*asked.borrow(), 2);
}

const SWITCH: &str = "Keep a history of fixes (30 days)";

struct General {
    window: SettingsWindow,
    screen: Rc<SwitchScreen>,
}

fn general(rig: &Rig) -> General {
    platform();
    let window = SettingsWindow::new().unwrap();
    let switch = HistorySwitch::new(rig.history.clone(), rig.preferences.clone());
    let screen = SwitchScreen::new(&window, switch);
    window.show().unwrap();
    show(window.window(), 620., 576.);
    General { window, screen }
}

impl General {
    fn question(&self) -> (String, String, String) {
        (
            self.window.get_history_question_title().into(),
            self.window.get_history_question_yes().into(),
            self.window.get_history_question_no().into(),
        )
    }
    fn asks_nothing(&self) -> bool {
        self.window.get_history_question_title() == ""
    }
}

fn one() -> Rig {
    start_with(&versioned(&[made(5, "n", "stored", "r")]))
}

#[test]
fn the_general_tab_fills_and_follows_its_switch_and_questions() {
    let rig = one();
    let general = general(&rig);
    assert!(general.window.get_history_shown());
    assert!(general.window.get_history_on());
    assert!(general.asks_nothing());
    assert_eq!(general.window.get_history_alert(), "");

    general.window.invoke_history_toggled(false);
    assert!(!general.window.get_history_on());
    assert!(!rig.preferences.get().keep_history);
    assert_eq!(
        general.question(),
        (
            "History is now off. Delete the fixes already stored?".into(),
            "Delete stored fixes".into(),
            "Keep them".into()
        )
    );
    general.window.invoke_history_cancelled();
    assert!(general.asks_nothing());
    assert_eq!(rig.originals(), ["stored"]);

    general.window.invoke_history_clear();
    assert_eq!(
        general.question(),
        (
            "Delete every saved fix?".into(),
            "Clear history".into(),
            "Cancel".into()
        )
    );
    general.window.invoke_history_confirmed();
    assert!(general.asks_nothing());
    assert!(history_names(&rig.folder).is_empty());
}

#[test]
fn the_general_tab_shows_a_failed_delete_until_ok() {
    let rig = one();
    fs::create_dir(rig.folder.join("history.new")).unwrap();
    let general = general(&rig);
    general.window.invoke_history_clear();
    general.window.invoke_history_confirmed();
    assert_eq!(general.window.get_history_alert(), NOT_DELETED);
    press(&general.window, "OK");
    assert_eq!(general.window.get_history_alert(), "");
}

#[test]
fn closing_settings_cancels_the_question_and_forgets_the_message() {
    let rig = one();
    fs::create_dir(rig.folder.join("history.new")).unwrap();
    let general = general(&rig);
    general.window.invoke_history_clear();
    general.window.invoke_history_confirmed();
    general.screen.close();
    assert_eq!(general.window.get_history_alert(), "");
    general.window.invoke_history_clear();
    general.screen.close();
    assert!(general.asks_nothing());
    fs::remove_dir(rig.folder.join("history.new")).unwrap();
    rig.add("n", "kept", "r");
    general.window.invoke_history_confirmed();
    assert_eq!(rig.originals(), ["kept"], "a closed question has no yes");
}

#[test]
fn settings_opening_reads_the_switch_again() {
    let rig = one();
    let general = general(&rig);
    rig.switch(false);
    general.screen.refresh();
    assert!(!general.window.get_history_on());
}

#[test]
fn the_controls_of_the_general_tab_are_there_and_work() {
    let rig = one();
    let general = general(&rig);
    let window = &general.window;
    let note = "Clipboard managers may record text copied from apps that Fix My Words can't read directly. Clipboard items over 50 MB can't be restored: with a large picture or text there, nothing is copied or pasted.";
    assert!(
        ElementHandle::find_by_accessible_label(window, note)
            .next()
            .is_some(),
        "the note on clipboard managers"
    );
    press(window, SWITCH);
    assert!(!rig.preferences.get().keep_history);
    press(window, "Keep them");
    assert!(general.asks_nothing());
    assert_eq!(rig.originals(), ["stored"]);
    press(window, SWITCH);
    assert!(rig.preferences.get().keep_history);
    press(window, "Clear history…");
    press(window, "Cancel");
    assert!(general.asks_nothing());
    assert_eq!(rig.originals(), ["stored"]);
    press(window, "Clear history…");
    press(window, "Clear history");
    assert!(history_names(&rig.folder).is_empty());
    press(window, SWITCH);
    assert!(general.asks_nothing(), "nothing is stored");
}

/// A key pressed by habit must not delete the fixes.
#[test]
fn escape_answers_no_and_return_does_not_delete() {
    let rig = one();
    let general = general(&rig);
    press(&general.window, "Clear history…");
    key(general.window.window(), Key::Return);
    assert_eq!(rig.originals(), ["stored"]);
    if general.asks_nothing() {
        press(&general.window, "Clear history…");
    }
    key(general.window.window(), Key::Escape);
    assert!(general.asks_nothing());
    assert_eq!(rig.originals(), ["stored"]);
}

#[test]
fn a_hidden_history_part_has_no_controls() {
    let rig = one();
    let general = general(&rig);
    general.window.set_history_shown(false);
    assert!(labelled(&general.window, SWITCH).is_empty());
    assert!(labelled(&general.window, "Clear history…").is_empty());
}

#[test]
fn the_date_is_the_systems_day_month_hour_and_minute() {
    // 2025-01-15 12:00 UTC.
    let noon = 758_635_200.0;
    let shown = short_date(noon);
    assert!(!shown.is_empty());
    assert_ne!(shown, short_date(noon + 60.0), "the minute");
    assert_ne!(shown, short_date(noon + 3600.0), "the hour");
    assert_ne!(shown, short_date(noon + DAY as f64), "the day");
    assert_ne!(shown, short_date(noon + 59.0 * DAY as f64), "the month");
    assert_eq!(shown, short_date(noon + 365.0 * DAY as f64), "no year");
}
