//! The rest of the Commands page's wiring: the import question, the alert, "Reset to default" and the keys.

use std::rc::Rc;
use std::sync::Arc;

use fix_my_words_poc::commands_window::CommandsScreen;
use fix_my_words_poc::ui::{SettingsTab, SettingsWindow};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, SharedString};

#[allow(dead_code)]
mod commands_support;
#[allow(dead_code)]
mod saved_support;
use commands_support::*;

struct Rig {
    saved: Saved,
    dialogs: Dialogs,
    window: SettingsWindow,
    _screen: Rc<CommandsScreen>,
}

fn open_on(saved: Saved) -> Rig {
    i_slint_backend_testing::init_no_event_loop();
    let dialogs = Dialogs::default();
    let window = SettingsWindow::new().unwrap();
    let screen = CommandsScreen::new(
        &window,
        Arc::clone(&saved.commands),
        Arc::clone(&saved.preferences),
        Some(saved.folder.clone()),
        Some(Box::new(dialogs.clone())),
    );
    window.set_tab(SettingsTab::Commands);
    window.show().unwrap();
    window
        .window()
        .set_size(slint::LogicalSize::new(620., 576.));
    window
        .window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    Rig {
        saved,
        dialogs,
        window,
        _screen: screen,
    }
}

impl Rig {
    fn found(&self, label: &str) -> Option<ElementHandle> {
        ElementHandle::find_by_accessible_label(&self.window, label)
            .filter(|e| !matches!(e.accessible_role(), None | Some(AccessibleRole::None)))
            .last()
    }

    fn press(&self, label: &str) {
        self.found(label)
            .unwrap_or_else(|| panic!("no {label}"))
            .invoke_accessible_default_action();
    }

    fn click(&self, label: &str) {
        let row = self.found(label).expect(label);
        let (at, size) = (row.absolute_position(), row.size());
        let position = LogicalPosition::new(at.x + size.width / 2., at.y + size.height / 2.);
        let button = PointerEventButton::Left;
        let window = self.window.window();
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed { position, button });
        window.dispatch_event(WindowEvent::PointerReleased { position, button });
    }

    fn down(&self, key: Key) {
        let text: SharedString = key.into();
        self.window
            .window()
            .dispatch_event(WindowEvent::KeyPressed { text });
    }

    fn up(&self, key: Key) {
        let text: SharedString = key.into();
        self.window
            .window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    }

    fn key(&self, key: Key) {
        self.down(key);
        self.up(key);
    }
}

#[test]
fn import_from_the_page_and_ok_on_its_alert() {
    let rig = open_on(Saved::three());
    rig.press("Import…");
    rig.press("Choose File…");
    rig.dialogs.answer(Some(picked(b"not ours")));
    assert_eq!(rig.window.get_commands_alert(), NOT_OURS);
    rig.press("OK");
    assert_eq!(rig.window.get_commands_alert(), "");

    rig.press("Import…");
    rig.press("Choose File…");
    let file = file_of(&[own(9, "Nine")]);
    rig.dialogs.answer(Some(picked(file.as_bytes())));
    assert_eq!(rig.saved.disk_names(), ["Nine"]);
}

#[test]
fn export_first_from_the_page_then_asks_for_the_file() {
    let rig = open_on(Saved::three());
    rig.press("Import…");
    rig.press("Export First…");
    let target = picked(b"");
    rig.dialogs.answer(Some(target.clone()));
    let written = std::fs::read_to_string(&target).unwrap();
    assert_eq!(commands_in(&written).len(), 3);
    let kinds: Vec<&str> = rig.dialogs.asked.borrow().iter().map(|a| a.0).collect();
    assert_eq!(kinds, ["save", "open"]);
}

#[test]
fn reset_to_default_from_the_page() {
    let mut changed = built_ins();
    changed[0].name = "Changed".into();
    let rig = open_on(Saved::with(&changed));
    rig.window.invoke_command_picked(0);
    rig.press("Reset to default");
    assert!(rig.saved.disk() == built_ins());
}

#[test]
fn arrows_choose_and_option_arrows_move() {
    let rig = open_on(Saved::three());
    rig.click("One");
    rig.key(Key::DownArrow);
    assert_eq!(rig.window.get_command_selected(), 1);
    rig.key(Key::UpArrow);
    assert_eq!(rig.window.get_command_selected(), 0);
    rig.down(Key::Alt);
    rig.key(Key::DownArrow);
    rig.key(Key::DownArrow);
    rig.key(Key::UpArrow);
    rig.up(Key::Alt);
    assert_eq!(rig.saved.disk_names(), ["Two", "One", "Three"]);
    assert_eq!(rig.window.get_command_selected(), 1);
}

#[test]
fn return_takes_the_first_button_but_never_resets() {
    let rig = open_on(Saved::three());
    rig.press("Reset all…");
    rig.key(Key::Return);
    assert_eq!(rig.saved.names(), ["One", "Two", "Three"]);
    rig.key(Key::Escape);
    rig.press("Import…");
    rig.key(Key::Return);
    assert_eq!(rig.dialogs.asked.borrow().len(), 1);
}
