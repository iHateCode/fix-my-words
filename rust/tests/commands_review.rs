//! The rules behind the review's findings on the Commands tab.

use std::rc::Rc;
use std::time::Duration;

use fix_my_words_poc::commands_tab::{CommandsTab, Request, SaveTimer};
use fix_my_words_poc::list::ListScreen;
use fix_my_words_poc::ui::PanelWindow;
use slint::Model;

#[allow(dead_code)]
mod commands_support;
#[allow(dead_code)]
mod saved_support;
use commands_support::*;

struct NoTimer;
impl SaveTimer for NoTimer {
    fn restart(&self) {}
    fn stop(&self) {}
}

fn tab(saved: &Saved) -> CommandsTab {
    CommandsTab::new(
        saved.commands.clone(),
        saved.preferences.clone(),
        Some(saved.folder.clone()),
        Box::new(NoTimer),
    )
}

fn tries_every_edit(tab: &mut CommandsTab) {
    tab.select(Some(0));
    tab.add();
    tab.edit_name("Changed");
    tab.edit_instruction("Changed");
    tab.set_apply_instantly(true);
    tab.move_row(0, 3);
    tab.move_selected(true);
    tab.delete_selected();
    tab.reset_all();
    tab.ask_reset_all();
    assert!(tab.question().is_none());
}

#[test]
fn no_edit_while_an_import_is_under_way() {
    let saved = Saved::three();
    let before = saved.list();
    let mut tab = tab(&saved);

    tab.ask_import();
    assert_eq!(tab.export_first(), Some(Request::PickSave));
    tries_every_edit(&mut tab);
    assert_eq!(tab.saved_to(Some(picked(b""))), Some(Request::PickOpen));
    tries_every_edit(&mut tab);
    assert!(saved.list() == before);
    tab.opened(None);
    tab.add();
    assert_eq!(saved.list().len(), 4);

    tab.ask_import();
    assert_eq!(tab.choose_file(), Some(Request::PickOpen));
    tries_every_edit(&mut tab);
    assert_eq!(saved.list().len(), 4);
}

#[test]
fn a_plain_export_blocks_no_edit() {
    let saved = Saved::three();
    let mut tab = tab(&saved);
    assert_eq!(tab.export(), Some(Request::PickSave));
    tab.add();
    assert_eq!(saved.list().len(), 4);
}

#[test]
fn a_repeated_id_in_an_import_gets_a_new_one_and_the_first_keeps_its_shortcut() {
    let saved = Saved::three();
    saved.shortcuts_for_all();
    let mut tab = tab(&saved);
    let file = file_of(&[own(1, "First"), own(1, "Copy"), own(1, "Another copy")]);
    tab.ask_import();
    tab.choose_file();
    tab.opened(Some(picked(file.as_bytes())));
    let list = saved.disk();
    assert!(list[0].id == own(1, "").id);
    assert!(list[1].id != list[0].id && list[2].id != list[0].id && list[2].id != list[1].id);
    assert_eq!(saved.shortcuts(), [own(1, "").id]);
}

#[test]
fn the_new_ids_of_the_apps_own_file_are_written_with_the_next_save() {
    let saved = Saved::with(&[own(1, "First"), own(1, "Copy")]);
    assert!(saved.commands.problem().is_none());
    let ids: Vec<_> = saved.list().iter().map(|c| c.id).collect();
    assert_ne!(ids[0], ids[1]);
    assert_eq!(
        saved.disk()[1].id,
        ids[0],
        "nothing is written for it alone"
    );
    let mut tab = tab(&saved);
    tab.add();
    assert_eq!(saved.disk()[1].id, ids[1]);
}

#[test]
fn a_long_name_is_shortened_in_the_sentence() {
    let saved = Saved::three();
    let mut long = own(9, &"a\n".repeat(5_000));
    long.instruction = "x".repeat(4_001);
    let mut tab = tab(&saved);
    tab.ask_import();
    tab.choose_file();
    tab.opened(Some(picked(file_of(&[long]).as_bytes())));
    let alert = tab.alert().expect("refused");
    assert!(
        alert.contains(&format!("“{}…”", "a ".repeat(30))),
        "{alert}"
    );
}

#[test]
fn a_line_break_in_a_name_is_a_space_in_the_shortcut_list() {
    i_slint_backend_testing::init_no_event_loop();
    let panel = PanelWindow::new().unwrap();
    let list = ListScreen::new(&panel, |_| {});
    list.open(vec![own(1, "One\r\nTwo\u{2028}Three")]);
    let rows = Rc::new(panel.get_rows());
    assert_eq!(rows.row_data(0).unwrap().name, "One Two Three");
}

/// Opening a pipe waits for a writer, on the window thread, for ever.
#[cfg(unix)]
#[test]
fn a_pipe_is_refused_without_being_opened() {
    let (done, answer) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let saved = Saved::three();
        let pipe = saved.folder.join("pipe.json");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.expect("mkfifo").success());
        let mut tab = tab(&saved);
        tab.ask_import();
        tab.choose_file();
        tab.opened(Some(pipe));
        done.send(tab.alert().map(String::from)).unwrap();
    });
    let alert = answer.recv_timeout(Duration::from_secs(10));
    assert_eq!(
        alert.expect("the pipe was opened").as_deref(),
        Some(NOT_OURS)
    );
}
