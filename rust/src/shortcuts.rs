//! The shortcuts of the running app: what is registered, the recorder, Pause, and what is saved. The
//! system's registration is behind `Registrar`, so that tests use a stand-in.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use global_hotkey::GlobalHotKeyManager;
use global_hotkey::hotkey::HotKey;

use crate::core::commands::{CommandId, CommandList};
use crate::core::preferences::Preferences;
use crate::core::shortcut::{self, KeyPress, Recorded, Recorder, Slot, Wanted};
use crate::log;
use crate::store::Kept;

/// Beside a box whose shortcut the system would not register.
pub const TAKEN: &str = "The shortcut is already taken by another program.";

/// The help under a recording box.
pub const HELP: &str =
    "Esc cancels, Delete clears. A shortcut that another app holds does not show here.";

const COMMANDS_NOT_SAVED: &str = "Couldn't save your commands.";
const SETTINGS_NOT_SAVED: &str = "Couldn't save your settings.";

/// The system refused to register a shortcut.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Refused;

/// The system's list of global shortcuts.
pub trait Registrar {
    fn register(&mut self, shortcut: HotKey) -> Result<(), Refused>;
    /// Gives a registered shortcut back.
    fn unregister(&mut self, shortcut: HotKey);
}

impl Registrar for Box<dyn Registrar> {
    fn register(&mut self, shortcut: HotKey) -> Result<(), Refused> {
        (**self).register(shortcut)
    }

    fn unregister(&mut self, shortcut: HotKey) {
        (**self).unregister(shortcut);
    }
}

/// None: the system gave no manager, so it refuses everything.
impl Registrar for Option<GlobalHotKeyManager> {
    fn register(&mut self, shortcut: HotKey) -> Result<(), Refused> {
        match self {
            Some(manager) => manager.register(shortcut).map_err(|_| Refused),
            None => Err(Refused),
        }
    }

    fn unregister(&mut self, shortcut: HotKey) {
        if let Some(manager) = self
            && manager.unregister(shortcut).is_err()
        {
            log::event("shortcut.not_given_back", &[]);
        }
    }
}

/// The table from each registered shortcut to its slot.
pub struct Table<R> {
    registrar: R,
    on: bool,
    wanted: BTreeMap<Slot, HotKey>,
    registered: BTreeMap<Slot, HotKey>,
    refused: BTreeSet<Slot>,
}

impl<R: Registrar> Table<R> {
    /// Empty and on.
    pub fn new(registrar: R) -> Table<R> {
        Table {
            registrar,
            on: true,
            wanted: BTreeMap::new(),
            registered: BTreeMap::new(),
            refused: BTreeSet::new(),
        }
    }

    /// Compares with what is registered and changes only what differs: what goes is given back first, so
    /// that two slots can swap. A slot whose new shortcut is refused keeps its old one, unless another
    /// slot now has that. While off, nothing is registered; `wanted` is remembered.
    pub fn set(&mut self, wanted: BTreeMap<Slot, HotKey>) {
        let before = std::mem::replace(&mut self.wanted, wanted);
        let now = &self.wanted;
        self.refused
            .retain(|slot| before.get(slot) == now.get(slot));
        if self.on {
            self.apply();
        }
    }

    /// Off gives every shortcut back. On registers what was last wanted. The same value again does nothing.
    pub fn set_on(&mut self, on: bool) {
        if on == self.on {
            return;
        }
        self.on = on;
        if on {
            self.refused.clear();
            self.apply();
        } else {
            for (_, key) in std::mem::take(&mut self.registered) {
                self.registrar.unregister(key);
            }
        }
    }

    /// What the system holds for us now.
    pub fn registered(&self) -> &BTreeMap<Slot, HotKey> {
        &self.registered
    }

    /// The last try to register what `slot` wants was refused.
    pub fn refused(&self, slot: Slot) -> bool {
        self.refused.contains(&slot)
    }

