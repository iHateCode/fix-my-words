//! The name in the permission window and the login note, the order on the General tab, and the line on the
//! Commands tab while a file dialog waits. No window reaches the screen.

use std::path::Path;
use std::rc::Rc;

use fix_my_words_poc::start::{LoginItem, System, shown_name};
use fix_my_words_poc::start_window::SupportScreen;
use fix_my_words_poc::ui::{PermissionWindow, SettingsTab, SettingsWindow};
use i_slint_backend_testing::ElementHandle;
use slint::ComponentHandle;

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

/// A bundle that macOS has yet to allow as a login item.
struct Waiting;

impl System for Waiting {
    fn may_read_other_apps(&self) -> bool {
        true
    }
    fn bundle_name(&self) -> Option<String> {
        Some("Fix My Words POC".into())
    }
    fn ask_for_permission(&self) {}
    fn open_permission_page(&self) {}
    fn login_item(&self) -> LoginItem {
        LoginItem::NeedsApproval
    }
    fn set_login_item(&self, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn os_version(&self) -> String {
        String::new()
    }
    fn can_share_diagnostics(&self) -> bool {
        false
    }
    fn copy_text(&self, _: &str) -> bool {
        false
    }
    fn open_folder(&self, _: &Path) -> bool {
        false
    }
}

#[test]
fn the_login_note_says_the_bundles_name_and_the_row_stands_above_history() {
    i_slint_backend_testing::init_no_event_loop();
    let window = SettingsWindow::new().unwrap();
    let _support = SupportScreen::new(
        &window,
        Rc::new(Waiting),
        None,
        Default::default(),
        String::new,
    );
    window.set_history_shown(true);
    window.set_tab(SettingsTab::General);
    window.show().unwrap();
    let height = |label: &str| {
        ElementHandle::find_by_accessible_label(&window, label)
            .next()
            .unwrap_or_else(|| panic!("no {label}"))
            .absolute_position()
            .y
    };
    let note = "Allow Fix My Words POC in System Settings → General → Login Items.";
    let history = "Keep a history of fixes (30 days)";
    assert!(height("Start at login") < height(note));
    assert!(height(note) < height(history));
}
