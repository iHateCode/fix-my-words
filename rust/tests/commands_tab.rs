//! Piece 3, the rules of the Commands tab: acceptance tests 12, 13 and 14, and the promises of
//! `commands_tab`. The expected values come from the plan, `CommandsSettingsView.swift` and the shared
//! case files. No window and no dialog.

use std::cell::Cell;
use std::fs;
use std::rc::Rc;
use std::time::Duration;

use fix_my_words_poc::commands_tab::*;
use serde_json::{Value, json};

#[allow(dead_code)]
mod saved_support;
use saved_support::{folder, names, put};
#[allow(dead_code)]
mod commands_support;
use commands_support::*;

/// The half-second wait, as far as the tab can see it.
#[derive(Clone, Default)]
struct Timer {
    running: Rc<Cell<bool>>,
    restarts: Rc<Cell<u32>>,
}

impl SaveTimer for Timer {
    fn restart(&self) {
        self.running.set(true);
        self.restarts.set(self.restarts.get() + 1);
    }
    fn stop(&self) {
        self.running.set(false);
    }
}

fn tab_on(saved: &Saved) -> (CommandsTab, Timer) {
    let timer = Timer::default();
    let tab = CommandsTab::new(
        saved.commands.clone(),
        saved.preferences.clone(),
        Some(saved.folder.clone()),
        Box::new(timer.clone()),
    );
    (tab, timer)
}

/// The tab over three commands of the person's own, with a shortcut each.
fn three() -> (Saved, CommandsTab) {
    let saved = Saved::three();
    saved.shortcuts_for_all();
    let (tab, _) = tab_on(&saved);
    (saved, tab)
}

fn start_import(tab: &mut CommandsTab) {
    tab.ask_import();
    assert!(tab.choose_file() == Some(Request::PickOpen));
}

fn import(tab: &mut CommandsTab, contents: &[u8]) {
    start_import(tab);
    tab.opened(Some(picked(contents)));
}

// ---- Numbers, words and the limit ----

type Action = fn(&mut CommandsTab);

#[test]
fn the_fixed_values() {
    assert_eq!(SAVE_DELAY, Duration::from_millis(500));
    assert_eq!(FILE_LIMIT, 5_000_000);
    assert_eq!(NEW_NAME, "New command");
    assert_eq!(EXPORT_NAME, "Fix My Words commands.json");
    assert_eq!(
        OPEN_MESSAGE,
        "Importing replaces all your current commands."
    );
}

/// One character made of seven code points.
const FAMILY: &str = "👨‍👩‍👧‍👦";

/// Test 12.
#[test]
fn an_instruction_is_cut_at_4000_characters_as_a_person_counts_them() {
    assert_eq!(cut_instruction(""), "");
    let full = "a".repeat(4_000);
    assert!(cut_instruction(&full) == full);
    assert!(cut_instruction(&format!("{full}b")) == full);
    let emoji = FAMILY.repeat(4_000);
    assert!(cut_instruction(&emoji) == emoji);
    assert!(cut_instruction(&format!("{emoji}{FAMILY}")) == emoji);
    let last = format!("{}{FAMILY}", "a".repeat(3_999));
    assert!(cut_instruction(&format!("{last}tail")) == last);
    // A letter and its accent mark are one character.
    let accented = "e\u{301}".repeat(4_000);
    assert!(cut_instruction(&format!("{accented}x")) == accented);
}

#[test]
fn the_count_line() {
    assert_eq!(count_line(""), "0 / 4,000");
    assert_eq!(count_line(&"a".repeat(83)), "83 / 4,000");
    assert_eq!(count_line(&"a".repeat(999)), "999 / 4,000");
    assert_eq!(count_line(&"a".repeat(1_000)), "1,000 / 4,000");
    assert_eq!(count_line(&"a".repeat(1_005)), "1,005 / 4,000");
    assert_eq!(count_line(&FAMILY.repeat(4_000)), "4,000 / 4,000");
    // A file changed by hand can hold more.
    assert_eq!(count_line(&"a".repeat(4_001)), "4,001 / 4,000");
}

#[test]
fn the_two_questions() {
    assert_eq!(
        Question::ResetAll.title(),
        "Replace all commands with the built-in ones?"
    );
    assert_eq!(Question::ResetAll.message(), "");
    assert_eq!(
        Question::Import(1).title(),
        "Importing replaces your 1 command."
    );
    assert_eq!(
        Question::Import(5).title(),
        "Importing replaces your 5 commands."
    );
    assert_eq!(
        Question::Import(0).title(),
        "Importing replaces your 0 commands."
    );
    assert_eq!(
        Question::Import(2).message(),
        "Commands that aren't in the file will be removed, along with their hotkeys."
    );
}

// ---- Editing ----

