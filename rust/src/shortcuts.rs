//! The shortcuts of the running app: what is registered, the recorder, Pause, and what is saved. The
//! system's registration is behind `Registrar`, so that tests use a stand-in.

// Until the bodies are written.
#![allow(dead_code, unused_variables)]

use std::collections::BTreeMap;
use std::sync::Arc;

use global_hotkey::GlobalHotKeyManager;
use global_hotkey::hotkey::HotKey;

use crate::core::commands::CommandList;
use crate::core::preferences::Preferences;
use crate::core::shortcut::{KeyPress, Recorder, Slot};
use crate::store::Kept;

/// Beside a box whose shortcut the system would not register.
pub const TAKEN: &str = "The shortcut is already taken by another program.";

/// The help under a recording box.
pub const HELP: &str =
    "Esc cancels, Delete clears. A shortcut that another app holds does not show here.";

/// The system refused to register a shortcut.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Refused;

/// The system's list of global shortcuts.
pub trait Registrar {
    fn register(&mut self, shortcut: HotKey) -> Result<(), Refused>;
    /// Gives a registered shortcut back.
    fn unregister(&mut self, shortcut: HotKey);
}

impl Registrar for GlobalHotKeyManager {
    fn register(&mut self, shortcut: HotKey) -> Result<(), Refused> {
        todo!()
    }

    fn unregister(&mut self, shortcut: HotKey) {
        todo!()
    }
}

/// The table from each registered shortcut to its slot.
pub struct Table<R> {
    registrar: R,
    on: bool,
    wanted: BTreeMap<Slot, HotKey>,
    registered: BTreeMap<Slot, HotKey>,
}

impl<R: Registrar> Table<R> {
    /// Empty and on.
    pub fn new(registrar: R) -> Table<R> {
        todo!()
    }

    /// Compares with what is registered and changes only what differs: what goes is given back first, so
    /// that two slots can swap. A slot whose new shortcut is refused keeps its old one, unless another
    /// slot now has that. While off, nothing is registered; `wanted` is remembered.
    pub fn set(&mut self, wanted: BTreeMap<Slot, HotKey>) {
        todo!()
    }

    /// Off gives every shortcut back. On registers what was last wanted. The same value again does nothing.
    pub fn set_on(&mut self, on: bool) {
        todo!()
    }

    /// What the system holds for us now.
    pub fn registered(&self) -> &BTreeMap<Slot, HotKey> {
        todo!()
    }

    /// The last try to register what `slot` wants was refused.
    pub fn refused(&self, slot: Slot) -> bool {
        todo!()
    }

    /// The slot of a press, by `HotKey::id`. None: not registered now.
    pub fn slot(&self, id: u32) -> Option<Slot> {
        todo!()
    }
}

/// All global shortcuts are on only while not paused and not recording. Pause is not saved.
pub struct Shortcuts<R> {
    table: Table<R>,
    recorder: Recorder,
    paused: bool,
    preferences: Arc<Kept<Preferences>>,
    commands: Arc<Kept<CommandList>>,
    problems: BTreeMap<Slot, String>,
}

impl<R: Registrar> Shortcuts<R> {
    /// Registers what `wanted` gives. A refused one leaves the others on and the settings as they are.
    pub fn new(
        registrar: R,
        preferences: Arc<Kept<Preferences>>,
        commands: Arc<Kept<CommandList>>,
    ) -> Shortcuts<R> {
        todo!()
    }

    /// Call after every change to the settings or the commands.
    pub fn refresh(&mut self) {
        todo!()
    }

    /// A box was clicked: it records, and all global shortcuts go off. Its old problem goes.
    pub fn record(&mut self, slot: Slot) {
        todo!()
    }

    pub fn recording(&self) -> Option<Slot> {
        todo!()
    }

    /// A key while recording. A press that ends the recording turns the shortcuts on again, unless paused.
    ///
    /// A new shortcut that `refusal` refuses changes nothing, and its sentence is the slot's problem. One
    /// that the system refuses changes nothing either: the old one stays on and saved, and the problem is
    /// `TAKEN`. While paused the system cannot be asked, so it is saved. For a command, the commands file
    /// is written first, even if unchanged; if that fails, nothing changes and the problem is
    /// "Couldn't save your commands.". If the settings cannot be written, the shortcut counts for this run
    /// and the problem is "Couldn't save your settings.".
    pub fn key(&mut self, press: KeyPress) {
        todo!()
    }

    /// A click elsewhere, or the window left or closing. No change; the shortcuts come back.
    pub fn stop_recording(&mut self) {
        todo!()
    }

    /// The ✕: the slot has no shortcut, saved as `null` for `Main` and as no entry for a command. Ends
    /// any recording. Saves as `key` does.
    pub fn clear(&mut self, slot: Slot) {
        todo!()
    }

    pub fn set_paused(&mut self, paused: bool) {
        todo!()
    }

    pub fn paused(&self) -> bool {
        todo!()
    }

    /// The slot of the system's press event. None while off.
    pub fn pressed(&self, id: u32) -> Option<Slot> {
        todo!()
    }

    /// What the slot's box shows: the saved shortcut, on or not. None: it has none that `parse` reads.
    pub fn shown(&self, slot: Slot) -> Option<String> {
        todo!()
    }

    /// The sentence beside the slot's box: what `key` set, else `TAKEN` for a refused registration, else
    /// what `wanted` found unusable.
    pub fn problem(&self, slot: Slot) -> Option<String> {
        todo!()
    }

    /// The main shortcut as shown, only if pressing it now would open the list. For the panel's
    /// "Press ⌘⇧W to go to this panel."
    pub fn opens_list(&self) -> Option<String> {
        todo!()
    }
}
