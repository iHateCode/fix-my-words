//! Piece 3, `CommandsScreen` on the real Settings window with no screen: its properties, its callbacks,
//! the half-second timer in Slint's mock time, and the file dialogs. Acceptance tests 12 and 13.

use std::fs;
use std::rc::Rc;

use fix_my_words_poc::commands_window::CommandsScreen;
use fix_my_words_poc::ui::{CommandsQuestion, SettingsWindow};
use i_slint_backend_testing::mock_elapsed_time;
use slint::{ComponentHandle, Model};

#[allow(dead_code)]
mod saved_support;
use saved_support::{folder, put};
#[allow(dead_code)]
mod commands_support;
use commands_support::*;

struct Rig {
    saved: Saved,
    window: SettingsWindow,
    screen: Rc<CommandsScreen>,
    dialogs: Dialogs,
}

/// Slint takes one platform per thread, and some tests open more than one window.
fn platform() {
    thread_local!(static STARTED: std::cell::OnceCell<()> = const { std::cell::OnceCell::new() });
    STARTED.with(|started| {
        started.get_or_init(i_slint_backend_testing::init_no_event_loop);
    });
}

fn open_on(saved: Saved, with_dialogs: bool) -> Rig {
    platform();
    let window = SettingsWindow::new().unwrap();
    let dialogs = Dialogs::default();
    let screen = CommandsScreen::new(
        &window,
        saved.commands.clone(),
        saved.preferences.clone(),
        Some(saved.folder.clone()),
        with_dialogs.then(|| Box::new(dialogs.clone()) as _),
    );
    Rig {
        saved,
        window,
        screen,
        dialogs,
    }
}

fn open() -> Rig {
    let saved = Saved::three();
    saved.shortcuts_for_all();
    open_on(saved, true)
}

fn wait(milliseconds: u64) {
    mock_elapsed_time(std::time::Duration::from_millis(milliseconds));
}

impl Rig {
    fn rows(&self) -> Vec<String> {
        self.window
            .get_command_names()
            .iter()
            .map(String::from)
            .collect()
    }

    /// As the page does: the box holds the text, then says so.
    fn type_name(&self, name: &str) {
        self.window.set_command_name(name.into());
        self.window.invoke_command_name_edited(name.into());
    }

    fn type_instruction(&self, text: &str) {
        self.window.set_command_instruction(text.into());
        self.window.invoke_command_instruction_edited(text.into());
    }
}

#[test]
fn the_tab_is_filled_at_once() {
    let mut list = built_ins();
    list.push(own(1, ""));
    let rig = open_on(Saved::with(&list), false);
    let window = &rig.window;
    let mut wanted: Vec<String> = built_ins().into_iter().map(|c| c.name).collect();
    wanted.push("Untitled".into());
    assert_eq!(rig.rows(), wanted);
    assert_eq!(window.get_command_selected(), -1);
    assert!(window.get_commands_enabled() && !window.get_commands_has_files());
    assert!(!window.get_commands_picking());
    assert_eq!(window.get_commands_stopped(), "");
    assert_eq!(window.get_commands_not_saved(), "");
    assert_eq!(window.get_commands_alert(), "");
    assert!(window.get_commands_question() == CommandsQuestion::None);
    assert!(open().window.get_commands_has_files());
}

#[test]
fn a_picked_row_fills_the_editor() {
    let mut list = built_ins();
    list[0].apply_instantly = true;
    list.push(own(1, ""));
    let rig = open_on(Saved::with(&list), true);
    let window = &rig.window;
    window.invoke_command_picked(0);
    assert_eq!(window.get_command_selected(), 0);
    assert_eq!(window.get_command_name(), list[0].name.as_str());
    assert_eq!(
        window.get_command_instruction(),
        list[0].instruction.as_str()
    );
    let count = format!("{} / 4,000", list[0].instruction.chars().count());
    assert_eq!(window.get_command_count(), count.as_str());
    assert!(window.get_command_instantly() && window.get_command_built_in());
    window.invoke_command_picked(5);
    assert_eq!(window.get_command_name(), "", "the box, not the row's word");
    assert!(!window.get_command_instantly() && !window.get_command_built_in());
    for row in [-1, 6, i32::MIN, i32::MAX] {
        window.invoke_command_picked(0);
        window.invoke_command_picked(row);
        assert_eq!(window.get_command_selected(), -1, "{row}");
    }
}

