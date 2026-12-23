//! What the Commands tab of Settings knows and does, apart from drawing it: the rules of
//! `CommandsSettingsView.swift`. A step that needs a file dialog returns a `Request`; the path the person
//! picked comes back through `opened` or `saved_to`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::core::commands::{CommandList, FixCommand};
use crate::core::preferences::Preferences;
use crate::store::Kept;

/// Typing is written to disk this long after the last key.
pub const SAVE_DELAY: Duration = Duration::from_millis(500);
/// A picked file with more bytes than this is refused before it is read.
pub const FILE_LIMIT: u64 = 5_000_000;
/// The name of a command that `add` makes.
pub const NEW_NAME: &str = "New command";
/// The file name that the save dialog suggests.
pub const EXPORT_NAME: &str = "Fix My Words commands.json";
/// The line under the open dialog's title.
pub const OPEN_MESSAGE: &str = "Importing replaces all your current commands.";

/// The first `INSTRUCTION_LIMIT` user-perceived characters of `text`; an emoji of many parts counts once
/// and is never split.
pub fn cut_instruction(text: &str) -> &str {
    todo!()
}

/// The line under the instruction, such as "83 / 4,000": user-perceived characters, thousands with a comma.
pub fn count_line(instruction: &str) -> String {
    todo!()
}

/// The system's own file dialogs. They do not block: `then` runs later, once, on the same thread, with
/// None if the person cancelled.
pub trait FileDialogs {
    /// Asks for a `.json` file to read, with `message` shown in the dialog.
    fn pick_json_to_open(&self, message: &str, then: Box<dyn FnOnce(Option<PathBuf>)>);
    /// Asks where to write a `.json` file, suggesting `name`.
    fn pick_json_to_save(&self, name: &str, then: Box<dyn FnOnce(Option<PathBuf>)>);
}

/// The one wait before typing is saved. The owner calls `CommandsTab::save_now` when it ends.
pub trait SaveTimer {
    /// Starts `SAVE_DELAY` again from now; an earlier wait is forgotten.
    fn restart(&self);
    /// Forgets the wait, because the text has been saved.
    fn stop(&self);
}

/// A dialog that the tab needs. Its answer goes to the method named here.
#[derive(PartialEq, Eq, Debug)]
pub enum Request {
    /// Show the open dialog with `OPEN_MESSAGE`; answer with `opened`.
    PickOpen,
    /// Show the save dialog with `EXPORT_NAME`; answer with `saved_to`.
    PickSave,
}

/// What the tab asks before it replaces the whole list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Question {
    ResetAll,
    /// How many commands an import would replace.
    Import(usize),
}

impl Question {
    /// "Replace all commands with the built-in ones?", or "Importing replaces your n commands."
    /// ("1 command").
    pub fn title(self) -> String {
        todo!()
    }

    /// The second sentence: empty for a reset; for an import, that commands not in the file are removed
    /// with their hotkeys.
    pub fn message(self) -> &'static str {
        todo!()
    }
}

/// The Commands tab. Every change counts at once for the next shortcut press. All but typing is saved at
/// once. While `stopped` is some, only `select`, `export`, `saved_to`, `close` and `dismiss_alert` do
/// anything.
///
/// A command that a delete, reset or import removes loses its shortcut in the settings, and only after
/// the commands were saved without it. If that save fails, the shortcut stays.
pub struct CommandsTab {
    commands: Arc<Kept<CommandList>>,
    preferences: Arc<Kept<Preferences>>,
    folder: Option<PathBuf>,
    timer: Box<dyn SaveTimer>,
}

impl CommandsTab {
    /// Nothing is selected. `folder` is the store's, and only names the file in the `stopped` sentence.
    pub fn new(
        commands: Arc<Kept<CommandList>>,
        preferences: Arc<Kept<Preferences>>,
        folder: Option<PathBuf>,
        timer: Box<dyn SaveTimer>,
    ) -> CommandsTab {
        todo!()
    }

    // ---- What the tab shows ----

    /// The list as it is now, typing not yet saved included.
    pub fn commands(&self) -> Vec<FixCommand> {
        todo!()
    }

    /// The row of the selected command, counted from 0. None shows "Select a command".
    pub fn selected(&self) -> Option<usize> {
        todo!()
    }

    /// The sentence from the start-up message, if the commands file cannot be saved in this run.
    pub fn stopped(&self) -> Option<String> {
        todo!()
    }

