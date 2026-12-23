//! The commands: the built-in ones, the person's own, and the file that holds them. The rules are those
//! of `CommandStore.swift`.

use crate::core::document::{Document, Parsed};

/// Written in capitals, as Swift does.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CommandId(pub uuid::Uuid);

// No Debug: an instruction is the person's text.
#[derive(Clone, PartialEq, Eq)]
pub struct FixCommand {
    pub id: CommandId,
    /// May be empty: "Untitled" in Settings.
    pub name: String,
    pub instruction: String,
    pub apply_instantly: bool,
    pub built_in_id: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct CommandList(pub Vec<FixCommand>);

// No Debug: a name is the person's text.
#[derive(Clone, PartialEq, Eq)]
pub enum CommandFileError {
    UnsupportedVersion(i64),
    Empty,
    /// The command's name.
    InvalidCommand(String),
    Unreadable,
}

/// In user-perceived characters.
pub const INSTRUCTION_LIMIT: usize = 4_000;

impl Default for CommandList {
    fn default() -> CommandList {
        todo!()
    }
}

impl Document for CommandList {
    const FILE: &'static str = "commands.json";
    const WHAT: &'static str = "commands";

    fn parse(_text: &str) -> Parsed<CommandList> {
        todo!()
    }

    fn text(&self) -> String {
        todo!()
    }
}

pub fn built_in() -> Vec<FixCommand> {
    todo!()
}

/// A file the person picked. Strict: version, not empty, instruction length.
pub fn import(_text: &str) -> Result<Vec<FixCommand>, CommandFileError> {
    todo!()
}

/// Gives a built-in command its first text back. The id stays, so its shortcut survives.
pub fn reset_one(_commands: &[FixCommand], _id: CommandId) -> Vec<FixCommand> {
    todo!()
}

/// Rows that match, each with its number in the whole list: 1 to 9, none from the tenth on.
pub fn matching<'a>(
    _commands: &'a [FixCommand],
    _search: &str,
) -> Vec<(Option<u8>, &'a FixCommand)> {
    todo!()
}
