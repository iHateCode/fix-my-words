//! The one owner of `history.json` and its set-aside copies, and the rules of the History window and of the
//! history switch in Settings. None of this needs a window. The fixes are the person's own texts: they
//! never go into a log or an error.

use std::io::{self, BufWriter, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::controller::Keeper;
use crate::core::document::{Document, Parsed};
use crate::core::history::{Entries, Entry, RETENTION, now, recent, search};
use crate::core::preferences::Preferences;
use crate::log;
use crate::platform::Desktop;
use crate::store::{self, Found, Kept, Problem, Store};

pub use crate::core::history::AVAILABLE;

/// "Couldn't delete all your saved fixes."
pub const NOT_DELETED: &str = "Couldn't delete all your saved fixes.";

/// Shown when the switch could not be saved, so it lasts only until the app quits.
pub const SWITCH_NOT_SAVED: &str = "Couldn't save your settings.";

/// Holds no fix in memory: each call reads the file and forgets it.
///
/// One lock of its own covers each whole read, change and write, in `add`, `entries`, `holds_fixes` and
/// `clear`, so a deleted fix is never written back. Lock order: the history's lock first, then the one of
/// the settings. So never call any of these inside `Kept<Preferences>::change` or `update`.
pub struct History {
    store: Arc<Store>,
    preferences: Arc<Kept<Preferences>>,
    /// The history's lock, around what was last found wrong.
    problem: Mutex<Option<Problem>>,
    changed: Mutex<Option<Box<dyn Fn() + Send>>>,
}

impl History {
    fn lock(&self) -> MutexGuard<'_, Option<Problem>> {
        self.problem.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the file, under the history's lock, which `problem` is.
    fn load(&self, problem: &mut Option<Problem>) -> (Entries, Option<Problem>) {
        let (entries, found) = self.store.load::<Entries>();
        // The repair makes the next read good, but the person has yet to see that a copy was kept.
        if found.is_some() || *problem != Some(Problem::DamagedKept) {
            *problem = found;
        }
        (recent(entries, now()), found)
    }

    fn read(&self, problem: &mut Option<Problem>) -> Entries {
        match AVAILABLE {
            true => self.load(problem).0,
            false => Entries::default(),
        }
    }

    /// `add`, under the history's lock. True if the file was written.
    fn write_fix(&self, command_name: &str, original: &str, result: &str) -> bool {
        let mut problem = self.lock();
        if !AVAILABLE || !self.preferences.get().keep_history {
            return false;
        }
        let (mut entries, found) = self.load(&mut problem);
        if found.is_some_and(Problem::stops_saving) {
            log::event("history_not_saved", &[]);
            return false;
        }
        let entry = Entry {
            id: uuid::Uuid::new_v4().to_string().to_uppercase(),
            date: now(),
            command_name: command_name.into(),
            original: original.into(),
            result: result.into(),
        };
        entries.0.insert(0, entry);
        let written = self.store.write_with(Entries::FILE, |file| {
            let mut out = BufWriter::new(file);
            entries.write_to(&mut out)?;
            out.flush()
        });
        if written.is_err() {
            log::event("history_not_written", &[]);
        }
        written.is_ok()
    }

    /// Called with no history lock held.
    fn tell(&self) {
        let changed = self.changed.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(changed) = changed.as_ref() {
            changed();
        }
    }

    /// Deletes a left-over `history.new` and set-aside history copies older than 30 days, then reads the file once by the table of
    /// `Store::load`. A good file is not rewritten, even if it holds old fixes. Where `AVAILABLE` is false
    /// it touches nothing.
    pub fn open(store: Arc<Store>, preferences: Arc<Kept<Preferences>>) -> History {
        let mut problem = None;
        if AVAILABLE {
            if store.delete_half_written(Entries::FILE).is_err() {
                log::event("history_half_written_not_deleted", &[]);
            }
            if store.delete_old_copies(Entries::FILE, RETENTION).is_err() {
                log::event("history_old_copies_not_deleted", &[]);
            }
            problem = store.load::<Entries>().1;
        }
        History {
            store,
            preferences,
            problem: Mutex::new(problem),
            changed: Mutex::new(None),
        }
    }

    /// What was wrong with the file when it was last read, except that `DamagedKept` stays after the repair.
    /// None after a `clear` that worked, unless there is no lock.
    pub fn problem(&self) -> Option<Problem> {
        *self.lock()
    }

    /// `store::message` for `problem`, for the start-up notice and the History window.
    pub fn sentence(&self) -> Option<String> {
        let folder = self.store.folder();
        self.problem()
            .map(|problem| store::message::<Entries>(problem, folder))
    }

    /// Read from disk now: nothing older than 30 days, newest first. Empty if the file cannot be read.
    /// The switch does not hide what is stored.
    pub fn entries(&self) -> Entries {
        self.read(&mut self.lock())
    }

    /// Something of the history is on disk that the person may want gone: a stored fix of any age, a
    /// file that cannot be read, a half-written file or a set-aside copy.
    pub fn holds_fixes(&self) -> bool {
        let _lock = self.lock();
        if !AVAILABLE {
            return false;
        }
        // Only looks: nothing is repaired or written for a question.
        let in_the_file = match self.store.read(Entries::FILE) {
            Found::Missing => false,
            Found::NotText | Found::Unreadable => true,
            Found::Text(text) => match Entries::parse(&text) {
                Parsed::Good(entries) => !entries.0.is_empty(),
                Parsed::Damaged(_) | Parsed::Newer(_) => true,
            },
        };
        in_the_file || self.store.has_copies(Entries::FILE)
    }

    /// Deletes every copy: the file, a half-written one and all set-aside copies, readable or not. After
    /// `Ok` the next fix is saved again, unless there is no lock.
    pub fn clear(&self) -> io::Result<()> {
        let deleted = {
            let mut problem = self.lock();
            let deleted = self.store.delete_all(Entries::FILE);
            *problem = match AVAILABLE {
                true => self.store.load::<Entries>().1,
                false => None,
            };
            deleted
        };
        self.tell();
        deleted
    }

    /// `then` runs after each `add` that wrote the file and each `clear`, on the caller's thread, with no
    /// lock held. It replaces the one before.
    pub fn on_changed(&self, then: impl Fn() + Send + 'static) {
        *self.changed.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(then));
    }
}