#[test]
fn a_new_tab_shows_the_list_with_nothing_selected_and_writes_nothing() {
    let saved = Saved::open_in(folder());
    let (mut tab, _) = tab_on(&saved);
    assert!(tab.commands() == built_ins());
    assert_eq!(tab.selected(), None);
    assert!(tab.stopped().is_none() && !tab.not_saved() && !tab.picking());
    assert!(tab.question().is_none() && tab.alert().is_none());
    tab.save_now();
    tab.close();
    assert!(!saved.folder.join(FILE).exists());
}

#[test]
fn only_a_row_that_is_there_can_be_selected() {
    let (_, mut tab) = three();
    tab.select(Some(2));
    assert_eq!(tab.selected(), Some(2));
    tab.select(Some(3));
    assert_eq!(tab.selected(), None);
    tab.select(Some(0));
    tab.select(None);
    assert_eq!(tab.selected(), None);
}

/// Test 12.
#[test]
fn add_puts_an_empty_new_command_at_the_end_selects_it_and_saves() {
    let (saved, mut tab) = three();
    tab.add();
    tab.add();
    assert_eq!(tab.selected(), Some(4));
    let list = saved.disk();
    assert!(list == tab.commands() && list == saved.list());
    assert_eq!(list.len(), 5);
    for new in &list[3..] {
        assert!(new.name == "New command" && new.instruction.is_empty());
        assert!(!new.apply_instantly && new.built_in_id.is_none());
    }
    assert!(list[3].id != list[4].id);
    assert!(list[..3] == [own(1, "One"), own(2, "Two"), own(3, "Three")]);
}

/// Test 12.
#[test]
fn delete_removes_the_command_and_then_its_shortcut() {
    let (saved, mut tab) = three();
    tab.select(Some(1));
    tab.delete_selected();
    assert_eq!(tab.selected(), None);
    assert!(tab.question().is_none(), "no question on delete");
    assert_eq!(saved.disk_names(), ["One", "Three"]);
    assert!(saved.shortcuts() == ids(&[1, 3]));
    assert!(commands_written_first(&saved.folder));
    let main = saved.preferences.get().main_shortcut;
    assert!(main.is_some(), "the main shortcut stays");
}

#[test]
fn delete_with_nothing_selected_does_nothing() {
    let (saved, mut tab) = three();
    let before = saved.disk_bytes();
    tab.delete_selected();
    assert_eq!(saved.names(), ["One", "Two", "Three"]);
    assert!(saved.disk_bytes() == before);
    assert!(saved.shortcuts() == ids(&[1, 2, 3]));
}

#[test]
fn the_last_command_can_be_deleted_and_stays_deleted() {
    let saved = Saved::with(&[own(1, "One")]);
    saved.shortcuts_for_all();
    let (mut tab, _) = tab_on(&saved);
    tab.select(Some(0));
    tab.delete_selected();
    assert!(tab.commands().is_empty());
    assert!(saved.disk().is_empty());
    assert!(saved.shortcuts().is_empty());
}

#[test]
fn if_the_save_after_a_delete_fails_the_shortcut_stays() {
    let (saved, mut tab) = three();
    let before = saved.disk_bytes();
    saved.block_commands();
    tab.select(Some(0));
    tab.delete_selected();
    assert!(tab.not_saved());
    assert_eq!(saved.names(), ["Two", "Three"], "the change is in use");
    assert!(saved.disk_bytes() == before);
    assert!(saved.shortcuts() == ids(&[1, 2, 3]));
    // A later save that works clears the line and leaves the shortcut.
    saved.unblock_commands();
    tab.add();
    assert!(!tab.not_saved());
    assert_eq!(saved.disk_names(), ["Two", "Three", "New command"]);
    assert!(saved.shortcuts() == ids(&[1, 2, 3]));
}

/// Test 12. The gap is counted in the list as it is.
#[test]
fn a_dragged_row_lands_in_the_gap_and_the_selection_follows() {
    let five = ["a", "b", "c", "d", "e"];
    let cases: [(usize, usize, [&str; 5]); 5] = [
        (0, 5, ["b", "c", "d", "e", "a"]),
        (0, 2, ["b", "a", "c", "d", "e"]),
        (3, 0, ["d", "a", "b", "c", "e"]),
        (3, 1, ["a", "d", "b", "c", "e"]),
        (4, 3, ["a", "b", "c", "e", "d"]),
    ];
    for (from, to, after) in cases {
        for selected in 0..5 {
            let list: Vec<_> = (0..5).map(|i| own(i as u128 + 1, five[i])).collect();
            let saved = Saved::with(&list);
            let (mut tab, _) = tab_on(&saved);
            tab.select(Some(selected));
            tab.move_row(from, to);
            assert_eq!(saved.disk_names(), after, "{from} to {to}");
            let at = tab.selected().expect("still selected");
            assert_eq!(after[at], five[selected], "{from} to {to}");
        }
    }
}

