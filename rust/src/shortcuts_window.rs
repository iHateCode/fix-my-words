//! Joins the shortcut boxes of the Settings window to their rules in `shortcuts`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use slint::ComponentHandle;

use crate::core::shortcut::{Heard, KeySource, Slot};
use crate::shortcuts::{HELP, Registrar, Shortcuts};
use crate::ui::SettingsWindow;

/// Listens to `keys` for exactly as long as a box records.
pub struct ShortcutsScreen<R> {
    window: slint::Weak<SettingsWindow>,
    shortcuts: RefCell<Shortcuts<R>>,
    keys: Box<dyn KeySource>,
    listening: Cell<bool>,
}

impl<R: Registrar + 'static> ShortcutsScreen<R> {
    /// Connects and fills both boxes.
    pub fn new(
        window: &SettingsWindow,
        shortcuts: Shortcuts<R>,
        keys: Box<dyn KeySource>,
    ) -> Rc<ShortcutsScreen<R>> {
        let screen = Rc::new(ShortcutsScreen {
            window: window.as_weak(),
            shortcuts: RefCell::new(shortcuts),
            keys,
            listening: Cell::new(false),
        });
        window.set_shortcut_help(HELP.into());
        let weak = Rc::downgrade(&screen);
        window.on_shortcut_record(move |command| {
            if let Some(screen) = weak.upgrade()
                && let Some(slot) = screen.slot(command)
            {
                screen.act(|shortcuts| shortcuts.record(slot));
                // Also when it already listens: the click that asked must not end the recording.
                screen.listen();
            }
        });
        let weak = Rc::downgrade(&screen);
        window.on_shortcut_clear(move |command| {
            if let Some(screen) = weak.upgrade()
                && let Some(slot) = screen.slot(command)
            {
                screen.act(|shortcuts| shortcuts.clear(slot));
            }
        });
        let weak = Rc::downgrade(&screen);
        window.on_shortcut_left(move || {
            if let Some(screen) = weak.upgrade() {
                screen.stop_recording();
            }
        });
        screen.act(|_| {});
        screen
    }

    /// After every change to the commands or the selected row.
    pub fn refresh(self: &Rc<Self>) {
        let selected = self.slot(true);
        self.act(|shortcuts| {
            // The other command's box took the place of the one that was recording.
            if matches!(shortcuts.recording(), Some(slot @ Slot::Command(_)) if Some(slot) != selected)
            {
                shortcuts.stop_recording();
            }
            shortcuts.refresh();
        });
    }

    pub fn stop_recording(self: &Rc<Self>) {
        self.act(Shortcuts::stop_recording);
    }

    /// The window closes.
    pub fn close(self: &Rc<Self>) {
        self.act(|shortcuts| {
            shortcuts.stop_recording();
            shortcuts.forget_problems();
        });
    }

    pub fn set_paused(self: &Rc<Self>, paused: bool) {
        self.act(|shortcuts| shortcuts.set_paused(paused));
    }

    pub fn paused(&self) -> bool {
        self.shortcuts.borrow().paused()
    }

    pub fn pressed(&self, id: u32) -> Option<Slot> {
        self.shortcuts.borrow().pressed(id)
    }

    pub fn opens_list(&self) -> Option<String> {
        self.shortcuts.borrow().opens_list()
    }

    /// Why the main shortcut does nothing, if it has one that does nothing.
    pub fn main_problem(&self) -> Option<String> {
        self.shortcuts.borrow().problem(Slot::Main)
    }

    /// The main box, or the selected command's.
    fn slot(&self, command: bool) -> Option<Slot> {
        if !command {
            return Some(Slot::Main);
        }
        let row = usize::try_from(self.window.upgrade()?.get_command_selected()).ok()?;
        self.shortcuts.borrow().command_at(row).map(Slot::Command)
    }

    fn act(self: &Rc<Self>, step: impl FnOnce(&mut Shortcuts<R>)) {
        step(&mut self.shortcuts.borrow_mut());
        let recording = self.shortcuts.borrow().recording().is_some();
        if recording != self.listening.replace(recording) {
            if recording {
                self.listen();
            } else {
                self.keys.stop();
            }
        }
        self.fill();
    }

    // Not part of `act`: a closure in it that calls `act` would be a new type for every step, without end.
    fn listen(self: &Rc<Self>) {
        let screen = Rc::downgrade(self);
        self.keys.listen(Box::new(move |heard| {
            if let Some(screen) = screen.upgrade() {
                screen.act(|shortcuts| match heard {
                    Heard::Key(press) => shortcuts.key(press),
                    Heard::WindowLeft => shortcuts.stop_recording(),
                });
            }
        }));
    }

    fn fill(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let command = self.slot(true);
        let shortcuts = self.shortcuts.borrow();
        let shown = |slot| shortcuts.shown(slot).unwrap_or_default().into();
        let problem = |slot| shortcuts.problem(slot).unwrap_or_default().into();
        let recording = shortcuts.recording();
        window.set_shortcut(shown(Slot::Main));
        window.set_shortcut_recording(recording == Some(Slot::Main));
        window.set_shortcut_problem(problem(Slot::Main));
        window.set_command_shortcut(command.map(shown).unwrap_or_default());
        window.set_command_shortcut_recording(command.is_some() && recording == command);
        window.set_command_shortcut_problem(command.map(problem).unwrap_or_default());
    }
}
