//! What the Commands tab of Settings knows and does, apart from drawing it: the rules of
//! `CommandsSettingsView.swift`. A step that needs a file dialog returns a `Request`; the path the person
//! picked comes back through `opened` or `saved_to`.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use unicode_segmentation::UnicodeSegmentation;

use crate::core::commands::{
    self, CommandFileError, CommandId, CommandList, FixCommand, INSTRUCTION_LIMIT,
};
use crate::core::document::Document;
use crate::core::preferences::Preferences;
use crate::log;
use crate::store::{self, Kept};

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
    match text.grapheme_indices(true).nth(INSTRUCTION_LIMIT) {
        Some((end, _)) => &text[..end],
        None => text,
    }
}

/// The line under the instruction, such as "83 / 4,000": user-perceived characters, thousands with a comma.
pub fn count_line(instruction: &str) -> String {
    let count = instruction.graphemes(true).count();
    let count = match count / 1000 {
        0 => count.to_string(),
        thousands => format!("{thousands},{:03}", count % 1000),
    };
    format!("{count} / 4,000")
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
        match self {
            Question::ResetAll => "Replace all commands with the built-in ones?".into(),
            Question::Import(1) => "Importing replaces your 1 command.".into(),
            Question::Import(count) => format!("Importing replaces your {count} commands."),
        }
    }

    /// The second sentence: empty for a reset; for an import, that commands not in the file are removed
    /// with their hotkeys.
    pub fn message(self) -> &'static str {
        match self {
            Question::ResetAll => "",
            Question::Import(_) => {
                "Commands that aren't in the file will be removed, along with their hotkeys."
            }
        }
    }
}

/// The Commands tab. Every change counts at once for the next shortcut press. All but typing is saved at
/// once. While `stopped` is some, and while an import is under way (from "Choose File…" or "Export
/// First…" until the last dialog is answered), only `select`, `export`, `saved_to`, `opened`, `close` and
/// `dismiss_alert` do anything.
///
/// A command that a delete, reset or import removes loses its shortcut in the settings, and only after
/// the commands were saved without it. If that save fails, the shortcut stays.
pub struct CommandsTab {
    commands: Arc<Kept<CommandList>>,
    preferences: Arc<Kept<Preferences>>,
    folder: Option<PathBuf>,
    timer: Box<dyn SaveTimer>,
    /// A row of the list. Only this tab changes the list, so it stays right.
    selected: Option<usize>,
    not_saved: bool,
    question: Option<Question>,
    picking: Option<Picking>,
    alert: Option<String>,
}

/// Why a file dialog is open.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Picking {
    Open,
    Export,
    ExportThenImport,
}

impl CommandsTab {
    /// Nothing is selected. `folder` is the store's, and only names the file in the `stopped` sentence.
    pub fn new(
        commands: Arc<Kept<CommandList>>,
        preferences: Arc<Kept<Preferences>>,
        folder: Option<PathBuf>,
        timer: Box<dyn SaveTimer>,
    ) -> CommandsTab {
        CommandsTab {
            commands,
            preferences,
            folder,
            timer,
            selected: None,
            not_saved: false,
            question: None,
            picking: None,
            alert: None,
        }
    }

    // ---- What the tab shows ----

    /// The list as it is now, typing not yet saved included.
    pub fn commands(&self) -> Vec<FixCommand> {
        self.commands.get().0
    }

    /// The row of the selected command, counted from 0. None shows "Select a command".
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// The sentence from the start-up message, if the commands file cannot be saved in this run.
    pub fn stopped(&self) -> Option<String> {
        let problem = self
            .commands
            .problem()
            .filter(|problem| problem.stops_saving())?;
        Some(store::message::<CommandList>(
            problem,
            self.folder.as_deref(),
        ))
    }

    /// The last save failed: show "Couldn't save your commands.". The next save that works clears it.
    pub fn not_saved(&self) -> bool {
        self.not_saved
    }

