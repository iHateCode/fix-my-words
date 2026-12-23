//! Piece 3, the Commands page itself, pressed by the words the Mac app and the plan give its controls.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use fix_my_words_poc::commands_window::CommandsScreen;
use fix_my_words_poc::core::resources;
use fix_my_words_poc::settings::{Keep, Settings};
use fix_my_words_poc::settings_window::SettingsScreen;
use fix_my_words_poc::store::{Kept, Store};
use fix_my_words_poc::ui::SettingsTab;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::ComponentHandle;
use slint::platform::WindowEvent;

#[allow(dead_code)]
mod support;
use support::key_store::FakeKeyStore;
#[allow(dead_code)]
mod saved_support;
use saved_support::{folder, put};
#[allow(dead_code)]
mod commands_support;
use commands_support::*;

struct Rig {
    saved: Saved,
    settings: Rc<SettingsScreen<FakeKeyStore>>,
    screen: Rc<CommandsScreen>,
}

fn open_on(saved: Saved) -> Rig {
    i_slint_backend_testing::init_no_event_loop();
    let keep = Keep {
        preferences: Arc::new(Kept::open(Arc::new(Store::open(None).unwrap()))),
        models: Arc::new(std::sync::Mutex::new(resources::models())),
    };
    let settings = SettingsScreen::new(
        Settings::new(FakeKeyStore::default(), false, keep),
        |_| {},
        || {},
    )
    .unwrap();
    let screen = CommandsScreen::new(
        settings.window(),
        saved.commands.clone(),
        saved.preferences.clone(),
        Some(saved.folder.clone()),
        Some(Box::new(Dialogs::default())),
    );
    settings.window().show().unwrap();
    settings
        .window()
        .window()
        .set_size(slint::LogicalSize::new(620., 576.));
    Rig {
        saved,
        settings,
        screen,
    }
}

impl Rig {
    fn all(&self, label: &str) -> Vec<ElementHandle> {
        ElementHandle::find_by_accessible_label(self.settings.window(), label)
            .filter(|e| !matches!(e.accessible_role(), None | Some(AccessibleRole::None)))
            .collect()
    }
    fn last(&self, label: &str) -> ElementHandle {
        self.all(label)
            .pop()
            .unwrap_or_else(|| panic!("no {label}"))
    }
    fn press(&self, label: &str) {
        self.last(label).invoke_accessible_default_action();
    }
    fn enabled(&self, label: &str) -> bool {
        self.last(label).accessible_enabled().unwrap_or(true)
    }
    fn close(&self) {
        self.settings
            .window()
            .window()
            .dispatch_event(WindowEvent::CloseRequested);
    }
}

#[test]
fn the_commands_tab_has_its_button_and_its_controls() {
    let rig = open_on(Saved::three());
    rig.press("Commands");
    assert!(rig.settings.window().get_tab() == SettingsTab::Commands);
    assert_eq!(rig.all("Select a command").len(), 1);
    for label in ["Add command", "Import…", "Export…", "Reset all…"] {
        assert!(rig.enabled(label), "{label}");
    }
    assert!(!rig.enabled("Delete command"), "nothing is selected");
    assert!(rig.all("Reset to default").is_empty());
}

#[test]
fn add_type_and_delete_on_the_page() {
    let rig = open_on(Saved::three());
    rig.press("Commands");
    rig.press("Add command");
    assert_eq!(rig.saved.disk().len(), 4);
    assert!(rig.all("Select a command").is_empty());
    assert!(rig.all("Reset to default").is_empty());
    assert_eq!(rig.all("0 / 4,000").len(), 1);
    rig.last("Name").set_accessible_value("Typed");
    rig.last("Instruction").set_accessible_value("Be brief.");
    assert_eq!(rig.saved.names()[3], "Typed");
    assert_eq!(rig.saved.list()[3].instruction, "Be brief.");
    rig.press("Apply instantly (skip the preview)");
    assert!(rig.saved.disk()[3].apply_instantly);
    rig.press("Delete command");
    assert_eq!(rig.saved.disk_names(), ["One", "Two", "Three"]);
}

#[test]
fn reset_all_from_the_page() {
    let rig = open_on(Saved::three());
    rig.press("Commands");
    rig.press("Reset all…");
    assert_eq!(
        rig.all("Replace all commands with the built-in ones?")
            .len(),
        1
    );
    rig.press("Cancel");
    assert_eq!(rig.saved.names(), ["One", "Two", "Three"]);
    rig.press("Reset all…");
    rig.press("Reset all");
    assert!(rig.saved.disk() == built_ins());
}

#[test]
fn controls_are_off_in_a_run_that_cannot_save() {
    let folder = folder();
    let newer = file_of(&[own(1, "One")]).replace("\"version\":1", "\"version\":2");
    put(&folder, FILE, newer.as_bytes());
    let rig = open_on(Saved::open_in(folder));
    rig.press("Commands");
    for label in ["Add command", "Delete command", "Import…", "Reset all…"] {
        assert!(!rig.enabled(label), "{label}");
    }
    assert!(rig.enabled("Export…"));
}

/// Test 12: the window is closed straight after a key, and the app is wired as `app` wires it.
#[test]
fn closing_the_window_saves_every_time() {
    let rig = open_on(Saved::three());
    let closed = Rc::new(Cell::new(0));
    let (screen, count) = (rig.screen.clone(), closed.clone());
    rig.settings.on_closed(move || {
        screen.close();
        count.set(count.get() + 1);
    });
    rig.press("Commands");
    for (round, name) in [(1, "First"), (2, "Second")] {
        rig.settings.window().show().unwrap();
        rig.settings.window().invoke_command_picked(0);
        rig.settings
            .window()
            .invoke_command_name_edited(name.into());
        rig.close();
        assert!(!rig.settings.window().window().is_visible());
        assert_eq!(closed.get(), round);
        assert_eq!(rig.saved.disk()[0].name, name);
    }
}
