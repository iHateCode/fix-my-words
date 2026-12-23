//! A history in a temporary folder of the test's own, with files written as the two apps write them.
//! The expected dates are worked out here, not by the code under test.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use fix_my_words_poc::core::history::{Entries, Entry};
use fix_my_words_poc::core::preferences::Preferences;
use fix_my_words_poc::history::History;
use fix_my_words_poc::store::{Kept, Store};
use serde_json::{Value, json};

#[path = "../saved_support/mod.rs"]
mod saved_support;
pub use saved_support::*;

pub const FILE: &str = "history.json";
pub const DAY: u64 = 24 * 60 * 60;
pub const MONTH: u64 = 30 * DAY;

/// Seconds since 1970.
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// Seconds since 2001, as Swift counts.
pub fn swift_now() -> f64 {
    (unix_now() - 978_307_200) as f64
}

/// One entry as it stands in a file, made `age` seconds ago.
pub fn made(age: u64, name: &str, original: &str, result: &str) -> Value {
    json!({
        "id": uuid::Uuid::new_v4().to_string().to_uppercase(),
        "date": swift_now() - age as f64,
        "commandName": name,
        "original": original,
        "result": result,
    })
}

pub fn versioned(entries: &[Value]) -> String {
    json!({"version": 1, "entries": entries}).to_string()
}

/// The form that today's Mac app writes.
pub fn bare(entries: &[Value]) -> String {
    Value::from(entries.to_vec()).to_string()
}

/// The history as the app has it at one start. The store holds the folder's lock.
pub struct Rig {
    pub folder: PathBuf,
    pub preferences: Arc<Kept<Preferences>>,
    pub history: Arc<History>,
}

pub fn start_on(folder: &Path) -> Rig {
    let store = Arc::new(Store::open(Some(folder.to_path_buf())).unwrap());
    let preferences = Arc::new(Kept::open(store.clone()));
    let history = Arc::new(History::open(store, preferences.clone()));
    Rig {
        folder: folder.to_path_buf(),
        preferences,
        history,
    }
}

/// A new folder with this `history.json`, then a start.
pub fn start_with(text: &str) -> Rig {
    let folder = folder();
    put(&folder, FILE, text.as_bytes());
    start_on(&folder)
}

pub fn start_empty() -> Rig {
    start_on(&folder())
}

impl Rig {
    pub fn add(&self, name: &str, original: &str, result: &str) {
        use fix_my_words_poc::controller::Keeper;
        self.history.add(name, original, result);
    }

    /// Switches history off or on and saves it, without the code of the switch.
    pub fn switch(&self, on: bool) {
        self.preferences
            .update(|preferences| preferences.keep_history = on)
            .unwrap();
    }

    pub fn originals(&self) -> Vec<String> {
        originals(&self.history.entries())
    }
}

pub fn originals(entries: &Entries) -> Vec<String> {
    entries.0.iter().map(|e| e.original.clone()).collect()
}

/// Name, original and result.
pub fn texts(entries: &[Entry]) -> Vec<(String, String, String)> {
    entries
        .iter()
        .map(|e| (e.command_name.clone(), e.original.clone(), e.result.clone()))
        .collect()
}

/// The entries of the versioned file on disk. No file holds none.
pub fn on_disk(folder: &Path) -> Vec<Value> {
    if !folder.join(FILE).exists() {
        return Vec::new();
    }
    let file: Value = serde_json::from_slice(&bytes(folder, FILE)).unwrap();
    assert_eq!(file["version"], json!(1));
    file["entries"].as_array().unwrap().clone()
}

/// Every name in the folder that belongs to the history.
pub fn history_names(folder: &Path) -> Vec<String> {
    names(folder)
        .into_iter()
        .filter(|name| name.starts_with("history."))
        .collect()
}