#[test]
fn a_drop_that_changes_no_order_writes_nothing() {
    let saved = Saved::three();
    let (mut tab, _) = tab_on(&saved);
    let before = saved.disk_bytes();
    for (from, to) in [(0, 0), (0, 1), (2, 2), (2, 3)] {
        tab.move_row(from, to);
    }
    assert!(saved.disk_bytes() == before);
}

#[test]
fn a_drop_with_a_row_that_is_not_there_loses_nothing() {
    let (saved, mut tab) = three();
    for (from, to) in [(3, 0), (usize::MAX, 1), (0, 4), (1, usize::MAX)] {
        tab.move_row(from, to);
        let mut names = saved.names();
        names.sort();
        assert_eq!(names, ["One", "Three", "Two"], "{from} to {to}");
    }
}

/// Test 12.
#[test]
fn option_up_and_down_move_one_row_and_stop_at_the_ends() {
    let saved = Saved::three();
    let (mut tab, _) = tab_on(&saved);
    let before = saved.disk_bytes();
    tab.move_selected(true);
    tab.select(Some(0));
    tab.move_selected(false);
    tab.select(Some(2));
    tab.move_selected(true);
    assert!(saved.disk_bytes() == before);
    tab.move_selected(false);
    assert_eq!(saved.disk_names(), ["One", "Three", "Two"]);
    assert_eq!(tab.selected(), Some(1));
    tab.move_selected(true);
    assert_eq!(saved.disk_names(), ["One", "Two", "Three"]);
    assert_eq!(tab.selected(), Some(2));
}

/// Test 12.
#[test]
fn typing_counts_at_once_and_is_written_when_the_wait_ends() {
    let saved = Saved::three();
    let (mut tab, timer) = tab_on(&saved);
    tab.select(Some(1));
    let before = saved.disk_bytes();
    tab.edit_name("Tw");
    assert!(timer.running.get() && timer.restarts.get() == 1);
    tab.edit_name("Second");
    tab.edit_instruction("Be brief.");
    assert_eq!(timer.restarts.get(), 3, "each key starts the wait again");
    assert_eq!(saved.names(), ["One", "Second", "Three"]);
    assert_eq!(saved.list()[1].instruction, "Be brief.");
    assert!(tab.commands() == saved.list());
    assert!(saved.disk_bytes() == before, "nothing is written yet");
    tab.save_now();
    assert!(!timer.running.get());
    assert!(saved.disk() == saved.list());
}

#[test]
fn a_name_may_be_empty() {
    let saved = Saved::three();
    let (mut tab, _) = tab_on(&saved);
    tab.select(Some(0));
    tab.edit_name("");
    tab.save_now();
    assert_eq!(saved.disk_names(), ["", "Two", "Three"]);
}

#[test]
fn typing_with_nothing_selected_changes_nothing() {
    let saved = Saved::three();
    let (mut tab, _) = tab_on(&saved);
    let before = saved.list();
    tab.edit_name("lost");
    tab.edit_instruction("lost");
    tab.set_apply_instantly(true);
    tab.reset_selected();
    tab.save_now();
    assert!(saved.list() == before);
}

/// Test 12.
#[test]
fn a_typed_or_pasted_instruction_is_saved_cut() {
    let saved = Saved::three();
    let (mut tab, _) = tab_on(&saved);
    tab.select(Some(0));
    tab.edit_instruction(&format!("{}tail", FAMILY.repeat(4_000)));
    tab.save_now();
    assert!(saved.disk()[0].instruction == FAMILY.repeat(4_000));
}

#[test]
fn save_now_writes_nothing_if_nothing_changed() {
    let saved = Saved::three();
    let (mut tab, _) = tab_on(&saved);
    tab.select(Some(0));
    tab.edit_name("x");
    tab.save_now();
    put(&saved.folder, FILE, b"left alone");
    tab.save_now();
    tab.close();
    assert_eq!(saved.disk_bytes(), b"left alone");
}

#[test]
fn choosing_another_row_saves_the_typing() {
    for other in [Some(1), None] {
        let saved = Saved::three();
        let (mut tab, _) = tab_on(&saved);
        tab.select(Some(0));
        tab.edit_name("Typed");
        tab.select(other);
        assert_eq!(saved.disk_names(), ["Typed", "Two", "Three"]);
    }
}

/// Test 12: type, then close the window at once.
#[test]
fn closing_straight_after_a_key_saves_and_forgets_what_was_on_screen() {
    let saved = Saved::three();
    let (mut tab, timer) = tab_on(&saved);
    tab.select(Some(2));
    tab.edit_instruction("Last key.");
    tab.ask_reset_all();
    tab.close();
    assert_eq!(saved.disk()[2].instruction, "Last key.");
    assert!(!timer.running.get());
    assert_eq!(tab.selected(), None);
    assert!(tab.question().is_none());
}

