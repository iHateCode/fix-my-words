//! Piece 4 on Windows, where this build keeps no history: the old app encrypts the file and this one cannot.
#![cfg(target_os = "windows")]

use fix_my_words_poc::history::{AVAILABLE, HistorySwitch};
use fix_my_words_poc::history_window::SwitchScreen;
use fix_my_words_poc::ui::SettingsWindow;

#[allow(dead_code)]
mod history_support;
use history_support::*;

#[test]
fn nothing_is_written_shown_or_touched() {
    const { assert!(!AVAILABLE) };
    let folder = folder();
    let text = versioned(&[made(5, "n", "there", "r")]);
    put(&folder, FILE, text.as_bytes());
    put(&folder, "history.broken-1.json", b"words");
    let rig = start_on(&folder);
    assert!(rig.history.entries().0.is_empty());
    rig.add("n", "secret", "r");
    assert_eq!(bytes(&folder, FILE), text.as_bytes());
    assert_eq!(history_names(&folder), ["history.broken-1.json", FILE]);
    assert!(
        rig.preferences.get().keep_history,
        "the settings are not changed"
    );

    i_slint_backend_testing::init_no_event_loop();
    let window = SettingsWindow::new().unwrap();
    let switch = HistorySwitch::new(rig.history.clone(), rig.preferences.clone());
    let _screen = SwitchScreen::new(&window, switch);
    assert!(!window.get_history_shown());
}
