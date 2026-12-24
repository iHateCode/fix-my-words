//! Piece 2, test 10: Cmd+C, Return and Esc in the real panel with no window, filled by `PanelText`. Also
//! what the panel then holds: both texts, the spoken label and the marks as Slint lays the letters out.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use fix_my_words_poc::changes::PanelText;
use fix_my_words_poc::types::*;
use fix_my_words_poc::ui::{ChangeMark, PanelKind, PanelWindow};
use i_slint_backend_testing::{ElementHandle, mock_elapsed_time};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model, SharedString};

use DiffKind::{Added, Removed, Same};

struct Rig {
    panel: PanelWindow,
    text: Rc<PanelText>,
    parts: Rc<RefCell<Vec<String>>>,
    /// Copy, Replace, Close.
    whole: Rc<Cell<usize>>,
    replaced: Rc<Cell<usize>>,
    dismissed: Rc<Cell<usize>>,
}

fn counter() -> (Rc<Cell<usize>>, impl Fn() + 'static) {
    let count: Rc<Cell<usize>> = Rc::default();
    let note = count.clone();
    (count, move || note.set(note.get() + 1))
}

/// Lets changed properties and the layout catch up.
fn settle() {
    for _ in 0..3 {
        mock_elapsed_time(Duration::from_millis(20));
    }
}

fn spans(parts: &[(DiffKind, &str)]) -> Vec<DiffSpan> {
    parts
        .iter()
        .map(|(kind, text)| DiffSpan {
            kind: *kind,
            text: text.to_string(),
        })
        .collect()
}

/// An empty panel of this kind, with the keyboard.
fn open(kind: PanelKind) -> Rig {
    thread_local!(static PLATFORM: () = i_slint_backend_testing::init_no_event_loop());
    PLATFORM.with(|_| {});
    let panel = PanelWindow::new().unwrap();
    let parts: Rc<RefCell<Vec<String>>> = Rc::default();
    let note = parts.clone();
    let text = PanelText::new(&panel, move |part| note.borrow_mut().push(part.into()));
    let (whole, count) = counter();
    panel.on_copy(count);
    let (replaced, count) = counter();
    panel.on_replace(count);
    let (dismissed, count) = counter();
    panel.on_dismiss(count);
    panel.set_kind(kind);
    panel.set_has_copy(kind == PanelKind::Message);
    panel.set_wanted_width(840.);
    panel.show().unwrap();
    panel.window().set_size(slint::LogicalSize::new(840., 500.));
    panel
        .window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    panel.invoke_take_keys();
    Rig {
        panel,
        text,
        parts,
        whole,
        replaced,
        dismissed,
    }
}

/// A review of one swapped word.
fn review() -> Rig {
    let rig = open(PanelKind::Review);
    let changes = spans(&[
        (Same, "I "),
        (Removed, "has"),
        (Added, "have"),
        (Same, " it"),
    ]);
    rig.show(Some(&changes), Some("I have it"));
    rig
}

impl Rig {
    fn show(&self, changes: Option<&[DiffSpan]>, body: Option<&str>) {
        self.text.show(changes, body);
        settle();
    }
    fn down(&self, text: impl Into<SharedString>, repeat: bool) {
        let text = text.into();
        self.panel.window().dispatch_event(if repeat {
            WindowEvent::KeyPressRepeated { text }
        } else {
            WindowEvent::KeyPressed { text }
        });
    }
    fn up(&self, text: impl Into<SharedString>) {
        let text = text.into();
        self.panel
            .window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    }
    fn key(&self, text: impl Into<SharedString>) {
        let text = text.into();
        self.down(text.clone(), false);
        self.up(text);
    }
    /// With the Command key, which Slint reports as `Control`.
    fn command(&self, letter: &str) {
        self.down(Key::Control, false);
        self.key(letter);
        self.up(Key::Control);
    }
    /// What Cmd+C copied: the parts, and how often the whole result.
    fn copied(&self) -> (Vec<String>, usize) {
        self.command("c");
        (
            std::mem::take(&mut self.parts.borrow_mut()),
            self.whole.replace(0),
        )
    }
    fn closed(&self) -> usize {
        self.dismissed.get()
    }
    fn body_part(&self, from: usize, to: usize) -> (Vec<String>, usize) {
        self.panel.invoke_select_body(from as i32, to as i32);
        self.copied()
    }
    fn changes_part(&self, from: usize, to: usize) -> (Vec<String>, usize) {
        self.panel.invoke_select_changes(from as i32, to as i32);
        self.copied()
    }
    fn marks(&self) -> Vec<ChangeMark> {
        self.panel.get_marks().iter().collect()
    }
    fn labelled(&self, label: &str) -> bool {
        ElementHandle::find_by_accessible_label(&self.panel, label)
            .next()
            .is_some()
    }
}

fn part(text: &str) -> (Vec<String>, usize) {
    (vec![text.to_string()], 0)
}