#[test]
fn closing_forgets_the_alert() {
    let (_, mut tab) = three();
    import(&mut tab, b"nonsense");
    assert!(tab.alert().is_some());
    tab.close();
    assert!(tab.alert().is_none());
}

/// Typing that is followed at once by another action is not lost.
#[test]
fn typing_followed_at_once_by_another_action_is_saved() {
    let actions: [(&str, Action); 4] = [
        ("add", |tab| tab.add()),
        ("drag", |tab| tab.move_row(2, 1)),
        ("step", |tab| tab.move_selected(true)),
        ("switch", |tab| tab.set_apply_instantly(true)),
    ];
    for (action, act) in actions {
        let saved = Saved::three();
        let (mut tab, _) = tab_on(&saved);
        tab.select(Some(0));
        tab.edit_name("Typed");
        act(&mut tab);
        assert!(saved.disk() == saved.list(), "{action}");
        assert!(saved.disk_names().contains(&"Typed".into()), "{action}");
    }
}

/// Test 12.
#[test]
fn the_instant_switch_is_saved_at_once() {
    let saved = Saved::three();
    let (mut tab, _) = tab_on(&saved);
    tab.select(Some(1));
    tab.set_apply_instantly(true);
    let flags = |s: &Saved| {
        s.disk()
            .iter()
            .map(|c| c.apply_instantly)
            .collect::<Vec<_>>()
    };
    assert_eq!(flags(&saved), [false, true, false]);
    tab.set_apply_instantly(false);
    assert_eq!(flags(&saved), [false, false, false]);
}

/// Test 12.
#[test]
fn reset_to_default_gives_a_built_in_its_text_back_in_place() {
    let mut changed = built_ins();
    changed[0].name = "Mine now".into();
    changed[0].instruction = "Be rude.".into();
    changed[0].apply_instantly = !changed[0].apply_instantly;
    changed[1].name = "Also changed".into();
    changed.swap(0, 2);
    let saved = Saved::with(&changed);
    saved.shortcuts_for_all();
    let (mut tab, _) = tab_on(&saved);
    tab.select(Some(2));
    tab.reset_selected();
    let mut wanted = changed.clone();
    wanted[2] = built_ins()[0].clone();
    assert!(saved.disk() == wanted);
    assert_eq!(tab.selected(), Some(2));
    assert_eq!(saved.shortcuts().len(), changed.len());
}

#[test]
fn reset_to_default_leaves_the_persons_own_command_alone() {
    let saved = Saved::three();
    let (mut tab, _) = tab_on(&saved);
    let before = saved.disk_bytes();
    tab.select(Some(0));
    tab.reset_selected();
    assert!(saved.disk_bytes() == before);
    assert_eq!(saved.names(), ["One", "Two", "Three"]);
}

// ---- A save that fails ----

/// Test 14.
#[test]
fn a_failed_save_of_typing_keeps_the_text_and_the_old_file_and_is_tried_again() {
    let saved = Saved::three();
    let (mut tab, _) = tab_on(&saved);
    let before = saved.disk_bytes();
    saved.block_commands();
    tab.select(Some(0));
    tab.edit_name("Typed");
    tab.save_now();
    assert!(tab.not_saved());
    assert_eq!(tab.commands()[0].name, "Typed");
    assert!(saved.disk_bytes() == before);
    tab.close();
    assert!(tab.not_saved(), "closing does not hide the failure");
    assert_eq!(tab.commands()[0].name, "Typed");
    saved.unblock_commands();
    // Quit, with no further key.
    tab.save_now();
    assert!(!tab.not_saved());
    assert_eq!(saved.disk_names(), ["Typed", "Two", "Three"]);
}

#[test]
fn every_change_that_cannot_be_saved_says_so() {
    let actions: [(&str, Action); 4] = [
        ("add", |tab| tab.add()),
        ("drag", |tab| tab.move_row(0, 3)),
        ("step", |tab| tab.move_selected(true)),
        ("switch", |tab| tab.set_apply_instantly(true)),
    ];
    for (action, act) in actions {
        let saved = Saved::three();
        let (mut tab, _) = tab_on(&saved);
        tab.select(Some(0));
        saved.block_commands();
        act(&mut tab);
        assert!(tab.not_saved(), "{action}");
        saved.unblock_commands();
        tab.save_now();
        assert!(!tab.not_saved(), "{action}");
        assert!(saved.disk() == saved.list(), "{action}");
    }
}

// ---- Reset all ----

