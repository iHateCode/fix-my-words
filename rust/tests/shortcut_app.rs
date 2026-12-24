//! Piece 5: the running app's shortcuts over real saved files and a stand-in for the system. Test 18 of
//! the parity plan is here: recording and every way it ends, a clash, Pause, and a closed window.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use fix_my_words_poc::commands_window::CommandsScreen;
use fix_my_words_poc::core::commands::{CommandId, FixCommand};
use fix_my_words_poc::core::shortcut::{KeyPress, Slot};
use fix_my_words_poc::shortcuts::{Shortcuts, TAKEN};
use fix_my_words_poc::ui::SettingsWindow;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use serde_json::{Value, json};
use slint::ComponentHandle;

#[allow(dead_code)]
mod commands_support;
#[allow(dead_code)]
mod saved_support;
#[allow(dead_code)]
mod shortcut_support;
use commands_support::*;
use saved_support::{folder, move_away};
use shortcut_support::*;

const OPENS_LIST: &str = "This shortcut already opens the command list.";
const OWN_KEYS: &str = "Fix My Words needs that shortcut itself.";
const ADD_MODIFIER: &str = "Add ⌘, ⌃ or ⌥ to that key.";
const SETTINGS_NOT_SAVED: &str = "Couldn't save your settings.";

fn id(number: u128) -> CommandId {
    CommandId(uuid::Uuid::from_u128(number))
}

const ONE: Slot = Slot::Command(CommandId(uuid::Uuid::from_u128(1)));
const TWO: Slot = Slot::Command(CommandId(uuid::Uuid::from_u128(2)));
const THREE: Slot = Slot::Command(CommandId(uuid::Uuid::from_u128(3)));

fn first() -> HotKey {
    spare(Code::Digit1)
}
fn second() -> HotKey {
    spare(Code::Digit2)
}
fn new_one() -> HotKey {
    spare(Code::KeyN)
}

/// What the rig registers at start.
fn usual() -> Vec<(Slot, HotKey)> {
    vec![(Slot::Main, standard()), (ONE, first()), (TWO, second())]
}

/// `usual` with one slot's shortcut changed, or gone.
fn with(slot: Slot, key: Option<HotKey>) -> Vec<(Slot, HotKey)> {
    let mut all = usual();
    all.retain(|(other, _)| *other != slot);
    all.extend(key.map(|key| (slot, key)));
    all
}

struct Rig {
    saved: Saved,
    system: System,
    shortcuts: Shortcuts<System>,
}

fn start(saved: Saved, system: System) -> Rig {
    let shortcuts = Shortcuts::new(
        system.clone(),
        Arc::clone(&saved.preferences),
        Arc::clone(&saved.commands),
    );
    Rig {
        saved,
        system,
        shortcuts,
    }
}

/// A folder with these commands and this settings file, as a person could have written it.
fn edited(commands: &[FixCommand], main: Option<Value>, keys: &[(u128, &str)]) -> Saved {
    let folder = folder();
    fs::write(folder.join(FILE), file_of(commands)).unwrap();
    let keys: serde_json::Map<String, Value> = keys
        .iter()
        .map(|(number, text)| (id(*number).to_string(), json!(text)))
        .collect();
    let mut settings = json!({ "version": 1, "keepHistory": true, "commandShortcuts": keys });
    if let Some(main) = main {
        settings["mainShortcut"] = main;
    }
    fs::write(folder.join(SETTINGS), settings.to_string()).unwrap();
    Saved::open_in(folder)
}

fn three() -> Vec<FixCommand> {
    vec![own(1, "One"), own(2, "Two"), own(3, "Three")]
}

/// The default main shortcut, one each for "One" and "Two", none for "Three".
fn saved() -> Saved {
    let keys = [(1, &*first().to_string()), (2, &*second().to_string())];
    edited(&three(), Some(json!(standard().to_string())), &keys)
}

fn rig() -> Rig {
    start(saved(), System::default())
}

/// Closes the app and starts it again on the same folder.
fn restart(rig: Rig) -> Rig {
    let folder: PathBuf = rig.saved.folder.clone();
    drop(rig);
    start(Saved::open_in(folder), System::default())
}

