use std::sync::{Arc, Mutex, MutexGuard};

use fix_my_words_poc::controller::{Keeper, Library};
use fix_my_words_poc::core::commands::{FixCommand, built_in};

/// The commands. A new one holds the built-in ones. Change `state()` as Settings would.
#[derive(Clone)]
pub struct FakeLibrary(Arc<Mutex<Vec<FixCommand>>>);

impl FakeLibrary {
    pub fn new() -> FakeLibrary {
        FakeLibrary(Arc::new(Mutex::new(built_in())))
    }

    pub fn state(&self) -> MutexGuard<'_, Vec<FixCommand>> {
        self.0.lock().unwrap()
    }
}

impl Library for FakeLibrary {
    fn commands(&self) -> Vec<FixCommand> {
        self.state().clone()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Added {
    pub command_name: String,
    pub original: String,
    pub result: String,
}

/// Every fix that was added, in order.
#[derive(Clone, Default)]
pub struct FakeKeeper(Arc<Mutex<Vec<Added>>>);

impl FakeKeeper {
    pub fn state(&self) -> MutexGuard<'_, Vec<Added>> {
        self.0.lock().unwrap()
    }
}

impl Keeper for FakeKeeper {
    fn add(&self, command_name: &str, original: &str, result: &str) {
        self.state().push(Added {
            command_name: command_name.into(),
            original: original.into(),
            result: result.into(),
        });
    }
}