#[test]
fn reset_all_asks_and_cancel_changes_nothing() {
    let (saved, mut tab) = three();
    let before = saved.disk_bytes();
    tab.select(Some(1));
    tab.ask_reset_all();
    assert!(tab.question() == Some(Question::ResetAll));
    assert!(saved.disk_bytes() == before);
    tab.cancel();
    assert!(tab.question().is_none());
    assert_eq!(tab.selected(), Some(1));
    assert_eq!(saved.names(), ["One", "Two", "Three"]);
    assert!(saved.disk_bytes() == before);
    assert!(saved.shortcuts() == ids(&[1, 2, 3]));
}

/// Test 12.
#[test]
fn reset_all_puts_the_built_ins_back_and_removes_only_the_other_shortcuts() {
    let kept = built_ins()[1].clone();
    let saved = Saved::with(&[own(1, "One"), kept.clone()]);
    saved.shortcuts_for_all();
    let (mut tab, _) = tab_on(&saved);
    // A command that stays in the list is selected.
    tab.select(Some(1));
    tab.ask_reset_all();
    tab.reset_all();
    assert!(tab.question().is_none());
    assert_eq!(tab.selected(), None);
    assert!(saved.disk() == built_ins() && saved.list() == built_ins());
    assert!(saved.shortcuts() == vec![kept.id]);
    assert!(commands_written_first(&saved.folder));
}

#[test]
fn if_the_save_after_reset_all_fails_the_shortcuts_stay() {
    let (saved, mut tab) = three();
    let before = saved.disk_bytes();
    saved.block_commands();
    tab.ask_reset_all();
    tab.reset_all();
    assert!(tab.not_saved());
    assert!(saved.disk_bytes() == before);
    assert!(saved.shortcuts() == ids(&[1, 2, 3]));
}

// ---- Import ----

/// Test 13.
#[test]
fn import_asks_with_the_number_of_commands_and_can_be_cancelled() {
    let (saved, mut tab) = three();
    let before = saved.disk_bytes();
    tab.ask_import();
    assert!(tab.question() == Some(Question::Import(3)));
    assert!(!tab.picking());
    tab.cancel();
    assert!(tab.question().is_none() && !tab.picking());
    assert!(saved.disk_bytes() == before);
}

/// Test 13.
#[test]
fn a_cancelled_open_dialog_changes_nothing() {
    let (saved, mut tab) = three();
    let before = saved.disk_bytes();
    tab.select(Some(1));
    start_import(&mut tab);
    assert!(tab.picking() && tab.question().is_none());
    tab.opened(None);
    assert!(!tab.picking() && tab.alert().is_none());
    assert_eq!(tab.selected(), Some(1));
    assert!(saved.disk_bytes() == before);
    assert!(saved.shortcuts() == ids(&[1, 2, 3]));
}

#[test]
fn a_good_file_replaces_the_list_and_only_the_gone_commands_lose_their_shortcut() {
    let (saved, mut tab) = three();
    // A command that the file holds too is selected.
    tab.select(Some(1));
    let new = [own(9, "Nine"), own(2, "Two again")];
    import(&mut tab, file_of(&new).as_bytes());
    assert!(!tab.picking() && tab.alert().is_none());
    assert_eq!(tab.selected(), None);
    assert!(saved.disk() == new && saved.list() == new);
    assert!(saved.shortcuts() == ids(&[2]));
    assert!(commands_written_first(&saved.folder));
}

#[test]
fn typing_before_an_import_does_not_bring_the_old_list_back() {
    let (saved, mut tab) = three();
    tab.select(Some(0));
    tab.edit_name("Typed");
    import(&mut tab, file_of(&[own(9, "Nine")]).as_bytes());
    tab.save_now();
    tab.close();
    assert_eq!(saved.disk_names(), ["Nine"]);
}

fn expand(value: &Value) -> Value {
    match value {
        Value::String(text) => match text.strip_prefix("@repeat:") {
            Some(rest) => {
                let (part, times) = rest.rsplit_once(':').unwrap();
                part.repeat(times.parse().unwrap()).into()
            }
            None => value.clone(),
        },
        Value::Array(values) => values.iter().map(expand).collect(),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(name, value)| (name.clone(), expand(value)))
                .collect(),
        ),
        _ => value.clone(),
    }
}

/// The Mac's sentence for each kind of error.
fn sentence(error: &Value) -> String {
    match error["kind"].as_str().unwrap() {
        "unsupportedVersion" => format!(
            "This file is from a different version of Fix My Words (version {}), so nothing was imported.",
            error["version"]
        ),
        "empty" => "This file has no commands, so nothing was imported.".into(),
        "invalidCommand" => {
            let name = error["name"].as_str().unwrap();
            format!(
                "The command “{name}” has an instruction over 4,000 characters, so nothing was imported."
            )
        }
        "unreadable" => NOT_OURS.into(),
        other => panic!("{other}"),
    }
}

