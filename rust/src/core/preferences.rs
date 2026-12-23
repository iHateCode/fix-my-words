//! `settings.json`: every setting of the app in one file.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::core::catalogue::Choices;
use crate::core::commands::CommandId;
use crate::core::document::{Document, Parsed};

#[derive(Clone, PartialEq, Debug)]
pub struct Preferences {
    /// "main" and "backup".
    pub choices: Choices,
    /// "keepHistory". Off when the file cannot say.
    pub keep_history: bool,
    /// "mainShortcut". None: the person cleared it.
    pub main_shortcut: Option<String>,
    /// "commandShortcuts"
    pub command_shortcuts: BTreeMap<CommandId, String>,
    /// Names that this build does not know. They are written back as they were.
    pub unknown: serde_json::Map<String, Value>,
}

impl Default for Preferences {
    fn default() -> Preferences {
        todo!()
    }
}

impl Document for Preferences {
    const FILE: &'static str = "settings.json";
    const WHAT: &'static str = "settings";

    fn unread() -> Preferences {
        todo!()
    }

    fn parse(_text: &str) -> Parsed<Preferences> {
        todo!()
    }

    fn text(&self) -> String {
        todo!()
    }
}