/// Test 12.
#[test]
fn typing_is_written_half_a_second_after_the_last_key() {
    let rig = open();
    rig.window.invoke_command_picked(0);
    let before = rig.saved.disk_bytes();
    rig.type_name("On");
    wait(300);
    rig.type_name("Typed");
    assert_eq!(rig.rows(), ["Typed", "Two", "Three"]);
    assert_eq!(rig.saved.names(), ["Typed", "Two", "Three"]);
    wait(499);
    assert!(rig.saved.disk_bytes() == before, "too soon");
    wait(2);
    assert_eq!(rig.saved.disk_names(), ["Typed", "Two", "Three"]);
    // Once only.
    put(&rig.saved.folder, FILE, b"left alone");
    wait(2_000);
    assert_eq!(rig.saved.disk_bytes(), b"left alone");
}

#[test]
fn typing_an_instruction_is_cut_on_screen_and_in_the_file() {
    let rig = open();
    rig.window.invoke_command_picked(0);
    let full = "é".repeat(4_000);
    rig.type_instruction(&format!("{full}tail"));
    assert!(rig.window.get_command_instruction() == full.as_str());
    assert_eq!(rig.window.get_command_count(), "4,000 / 4,000");
    wait(600);
    assert!(rig.saved.disk()[0].instruction == full);
}

/// Test 12: each of these writes at once, with no wait.
#[test]
fn a_field_left_the_tab_left_the_window_closed_and_quit_write_at_once() {
    let ways: [(&str, fn(&Rig)); 4] = [
        ("field", |rig| rig.window.invoke_command_field_left()),
        ("tab", |rig| rig.window.invoke_commands_left()),
        ("close", |rig| rig.screen.close()),
        ("quit", |rig| rig.screen.save_now()),
    ];
    for (way, leave) in ways {
        let rig = open();
        rig.window.invoke_command_picked(1);
        rig.type_instruction("Last key.");
        leave(&rig);
        assert_eq!(rig.saved.disk()[1].instruction, "Last key.", "{way}");
    }
}

#[test]
fn closing_the_screen_forgets_the_selection_and_the_question() {
    let rig = open();
    rig.window.invoke_command_picked(1);
    rig.window.invoke_commands_reset_all();
    rig.screen.close();
    assert_eq!(rig.window.get_command_selected(), -1);
    assert!(rig.window.get_commands_question() == CommandsQuestion::None);
}

#[test]
fn the_buttons_of_the_list_and_the_editor() {
    let rig = open();
    let window = &rig.window;
    window.invoke_command_add();
    assert_eq!(rig.rows(), ["One", "Two", "Three", "New command"]);
    assert_eq!(window.get_command_selected(), 3);
    assert_eq!(window.get_command_name(), "New command");
    assert_eq!(window.get_command_count(), "0 / 4,000");
    window.invoke_command_instantly_toggled(true);
    assert!(window.get_command_instantly() && rig.saved.disk()[3].apply_instantly);
    window.invoke_command_moved(3, 0);
    assert_eq!(rig.rows(), ["New command", "One", "Two", "Three"]);
    assert_eq!(window.get_command_selected(), 0);
    window.invoke_command_stepped(true);
    assert_eq!(rig.rows(), ["One", "New command", "Two", "Three"]);
    window.invoke_command_stepped(false);
    assert_eq!(
        rig.saved.disk_names(),
        ["New command", "One", "Two", "Three"]
    );
    window.invoke_command_delete();
    assert_eq!(rig.rows(), ["One", "Two", "Three"]);
    assert_eq!(rig.saved.disk_names(), ["One", "Two", "Three"]);
    assert_eq!(window.get_command_selected(), -1);
    window.invoke_command_picked(0);
    window.invoke_command_delete();
    assert!(rig.saved.shortcuts() == ids(&[2, 3]));
}

#[test]
fn negative_rows_from_a_drag_lose_nothing() {
    let rig = open();
    for (from, gap) in [(-1, 0), (0, -1), (i32::MIN, i32::MAX)] {
        rig.window.invoke_command_moved(from, gap);
        let mut rows = rig.rows();
        rows.sort();
        assert_eq!(rows, ["One", "Three", "Two"], "{from} {gap}");
    }
}

#[test]
fn reset_to_default_shows_the_first_text_again() {
    let mut list = built_ins();
    list[0].instruction = "Be rude.".into();
    let rig = open_on(Saved::with(&list), true);
    rig.window.invoke_command_picked(0);
    rig.window.invoke_command_reset();
    let wanted = built_ins()[0].instruction.clone();
    assert_eq!(rig.window.get_command_instruction(), wanted.as_str());
    assert!(rig.saved.disk() == built_ins());
}