impl Rig {
    fn on(&self, expected: &[(Slot, HotKey)]) {
        assert_eq!(
            self.system.held(),
            sorted_ids(expected.iter().map(|(_, key)| *key)),
            "registered"
        );
        for (slot, key) in expected {
            assert_eq!(self.shortcuts.pressed(key.id()), Some(*slot));
        }
    }

    /// Nothing is registered, and a late press of the system does nothing.
    fn off(&self) {
        assert_eq!(self.system.held(), [] as [u32; 0], "registered");
        for key in [standard(), first(), second(), new_one()] {
            assert_eq!(self.shortcuts.pressed(key.id()), None);
        }
        assert_eq!(self.shortcuts.opens_list(), None);
    }

    fn press(&mut self, key: HotKey) {
        self.shortcuts.key(KeyPress {
            code: key.key,
            held: key.mods,
        });
    }

    fn bare(&mut self, code: Code) {
        self.press(key(Modifiers::empty(), code));
    }

    fn record_and_press(&mut self, slot: Slot, key: HotKey) {
        self.shortcuts.record(slot);
        self.press(key);
    }

    fn settings_file(&self) -> Value {
        let bytes = fs::read(self.saved.folder.join(SETTINGS)).unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    /// The text in the settings file.
    fn on_disk(&self, slot: Slot) -> Option<String> {
        let file = self.settings_file();
        let value = match slot {
            Slot::Main => &file["mainShortcut"],
            Slot::Command(id) => &file["commandShortcuts"][id.to_string()],
        };
        value.as_str().map(Into::into)
    }

    fn untouched(&self) {
        assert_eq!(self.on_disk(Slot::Main), Some(standard().to_string()));
        assert_eq!(self.on_disk(ONE), Some(first().to_string()));
        assert_eq!(self.on_disk(TWO), Some(second().to_string()));
        assert_eq!(self.on_disk(THREE), None);
    }

    fn block_settings(&self) {
        fs::create_dir(self.saved.folder.join("settings.new")).unwrap();
    }
}

#[test]
fn the_start_registers_what_is_saved() {
    let rig = rig();
    rig.on(&usual());
    assert!(!rig.shortcuts.paused());
    assert_eq!(rig.shortcuts.recording(), None);
    assert_eq!(rig.shortcuts.opens_list().as_deref(), Some(STANDARD_SHOWN));
    assert_eq!(
        rig.shortcuts.shown(Slot::Main).as_deref(),
        Some(STANDARD_SHOWN)
    );
    assert_eq!(rig.shortcuts.shown(THREE), None);
    for slot in [Slot::Main, ONE, TWO, THREE] {
        assert_eq!(rig.shortcuts.problem(slot), None);
    }
}

#[test]
fn a_new_install_has_the_default_and_keeps_it_when_the_file_names_none() {
    let fresh = start(Saved::open_in(folder()), System::default());
    fresh.on(&[(Slot::Main, standard())]);
    let unnamed = start(edited(&three(), None, &[]), System::default());
    unnamed.on(&[(Slot::Main, standard())]);
}

#[test]
fn a_shortcut_that_another_program_holds_at_start_leaves_the_others_on() {
    let system = System::default();
    system.another_program_takes(standard());
    let rig = start(saved(), system);
    rig.on(&with(Slot::Main, None));
    assert_eq!(rig.shortcuts.problem(Slot::Main).as_deref(), Some(TAKEN));
    assert_eq!(rig.shortcuts.problem(ONE), None);
    assert_eq!(
        rig.shortcuts.shown(Slot::Main).as_deref(),
        Some(STANDARD_SHOWN)
    );
    assert_eq!(rig.shortcuts.opens_list(), None);
    rig.untouched();
}

#[test]
fn everything_is_off_while_a_box_records() {
    for slot in [Slot::Main, ONE, THREE] {
        let mut rig = rig();
        rig.shortcuts.record(slot);
        assert_eq!(rig.shortcuts.recording(), Some(slot));
        rig.off();
        rig.bare(Code::ShiftLeft);
        rig.press(key(Modifiers::META, Code::MetaLeft));
        assert_eq!(rig.shortcuts.recording(), Some(slot));
        rig.off();
        rig.shortcuts.refresh();
        rig.off();
    }
}

/// Every way a recording can end without a new shortcut, with the sentence that it leaves.
type End = (&'static str, fn(&mut Rig), Option<&'static str>);

const UNCHANGED: [End; 9] = [
    ("Esc", |rig| rig.bare(Code::Escape), None),
    (
        "the window left",
        |rig| rig.shortcuts.stop_recording(),
        None,
    ),
    (
        "a bare letter",
        |rig| rig.bare(Code::KeyA),
        Some(ADD_MODIFIER),
    ),
    (
        "copy",
        |rig| rig.press(key(COMMAND, Code::KeyC)),
        Some(OWN_KEYS),
    ),
    (
        "paste",
        |rig| rig.press(key(COMMAND, Code::KeyV)),
        Some(OWN_KEYS),
    ),
    (
        "the main shortcut",
        |rig| rig.press(standard()),
        Some(OPENS_LIST),
    ),
    (
        "another command's",
        |rig| rig.press(second()),
        Some("This shortcut is already used by “Two”."),
    ),
    (
        "one that another program holds",
        |rig| {
            rig.system.another_program_takes(new_one());
            rig.press(new_one());
        },
        Some(TAKEN),
    ),
    // The box's own shortcut again.
    ("the same one", |rig| rig.press(first()), None),
];

#[test]
fn every_end_without_a_change_brings_the_same_shortcuts_back() {
    for (name, end, problem) in UNCHANGED {
        let mut rig = rig();
        rig.shortcuts.record(ONE);
        end(&mut rig);
        assert_eq!(rig.shortcuts.recording(), None, "{name}");
        rig.on(&usual());
        rig.untouched();
        assert_eq!(rig.shortcuts.problem(ONE).as_deref(), problem, "{name}");
        assert_eq!(rig.shortcuts.problem(TWO), None, "{name}");
        assert_eq!(rig.shortcuts.problem(Slot::Main), None, "{name}");
    }
}

#[test]
fn every_end_while_paused_leaves_everything_off() {
    for (name, end, _) in UNCHANGED {
        // Another program is asked only when the pause ends.
        if name.starts_with("one that another") {
            continue;
        }
        for pause_first in [true, false] {
            let mut rig = rig();
            if pause_first {
                rig.shortcuts.set_paused(true);
                rig.shortcuts.record(ONE);
            } else {
                rig.shortcuts.record(ONE);
                rig.shortcuts.set_paused(true);
            }
            rig.off();
            end(&mut rig);
            assert_eq!(rig.shortcuts.recording(), None, "{name}");
            assert!(rig.shortcuts.paused(), "{name}");
            rig.off();
            rig.shortcuts.set_paused(false);
            rig.on(&usual());
        }
    }
}

#[test]
fn a_new_shortcut_replaces_the_old_one_and_is_saved() {
    for (slot, old) in [(Slot::Main, standard()), (ONE, first())] {
        let mut rig = rig();
        rig.record_and_press(slot, new_one());
        assert_eq!(rig.shortcuts.recording(), None);
        rig.on(&with(slot, Some(new_one())));
        assert_eq!(rig.shortcuts.pressed(old.id()), None);
        assert_eq!(rig.on_disk(slot), Some(new_one().to_string()));
        assert_eq!(rig.shortcuts.problem(slot), None);
        let rig = restart(rig);
        rig.on(&with(slot, Some(new_one())));
    }
    let mut rig = rig();
    rig.record_and_press(THREE, new_one());
    rig.on(&with(THREE, Some(new_one())));
}

#[test]
fn delete_backspace_and_the_cross_take_the_shortcut_away() {
    let ways: [fn(&mut Rig, Slot); 3] = [
        |rig, slot| {
            rig.shortcuts.record(slot);
            rig.bare(Code::Delete);
        },
        |rig, slot| {
            rig.shortcuts.record(slot);
            rig.bare(Code::Backspace);
        },
        |rig, slot| rig.shortcuts.clear(slot),
    ];
    for way in ways {
        let mut rig = rig();
        way(&mut rig, Slot::Main);
        way(&mut rig, ONE);
        assert_eq!(rig.shortcuts.recording(), None);
        rig.on(&[(TWO, second())]);
        assert_eq!(rig.settings_file()["mainShortcut"], Value::Null);
        assert!(
            rig.settings_file().get("mainShortcut").is_some(),
            "saved as null"
        );
        let commands = rig.settings_file()["commandShortcuts"].clone();
        assert!(commands.get(id(1).to_string()).is_none(), "no entry");
        assert_eq!(rig.shortcuts.shown(Slot::Main), None);
        assert_eq!(rig.shortcuts.shown(ONE), None);
        assert_eq!(rig.shortcuts.opens_list(), None);
        let rig = restart(rig);
        rig.on(&[(TWO, second())]);
    }
}

#[test]
fn the_cross_ends_any_recording() {
    for cleared in [ONE, TWO] {
        let mut rig = rig();
        rig.shortcuts.record(ONE);
        rig.shortcuts.clear(cleared);
        assert_eq!(rig.shortcuts.recording(), None);
        rig.on(&with(cleared, None));
        // Still paused stays off.
        rig.shortcuts.set_paused(true);
        rig.shortcuts.record(Slot::Main);
        rig.shortcuts.clear(cleared);
        rig.off();
    }
}

#[test]
fn a_second_box_takes_over_the_recording() {
    let mut rig = rig();
    rig.shortcuts.record(ONE);
    rig.shortcuts.record(TWO);
    assert_eq!(rig.shortcuts.recording(), Some(TWO));
    rig.off();
    rig.press(new_one());
    rig.on(&with(TWO, Some(new_one())));
    assert_eq!(rig.on_disk(ONE), Some(first().to_string()));
}

#[test]
fn a_key_or_a_left_window_with_nothing_recording_changes_nothing() {
    let mut rig = rig();
    let calls = rig.system.calls();
    rig.press(new_one());
    rig.bare(Code::Delete);
    rig.shortcuts.stop_recording();
    assert_eq!(rig.system.calls(), calls);
    rig.on(&usual());
    rig.untouched();
    rig.shortcuts.set_paused(true);
    rig.shortcuts.stop_recording();
    rig.off();
}

#[test]
fn a_refused_new_shortcut_leaves_the_old_one_working() {
    for (slot, old) in [(Slot::Main, standard()), (ONE, first())] {
        let mut rig = rig();
        rig.system.another_program_takes(new_one());
        let before = fs::read(rig.saved.folder.join(SETTINGS)).unwrap();
        let shown = rig.shortcuts.shown(slot);
        rig.record_and_press(slot, new_one());
        rig.on(&usual());
        assert_eq!(fs::read(rig.saved.folder.join(SETTINGS)).unwrap(), before);
        assert_eq!(rig.shortcuts.problem(slot).as_deref(), Some(TAKEN));
        assert_eq!(rig.shortcuts.shown(slot), shown, "the old one");
        assert_eq!(rig.shortcuts.pressed(old.id()), Some(slot));
        // A later comparison does not bring the refused one in.
        rig.system.another_program_quits();
        rig.shortcuts.refresh();
        rig.on(&usual());
        // A click on the box takes the sentence away.
        rig.shortcuts.record(slot);
        assert_eq!(rig.shortcuts.problem(slot), None);
        rig.bare(Code::Escape);
        assert_eq!(rig.shortcuts.problem(slot), None);
        rig.on(&usual());
    }
}

#[test]
fn a_refused_shortcut_for_an_empty_box_saves_nothing() {
    let mut rig = rig();
    rig.system.another_program_takes(new_one());
    rig.record_and_press(THREE, new_one());
    rig.on(&usual());
    rig.untouched();
    assert_eq!(rig.shortcuts.shown(THREE), None);
    assert_eq!(rig.shortcuts.problem(THREE).as_deref(), Some(TAKEN));
    rig.shortcuts.clear(THREE);
    assert_eq!(
        rig.shortcuts.problem(THREE),
        None,
        "no shortcut, no complaint"
    );
}

#[test]
fn a_clash_names_the_owner_until_the_next_click() {
    let mut rig = rig();
    rig.record_and_press(Slot::Main, first());
    assert_eq!(
        rig.shortcuts.problem(Slot::Main).as_deref(),
        Some("This shortcut is already used by “One”.")
    );
    rig.on(&usual());
    rig.shortcuts.record(Slot::Main);
    assert_eq!(rig.shortcuts.problem(Slot::Main), None);
    rig.press(new_one());
    rig.on(&with(Slot::Main, Some(new_one())));
    // The old main shortcut is free now.
    rig.record_and_press(THREE, standard());
    assert_eq!(rig.shortcuts.problem(THREE), None);
    assert_eq!(rig.on_disk(THREE), Some(standard().to_string()));
}

#[test]
fn pause_gives_everything_back_until_it_ends() {
    let mut rig = rig();
    rig.shortcuts.set_paused(true);
    assert!(rig.shortcuts.paused());
    rig.off();
    assert_eq!(
        rig.shortcuts.shown(Slot::Main).as_deref(),
        Some(STANDARD_SHOWN)
    );
    rig.shortcuts.set_paused(true);
    rig.shortcuts.refresh();
    rig.off();
    rig.shortcuts.set_paused(false);
    assert!(!rig.shortcuts.paused());
    rig.on(&usual());
}

#[test]
fn the_end_of_a_pause_during_a_recording_waits_for_the_recording() {
    let mut rig = rig();
    rig.shortcuts.set_paused(true);
    rig.shortcuts.record(ONE);
    rig.shortcuts.set_paused(false);
    assert_eq!(rig.shortcuts.recording(), Some(ONE));
    rig.off();
    rig.bare(Code::Escape);
    rig.on(&usual());
}

#[test]
fn pause_is_not_remembered() {
    let mut rig = rig();
    rig.shortcuts.set_paused(true);
    let rig = restart(rig);
    assert!(!rig.shortcuts.paused());
    rig.on(&usual());
}

#[test]
fn a_shortcut_recorded_during_a_pause_is_saved_and_asked_for_afterwards() {
    for refused in [false, true] {
        let mut rig = rig();
        rig.shortcuts.set_paused(true);
        if refused {
            rig.system.another_program_takes(new_one());
        }
        rig.record_and_press(ONE, new_one());
        rig.off();
        assert_eq!(rig.on_disk(ONE), Some(new_one().to_string()));
        rig.shortcuts.set_paused(false);
        if refused {
            rig.on(&with(ONE, None));
            assert_eq!(rig.shortcuts.problem(ONE).as_deref(), Some(TAKEN));
        } else {
            rig.on(&with(ONE, Some(new_one())));
            assert_eq!(rig.shortcuts.problem(ONE), None);
        }
    }
}

#[test]
fn the_rules_hold_during_a_pause_too() {
    let mut rig = rig();
    rig.shortcuts.set_paused(true);
    rig.record_and_press(ONE, second());
    assert!(rig.shortcuts.problem(ONE).is_some());
    rig.untouched();
    rig.off();
}

#[test]
fn a_commands_file_that_cannot_be_written_changes_nothing() {
    for clears in [false, true] {
        let mut rig = rig();
        rig.saved.block_commands();
        if clears {
            rig.shortcuts.clear(ONE);
        } else {
            rig.record_and_press(ONE, new_one());
        }
        assert_eq!(rig.shortcuts.recording(), None);
        rig.on(&usual());
        rig.untouched();
        assert_eq!(rig.shortcuts.problem(ONE).as_deref(), Some(NOT_SAVED));
        rig.saved.unblock_commands();
        rig.record_and_press(ONE, new_one());
        assert_eq!(rig.shortcuts.problem(ONE), None);
        rig.on(&with(ONE, Some(new_one())));
    }
}

#[test]
fn a_settings_file_that_cannot_be_written_still_counts_for_this_run() {
    for (slot, old) in [(Slot::Main, standard()), (ONE, first())] {
        let mut rig = rig();
        rig.block_settings();
        rig.record_and_press(slot, new_one());
        rig.on(&with(slot, Some(new_one())));
        assert_eq!(rig.shortcuts.pressed(old.id()), None);
        assert_eq!(
            rig.shortcuts.problem(slot).as_deref(),
            Some(SETTINGS_NOT_SAVED)
        );
        rig.untouched();
        move_away(&rig.saved.folder.join("settings.new"));
        rig.record_and_press(slot, new_one());
        assert_eq!(rig.shortcuts.problem(slot), None);
        assert_eq!(rig.on_disk(slot), Some(new_one().to_string()));
    }
}

#[test]
fn a_commands_shortcut_is_saved_only_with_the_commands_on_disk() {
    let rig_folder = folder();
    let mut rig = start(Saved::open_in(rig_folder.clone()), System::default());
    assert!(!rig_folder.join(FILE).exists());
    let command = rig.saved.list()[0].id;
    rig.record_and_press(Slot::Command(command), new_one());
    assert_eq!(rig.saved.disk()[0].id, command);
}

#[test]
fn a_repeated_ids_new_one_keeps_its_shortcut_after_a_restart() {
    let commands = [own(1, "One"), own(1, "Copy")];
    let keys = [(1, &*first().to_string())];
    let mut rig = start(
        edited(&commands, Some(json!(standard().to_string())), &keys),
        System::default(),
    );
    let new_id = rig.saved.list()[1].id;
    assert_ne!(new_id, id(1));
    let copy = Slot::Command(new_id);
    rig.record_and_press(copy, new_one());
    let expected = [(Slot::Main, standard()), (ONE, first()), (copy, new_one())];
    rig.on(&expected);
    let rig = restart(rig);
    assert!(rig.saved.list()[1].id == new_id);
    rig.on(&expected);
}

#[test]
fn nonsense_in_the_settings_is_left_out_and_left_alone() {
    for main in [json!("banana"), json!(""), json!("shift+meta")] {
        let keys = [(1, "nonsense"), (2, &*second().to_string()), (9, "x+y")];
        let saved = edited(&three(), Some(main.clone()), &keys);
        let before = fs::read(saved.folder.join(SETTINGS)).unwrap();
        let rig = start(saved, System::default());
        rig.on(&[(TWO, second())]);
        for slot in [Slot::Main, ONE] {
            assert_eq!(rig.shortcuts.shown(slot), None, "{main}");
            assert_eq!(rig.shortcuts.problem(slot), None, "{main}");
        }
        assert_eq!(rig.shortcuts.opens_list(), None);
        assert_eq!(fs::read(rig.saved.folder.join(SETTINGS)).unwrap(), before);
    }
}

#[test]
fn copy_from_a_hand_edited_file_is_never_registered() {
    let copy = key(COMMAND, Code::KeyC);
    let text = copy.to_string();
    let saved = edited(&three(), Some(json!(text)), &[(1, &text)]);
    let mut rig = start(saved, System::default());
    rig.on(&[]);
    assert_eq!(rig.shortcuts.problem(Slot::Main).as_deref(), Some(OWN_KEYS));
    assert_eq!(rig.shortcuts.problem(ONE).as_deref(), Some(OWN_KEYS));
    assert!(rig.shortcuts.shown(Slot::Main).is_some());
    assert_eq!(rig.shortcuts.opens_list(), None);
    rig.shortcuts.set_paused(true);
    rig.shortcuts.set_paused(false);
    rig.shortcuts.record(TWO);
    rig.bare(Code::Escape);
    rig.on(&[]);
}

#[test]
fn a_duplicate_in_the_file_gets_it_when_the_winner_lets_go() {
    let k = new_one().to_string();
    let saved = edited(&three(), Some(json!(k)), &[(1, &k), (2, &k)]);
    let mut rig = start(saved, System::default());
    rig.on(&[(Slot::Main, new_one())]);
    assert_eq!(rig.shortcuts.problem(Slot::Main), None);
    assert_eq!(rig.shortcuts.problem(ONE).as_deref(), Some(OPENS_LIST));
    assert_eq!(rig.shortcuts.problem(TWO).as_deref(), Some(OPENS_LIST));
    rig.shortcuts.clear(Slot::Main);
    rig.on(&[(ONE, new_one())]);
    assert_eq!(rig.shortcuts.problem(ONE), None);
    assert_eq!(
        rig.shortcuts.problem(TWO).as_deref(),
        Some("This shortcut is already used by “One”.")
    );
}

#[test]
fn a_refresh_follows_changed_settings() {
    let mut rig = rig();
    let k = new_one().to_string();
    rig.saved
        .preferences
        .update(|all| all.main_shortcut = Some(k))
        .unwrap();
    rig.shortcuts.refresh();
    rig.on(&with(Slot::Main, Some(new_one())));
}

/// The Commands tab over the same files, comparing the shortcuts after each thing done on it.
struct Tab {
    saved: Saved,
    system: System,
    shortcuts: Rc<RefCell<Shortcuts<System>>>,
    window: SettingsWindow,
    dialogs: Dialogs,
    _screen: Rc<CommandsScreen>,
}

fn tab(saved: Saved) -> Tab {
    i_slint_backend_testing::init_no_event_loop();
    let system = System::default();
    let shortcuts = Rc::new(RefCell::new(Shortcuts::new(
        system.clone(),
        Arc::clone(&saved.preferences),
        Arc::clone(&saved.commands),
    )));
    let window = SettingsWindow::new().unwrap();
    let dialogs = Dialogs::default();
    let screen = CommandsScreen::new(
        &window,
        Arc::clone(&saved.commands),
        Arc::clone(&saved.preferences),
        Some(saved.folder.clone()),
        Some(Box::new(dialogs.clone())),
    );
    let compared = Rc::clone(&shortcuts);
    screen.on_changed(move || compared.borrow_mut().refresh());
    window.show().unwrap();
    Tab {
        saved,
        system,
        shortcuts,
        window,
        dialogs,
        _screen: screen,
    }
}

#[test]
fn a_deleted_command_gives_its_shortcut_back() {
    let tab = tab(saved());
    tab.window.invoke_command_picked(0);
    tab.window.invoke_command_delete();
    assert_eq!(tab.system.held(), sorted_ids([standard(), second()]));
    let mut shortcuts = tab.shortcuts.borrow_mut();
    assert_eq!(shortcuts.pressed(first().id()), None);
    // It is free for another command.
    shortcuts.record(THREE);
    shortcuts.key(KeyPress {
        code: first().key,
        held: first().mods,
    });
    assert_eq!(shortcuts.problem(THREE), None);
    assert_eq!(shortcuts.pressed(first().id()), Some(THREE));
}

#[test]
fn an_import_keeps_only_the_shortcuts_of_the_commands_in_the_file() {
    let tab = tab(saved());
    tab.window.invoke_commands_import();
    tab.window.invoke_commands_choose_file();
    let file = file_of(&[own(2, "Two again"), own(9, "Nine")]);
    tab.dialogs.answer(Some(picked(file.as_bytes())));
    assert_eq!(tab.saved.disk_names(), ["Two again", "Nine"]);
    assert_eq!(tab.system.held(), sorted_ids([standard(), second()]));
    assert_eq!(tab.shortcuts.borrow().pressed(second().id()), Some(TWO));
}

#[test]
fn reset_all_keeps_the_built_ins_shortcuts_and_drops_the_others() {
    let builtin = built_ins()[0].clone();
    let slot = Slot::Command(builtin.id);
    let k = new_one().to_string();
    let f = first().to_string();
    let mut changed = builtin.clone();
    changed.name = "Changed".into();
    let commands = [changed, own(1, "One")];
    let saved = edited(&commands, None, &[(1, &f)]);
    saved
        .preferences
        .update(|all| {
            all.command_shortcuts.insert(builtin.id, k);
        })
        .unwrap();
    let tab = tab(saved);
    tab.window.invoke_command_picked(0);
    tab.window.invoke_command_reset();
    assert_eq!(
        tab.system.held(),
        sorted_ids([standard(), first(), new_one()]),
        "a reset command keeps its shortcut"
    );
    tab.window.invoke_commands_reset_all();
    tab.window.invoke_commands_reset_confirmed();
    assert_eq!(tab.system.held(), sorted_ids([standard(), new_one()]));
    assert_eq!(tab.shortcuts.borrow().pressed(new_one().id()), Some(slot));
}

#[test]
fn a_change_on_the_tab_during_a_pause_stays_off() {
    let tab = tab(saved());
    tab.shortcuts.borrow_mut().set_paused(true);
    tab.window.invoke_command_picked(0);
    tab.window.invoke_command_delete();
    assert!(tab.system.held().is_empty());
    tab.shortcuts.borrow_mut().set_paused(false);
    assert_eq!(tab.system.held(), sorted_ids([standard(), second()]));
}