impl Keeper for Arc<History> {
    /// Does nothing if the switch is off, looked at under the history's lock. Otherwise reads the file,
    /// puts the fix first with a new id and the time now, drops those over 30 days and writes. It writes
    /// nothing when the file cannot be saved (see `Problem::stops_saving`). A failure is logged by a fixed
    /// name, and nothing is said: the paste already worked.
    fn add(&self, command_name: &str, original: &str, result: &str) {
        if self.write_fix(command_name, original, result) {
            self.tell();
        }
    }
}

/// An ordinary copy, not marked private, of a text from the History window. It holds `in_use` while it
/// writes. False, and nothing written, while a read or a paste holds it, or if the clipboard is busy.
pub fn copy_kept(desktop: &dyn Desktop, in_use: &AtomicBool, text: &str) -> bool {
    if in_use.swap(true, Ordering::SeqCst) {
        return false;
    }
    let copied = desktop.set_clipboard_text(text, false).is_ok();
    in_use.store(false, Ordering::SeqCst);
    copied
}

/// One of the two texts of a fix.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Original,
    Result,
}

/// What the History window shows. Made when the window opens and dropped, with its fixes, when it closes.
pub struct HistoryList {
    history: Arc<History>,
    entries: Entries,
    search: String,
}

impl HistoryList {
    /// Reads the fixes, with an empty search.
    pub fn new(history: Arc<History>) -> HistoryList {
        let entries = history.entries();
        HistoryList {
            history,
            entries,
            search: String::new(),
        }
    }

    /// Reads the fixes again. The search stays.
    pub fn refresh(&mut self) {
        self.entries = self.history.entries();
    }

    pub fn set_search(&mut self, text: &str) {
        self.search = text.into();
    }

