//! What the shortcut tests share: keys, and a stand-in for the system's list of global shortcuts. No
//! real shortcut is ever registered.

use std::cell::RefCell;
use std::rc::Rc;

use fix_my_words_poc::shortcuts::{Refused, Registrar};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};

/// Cmd on the Mac, Ctrl on Windows.
pub const COMMAND: Modifiers = if cfg!(target_os = "macos") {
    Modifiers::META
} else {
    Modifiers::CONTROL
};

pub fn key(held: Modifiers, code: Code) -> HotKey {
    HotKey::new(Some(held), code)
}

/// A usable shortcut that is not the default: Cmd (Ctrl) with Option.
pub fn spare(code: Code) -> HotKey {
    key(COMMAND | Modifiers::ALT, code)
}

/// The shortcut of a new install.
pub fn standard() -> HotKey {
    let code = if cfg!(target_os = "macos") {
        Code::KeyW
    } else {
        Code::F9
    };
    key(COMMAND | Modifiers::SHIFT, code)
}

pub const STANDARD_SHOWN: &str = if cfg!(target_os = "macos") {
    "⇧⌘W"
} else {
    "Ctrl+Shift+F9"
};

#[derive(Default)]
struct State {
    held: Vec<HotKey>,
    /// Held by another program.
    taken: Vec<HotKey>,
    calls: usize,
}

/// The system. A clone looks at the same one.
#[derive(Clone, Default)]
pub struct System(Rc<RefCell<State>>);

impl System {
    pub fn another_program_takes(&self, shortcut: HotKey) {
        self.0.borrow_mut().taken.push(shortcut);
    }

    pub fn another_program_quits(&self) {
        self.0.borrow_mut().taken.clear();
    }

    /// The ids of what is registered now, sorted.
    pub fn held(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self.0.borrow().held.iter().map(HotKey::id).collect();
        ids.sort();
        ids
    }

    /// How often anything was registered or given back.
    pub fn calls(&self) -> usize {
        self.0.borrow().calls
    }
}

impl Registrar for System {
    fn register(&mut self, shortcut: HotKey) -> Result<(), Refused> {
        let mut state = self.0.borrow_mut();
        state.calls += 1;
        // The system refuses one that is already registered, also by us.
        if state.taken.contains(&shortcut) || state.held.contains(&shortcut) {
            return Err(Refused);
        }
        state.held.push(shortcut);
        Ok(())
    }

    fn unregister(&mut self, shortcut: HotKey) {
        let mut state = self.0.borrow_mut();
        state.calls += 1;
        state.held.retain(|held| *held != shortcut);
    }
}

pub fn sorted_ids(keys: impl IntoIterator<Item = HotKey>) -> Vec<u32> {
    let mut ids: Vec<u32> = keys.into_iter().map(|key| key.id()).collect();
    ids.sort();
    ids
}