    /// The question on the screen, if any.
    pub fn question(&self) -> Option<Question> {
        self.question
    }

    /// A file dialog is open, so `ask_import` and `export` do nothing.
    pub fn picking(&self) -> bool {
        self.picking.is_some()
    }

    /// The sentence about a failed import or export, until `dismiss_alert`.
    pub fn alert(&self) -> Option<&str> {
        self.alert.as_deref()
    }

    // ---- Editing ----

    /// Selects a row; None or a row that is not there selects nothing. Typing not yet saved is saved.
    pub fn select(&mut self, row: Option<usize>) {
        self.save_now();
        let count = self.commands.get().0.len();
        self.selected = row.filter(|row| *row < count);
    }

    /// Puts a `NEW_NAME` command with an empty instruction, a new id and no instant paste at the end,
    /// selects it and saves.
    pub fn add(&mut self) {
        if !self.can_change() {
            return;
        }
        let mut list = self.commands();
        list.push(FixCommand {
            id: CommandId(uuid::Uuid::new_v4()),
            name: NEW_NAME.into(),
            instruction: String::new(),
            apply_instantly: false,
            built_in_id: None,
        });
        self.selected = Some(list.len() - 1);
        self.replace(list);
    }

    /// Removes the selected command without asking, the last one too, and saves. Nothing is selected after.
    pub fn delete_selected(&mut self) {
        let mut list = self.commands();
        let Some(row) = self.selected.filter(|_| self.can_change()) else {
            return;
        };
        list.remove(row);
        self.selected = None;
        self.replace(list);
    }

    /// Moves the row `from` into the gap before row `to`, both counted in the list as it is; `to` equal
    /// to the length is the end. Saves if the order changed. The selected command stays selected.
    pub fn move_row(&mut self, from: usize, to: usize) {
        let mut list = self.commands();
        if !self.can_change() || from >= list.len() || to > list.len() {
            return;
        }
        let end = if to > from { to - 1 } else { to };
        if end == from {
            return;
        }
        let command = list.remove(from);
        list.insert(end, command);
        self.selected = self.selected.map(|row| {
            if row == from {
                return end;
            }
            let without = row - usize::from(row > from);
            without + usize::from(without >= end)
        });
        self.replace(list);
    }

    /// Option+Up and Option+Down: moves the selected command one row, and stops at the ends.
    pub fn move_selected(&mut self, down: bool) {
        match self.selected {
            Some(row) if down => self.move_row(row, row + 2),
            Some(row) if row > 0 => self.move_row(row, row - 1),
            _ => {}
        }
    }

    /// The selected command's name, which may be empty. Restarts the timer; nothing is written yet.
    pub fn edit_name(&mut self, name: &str) {
        self.type_into(|command| command.name = name.into());
    }

    /// The selected command's instruction, cut by `cut_instruction`. Restarts the timer; nothing is
    /// written yet.
    pub fn edit_instruction(&mut self, instruction: &str) {
        let instruction = cut_instruction(instruction);
        self.type_into(|command| command.instruction = instruction.into());
    }

    /// The selected command's "Apply instantly" switch. Saved at once.
    pub fn set_apply_instantly(&mut self, on: bool) {
        self.type_into(|command| command.apply_instantly = on);
        self.save_now();
    }

    /// Gives a selected built-in its first name, instruction and switch back, keeping its id and place,
    /// and saves. Does nothing for the person's own command.
    pub fn reset_selected(&mut self) {
        let mut list = self.commands();
        let Some(row) = self.selected.filter(|_| self.can_change()) else {
            return;
        };
        if list[row].built_in_id.is_none() {
            return;
        }
        list = commands::reset_one(&list, list[row].id);
        self.replace(list);
    }

    // ---- Saving ----