/// The file is refused with `wanted`, and nothing else happens.
fn refused(path: std::path::PathBuf, wanted: &str, case: &str) {
    let (saved, mut tab) = three();
    let before = saved.disk_bytes();
    tab.select(Some(1));
    start_import(&mut tab);
    tab.opened(Some(path));
    assert_eq!(tab.alert(), Some(wanted), "{case}");
    assert!(!tab.picking() && !tab.not_saved(), "{case}");
    assert_eq!(tab.selected(), Some(1), "{case}");
    assert_eq!(saved.names(), ["One", "Two", "Three"], "{case}");
    assert!(saved.disk_bytes() == before, "{case}");
    assert!(saved.shortcuts() == ids(&[1, 2, 3]), "{case}");
    tab.dismiss_alert();
    assert!(tab.alert().is_none(), "{case}");
}

/// Tests 13 and 6, through the tab.
#[test]
fn every_shared_import_case_through_the_tab() {
    let suite: Value =
        serde_json::from_str(include_str!("../../shared/tests/command-files.json")).unwrap();
    let cases = suite["import_cases"].as_array().unwrap();
    assert_eq!(cases.len(), 23);
    for case in cases {
        let id = case["id"].as_str().unwrap();
        let text = match case["input"].get("file_raw") {
            Some(raw) => raw.as_str().unwrap().to_string(),
            None => expand(&case["input"]["file"]).to_string(),
        };
        let path = picked(text.as_bytes());
        match case["expected"].get("error") {
            Some(error) => refused(path, &sentence(error), id),
            None => {
                let (saved, mut tab) = three();
                start_import(&mut tab);
                tab.opened(Some(path));
                let wanted = expand(&case["expected"]["commands"]);
                let wanted = commands_in(&json!({"version": 1, "commands": wanted}).to_string());
                assert!(tab.alert().is_none(), "{id}");
                assert!(saved.disk() == wanted, "{id}");
            }
        }
    }
}

/// Test 13.
#[test]
fn a_long_command_without_a_name_is_called_untitled() {
    let mut long = own(1, "");
    long.instruction = "a".repeat(4_001);
    refused(
        picked(file_of(&[long]).as_bytes()),
        "The command “Untitled” has an instruction over 4,000 characters, so nothing was imported.",
        "untitled",
    );
}

/// Test 13.
#[test]
fn a_file_that_cannot_be_read_is_refused() {
    refused(folder().join("gone.json"), NOT_OURS, "missing");
    refused(folder(), NOT_OURS, "a folder");
    refused(picked(b""), NOT_OURS, "empty file");
    refused(picked(&[0xff, 0xfe, 0x00, 0x7b]), NOT_OURS, "not text");
}

/// A valid command file of exactly `size` bytes.
fn sized(size: usize) -> Vec<u8> {
    let mut text = file_of(&[own(9, "Nine")]).into_bytes();
    text.resize(size, b' ');
    text
}

/// Test 13.
#[test]
fn a_file_over_5_mb_is_refused_and_one_of_just_5_mb_is_not() {
    let (saved, mut tab) = three();
    import(&mut tab, &sized(5_000_000));
    assert!(tab.alert().is_none());
    assert_eq!(saved.disk_names(), ["Nine"]);
    refused(picked(&sized(5_000_001)), NOT_OURS, "one byte over");
    refused(picked(&sized(20_000_000)), NOT_OURS, "far over");
}

#[test]
fn if_the_save_after_an_import_fails_the_shortcuts_stay() {
    let (saved, mut tab) = three();
    let before = saved.disk_bytes();
    saved.block_commands();
    import(&mut tab, file_of(&[own(9, "Nine")]).as_bytes());
    assert!(tab.not_saved());
    assert!(tab.alert().is_none(), "the file itself was good");
    assert_eq!(saved.names(), ["Nine"]);
    assert!(saved.disk_bytes() == before);
    assert!(saved.shortcuts() == ids(&[1, 2, 3]));
}

// ---- Export ----

#[test]
fn export_writes_the_list_as_it_is_now_typing_included() {
    let (_, mut tab) = three();
    tab.select(Some(0));
    tab.edit_name("Typed");
    assert!(tab.export() == Some(Request::PickSave));
    assert!(tab.picking());
    let target = folder().join(EXPORT_NAME);
    assert!(tab.saved_to(Some(target.clone())).is_none());
    assert!(!tab.picking() && tab.alert().is_none());
    let text = fs::read_to_string(&target).unwrap();
    assert!(commands_in(&text) == tab.commands());
    assert_eq!(commands_in(&text)[0].name, "Typed");
    assert_eq!(names(target.parent().unwrap()), [EXPORT_NAME]);
    // What was exported imports again.
    tab.ask_reset_all();
    tab.reset_all();
    import(&mut tab, text.as_bytes());
    assert_eq!(tab.commands()[0].name, "Typed");
    assert_eq!(tab.commands().len(), 3);
}