    /// The slot of a press, by `HotKey::id`. None: not registered now.
    pub fn slot(&self, id: u32) -> Option<Slot> {
        self.registered
            .iter()
            .find(|(_, key)| key.id() == id)
            .map(|(slot, _)| *slot)
    }
}

impl<R: Registrar> Table<R> {
    fn apply(&mut self) {
        let mut old = Vec::new();
        for (slot, key) in self.registered.clone() {
            let wanted = self.wanted.get(&slot) == Some(&key);
            // A slot that is still refused what it wants keeps its old one, while no other slot has that.
            let kept = self.refused.contains(&slot)
                && self.wanted.contains_key(&slot)
                && !self.wanted.values().any(|other| *other == key);
            if !wanted && !kept {
                self.registrar.unregister(key);
                self.registered.remove(&slot);
                old.push((slot, key));
            }
        }
        for (slot, key) in self.wanted.clone() {
            if self.registered.get(&slot) == Some(&key) || self.refused.contains(&slot) {
                continue;
            }
            match self.registrar.register(key) {
                Ok(()) => {
                    self.registered.insert(slot, key);
                }
                Err(Refused) => {
                    self.refused.insert(slot);
                }
            }
        }
        for (slot, key) in old {
            if self.refused.contains(&slot)
                && !self.wanted.values().any(|other| *other == key)
                && self.registrar.register(key).is_ok()
            {
                self.registered.insert(slot, key);
            }
        }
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
        let mut shortcuts = Shortcuts {
            table: Table::new(registrar),
            recorder: Recorder::default(),
            paused: false,
            preferences,
            commands,
            problems: BTreeMap::new(),
        };
        // Only here: the file is read at start, and `refresh` runs at every change.
        let saved = shortcuts.preferences.get();
        let texts = saved
            .main_shortcut
            .iter()
            .chain(saved.command_shortcuts.values());
        if texts
            .map(|text| shortcut::parse(text))
            .any(|key| key.is_none())
        {
            log::event("shortcut.unreadable", &[]);
        }
        shortcuts.refresh();
        shortcuts
    }

    /// Call after every change to the settings or the commands.
    pub fn refresh(&mut self) {
        let commands = self.commands.get().0;
        let here = |slot: &Slot| {
            slot.command()
                .is_none_or(|id| commands.iter().any(|command| command.id == id))
        };
        if self.recorder.recording().is_some_and(|slot| !here(&slot)) {
            self.recorder.stop();
        }
        self.problems.retain(|slot, _| here(slot));
        let wanted = self.wanted().keys;
        self.table.set(wanted);
        self.turn();
    }

    /// A box was clicked: it records, and all global shortcuts go off. Its old problem goes.
    pub fn record(&mut self, slot: Slot) {
        self.problems.remove(&slot);
        self.recorder.start(slot);
        self.turn();
    }

    pub fn recording(&self) -> Option<Slot> {
        self.recorder.recording()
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
        match self.recorder.press(press) {
            Some((slot, Recorded::Clear)) => self.save(slot, None),
            Some((slot, Recorded::Shortcut(new))) => {
                let commands = self.commands.get().0;
                match shortcut::refusal(&new, slot, &self.preferences.get(), &commands) {
                    Some(why) => self.refuse(slot, why),
                    None => self.save(slot, Some(new)),
                }
            }
            Some((_, Recorded::Cancel)) | None => {}
        }
        self.turn();
    }

    /// A click elsewhere, or the window left or closing. No change; the shortcuts come back.
    pub fn stop_recording(&mut self) {
        self.recorder.stop();
        self.turn();
    }

    /// The ✕: the slot has no shortcut, saved as `null` for `Main` and as no entry for a command. Ends
    /// any recording. Saves as `key` does.
    pub fn clear(&mut self, slot: Slot) {
        self.recorder.stop();
        self.problems.remove(&slot);
        self.save(slot, None);
        self.turn();
    }