    /// Writes typing that is not yet saved, and stops the timer. For the timer's end, a field losing the
    /// keyboard, the tab or window closing, and Quit. Writes nothing if nothing changed.
    pub fn save_now(&mut self) {
        self.timer.stop();
        self.not_saved = self.commands.save().is_err();
        if self.not_saved {
            log::event("commands_file_not_written", &[]);
        }
    }

    /// The window closes: `save_now`, then the selection, the question and the alert are forgotten. An
    /// open file dialog is not, and its answer still counts.
    pub fn close(&mut self) {
        self.save_now();
        self.selected = None;
        self.question = None;
        self.alert = None;
    }

    // ---- Reset all, import, export ----

    /// "Reset all…": shows `Question::ResetAll`.
    pub fn ask_reset_all(&mut self) {
        if self.can_change() {
            self.question = Some(Question::ResetAll);
        }
    }

    /// The person said yes: the built-ins replace the list, it is saved, and nothing is selected.
    pub fn reset_all(&mut self) {
        if self.can_change() {
            self.question = None;
            self.selected = None;
            self.replace(commands::built_in());
        }
    }

    /// "Import…": shows `Question::Import` with the number of commands now.
    pub fn ask_import(&mut self) {
        if self.can_change() && self.picking.is_none() {
            self.question = Some(Question::Import(self.commands().len()));
        }
    }

    /// "Cancel" on either question. Nothing changes.
    pub fn cancel(&mut self) {
        if self.can_change() {
            self.question = None;
        }
    }

    /// "Choose File…" on the import question.
    pub fn choose_file(&mut self) -> Option<Request> {
        if !self.can_change() {
            return None;
        }
        self.pick(Picking::Open)
    }

    /// "Export First…" on the import question: after an export that worked, `saved_to` returns
    /// `PickOpen`. A cancelled or failed export ends the import.
    pub fn export_first(&mut self) -> Option<Request> {
        if !self.can_change() {
            return None;
        }
        self.pick(Picking::ExportThenImport)
    }

    /// "Export…".
    pub fn export(&mut self) -> Option<Request> {
        self.pick(Picking::Export)
    }

    /// The open dialog's answer. Only a file of at most `FILE_LIMIT` bytes that `commands::import`
    /// accepts replaces the list; it is saved, and nothing is selected. Anything else changes nothing and
    /// sets the Mac's sentence as the alert. None, a cancel, does nothing.
    pub fn opened(&mut self, path: Option<PathBuf>) {
        self.picking = None;
        let Some(path) = path.filter(|_| self.can_change()) else {
            return;
        };
        match read_import(&path) {
            Ok(list) => {
                self.selected = None;
                self.replace(list);
            }
            Err(sentence) => self.alert = Some(sentence),
        }
    }

    /// The save dialog's answer. Writes the list, as `commands.json` is written, as a new file beside the
    /// target and then over it. A failure sets the alert "Couldn't write the file.".
    pub fn saved_to(&mut self, path: Option<PathBuf>) -> Option<Request> {
        let picking = self.picking.take();
        let path = path?;
        if write_whole(&path, &CommandList(self.commands()).text()).is_err() {
            log::event("commands_export_failed", &[]);
            self.alert = Some("Couldn't write the file.".into());
            return None;
        }
        if picking == Some(Picking::ExportThenImport) {
            return self.pick(Picking::Open);
        }
        None
    }

    /// "OK" on the alert.
    pub fn dismiss_alert(&mut self) {
        self.alert = None;
    }

    // ---- Within ----

    /// False when saving has stopped, and while an import is under way: the file, once picked, would replace
    /// an edit made meanwhile, and "Export First…" would not hold it.
    pub(crate) fn can_change(&self) -> bool {
        let importing = matches!(
            self.picking,
            Some(Picking::Open | Picking::ExportThenImport)
        );
        self.stopped().is_none() && !importing
    }

