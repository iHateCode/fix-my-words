//! The system-wide shortcut.

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use super::{App, on_window_thread};
use crate::controller::Command;

/// The same shortcut handling on both systems; only the keys differ.
pub(super) fn register_shortcut() -> Result<GlobalHotKeyManager, global_hotkey::Error> {
    let shortcut = if cfg!(target_os = "macos") {
        HotKey::new(Some(Modifiers::META | Modifiers::SHIFT), Code::KeyW)
    } else {
        HotKey::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::F9)
    };
    let manager = GlobalHotKeyManager::new()?;
    manager.register(shortcut)?;
    GlobalHotKeyEvent::set_event_handler(Some(|event: GlobalHotKeyEvent| {
        if event.state == HotKeyState::Pressed {
            on_window_thread(|app| {
                let had_keyboard = app.had_keyboard();
                app.send_exclusive(Command::Shortcut {
                    had_keyboard,
                    has_keyboard: app.has_keyboard(),
                    command: None,
                });
            });
        }
    }));
    Ok(manager)
}

impl App {
    /// The main shortcut as the person reads it, such as "⇧⌘W". None: pressing it would not open the list,
    /// so a line that names it is left out. `Shortcuts::opens_list`.
    #[allow(dead_code)] // until the panel asks
    pub(super) fn shown_main_shortcut(&self) -> Option<String> {
        todo!()
    }
}
