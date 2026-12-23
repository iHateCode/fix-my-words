//! The app's own folder. Nothing else reads or writes there, apart from the log.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::core::document::Document;

/// Names another folder, for tests. Release builds ignore it.
pub const FOLDER_VARIABLE: &str = "FMW_POC_FOLDER";

pub enum Found {
    Missing,
    Text(String),
    NotText,
    Unreadable,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problem {
    DamagedKept,
    /// The set-aside copy or the write over the damaged file failed.
    DamagedNotKept,
    Unreadable,
    Newer,
    NoLock,
}

impl Problem {
    pub fn stops_saving(self) -> bool {
        todo!()
    }
}

/// Another copy of the app has the folder.
#[derive(Debug)]
pub struct InUse;

#[derive(Debug)]
pub struct NotSaved;

/// `variable` counts only when `override_allowed` (`endpoint::OVERRIDE_ALLOWED`), and must be a full path:
/// otherwise there is no folder, and nothing is saved.
pub fn folder(_variable: Option<&str>, _override_allowed: bool) -> Option<PathBuf> {
    todo!()
}

/// The sentence for the person. It names the file's place when saving has stopped and there is a folder.
pub fn message<T: Document>(_problem: Problem, _folder: Option<&Path>) -> String {
    todo!()
}

#[allow(dead_code)]
pub struct Store {
    folder: Option<PathBuf>,
    /// Held until the store is dropped. None: nothing may be written.
    lock: Option<File>,
}

impl Store {
    /// Makes the folder and takes its lock.
    pub fn open(_folder: Option<PathBuf>) -> Result<Store, InUse> {
        todo!()
    }

    pub fn read(&self, _name: &str) -> Found {
        todo!()
    }

    /// Writes a second file and then renames it over the first, so a crash leaves the old file or the new one.
    pub fn write(&self, _name: &str, _text: &str) -> io::Result<()> {
        todo!()
    }

    /// Gives the file a second, free name beside it. The file itself stays where it is all along.
    pub fn set_aside(&self, _name: &str) -> io::Result<()> {
        todo!()
    }

    /// A damaged file is repaired: the copy first, then the write over it.
    pub fn load<T: Document>(&self) -> (T, Option<Problem>) {
        todo!()
    }
}

/// The one owner of a file that stays in memory.
#[allow(dead_code)]
pub struct Kept<T> {
    store: Arc<Store>,
    problem: Option<Problem>,
    live: Mutex<Live<T>>,
}

#[allow(dead_code)]
struct Live<T> {
    value: T,
    /// Something changed since the last save.
    unsaved: bool,
}

impl<T: Document> Kept<T> {
    pub fn open(_store: Arc<Store>) -> Kept<T> {
        todo!()
    }

    /// As found at start.
    pub fn problem(&self) -> Option<Problem> {
        todo!()
    }

    pub fn get(&self) -> T {
        todo!()
    }

    /// In memory only.
    pub fn change(&self, _change: impl FnOnce(&mut T)) {
        todo!()
    }

    /// Writes if something changed since the last save. After a failure the change stays in use, and the
    /// next save tries again.
    pub fn save(&self) -> Result<(), NotSaved> {
        todo!()
    }

    /// `change` and `save` under one lock.
    pub fn update(&self, _change: impl FnOnce(&mut T)) -> Result<(), NotSaved> {
        todo!()
    }
}