#[test]
fn a_failed_save_shows_its_line_until_a_save_works() {
    let rig = open();
    rig.window.invoke_command_picked(0);
    rig.saved.block_commands();
    rig.type_name("Typed");
    wait(600);
    assert_eq!(rig.window.get_commands_not_saved(), NOT_SAVED);
    assert_eq!(rig.window.get_command_name(), "Typed");
    rig.saved.unblock_commands();
    rig.screen.save_now();
    assert_eq!(rig.window.get_commands_not_saved(), "");
}

#[test]
fn reset_all_asks_then_replaces() {
    let rig = open();
    let window = &rig.window;
    window.invoke_commands_reset_all();
    assert!(window.get_commands_question() == CommandsQuestion::ResetAll);
    assert_eq!(
        window.get_commands_question_title(),
        "Replace all commands with the built-in ones?"
    );
    window.invoke_commands_cancel();
    assert!(window.get_commands_question() == CommandsQuestion::None);
    assert_eq!(rig.rows(), ["One", "Two", "Three"]);
    window.invoke_commands_reset_all();
    window.invoke_commands_reset_confirmed();
    assert!(window.get_commands_question() == CommandsQuestion::None);
    assert!(rig.saved.disk() == built_ins());
    assert_eq!(rig.rows().len(), 5);
}

#[test]
fn import_asks_opens_the_dialog_and_replaces_the_list() {
    let rig = open();
    let window = &rig.window;
    window.invoke_commands_import();
    assert!(window.get_commands_question() == CommandsQuestion::Import);
    assert_eq!(
        window.get_commands_question_title(),
        "Importing replaces your 3 commands."
    );
    assert_eq!(
        window.get_commands_question_message(),
        "Commands that aren't in the file will be removed, along with their hotkeys."
    );
    assert!(rig.dialogs.asked.borrow().is_empty());
    window.invoke_commands_choose_file();
    assert!(window.get_commands_question() == CommandsQuestion::None);
    assert!(window.get_commands_picking());
    assert_eq!(
        *rig.dialogs.asked.borrow(),
        [(
            "open",
            "Importing replaces all your current commands.".to_string()
        )]
    );
    rig.dialogs
        .answer(Some(picked(file_of(&[own(9, "Nine")]).as_bytes())));
    assert!(!window.get_commands_picking());
    assert_eq!(rig.rows(), ["Nine"]);
    assert!(rig.saved.shortcuts().is_empty());
}

/// Test 13.
#[test]
fn a_bad_file_shows_the_alert_until_ok() {
    let rig = open();
    rig.window.invoke_commands_import();
    rig.window.invoke_commands_choose_file();
    rig.dialogs.answer(Some(picked(b"nonsense")));
    assert_eq!(rig.window.get_commands_alert(), NOT_OURS);
    assert_eq!(rig.rows(), ["One", "Two", "Three"]);
    rig.window.invoke_commands_alert_closed();
    assert_eq!(rig.window.get_commands_alert(), "");
}

#[test]
fn export_and_export_first() {
    let rig = open();
    let window = &rig.window;
    window.invoke_commands_export();
    assert!(window.get_commands_picking());
    let out = folder().join("out.json");
    rig.dialogs.answer(Some(out.clone()));
    assert!(!window.get_commands_picking());
    assert_eq!(commands_in(&fs::read_to_string(out).unwrap()).len(), 3);

    window.invoke_commands_import();
    window.invoke_commands_export_first();
    rig.dialogs.answer(Some(folder().join("backup.json")));
    assert!(window.get_commands_picking());
    rig.dialogs.answer(None);
    assert!(!window.get_commands_picking());
    let save = ("save", "Fix My Words commands.json".to_string());
    let open = (
        "open",
        "Importing replaces all your current commands.".to_string(),
    );
    assert_eq!(*rig.dialogs.asked.borrow(), [save.clone(), save, open]);
    assert_eq!(rig.rows(), ["One", "Two", "Three"]);
}

#[test]
fn a_run_that_cannot_save_shows_why_and_turns_the_controls_off() {
    let folder = folder();
    let newer = file_of(&[own(1, "One")]).replace("\"version\":1", "\"version\":2");
    put(&folder, FILE, newer.as_bytes());
    let rig = open_on(Saved::open_in(folder), true);
    assert!(!rig.window.get_commands_enabled());
    assert_eq!(
        rig.window.get_commands_stopped(),
        "Your saved commands are from a newer version of Fix My Words. Changes won't be saved."
    );
    rig.window.invoke_command_add();
    rig.window.invoke_command_picked(0);
    rig.window.invoke_command_delete();
    assert_eq!(rig.rows(), ["One"]);
    assert_eq!(rig.saved.disk_bytes(), newer.as_bytes());
    rig.window.invoke_commands_export();
    assert_eq!(rig.dialogs.asked.borrow().len(), 1);
}
