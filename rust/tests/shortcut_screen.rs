//! The two shortcut rows of the Settings window, without a screen: their labels, what they show, and what
//! ends a recording. The keys and the system are stand-ins.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use fix_my_words_poc::commands_window::CommandsScreen;
use fix_my_words_poc::core::shortcut::{Heard, KeyPress, KeySource};
use fix_my_words_poc::shortcuts::{HELP, Shortcuts};
use fix_my_words_poc::shortcuts_window::ShortcutsScreen;
use fix_my_words_poc::ui::{SettingsTab, SettingsWindow};
use global_hotkey::hotkey::Code;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};

#[allow(dead_code)]
mod commands_support;
#[allow(dead_code)]
mod saved_support;
#[allow(dead_code)]
mod shortcut_support;
use commands_support::*;
use shortcut_support::*;

const MAIN: &str = "Open command list:";
const HOTKEY: &str = "Hotkey:";

type Listener = Rc<dyn Fn(Heard)>;

#[derive(Clone, Default)]
struct Keys(Rc<RefCell<Option<Listener>>>, Rc<Cell<usize>>);

impl KeySource for Keys {
    fn listen(&self, heard: Box<dyn Fn(Heard)>) {
        *self.0.borrow_mut() = Some(heard.into());
        self.1.set(self.1.get() + 1);
    }
    fn stop(&self) {
        self.0.borrow_mut().take();
    }
}

impl Keys {
    fn listening(&self) -> bool {
        self.0.borrow().is_some()
    }
    fn hear(&self, heard: Heard) {
        let listener = self.0.borrow().clone().expect("listening");
        listener(heard);
    }
}

struct Rig {
    window: SettingsWindow,
    keys: Keys,
    system: System,
    screen: Rc<ShortcutsScreen<System>>,
}

fn open() -> Rig {
    i_slint_backend_testing::init_no_event_loop();
    let saved = Saved::with(&[own(1, "One"), own(2, "Two")]);
    let window = SettingsWindow::new().unwrap();
    let commands = CommandsScreen::new(
        &window,
        Arc::clone(&saved.commands),
        Arc::clone(&saved.preferences),
        None,
        None,
    );
    let system = System::default();
    let keys = Keys::default();
    let shortcuts = Shortcuts::new(system.clone(), saved.preferences, saved.commands);
    let screen = ShortcutsScreen::new(&window, shortcuts, Box::new(keys.clone()));
    let weak = Rc::downgrade(&screen);
    commands.on_changed(move || {
        // Holds the tab for as long as the window calls it.
        if let Some(screen) = weak.upgrade() {
            screen.refresh();
        }
    });
    std::mem::forget(commands);
    window.show().unwrap();
    window
        .window()
        .set_size(slint::LogicalSize::new(620., 576.));
    window
        .window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    Rig {
        window,
        keys,
        system,
        screen,
    }
}

impl Rig {
    fn all(&self, label: &str) -> Vec<ElementHandle> {
        ElementHandle::find_by_accessible_label(&self.window, label)
            .filter(|element| {
                !matches!(element.accessible_role(), None | Some(AccessibleRole::None))
            })
            .collect()
    }
    fn one(&self, label: &str) -> ElementHandle {
        let mut found = self.all(label);
        assert_eq!(found.len(), 1, "{label}");
        found.remove(0)
    }
    fn shows(&self, label: &str) -> String {
        self.one(label).accessible_value().unwrap().into()
    }
    fn press(&self, label: &str) {
        self.one(label).invoke_accessible_default_action();
    }
    fn says(&self, text: &str) -> bool {
        ElementHandle::find_by_accessible_label(&self.window, text)
            .next()
            .is_some()
    }
    fn commands_tab(&self) {
        self.window.set_tab(SettingsTab::Commands);
        self.window.invoke_command_picked(0);
    }
    fn click(&self, element: &ElementHandle) {
        let (at, size) = (element.absolute_position(), element.size());
        let position = LogicalPosition::new(at.x + size.width / 2., at.y + size.height / 2.);
        let button = PointerEventButton::Left;
        let window = self.window.window();
        window.dispatch_event(WindowEvent::PointerPressed { position, button });
        window.dispatch_event(WindowEvent::PointerReleased { position, button });
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(1));
    }
}

