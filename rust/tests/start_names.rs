//! The name in the permission window, and the line on the Commands tab while a file dialog waits. No window
//! reaches the screen.

use fix_my_words_poc::start::shown_name;
use fix_my_words_poc::ui::{PermissionWindow, SettingsTab, SettingsWindow};
use i_slint_backend_testing::ElementHandle;

#[test]
fn the_name_is_the_running_bundles_or_the_apps_own_outside_one() {
    assert_eq!(shown_name(Some("Fix My Words POC")), "Fix My Words POC");
    assert_eq!(shown_name(Some("")), "Fix My Words");
    assert_eq!(shown_name(None), "Fix My Words");
}

#[test]
fn the_permission_window_says_the_name_it_is_given() {
    i_slint_backend_testing::init_no_event_loop();
    let window = PermissionWindow::new().unwrap();
    window.set_app_name("Fix My Words POC".into());
    let sentence = "Turn on Fix My Words POC in System Settings → Privacy & Security → Accessibility. \
                    This window closes by itself once it's on.";
    assert_eq!(
        ElementHandle::find_by_accessible_label(&window, sentence).count(),
        1
    );
}

#[test]
fn the_commands_tab_says_why_it_is_off_only_while_a_dialog_waits() {
    i_slint_backend_testing::init_no_event_loop();
    let window = SettingsWindow::new().unwrap();
    window.set_tab(SettingsTab::Commands);
    let shown = || {
        ElementHandle::find_by_accessible_label(
            &window,
            "Choose a file in the open dialog to continue.",
        )
        .count()
    };
    assert_eq!(shown(), 0);
    window.set_commands_picking(true);
    assert_eq!(shown(), 1);
    window.set_commands_picking(false);
    assert_eq!(shown(), 0);
}