#[test]
fn an_export_has_no_built_in_key_for_the_persons_own_command() {
    let saved = Saved::with(&[own(1, ""), built_ins()[0].clone()]);
    let (mut tab, _) = tab_on(&saved);
    tab.export();
    let target = folder().join("out.json");
    tab.saved_to(Some(target.clone()));
    let file: Value = serde_json::from_slice(&fs::read(target).unwrap()).unwrap();
    assert!(file["commands"][0].get("builtInID").is_none());
    assert_eq!(file["commands"][0]["name"], "");
    assert_eq!(file["commands"][1]["builtInID"], "proofread");
}

#[test]
fn a_cancelled_export_writes_nothing() {
    let (_, mut tab) = three();
    tab.export();
    assert!(tab.saved_to(None).is_none());
    assert!(!tab.picking() && tab.alert().is_none());
}

#[test]
fn only_one_file_dialog_at_a_time() {
    let (_, mut tab) = three();
    tab.export();
    assert!(tab.export().is_none());
    tab.ask_import();
    assert!(tab.question().is_none());
    tab.saved_to(None);
    assert!(tab.export() == Some(Request::PickSave));
}

/// Test 14. The export replaces the file whole; it never writes into the old one.
#[test]
fn an_export_over_a_file_leaves_the_old_bytes_whole() {
    let (_, mut tab) = three();
    let folder = folder();
    let target = folder.join("backup.json");
    fs::write(&target, "the older backup").unwrap();
    fs::hard_link(&target, folder.join("same-file")).unwrap();
    tab.export();
    tab.saved_to(Some(target.clone()));
    assert_eq!(commands_in(&fs::read_to_string(&target).unwrap()).len(), 3);
    assert_eq!(
        fs::read_to_string(folder.join("same-file")).unwrap(),
        "the older backup"
    );
}

#[test]
fn an_export_that_cannot_be_written_says_so() {
    let (saved, mut tab) = three();
    for target in [folder(), folder().join("no-such-folder/out.json")] {
        tab.export();
        assert!(tab.saved_to(Some(target)).is_none());
        assert_eq!(tab.alert(), Some(NOT_WRITTEN));
        assert!(!tab.picking());
        assert!(!tab.not_saved(), "the app's own file was not the trouble");
        tab.dismiss_alert();
        assert!(tab.alert().is_none());
    }
    assert_eq!(saved.names(), ["One", "Two", "Three"]);
}

/// Test 14: the new file cannot be made, so the old one is not touched.
#[cfg(unix)]
#[test]
fn a_failed_export_leaves_the_old_file_whole() {
    let (_, mut tab) = three();
    let folder = folder();
    let target = folder.join("backup.json");
    fs::write(&target, "the older backup").unwrap();
    saved_support::set_mode(&folder, 0o500);
    tab.export();
    tab.saved_to(Some(target.clone()));
    saved_support::set_mode(&folder, 0o700);
    assert_eq!(fs::read_to_string(&target).unwrap(), "the older backup");
    assert_eq!(tab.alert(), Some(NOT_WRITTEN));
}

// ---- Export First ----

#[test]
fn export_first_writes_the_old_list_and_then_asks_for_the_file() {
    let (saved, mut tab) = three();
    tab.ask_import();
    assert!(tab.export_first() == Some(Request::PickSave));
    assert!(tab.question().is_none() && tab.picking());
    let backup = folder().join("backup.json");
    assert!(tab.saved_to(Some(backup.clone())) == Some(Request::PickOpen));
    assert!(tab.picking());
    assert_eq!(saved.names(), ["One", "Two", "Three"], "not replaced yet");
    tab.opened(Some(picked(file_of(&[own(9, "Nine")]).as_bytes())));
    assert_eq!(saved.disk_names(), ["Nine"]);
    assert_eq!(commands_in(&fs::read_to_string(backup).unwrap()).len(), 3);
}

/// A cancelled or failed export ends the import, and a later export does not restart it.
#[test]
fn a_cancelled_or_failed_export_first_ends_the_import() {
    for target in [None, Some(folder())] {
        let (saved, mut tab) = three();
        let before = saved.disk_bytes();
        let failed = target.is_some();
        tab.ask_import();
        tab.export_first();
        assert!(tab.saved_to(target).is_none());
        assert!(!tab.picking() && tab.question().is_none());
        assert_eq!(tab.alert(), failed.then_some(NOT_WRITTEN));
        assert!(saved.disk_bytes() == before);
        assert!(saved.shortcuts() == ids(&[1, 2, 3]));
        tab.dismiss_alert();
        assert!(tab.export() == Some(Request::PickSave));
        assert!(tab.saved_to(Some(folder().join("later.json"))).is_none());
    }
}

// ---- A dialog that outlives the window ----

