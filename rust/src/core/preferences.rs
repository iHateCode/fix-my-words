//! `settings.json`: every setting of the app in one file.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::core::catalogue::{self, Choices};
use crate::core::commands::CommandId;
use crate::core::document::{Document, Parsed, whole};
use crate::core::history;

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

/// The second sentence of the settings' message while history is off: `note()` gives it when
/// `keep_history` is false, and nothing when it is true.
pub const HISTORY_OFF_NOTE: &str = "History is off until you switch it on.";

/// Today's shortcut, in the text form of `global_hotkey::HotKey`.
const MAIN_SHORTCUT: &str = if cfg!(target_os = "macos") {
    "shift+meta+KeyW"
} else {
    "shift+control+F9"
};

impl Default for Preferences {
    fn default() -> Preferences {
        Preferences {
            choices: Choices::default(),
            keep_history: true,
            main_shortcut: Some(MAIN_SHORTCUT.into()),
            command_shortcuts: BTreeMap::new(),
            unknown: serde_json::Map::new(),
        }
    }
}

impl Document for Preferences {
    const FILE: &'static str = "settings.json";
    const WHAT: &'static str = "settings";

    /// The person may have switched history off, so it is off.
    fn unread() -> Preferences {
        Preferences {
            keep_history: false,
            ..Preferences::default()
        }
    }

    /// Where no history is kept, the switch is hidden, so nothing is said about it.
    fn note(&self) -> Option<&'static str> {
        (!self.keep_history && history::AVAILABLE).then_some(HISTORY_OFF_NOTE)
    }

    fn parse(text: &str) -> Parsed<Preferences> {
        let Ok(Value::Object(mut file)) = serde_json::from_str(text) else {
            return Parsed::Damaged(Preferences::unread());
        };
        let mut all = Preferences::default();
        let mut damaged = false;
        // The first Settings build wrote neither a version nor the history switch; later ones write both.
        let needs_switch = file.contains_key("version");
        let newer = match file.remove("version").map(|version| whole(&version)) {
            None => false,
            Some(Some(version)) if version >= 1.0 => version > 1.0,
            Some(_) => {
                damaged = true;
                false
            }
        };

        all.choices = catalogue::read_choices(Some(text));
        // `read_choices` hides a part that it could not use, so compare with what it made of it.
        let used: Value =
            serde_json::from_str(&catalogue::write_choices(&all.choices)).unwrap_or_default();
        for part in ["main", "backup"] {
            if let Some(saved) = file.remove(part) {
                damaged |=
                    ["id", "effort"].map(|name| saved[name] != used[part][name]) != [false; 2];
            }
        }

        match file.remove("mainShortcut") {
            None => {}
            Some(Value::Null) => all.main_shortcut = None,
            Some(Value::String(shortcut)) => all.main_shortcut = Some(shortcut),
            Some(_) => damaged = true,
        }
        match file.remove("commandShortcuts") {
            None => {}
            Some(Value::Object(shortcuts)) => {
                for (id, shortcut) in shortcuts {
                    match (CommandId::parse(&id), shortcut) {
                        (Some(id), Value::String(shortcut)) => {
                            // The same id twice, in capitals and not: one of the two is lost.
                            damaged |= all.command_shortcuts.insert(id, shortcut).is_some();
                        }
                        _ => damaged = true,
                    }
                }
            }
            Some(_) => damaged = true,
        }

        // Last: a file that is damaged or newer and does not say "on" means off.
        all.keep_history = match file.remove("keepHistory") {
            None => {
                damaged |= needs_switch;
                !damaged
            }
            Some(Value::Bool(keep)) => keep,
            Some(_) => {
                damaged = true;
                false
            }
        };
        all.unknown = file;
        match (newer, damaged) {
            (true, _) => Parsed::Newer(all),
            (_, true) => Parsed::Damaged(all),
            _ => Parsed::Good(all),
        }
    }

    fn text(&self) -> String {
        let mut file = self.unknown.clone();
        let choices = serde_json::from_str(&catalogue::write_choices(&self.choices));
        if let Ok(Value::Object(mut choices)) = choices {
            file.append(&mut choices);
        }
        let shortcuts = self.command_shortcuts.iter();
        let shortcuts = shortcuts.map(|(id, shortcut)| (id.to_string(), json!(shortcut)));
        file.insert("version".into(), json!(1));
        file.insert("keepHistory".into(), json!(self.keep_history));
        file.insert("mainShortcut".into(), json!(self.main_shortcut));
        file.insert("commandShortcuts".into(), shortcuts.collect());
        Value::Object(file).to_string()
    }
}
