//! The commands: the built-in ones, the person's own, and the file that holds them. The rules are those
//! of `CommandStore.swift`.

use std::collections::HashSet;
use std::fmt;

use serde_json::{Value, json};
use unicode_segmentation::UnicodeSegmentation;

use crate::core::document::{Document, Parsed, whole};

const BUILT_IN: &str = include_str!("../../../shared/commands.json");

/// Written in capitals, as Swift does.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CommandId(pub uuid::Uuid);

impl CommandId {
    /// Only the form with hyphens, in capitals or not. The library also reads others.
    pub(crate) fn parse(text: &str) -> Option<CommandId> {
        let id = uuid::Uuid::try_parse(text).ok()?;
        (text.len() == uuid::fmt::Hyphenated::LENGTH).then_some(CommandId(id))
    }
}

impl fmt::Display for CommandId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:X}", self.0.hyphenated())
    }
}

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
        CommandList(built_in())
    }
}

/// The commands in a file. None: one of them, or the list, does not have the right shape. A repeated id,
/// as a copied block in a file has, is replaced by a new one, so that each row runs its own command; the
/// first keeps the id, and so its shortcut.
fn read_commands(file: &Value) -> Option<Vec<FixCommand>> {
    let mut commands: Vec<FixCommand> = file
        .get("commands")?
        .as_array()?
        .iter()
        .map(read_command)
        .collect::<Option<_>>()?;
    let mut ids = HashSet::new();
    for command in &mut commands {
        if !ids.insert(command.id) {
            command.id = CommandId(uuid::Uuid::new_v4());
        }
    }
    Some(commands)
}

/// A name for one line of the screen: each line break is a space. The file keeps the name as it is.
pub fn shown_name(name: &str) -> String {
    name.replace("\r\n", " ").replace(
        [
            '\n', '\r', '\u{B}', '\u{C}', '\u{85}', '\u{2028}', '\u{2029}',
        ],
        " ",
    )
}

fn read_command(command: &Value) -> Option<FixCommand> {
    let text = |name| command.get(name)?.as_str().map(String::from);
    Some(FixCommand {
        id: CommandId::parse(command.get("id")?.as_str()?)?,
        name: text("name")?,
        instruction: text("instruction")?,
        apply_instantly: command.get("applyInstantly")?.as_bool()?,
        built_in_id: match command.get("builtInID") {
            None | Some(Value::Null) => None,
            Some(id) => Some(id.as_str()?.to_string()),
        },
    })
}

fn write_command(command: &FixCommand) -> Value {
    let mut written = json!({
        "id": command.id.to_string(),
        "name": command.name,
        "instruction": command.instruction,
        "applyInstantly": command.apply_instantly,
    });
    if let Some(id) = &command.built_in_id {
        written["builtInID"] = json!(id);
    }
    written
}

impl Document for CommandList {
    const FILE: &'static str = "commands.json";
    const WHAT: &'static str = "commands";

    fn parse(text: &str) -> Parsed<CommandList> {
        let file: Value = serde_json::from_str(text).unwrap_or_default();
        let commands = read_commands(&file).map(CommandList);
        match (file.get("version").and_then(whole), commands) {
            (Some(version), commands) if version > 1.0 => {
                Parsed::Newer(commands.unwrap_or_default())
            }
            // 0 or lower counts as 1.
            (Some(_), Some(commands)) => Parsed::Good(commands),
            _ => Parsed::Damaged(CommandList::unread()),
        }
    }

    /// Also what an export holds, so it is laid out for reading.
    fn text(&self) -> String {
        let commands: Vec<Value> = self.0.iter().map(write_command).collect();
        format!("{:#}", json!({ "version": 1, "commands": commands }))
    }
}

/// Their ids are fixed, so a shortcut for one fits before the list is first saved.
pub fn built_in() -> Vec<FixCommand> {
    let file = serde_json::from_str(BUILT_IN).expect("commands.json is not valid JSON");
    read_commands(&file).expect("commands.json is not a valid command file")
}

/// A file the person picked. Strict: version, not empty, instruction length.
pub fn import(text: &str) -> Result<Vec<FixCommand>, CommandFileError> {
    let file: Value = serde_json::from_str(text).map_err(|_| CommandFileError::Unreadable)?;
    let version = file.get("version").and_then(Value::as_i64);
    let (Some(version), Some(commands)) = (version, read_commands(&file)) else {
        return Err(CommandFileError::Unreadable);
    };
    if version != 1 {
        return Err(CommandFileError::UnsupportedVersion(version));
    }
    if commands.is_empty() {
        return Err(CommandFileError::Empty);
    }
    let too_long =
        |command: &&FixCommand| command.instruction.graphemes(true).count() > INSTRUCTION_LIMIT;
    match commands.iter().find(too_long) {
        Some(command) => Err(CommandFileError::InvalidCommand(command.name.clone())),
        None => Ok(commands),
    }
}

/// Gives a built-in command its first text back. The id stays, so its shortcut survives.
pub fn reset_one(commands: &[FixCommand], id: CommandId) -> Vec<FixCommand> {
    let built_in = built_in();
    let reset = |command: &FixCommand| {
        let fresh = built_in
            .iter()
            .find(|fresh| command.id == id && fresh.built_in_id == command.built_in_id);
        FixCommand {
            id: command.id,
            ..fresh.unwrap_or(command).clone()
        }
    };
    commands.iter().map(reset).collect()
}

/// Rows that match, each with its number in the whole list: 1 to 9, none from the tenth on.
pub fn matching<'a>(commands: &'a [FixCommand], search: &str) -> Vec<(Option<u8>, &'a FixCommand)> {
    let search = search.to_lowercase();
    let numbers = (1..=9).map(Some).chain(std::iter::repeat(None));
    numbers
        .zip(commands)
        .filter(|(_, command)| command.name.to_lowercase().contains(&search))
        .collect()
}