#[test]
fn an_open_dialog_still_counts_after_the_window_closed() {
    let (saved, mut tab) = three();
    start_import(&mut tab);
    tab.close();
    assert!(tab.picking());
    tab.opened(Some(picked(file_of(&[own(9, "Nine")]).as_bytes())));
    assert_eq!(saved.disk_names(), ["Nine"]);
}

#[test]
fn a_save_dialog_still_counts_after_the_window_closed() {
    let (_, mut tab) = three();
    tab.export();
    tab.close();
    let target = folder().join("out.json");
    tab.saved_to(Some(target.clone()));
    assert_eq!(commands_in(&fs::read_to_string(target).unwrap()).len(), 3);
}

// ---- Saving has stopped ----

/// Everything that edits, tried in a run that cannot save.
fn try_to_change(tab: &mut CommandsTab) {
    tab.select(Some(0));
    tab.add();
    tab.delete_selected();
    tab.select(Some(0));
    tab.move_row(0, 2);
    tab.move_selected(true);
    tab.edit_name("changed");
    tab.edit_instruction("changed");
    tab.set_apply_instantly(true);
    tab.reset_selected();
    tab.save_now();
    tab.ask_reset_all();
    assert!(tab.question().is_none());
    tab.reset_all();
    tab.ask_import();
    assert!(tab.question().is_none());
    assert!(tab.choose_file().is_none());
    assert!(tab.export_first().is_none());
    tab.opened(Some(picked(file_of(&[own(9, "Nine")]).as_bytes())));
    tab.cancel();
}

/// What must still hold, and still work, when saving has stopped.
fn stays_as_it_is(saved: &Saved, sentence: &str) {
    let (mut tab, timer) = tab_on(saved);
    let before = tab.commands();
    let bytes = fs::read(saved.folder.join(FILE)).ok();
    let shortcuts = saved.preferences.get().command_shortcuts;
    assert_eq!(tab.stopped().as_deref(), Some(sentence));
    try_to_change(&mut tab);
    assert!(tab.commands() == before && saved.list() == before);
    assert!(fs::read(saved.folder.join(FILE)).ok() == bytes);
    assert!(saved.preferences.get().command_shortcuts == shortcuts);
    assert_eq!(timer.restarts.get(), 0);
    // Reading and exporting work.
    tab.select(Some(1));
    assert_eq!(tab.selected(), Some(1));
    assert!(tab.export() == Some(Request::PickSave));
    let target = folder().join("out.json");
    assert!(tab.saved_to(Some(target.clone())).is_none());
    assert!(commands_in(&fs::read_to_string(target).unwrap()) == before);
    tab.export();
    tab.saved_to(Some(folder()));
    assert_eq!(tab.alert(), Some(NOT_WRITTEN));
    tab.dismiss_alert();
    assert!(tab.alert().is_none());
    tab.close();
    assert_eq!(tab.selected(), None);
}

#[test]
fn a_file_from_a_newer_version_is_never_changed() {
    let folder = folder();
    let newer = file_of(&[own(1, "One"), own(2, "Two")]).replace("\"version\":1", "\"version\":2");
    put(&folder, FILE, newer.as_bytes());
    let saved = Saved::open_in(folder);
    saved.shortcuts_for_all();
    stays_as_it_is(
        &saved,
        "Your saved commands are from a newer version of Fix My Words. Changes won't be saved.",
    );
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_opened_is_named_and_never_changed() {
    let folder = folder();
    put(&folder, FILE, file_of(&[own(1, "One")]).as_bytes());
    saved_support::set_mode(&folder.join(FILE), 0o000);
    let saved = Saved::open_in(folder.clone());
    let sentence = format!(
        "Your saved commands couldn't be opened. Changes won't be saved. The file is {}.",
        folder.join(FILE).display()
    );
    stays_as_it_is(&saved, &sentence);
    saved_support::set_mode(&folder.join(FILE), 0o600);
    assert!(commands_in(&fs::read_to_string(folder.join(FILE)).unwrap()) == [own(1, "One")]);
}

#[test]
fn without_the_lock_nothing_is_changed() {
    let folder = folder();
    put(
        &folder,
        FILE,
        file_of(&[own(1, "One"), own(2, "Two")]).as_bytes(),
    );
    fs::create_dir(folder.join("lock")).unwrap();
    let saved = Saved::open_in(folder.clone());
    let sentence = format!(
        "Fix My Words couldn't lock its folder, so changes to your saved commands won't be saved. The file is {}.",
        folder.join(FILE).display()
    );
    stays_as_it_is(&saved, &sentence);
}

#[test]
fn a_damaged_file_that_was_repaired_does_not_stop_saving() {
    let folder = folder();
    put(&folder, FILE, b"{ nope");
    let saved = Saved::open_in(folder);
    let (mut tab, _) = tab_on(&saved);
    assert!(tab.stopped().is_none());
    tab.add();
    assert_eq!(saved.disk().len(), 6);
}
