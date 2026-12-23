//! The History window and its cards against what the Commands tab's review settled.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use fix_my_words_poc::controller::Keeper;
use fix_my_words_poc::history::History;
use fix_my_words_poc::history_window::HistoryScreen;
use fix_my_words_poc::store::{Kept, Store};
use fix_my_words_poc::ui::{HistoryWindow, SettingsTab, SettingsWindow};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model, SharedString};

#[test]
fn a_line_break_in_a_commands_name_is_a_space_in_the_history_window() {
    i_slint_backend_testing::init_no_event_loop();
    let folder = std::env::temp_dir().join(format!("fmw-history-name-{}", uuid::Uuid::new_v4()));
    let store = Arc::new(Store::open(Some(folder)).unwrap());
    let preferences = Arc::new(Kept::open(store.clone()));
    let history = Arc::new(History::open(store, preferences));
    history.add("Make\r\nit\u{2028}short", "a", "b");

    let window = HistoryWindow::new().unwrap();
    let _screen = HistoryScreen::new(&window, history, |_| {});
    assert_eq!(window.get_rows().row_data(0).unwrap().name, "Make it short");
}

fn press(window: &SettingsWindow, key: Key) {
    let text: SharedString = key.into();
    let window = window.window();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
    // A card is made, and takes the keys, on the next event.
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(20));
}

#[test]
fn no_key_reaches_the_page_behind_a_history_card() {
    for (alert_first, tabs) in [false, true]
        .into_iter()
        .flat_map(|alert| (0..=6).map(move |tabs| (alert, tabs)))
    {
        // A thread each, for a new window.
        let case = move || {
            i_slint_backend_testing::init_no_event_loop();
            let window = SettingsWindow::new().unwrap();
            window.set_history_shown(true);
            window.show().unwrap();
            window.set_tab(SettingsTab::General);
            let answered = Rc::new(Cell::new(0));
            let count = answered.clone();
            window.on_history_confirmed(move || count.set(count.get() + 1));
            let count = answered.clone();
            window.on_history_cancelled(move || count.set(count.get() + 1));
            let behind = Rc::new(Cell::new(0));
            let count = behind.clone();
            window.on_history_toggled(move |_| count.set(count.get() + 1));
            let count = behind.clone();
            window.on_history_clear(move || count.set(count.get() + 1));
            let weak = window.as_weak();
            window.on_history_alert_closed(move || {
                weak.unwrap().set_history_alert("".into());
            });

            window.set_history_question_yes("Delete stored fixes".into());
            window.set_history_question_no("Keep them".into());
            window.set_history_question_title("Delete?".into());
            if alert_first {
                window.set_history_alert("Not saved.".into());
            }
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(20));
            if alert_first {
                press(&window, Key::Return); // "OK"
                assert_eq!(window.get_history_alert(), "");
            }
            for _ in 0..tabs {
                press(&window, Key::Tab);
            }
            press(&window, Key::Space);
            assert_eq!(behind.get(), 0, "the page behind");
            assert!(window.get_tab() == SettingsTab::General, "a tab button");
            // From no focus the first Space presses nothing; after a Tab it is a button of the card.
            assert!(tabs == 0 || answered.get() == 1, "a button of the card");
        };
        let ran = std::thread::spawn(case).join();
        assert!(ran.is_ok(), "alert {alert_first}, {tabs} tabs");
    }
}
