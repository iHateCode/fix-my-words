//! The rules of the shortcuts: their text, what may be used, the recorder, and which should be on. No
//! window and no registration with the system.

// Until the bodies are written.
#![allow(dead_code, unused_variables)]

use std::collections::BTreeMap;

use global_hotkey::hotkey::{Code, HotKey, Modifiers};

use crate::core::commands::{CommandId, FixCommand};
use crate::core::preferences::Preferences;

/// What a shortcut does. `Main` sorts first: it wins when the file gives two slots the same shortcut.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Slot {
    /// Opens the command list.
    Main,
    /// Runs this command, without the list.
    Command(CommandId),
}

impl Slot {
    /// What `controller::Command::Shortcut` takes: None for `Main`.
    pub fn command(self) -> Option<CommandId> {
        todo!()
    }
}

/// The saved text of a shortcut, such as "shift+meta+KeyW". It is `HotKey`'s own text form, so there is
/// no second format. None: the text is no shortcut.
pub fn parse(text: &str) -> Option<HotKey> {
    todo!()
}

/// What the person reads. Mac: ⌃⌥⇧⌘ in that order, then the key, as "⇧⌘W". Windows: "Ctrl+Alt+Shift+Win+"
/// in that order, then the key, as "Ctrl+Shift+F9". A letter or digit is that of the key's place on a US
/// keyboard. Never the internal names "KeyW", "Digit1" or "meta".
pub fn shown(shortcut: &HotKey) -> String {
    todo!()
}

/// Why `new` cannot be used for `slot`, in the words the person sees. None: it can. The first that fits:
/// 1. Cmd+C or Cmd+V with no other modifier (Ctrl+C, Ctrl+V on Windows):
///    "Fix My Words needs that shortcut itself."
/// 2. No Cmd, Ctrl or Option, and not F1 to F20 (Shift alone does not count): "Add ⌘, ⌃ or ⌥ to that key."
/// 3. `slot` is not `Main` and the main shortcut is `new`: "This shortcut already opens the command list."
/// 4. Another command in `commands` has it: "This shortcut is already used by “X”.", with `X` its
///    `shown_name`, or "Untitled" if that is empty.
///
/// A slot never clashes with itself. A saved shortcut of a command that is gone does not count.
pub fn refusal(
    new: &HotKey,
    slot: Slot,
    settings: &Preferences,
    commands: &[FixCommand],
) -> Option<String> {
    todo!()
}

/// What the settings and commands ask for.
#[derive(Default, PartialEq, Debug)]
pub struct Wanted {
    /// The shortcuts to register. No two are the same.
    pub keys: BTreeMap<Slot, HotKey>,
    /// Saved shortcuts that are not used, each with the sentence of `refusal`.
    pub unusable: BTreeMap<Slot, String>,
}

/// Leaves out: a cleared main shortcut, a text that `parse` does not read, and a command that is gone.
/// Rules 1 and 2 of `refusal` put a shortcut in `unusable`. Of two slots with one shortcut, `Main` keeps
/// it, else the command higher in the list; the other is `unusable`.
pub fn wanted(settings: &Preferences, commands: &[FixCommand]) -> Wanted {
    todo!()
}

/// The keys held down with one press.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeyPress {
    /// The physical key, not the letter that it types.
    pub code: Code,
    pub held: Modifiers,
}

/// What a `KeySource` reports.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Heard {
    /// A key went down. Repeats of a held key are not reported.
    Key(KeyPress),
    /// The window lost the keyboard, or is closing.
    WindowLeft,
}

/// Where the recorder's keys come from: winit now, macOS's local event monitor if some keys never arrive.
pub trait KeySource {
    /// Reports to `heard` until `stop`. While listening, a key press reaches nothing else in the window,
    /// so that Cmd+W closes nothing. A second call replaces the first.
    fn listen(&self, heard: Box<dyn Fn(Heard)>);
    fn stop(&self);
}

/// What a press means to the recorder.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Recorded {
    /// Esc with no modifier: nothing changes.
    Cancel,
    /// Delete or Backspace (the Mac's ⌫) with no modifier: the slot has no shortcut.
    Clear,
    /// Any other full press. `refusal` has not been asked yet.
    Shortcut(HotKey),
}

/// Which box is recording, if any.
#[derive(Default, Debug)]
pub struct Recorder {
    slot: Option<Slot>,
}

impl Recorder {
    /// Records for `slot`; any other box stops.
    pub fn start(&mut self, slot: Slot) {
        todo!()
    }

    pub fn recording(&self) -> Option<Slot> {
        todo!()
    }

    /// Stops with no change.
    pub fn stop(&mut self) {
        todo!()
    }

    /// Ends the recording with its result. None, and recording goes on: a modifier, Fn or Caps Lock on its
    /// own. None also when nothing is recording.
    pub fn press(&mut self, press: KeyPress) -> Option<(Slot, Recorded)> {
        todo!()
    }
}