    /// Changes the selected command in memory, where the next shortcut press finds it, and starts the wait.
    fn type_into(&mut self, edit: impl FnOnce(&mut FixCommand)) {
        let Some(row) = self.selected.filter(|_| self.can_change()) else {
            return;
        };
        let Some(before) = self.commands().into_iter().nth(row) else {
            return;
        };
        let mut after = before.clone();
        edit(&mut after);
        if after != before {
            self.commands.change(|list| list.0[row] = after);
            self.timer.restart();
        }
    }

    /// Saves the new list, and only then drops the shortcuts of the commands that are gone. Stopped
    /// between the two, the app leaves a shortcut with no command, which does nothing.
    fn replace(&mut self, list: Vec<FixCommand>) {
        let kept: BTreeSet<CommandId> = list.iter().map(|command| command.id).collect();
        let gone: Vec<CommandId> = self
            .commands()
            .iter()
            .map(|command| command.id)
            .filter(|id| !kept.contains(id))
            .collect();
        self.commands.change(|commands| commands.0 = list);
        self.save_now();
        let shortcuts = self.preferences.get().command_shortcuts;
        if self.not_saved || !gone.iter().any(|id| shortcuts.contains_key(id)) {
            return;
        }
        let removed = self
            .preferences
            .update(|all| all.command_shortcuts.retain(|id, _| !gone.contains(id)));
        if removed.is_err() {
            log::event("settings_file_not_written", &[]);
        }
    }

    fn pick(&mut self, picking: Picking) -> Option<Request> {
        if self.picking.is_some() {
            return None;
        }
        self.question = None;
        self.picking = Some(picking);
        Some(match picking {
            Picking::Open => Request::PickOpen,
            Picking::Export | Picking::ExportThenImport => Request::PickSave,
        })
    }
}

const NAME_IN_SENTENCE: usize = 60;

const NOT_A_COMMANDS_FILE: &str =
    "This isn't a Fix My Words commands file, so nothing was imported.";

/// The commands in a picked file, or the sentence that says why not. A file is outside input.
fn read_import(path: &Path) -> Result<Vec<FixCommand>, String> {
    let read = || -> io::Result<String> {
        // Not a pipe or a device, which could hold the window thread for ever.
        let about = fs::metadata(path)?;
        if !about.is_file() || about.len() > FILE_LIMIT {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut text = String::new();
        // It may have grown since.
        File::open(path)?
            .take(FILE_LIMIT + 1)
            .read_to_string(&mut text)?;
        if text.len() as u64 > FILE_LIMIT {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(text)
    };
    let text = read().map_err(|_| NOT_A_COMMANDS_FILE)?;
    commands::import(&text).map_err(|error| match error {
        CommandFileError::UnsupportedVersion(version) => format!(
            "This file is from a different version of Fix My Words (version {version}), so nothing was imported."
        ),
        CommandFileError::Empty => "This file has no commands, so nothing was imported.".into(),
        CommandFileError::InvalidCommand(name) => {
            let name = if name.is_empty() {
                "Untitled".into()
            } else {
                short(&commands::shown_name(&name))
            };
            format!("The command “{name}” has an instruction over 4,000 characters, so nothing was imported.")
        }
        CommandFileError::Unreadable => NOT_A_COMMANDS_FILE.into(),
    })
}

/// At most `NAME_IN_SENTENCE` characters, so that a long name cannot push "OK" off the window.
fn short(name: &str) -> String {
    match name.grapheme_indices(true).nth(NAME_IN_SENTENCE) {
        Some((end, _)) => format!("{}…", &name[..end]),
        None => name.into(),
    }
}

/// A new file beside the target, then over it, so that a file already there is whole or replaced.
fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    let beside = path.with_file_name(format!(".fix-my-words-{}.tmp", uuid::Uuid::new_v4()));
    let written = File::create_new(&beside)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&beside, path));
    if written.is_err() {
        let _ = fs::remove_file(&beside);
    }
    written
}
