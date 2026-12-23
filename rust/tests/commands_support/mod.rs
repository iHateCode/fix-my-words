//! What the piece 3 tests share. Every test has its own new temporary folder.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use fix_my_words_poc::commands_tab::FileDialogs;
use fix_my_words_poc::core::commands::{CommandId, CommandList, FixCommand};
use fix_my_words_poc::core::preferences::Preferences;
use fix_my_words_poc::store::{Kept, Store};
use serde_json::Value;

use crate::saved_support::{folder, move_away};

pub const FILE: &str = "commands.json";
pub const SETTINGS: &str = "settings.json";
const BUILT_INS: &str = include_str!("../../../shared/commands.json");

pub const NOT_SAVED: &str = "Couldn't save your commands.";
pub const NOT_WRITTEN: &str = "Couldn't write the file.";
pub const NOT_OURS: &str = "This isn't a Fix My Words commands file, so nothing was imported.";

/// The five built-ins, read from the shared file and not through the code under test.
pub fn built_ins() -> Vec<FixCommand> {
    commands_in(BUILT_INS)
}

/// The commands of a command file's text.
pub fn commands_in(text: &str) -> Vec<FixCommand> {
    let file: Value = serde_json::from_str(text).expect("not JSON");
    assert_eq!(file["version"], 1);
    file["commands"]
        .as_array()
        .expect("no commands")
        .iter()
        .map(|c| {
            let text = |name: &str| c[name].as_str().unwrap().to_string();
            FixCommand {
                id: CommandId(uuid::Uuid::parse_str(&text("id")).unwrap()),
                name: text("name"),
                instruction: text("instruction"),
                apply_instantly: c["applyInstantly"].as_bool().unwrap(),
                built_in_id: c.get("builtInID").map(|v| v.as_str().unwrap().into()),
            }
        })
        .collect()
}

pub fn own(number: u128, name: &str) -> FixCommand {
    FixCommand {
        id: CommandId(uuid::Uuid::from_u128(number)),
        name: name.into(),
        instruction: format!("Instruction {number}."),
        apply_instantly: false,
        built_in_id: None,
    }
}

pub fn file_of(commands: &[FixCommand]) -> String {
    let commands: Vec<Value> = commands
        .iter()
        .map(|c| {
            let mut v = serde_json::json!({
                "id": c.id.to_string(),
                "name": c.name,
                "instruction": c.instruction,
                "applyInstantly": c.apply_instantly,
            });
            if let Some(built_in) = &c.built_in_id {
                v["builtInID"] = built_in.as_str().into();
            }
            v
        })
        .collect();
    serde_json::json!({ "version": 1, "commands": commands }).to_string()
}

/// The app's saved files in one folder.
pub struct Saved {
    pub folder: PathBuf,
    pub commands: Arc<Kept<CommandList>>,
    pub preferences: Arc<Kept<Preferences>>,
}

impl Saved {
    pub fn open_in(folder: PathBuf) -> Saved {
        let store = Arc::new(Store::open(Some(folder.clone())).unwrap());
        Saved {
            folder,
            commands: Arc::new(Kept::open(store.clone())),
            preferences: Arc::new(Kept::open(store)),
        }
    }

    /// A new folder whose commands file holds `commands`.
    pub fn with(commands: &[FixCommand]) -> Saved {
        let folder = folder();
        fs::write(folder.join(FILE), file_of(commands)).unwrap();
        Saved::open_in(folder)
    }

    /// Three commands of the person's own.
    pub fn three() -> Saved {
        Saved::with(&[own(1, "One"), own(2, "Two"), own(3, "Three")])
    }

    pub fn list(&self) -> Vec<FixCommand> {
        self.commands.get().0
    }

    pub fn names(&self) -> Vec<String> {
        self.list().into_iter().map(|c| c.name).collect()
    }

    pub fn disk(&self) -> Vec<FixCommand> {
        commands_in(&fs::read_to_string(self.folder.join(FILE)).unwrap())
    }

    pub fn disk_names(&self) -> Vec<String> {
        self.disk().into_iter().map(|c| c.name).collect()
    }

    pub fn disk_bytes(&self) -> Vec<u8> {
        fs::read(self.folder.join(FILE)).unwrap()
    }

    /// Gives each command in the list a shortcut, saved.
    pub fn shortcuts_for_all(&self) {
        let ids: Vec<CommandId> = self.list().iter().map(|c| c.id).collect();
        self.preferences
            .update(|p| {
                for (number, id) in ids.into_iter().enumerate() {
                    p.command_shortcuts
                        .insert(id, format!("super+Digit{number}"));
                }
            })
            .unwrap();
    }

    /// The ids that have a shortcut, in memory; the settings file must say the same.
    pub fn shortcuts(&self) -> Vec<CommandId> {
        let live: Vec<CommandId> = self
            .preferences
            .get()
            .command_shortcuts
            .into_keys()
            .collect();
        let file: Value =
            serde_json::from_slice(&fs::read(self.folder.join(SETTINGS)).unwrap()).unwrap();
        let mut disk: Vec<CommandId> = file["commandShortcuts"]
            .as_object()
            .unwrap()
            .keys()
            .map(|id| CommandId(uuid::Uuid::parse_str(id).unwrap()))
            .collect();
        disk.sort();
        assert!(live == disk, "shortcuts in memory and on disk differ");
        live
    }

    /// Every later write of the commands file fails: a folder stands where the new file would go.
    pub fn block_commands(&self) {
        fs::create_dir(self.folder.join("commands.new")).unwrap();
    }

    pub fn unblock_commands(&self) {
        move_away(&self.folder.join("commands.new"));
    }
}

pub fn ids(numbers: &[u128]) -> Vec<CommandId> {
    numbers
        .iter()
        .map(|n| CommandId(uuid::Uuid::from_u128(*n)))
        .collect()
}

/// A file of the person's, in a new folder.
pub fn picked(contents: &[u8]) -> PathBuf {
    let path = folder().join("picked.json");
    fs::write(&path, contents).unwrap();
    path
}

/// The commands file was saved before the shortcuts were taken out of the settings.
pub fn commands_written_first(folder: &Path) -> bool {
    let time = |name| fs::metadata(folder.join(name)).unwrap().modified().unwrap();
    time(FILE) < time(SETTINGS)
}

type Then = Box<dyn FnOnce(Option<PathBuf>)>;

/// File dialogs that wait for the test to answer them.
#[derive(Clone, Default)]
pub struct Dialogs {
    /// What was asked for: ("open" or "save", message or name).
    pub asked: Rc<RefCell<Vec<(&'static str, String)>>>,
    waiting: Rc<RefCell<Option<Then>>>,
}

impl Dialogs {
    pub fn answer(&self, path: Option<PathBuf>) {
        let then = self.waiting.borrow_mut().take().expect("no dialog is open");
        then(path);
    }

    fn ask(&self, kind: &'static str, text: &str, then: Then) {
        assert!(self.waiting.borrow().is_none(), "a second dialog");
        self.asked.borrow_mut().push((kind, text.into()));
        *self.waiting.borrow_mut() = Some(then);
    }
}

impl FileDialogs for Dialogs {
    fn pick_json_to_open(&self, message: &str, then: Then) {
        self.ask("open", message, then);
    }
    fn pick_json_to_save(&self, name: &str, then: Then) {
        self.ask("save", name, then);
    }
}