fn whole() -> (Vec<String>, usize) {
    (vec![], 1)
}

fn nothing() -> (Vec<String>, usize) {
    (vec![], 0)
}

/// Where `words` stand in `text`.
fn find(text: &str, words: &str) -> (usize, usize) {
    let start = text.find(words).expect(words);
    (start, start + words.len())
}

// ---- Test 10 ----

#[test]
fn a_selected_part_of_new_version_is_copied_and_the_panel_stays() {
    let rig = review();
    assert_eq!(rig.body_part(2, 6), part("have"));
    assert_eq!(rig.body_part(6, 2), part("have"), "selected backwards");
    assert_eq!(rig.body_part(0, 9), part("I have it"));
    assert_eq!((rig.closed(), rig.replaced.get()), (0, 0));
}

#[test]
fn a_selected_part_of_changes_has_the_removed_words() {
    let rig = review();
    assert_eq!(rig.panel.get_changes_text(), "I hashave it");
    assert_eq!(rig.changes_part(2, 9), part("hashave"));
    assert_eq!(rig.changes_part(5, 2), part("has"));
    assert_eq!(rig.closed(), 0);
}

#[test]
fn without_a_selection_the_whole_result_is_copied_once() {
    let rig = review();
    assert_eq!(rig.copied(), whole(), "no box has the keyboard");
    assert_eq!(rig.body_part(3, 3), whole(), "an empty selection");
    assert_eq!(rig.changes_part(0, 0), whole());
    // A selection left in the other box does not count.
    rig.panel.invoke_select_changes(0, 5);
    assert_eq!(rig.body_part(1, 1), whole());
}

#[test]
fn a_capital_c_copies_too() {
    let rig = review();
    rig.panel.invoke_select_body(2, 6);
    rig.command("C");
    assert_eq!(*rig.parts.borrow(), ["have"]);
    assert_eq!(rig.whole.get(), 0);
}

#[test]
fn a_part_is_exactly_the_selected_letters() {
    let body = "  a\t👩‍👩‍👧  مرحبا بك\r\n\tend  \rlast ";
    let even = "  a\t👩‍👩‍👧  مرحبا بك\n\tend  \nlast ";
    let rig = open(PanelKind::Review);
    rig.show(None, Some(body));
    assert_eq!(rig.panel.get_body(), even);
    for words in [
        "  a",
        "\t👩‍👩‍👧  ",
        "👩‍👩‍👧",
        "مرحبا بك",
        "بك\n\tend",
        "  \nlast ",
        even,
    ] {
        let (from, to) = find(even, words);
        assert_eq!(rig.body_part(from, to), part(words), "{words:?}");
    }
}

#[test]
fn a_part_of_changes_is_exactly_the_selected_letters() {
    let rig = open(PanelKind::Review);
    let changes = spans(&[(Same, "\tx  "), (Removed, "👍🏽 مرحبا\r"), (Added, "\ny ")]);
    rig.show(Some(&changes), Some("\tx  \ny "));
    let text = "\tx  👍🏽 مرحبا\ny ";
    assert_eq!(rig.panel.get_changes_text(), text);
    for words in ["\tx  ", "👍🏽 مرحبا\ny", text] {
        let (from, to) = find(text, words);
        assert_eq!(rig.changes_part(from, to), part(words), "{words:?}");
    }
}

#[test]
fn a_refused_paste_copies_the_part_or_the_whole() {
    let rig = open(PanelKind::Message);
    rig.show(None, Some("the result"));
    assert_eq!(rig.body_part(4, 10), part("result"));
    assert_eq!(rig.closed(), 0);
    assert_eq!(rig.body_part(0, 0), whole());
}

#[test]
fn while_working_only_a_selected_part_is_copied() {
    let rig = open(PanelKind::Working);
    rig.show(None, Some("so far"));
    assert_eq!(rig.copied(), nothing());
    assert_eq!(rig.body_part(0, 2), part("so"));
    assert_eq!(rig.body_part(2, 2), nothing());
    assert_eq!(rig.closed(), 0);
}

#[test]
fn a_box_whose_text_stays_the_same_keeps_its_selection() {
    let rig = open(PanelKind::Working);
    rig.show(None, Some("so far"));
    rig.panel.invoke_select_body(0, 2);
    rig.show(None, Some("so far"));
    assert_eq!(rig.copied(), part("so"));
}

// ---- The boxes are read only, and Return and Esc work in them ----

#[test]
fn keys_do_not_change_the_text_of_a_box() {
    let rig = review();
    for in_changes in [false, true] {
        if in_changes {
            rig.panel.invoke_select_changes(0, 5);
        } else {
            rig.panel.invoke_select_body(0, 4);
        }
        rig.key("z");
        rig.key(Key::Backspace);
        rig.key(Key::Delete);
        rig.command("x");
        rig.command("v");
    }
    assert_eq!(rig.body_part(0, 9), part("I have it"));
    assert_eq!(rig.changes_part(0, 12), part("I hashave it"));
}