    pub fn set_paused(&mut self, paused: bool) {
        if paused != self.paused {
            let name = if paused {
                "shortcut.paused"
            } else {
                "shortcut.resumed"
            };
            log::event(name, &[]);
        }
        self.paused = paused;
        self.turn();
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    /// The slot of the system's press event. None while off.
    pub fn pressed(&self, id: u32) -> Option<Slot> {
        self.table.slot(id)
    }

    /// What the slot's box shows: the saved shortcut, on or not. None: it has none that `parse` reads.
    pub fn shown(&self, slot: Slot) -> Option<String> {
        let settings = self.preferences.get();
        let text = match slot {
            Slot::Main => settings.main_shortcut.as_ref(),
            Slot::Command(id) => settings.command_shortcuts.get(&id),
        };
        text.and_then(|text| shortcut::parse(text))
            .map(|key| shortcut::shown(&key))
    }

    /// The sentence beside the slot's box: what `key` set, else `TAKEN` for a refused registration, else
    /// what `wanted` found unusable.
    pub fn problem(&self, slot: Slot) -> Option<String> {
        if let Some(problem) = self.problems.get(&slot) {
            return Some(problem.clone());
        }
        if self.table.refused(slot) {
            return Some(TAKEN.into());
        }
        self.wanted().unusable.remove(&slot)
    }

    /// The main shortcut as shown, only if pressing it now would open the list. For the panel's
    /// "Press ⌘⇧W to go to this panel."
    pub fn opens_list(&self) -> Option<String> {
        self.table
            .registered()
            .get(&Slot::Main)
            .map(shortcut::shown)
    }

    /// The command in this row of the list.
    pub fn command_at(&self, row: usize) -> Option<CommandId> {
        self.commands.get().0.get(row).map(|command| command.id)
    }

    /// The window closed: the sentences from recording are forgotten.
    pub fn forget_problems(&mut self) {
        self.problems.clear();
    }

    fn wanted(&self) -> Wanted {
        shortcut::wanted(&self.preferences.get(), &self.commands.get().0)
    }

    fn turn(&mut self) {
        let on = !self.paused && self.recorder.recording().is_none();
        self.table.set_on(on);
    }

    fn refuse(&mut self, slot: Slot, why: String) {
        log::event("shortcut.refused", &[]);
        self.problems.insert(slot, why);
    }

    /// Ends a recording with `new` for `slot`; None: the slot has no shortcut.
    fn save(&mut self, slot: Slot, new: Option<HotKey>) {
        // A command that got a new id at start must be on disk with it first, changed or not.
        if slot != Slot::Main && self.commands.update(|_| {}).is_err() {
            return self.refuse(slot, COMMANDS_NOT_SAVED.into());
        }
        let text = new.map(|key| key.to_string());
        let change = |all: &mut Preferences| match (slot, &text) {
            (Slot::Main, _) => all.main_shortcut = text.clone(),
            (Slot::Command(id), Some(text)) => {
                all.command_shortcuts.insert(id, text.clone());
            }
            (Slot::Command(id), None) => {
                all.command_shortcuts.remove(&id);
            }
        };
        let mut next = self.preferences.get();
        change(&mut next);
        let commands = self.commands.get().0;
        self.table.set(shortcut::wanted(&next, &commands).keys);
        self.turn();
        // While paused the system cannot be asked, and the new one is saved.
        if new.is_some() && self.table.refused(slot) {
            let old = self.wanted().keys;
            self.table.set(old);
            return self.refuse(slot, TAKEN.into());
        }
        let name = match new {
            Some(_) => "shortcut.recorded",
            None => "shortcut.cleared",
        };
        log::event(name, &[]);
        if self.preferences.update(change).is_err() {
            self.problems.insert(slot, SETTINGS_NOT_SAVED.into());
        }
    }
}