fn press(code: Code) -> Heard {
    let new = spare(code);
    Heard::Key(KeyPress {
        code,
        held: new.mods,
    })
}

#[test]
fn the_general_row_shows_records_and_clears_the_main_shortcut() {
    let rig = open();
    assert_eq!(rig.shows(MAIN), STANDARD_SHOWN);
    assert!(!rig.says(HELP));

    rig.press(MAIN);
    assert!(rig.keys.listening());
    assert_eq!(rig.shows(MAIN), "Press Shortcut");
    assert!(rig.says(HELP) && rig.all("Clear shortcut").is_empty());
    assert!(rig.system.held().is_empty());

    rig.keys.hear(press(Code::KeyN));
    assert!(!rig.keys.listening());
    assert_eq!(rig.system.held(), sorted_ids([spare(Code::KeyN)]));
    assert_ne!(rig.shows(MAIN), STANDARD_SHOWN);

    rig.press("Clear shortcut");
    assert_eq!(rig.shows(MAIN), "Record Shortcut");
    assert!(rig.system.held().is_empty());
}

#[test]
fn another_tab_and_a_left_window_end_a_recording() {
    let rig = open();
    for name in ["tab", "window"] {
        rig.window.set_tab(SettingsTab::General);
        rig.press(MAIN);
        assert!(rig.keys.listening(), "{name}");
        match name {
            "tab" => rig.press("AI"),
            _ => rig.keys.hear(Heard::WindowLeft),
        }
        assert!(!rig.keys.listening(), "{name}");
        assert_eq!(rig.system.held(), sorted_ids([standard()]), "{name}");
    }
}

#[test]
fn the_command_row_records_for_the_selected_command_until_another_is_picked() {
    let rig = open();
    rig.commands_tab();
    assert_eq!(rig.shows(HOTKEY), "Record Shortcut");
    rig.press(HOTKEY);
    rig.keys.hear(press(Code::Digit1));
    assert_eq!(
        rig.system.held(),
        sorted_ids([standard(), spare(Code::Digit1)])
    );

    rig.press(HOTKEY);
    rig.window.invoke_command_picked(1);
    assert!(!rig.keys.listening());
    assert_eq!(
        rig.system.held(),
        sorted_ids([standard(), spare(Code::Digit1)])
    );
    assert_eq!(rig.shows(HOTKEY), "Record Shortcut");
    assert!(rig.screen.main_problem().is_none());
}

#[test]
fn a_click_into_a_text_box_ends_a_recording() {
    let rig = open();
    rig.commands_tab();
    rig.click(&rig.one(HOTKEY));
    assert!(rig.keys.listening(), "a click on the box records");
    let name = rig
        .all("Name")
        .into_iter()
        .find(|element| element.accessible_role() == Some(AccessibleRole::TextInput));
    rig.click(&name.expect("the Name box"));
    assert!(!rig.keys.listening());
    assert_eq!(rig.system.held(), sorted_ids([standard()]));
}

#[test]
fn asking_a_recording_box_to_record_listens_anew() {
    // The winit keys end a recording after a click, unless the click made them listen again.
    let rig = open();
    rig.press(MAIN);
    let before = rig.keys.1.get();
    rig.press(MAIN);
    assert!(rig.keys.1.get() > before);
}

#[test]
fn the_hotkey_row_is_off_while_the_commands_cannot_be_changed() {
    let rig = open();
    rig.commands_tab();
    rig.press(HOTKEY);
    rig.keys.hear(press(Code::Digit1));
    rig.window.set_commands_enabled(false);
    assert_eq!(rig.one(HOTKEY).accessible_enabled(), Some(false));
    rig.press(HOTKEY);
    assert!(!rig.keys.listening());
    assert!(rig.all("Clear shortcut").is_empty());
}
