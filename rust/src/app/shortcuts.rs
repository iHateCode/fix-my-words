//! The system-wide shortcuts in the running app.

use std::rc::Rc;
use std::sync::Arc;

use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use super::{App, on_window_thread};
use crate::controller::Command;
use crate::core::commands::CommandList;
use crate::core::preferences::Preferences;
use crate::core::shortcut::Slot;
use crate::log;
use crate::shortcuts::Shortcuts;
use crate::shortcuts_window::ShortcutsScreen;
use crate::store::Kept;
use crate::ui::SettingsWindow;
use crate::winit_keys::WinitKeys;

pub(super) type Screen = Rc<ShortcutsScreen<Option<GlobalHotKeyManager>>>;

/// The system's manager, with its presses joined to the app. None: the system gives none.
pub(super) fn manager() -> Option<GlobalHotKeyManager> {
    let manager = GlobalHotKeyManager::new().ok()?;
    GlobalHotKeyEvent::set_event_handler(Some(|event: GlobalHotKeyEvent| {
        if event.state == HotKeyState::Pressed {
            on_window_thread(move |app| {
                let Some(slot) = app.shortcuts.pressed(event.id) else {
                    return;
                };
                let had_keyboard = app.had_keyboard();
                app.send_exclusive(press(slot, had_keyboard, app.has_keyboard()));
            });
        }
    }));
    Some(manager)
}

/// What a press of `slot`'s shortcut asks of the worker.
fn press(slot: Slot, had_keyboard: bool, has_keyboard: bool) -> Command {
    Command::Shortcut {
        had_keyboard,
        has_keyboard,
        command: slot.command(),
    }
}

/// Registers what is saved. `manager` None registers nothing.
pub(super) fn connect(
    window: &SettingsWindow,
    manager: Option<GlobalHotKeyManager>,
    preferences: Arc<Kept<Preferences>>,
    commands: Arc<Kept<CommandList>>,
) -> Screen {
    ShortcutsScreen::new(
        window,
        Shortcuts::new(manager, preferences, commands),
        Box::new(WinitKeys::new(slint::ComponentHandle::window(window))),
    )
}

impl App {
    pub(super) fn set_paused(&self, paused: bool) {
        self.shortcuts.set_paused(paused);
    }

    /// At start, after `connect`: only the main shortcut opens Settings.
    pub(super) fn main_shortcut_refused(&self) -> bool {
        let refused = self.shortcuts.main_problem().is_some();
        if refused {
            log::event("shortcut_taken", &[]);
        }
        refused
    }

    /// The main shortcut as the person reads it, such as "⇧⌘W". None: pressing it would not open the list,
    /// so a line that names it is left out. `Shortcuts::opens_list`.
    #[allow(dead_code)] // until the panel asks
    pub(super) fn shown_main_shortcut(&self) -> Option<String> {
        self.shortcuts.opens_list()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::commands::CommandId;

    #[test]
    fn a_press_carries_the_command_of_its_slot() {
        let id = CommandId(uuid::Uuid::from_u128(1));
        for (slot, wanted) in [(Slot::Main, None), (Slot::Command(id), Some(id))] {
            let pressed = press(slot, false, false);
            assert!(matches!(pressed, Command::Shortcut { command, .. } if command == wanted));
        }
    }
}