#[test]
fn return_replaces_and_esc_closes_while_a_box_has_the_keyboard() {
    let rig = review();
    rig.panel.invoke_select_body(2, 6);
    rig.key(Key::Return);
    assert_eq!((rig.replaced.get(), rig.closed()), (1, 0));
    rig.panel.invoke_select_changes(2, 5);
    rig.key(Key::Return);
    assert_eq!((rig.replaced.get(), rig.closed()), (2, 0));
    rig.key(Key::Escape);
    rig.panel.invoke_select_body(0, 0);
    rig.key(Key::Escape);
    assert_eq!((rig.replaced.get(), rig.closed()), (2, 2));
}

#[test]
fn a_held_return_replaces_nothing_from_a_box() {
    let rig = review();
    rig.panel.invoke_select_body(0, 4);
    rig.down(Key::Return, true);
    assert_eq!(rig.replaced.get(), 0);
}

#[test]
fn return_does_nothing_outside_a_review() {
    for kind in [PanelKind::Working, PanelKind::Message] {
        let rig = open(kind);
        rig.show(None, Some("text"));
        rig.panel.invoke_select_body(0, 4);
        rig.key(Key::Return);
        assert_eq!((rig.replaced.get(), rig.whole.get()), (0, 0));
        rig.key(Key::Escape);
        assert_eq!(rig.closed(), 1);
    }
}

// ---- What the panel holds after `show` ----

#[test]
fn show_fills_the_boxes_and_takes_them_away() {
    let rig = review();
    assert!(rig.panel.get_has_changes() && rig.panel.get_has_body());
    assert_eq!(rig.panel.get_body(), "I have it");
    assert_eq!(rig.panel.get_changes_spoken(), "I [-has-]{+have+} it");
    rig.show(None, Some("only"));
    assert!(!rig.panel.get_has_changes() && rig.panel.get_has_body());
    assert_eq!(rig.panel.get_body(), "only");
    assert!(rig.marks().is_empty());
    rig.show(None, None);
    assert!(!rig.panel.get_has_changes() && !rig.panel.get_has_body());
}

#[test]
fn a_screen_reader_is_told_the_changes_in_the_label() {
    let rig = review();
    assert!(rig.labelled("Changes: I [-has-]{+have+} it"));
}

#[test]
fn the_line_to_reach_the_panel_shows_only_when_there_is_one() {
    let rig = open(PanelKind::Message);
    let line = "Press ⌘⇧W to go to this panel.";
    assert!(!rig.labelled(line));
    rig.panel.set_go_to(line.into());
    settle();
    assert!(rig.labelled(line));
}

// ---- The marks, with letters as Slint draws them ----

#[test]
fn a_swapped_word_is_marked_removed_then_added_side_by_side() {
    let rig = review();
    let marks = rig.marks();
    assert_eq!(marks.len(), 2);
    let (removed, added) = (&marks[0], &marks[1]);
    assert!(!removed.added && added.added);
    assert!(removed.x > 0. && removed.width > 0. && removed.height > 0.);
    assert_eq!(removed.y, added.y);
    assert!((added.x - (removed.x + removed.width)).abs() < 1.);
}

#[test]
fn a_long_change_is_marked_on_each_line_it_wraps_to() {
    let rig = open(PanelKind::Review);
    let long = "several words that wrap ".repeat(12);
    rig.show(Some(&spans(&[(Added, &long)])), Some(&long));
    let marks = rig.marks();
    assert!(marks.len() > 2, "{}", marks.len());
    for pair in marks.windows(2) {
        assert!(pair[1].y >= pair[0].y + pair[0].height - 0.5);
    }
    // The box is half of the panel at most.
    for mark in marks {
        assert!(mark.x >= 0. && mark.width > 0. && mark.x + mark.width <= 420.);
    }
}

#[test]
fn right_to_left_and_later_lines_are_marked() {
    let rig = open(PanelKind::Review);
    let changes = spans(&[(Same, "one\n"), (Removed, "مرحبا"), (Added, "שלום")]);
    rig.show(Some(&changes), Some("one\nשלום"));
    let marks = rig.marks();
    assert!(marks.iter().any(|mark| mark.added));
    assert!(marks.iter().any(|mark| !mark.added));
    for mark in marks {
        // Below the first line.
        assert!(mark.y > 0. && mark.width > 0. && mark.x >= 0. && mark.x + mark.width <= 420.);
    }
}

#[test]
fn new_changes_move_the_marks() {
    let rig = review();
    let first = rig.marks()[0].x;
    let changes = spans(&[(Same, "a much longer start "), (Added, "x")]);
    rig.show(Some(&changes), Some("a much longer start x"));
    let marks = rig.marks();
    assert_eq!(marks.len(), 1);
    assert!(marks[0].added && marks[0].x > first);
}