    /// The last save failed: show "Couldn't save your commands.". The next save that works clears it.
    pub fn not_saved(&self) -> bool {
        todo!()
    }

    /// The question on the screen, if any.
    pub fn question(&self) -> Option<Question> {
        todo!()
    }

    /// A file dialog is open, so `ask_import` and `export` do nothing.
    pub fn picking(&self) -> bool {
        todo!()
    }

    /// The sentence about a failed import or export, until `dismiss_alert`.
    pub fn alert(&self) -> Option<&str> {
        todo!()
    }

    // ---- Editing ----

    /// Selects a row; None or a row that is not there selects nothing. Typing not yet saved is saved.
    pub fn select(&mut self, row: Option<usize>) {
        todo!()
    }

    /// Puts a `NEW_NAME` command with an empty instruction, a new id and no instant paste at the end,
    /// selects it and saves.
    pub fn add(&mut self) {
        todo!()
    }

    /// Removes the selected command without asking, the last one too, and saves. Nothing is selected after.
    pub fn delete_selected(&mut self) {
        todo!()
    }

    /// Moves the row `from` into the gap before row `to`, both counted in the list as it is; `to` equal
    /// to the length is the end. Saves if the order changed. The selected command stays selected.
    pub fn move_row(&mut self, from: usize, to: usize) {
        todo!()
    }

    /// Option+Up and Option+Down: moves the selected command one row, and stops at the ends.
    pub fn move_selected(&mut self, down: bool) {
        todo!()
    }

    /// The selected command's name, which may be empty. Restarts the timer; nothing is written yet.
    pub fn edit_name(&mut self, name: &str) {
        todo!()
    }

    /// The selected command's instruction, cut by `cut_instruction`. Restarts the timer; nothing is
    /// written yet.
    pub fn edit_instruction(&mut self, instruction: &str) {
        todo!()
    }

    /// The selected command's "Apply instantly" switch. Saved at once.
    pub fn set_apply_instantly(&mut self, on: bool) {
        todo!()
    }

    /// Gives a selected built-in its first name, instruction and switch back, keeping its id and place,
    /// and saves. Does nothing for the person's own command.
    pub fn reset_selected(&mut self) {
        todo!()
    }

    // ---- Saving ----

    /// Writes typing that is not yet saved, and stops the timer. For the timer's end, a field losing the
    /// keyboard, the tab or window closing, and Quit. Writes nothing if nothing changed.
    pub fn save_now(&mut self) {
        todo!()
    }

    /// The window closes: `save_now`, then the selection, the question and the alert are forgotten. An
    /// open file dialog is not, and its answer still counts.
    pub fn close(&mut self) {
        todo!()
    }

    // ---- Reset all, import, export ----

    /// "Reset all…": shows `Question::ResetAll`.
    pub fn ask_reset_all(&mut self) {
        todo!()
    }

    /// The person said yes: the built-ins replace the list, it is saved, and nothing is selected.
    pub fn reset_all(&mut self) {
        todo!()
    }

    /// "Import…": shows `Question::Import` with the number of commands now.
    pub fn ask_import(&mut self) {
        todo!()
    }

    /// "Cancel" on either question. Nothing changes.
    pub fn cancel(&mut self) {
        todo!()
    }

    /// "Choose File…" on the import question.
    pub fn choose_file(&mut self) -> Option<Request> {
        todo!()
    }

    /// "Export First…" on the import question: after an export that worked, `saved_to` returns
    /// `PickOpen`. A cancelled or failed export ends the import.
    pub fn export_first(&mut self) -> Option<Request> {
        todo!()
    }

    /// "Export…".
    pub fn export(&mut self) -> Option<Request> {
        todo!()
    }

    /// The open dialog's answer. Only a file of at most `FILE_LIMIT` bytes that `commands::import`
    /// accepts replaces the list; it is saved, and nothing is selected. Anything else changes nothing and
    /// sets the Mac's sentence as the alert. None, a cancel, does nothing.
    pub fn opened(&mut self, path: Option<PathBuf>) {
        todo!()
    }

    /// The save dialog's answer. Writes the list, as `commands.json` is written, as a new file beside the
    /// target and then over it. A failure sets the alert "Couldn't write the file.".
    pub fn saved_to(&mut self, path: Option<PathBuf>) -> Option<Request> {
        todo!()
    }

    /// "OK" on the alert.
    pub fn dismiss_alert(&mut self) {
        todo!()
    }
}