    /// The fixes that match the search, newest first: the window's rows, counted from 0.
    pub fn rows(&self) -> Vec<&Entry> {
        search(&self.entries.0, &self.search)
    }

    /// Instead of rows: "No fixes yet" when nothing is stored, "No matches" when the search hides all.
    /// None while there are rows.
    pub fn empty_line(&self) -> Option<&'static str> {
        if self.entries.0.is_empty() {
            Some("No fixes yet")
        } else if self.rows().is_empty() {
            Some("No matches")
        } else {
            None
        }
    }

    /// `History::sentence`, shown above the list.
    pub fn problem_line(&self) -> Option<String> {
        self.history.sentence()
    }

    /// What "Copy" beside that text of that row copies: all of it, also what four lines cut off. None: no
    /// such row.
    pub fn text(&self, row: usize, side: Side) -> Option<&str> {
        let entry = *self.rows().get(row)?;
        Some(match side {
            Side::Original => &entry.original,
            Side::Result => &entry.result,
        })
    }
}

/// A question before something is deleted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Question {
    /// From "Clear history…".
    Clear,
    /// From turning the switch off with fixes stored.
    DeleteStored,
}

impl Question {
    /// "Delete every saved fix?" or "History is now off. Delete the fixes already stored?".
    pub fn title(self) -> &'static str {
        match self {
            Question::Clear => "Delete every saved fix?",
            Question::DeleteStored => "History is now off. Delete the fixes already stored?",
        }
    }

    /// The button that deletes: "Clear history" or "Delete stored fixes".
    pub fn yes(self) -> &'static str {
        match self {
            Question::Clear => "Clear history",
            Question::DeleteStored => "Delete stored fixes",
        }
    }

    /// The button that keeps: "Cancel" or "Keep them".
    pub fn no(self) -> &'static str {
        match self {
            Question::Clear => "Cancel",
            Question::DeleteStored => "Keep them",
        }
    }
}

/// The history switch and "Clear history…" on the General tab.
pub struct HistorySwitch {
    history: Arc<History>,
    preferences: Arc<Kept<Preferences>>,
    question: Option<Question>,
    alert: Option<&'static str>,
}

impl HistorySwitch {
    pub fn new(history: Arc<History>, preferences: Arc<Kept<Preferences>>) -> HistorySwitch {
        HistorySwitch {
            history,
            preferences,
            question: None,
            alert: None,
        }
    }

    /// `keepHistory` as it is now.
    pub fn is_on(&self) -> bool {
        self.preferences.get().keep_history
    }

    /// Saves the switch at once. If it cannot be saved, it still counts until the app quits, and the alert
    /// is `SWITCH_NOT_SAVED`. Turning it off while `History::holds_fixes` asks `DeleteStored`. Deletes
    /// nothing by itself.
    pub fn turn(&mut self, on: bool) {
        if !AVAILABLE {
            return;
        }
        let was_on = self.is_on();
        let saved = self
            .preferences
            .update(|preferences| preferences.keep_history = on);
        self.alert = saved.is_err().then_some(SWITCH_NOT_SAVED);
        let ask = was_on && !on && self.history.holds_fixes();
        self.question = ask.then_some(Question::DeleteStored);
    }

    /// "Clear history…": asks `Clear`, also when nothing seems to be stored.
    pub fn ask_clear(&mut self) {
        self.question = Some(Question::Clear);
    }

    /// The yes button: `History::clear`, and the alert is `NOT_DELETED` if that fails. Without a question
    /// it does nothing.
    pub fn confirm(&mut self) {
        if self.question.take().is_some() {
            self.alert = self.history.clear().is_err().then_some(NOT_DELETED);
        }
    }

    /// The no button, Esc, or Settings closing: the question goes and nothing is deleted.
    pub fn cancel(&mut self) {
        self.question = None;
    }

    /// The question to show.
    pub fn question(&self) -> Option<Question> {
        self.question
    }

    /// The message to show, with "OK".
    pub fn alert(&self) -> Option<&'static str> {
        self.alert
    }

    pub fn close_alert(&mut self) {
        self.alert = None;
    }
}
