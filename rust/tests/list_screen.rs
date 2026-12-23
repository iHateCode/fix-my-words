//! Part 1C, test 2: the keys of the command list, through `ListScreen` on the real panel with no window.
//! As today's `CommandListView.swift`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use fix_my_words_poc::core::commands::{CommandId, FixCommand};
use fix_my_words_poc::list::ListScreen;
use fix_my_words_poc::ui::{PanelKind, PanelWindow};
use i_slint_backend_testing::ElementHandle;
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model, SharedString};

struct Rig {
    panel: PanelWindow,
    list: Rc<ListScreen>,
    picked: Rc<RefCell<Vec<CommandId>>>,
    dismissed: Rc<Cell<usize>>,
    replaced: Rc<Cell<usize>>,
}

fn id(number: usize) -> CommandId {
    CommandId(uuid::Uuid::from_u128(number as u128))
}

/// Command `n` of the list, counted from 1, has id `n`.
fn commands(names: &[&str]) -> Vec<FixCommand> {
    names
        .iter()
        .zip(1..)
        .map(|(name, number)| FixCommand {
            id: id(number),
            name: name.to_string(),
            instruction: "Do it.".into(),
            apply_instantly: false,
            built_in_id: None,
        })
        .collect()
}

const BUILT_INS: [&str; 5] = [
    "Proofread",
    "Rewrite",
    "Friendlier",
    "More professional",
    "Shorter",
];

fn open(names: &[&str]) -> Rig {
    // Slint takes its platform once on each thread, and a test may open more than one panel.
    thread_local!(static PLATFORM: () = i_slint_backend_testing::init_no_event_loop());
    PLATFORM.with(|_| {});
    let panel = PanelWindow::new().unwrap();
    let picked: Rc<RefCell<Vec<CommandId>>> = Rc::default();
    let note = picked.clone();
    let list = ListScreen::new(&panel, move |id| note.borrow_mut().push(id));
    let dismissed: Rc<Cell<usize>> = Rc::default();
    let note = dismissed.clone();
    panel.on_dismiss(move || note.set(note.get() + 1));
    let replaced: Rc<Cell<usize>> = Rc::default();
    let note = replaced.clone();
    panel.on_replace(move || note.set(note.get() + 1));
    list.open(commands(names));
    panel.show().unwrap();
    panel.window().set_size(slint::LogicalSize::new(280., 500.));
    panel
        .window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    panel.invoke_take_keys();
    Rig {
        panel,
        list,
        picked,
        dismissed,
        replaced,
    }
}

impl Rig {
    fn down(&self, text: impl Into<SharedString>) {
        let text = text.into();
        self.panel
            .window()
            .dispatch_event(WindowEvent::KeyPressed { text });
    }
    fn up(&self, text: impl Into<SharedString>) {
        let text = text.into();
        self.panel
            .window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    }
    fn key(&self, text: impl Into<SharedString>) {
        let text = text.into();
        self.down(text.clone());
        self.up(text);
    }
    fn type_text(&self, text: &str) {
        for letter in text.chars() {
            self.key(letter);
        }
    }
    /// (number, name) of each row shown.
    fn rows(&self) -> Vec<(String, String)> {
        self.panel
            .get_rows()
            .iter()
            .map(|row| (row.number.to_string(), row.name.to_string()))
            .collect()
    }
    fn chosen(&self) -> i32 {
        self.panel.get_chosen()
    }
    fn search(&self) -> String {
        self.panel.get_search().to_string()
    }
    fn picked(&self) -> Vec<CommandId> {
        std::mem::take(&mut self.picked.borrow_mut())
    }
    fn shows_nothing_found(&self) -> bool {
        ElementHandle::find_by_accessible_label(&self.panel, "No matching command")
            .next()
            .is_some()
    }
}

fn row(number: &str, name: &str) -> (String, String) {
    (number.into(), name.into())
}

#[test]
fn it_opens_as_the_list_with_an_empty_search_and_the_first_row_chosen() {
    let rig = open(&BUILT_INS);
    assert!(rig.panel.get_kind() == PanelKind::List);
    assert_eq!(rig.panel.get_heading(), "Fix My Words");
    let expected: Vec<_> = ["1", "2", "3", "4", "5"]
        .iter()
        .zip(BUILT_INS)
        .map(|(number, name)| row(number, name))
        .collect();
    assert_eq!(rig.rows(), expected);
    assert_eq!((rig.search().as_str(), rig.chosen()), ("", 0));
    assert!(!rig.shows_nothing_found());
}

#[test]
fn a_number_key_picks_that_command_and_is_not_typed() {
    let rig = open(&BUILT_INS);
    for number in 1..=5 {
        rig.key(number.to_string().as_str());
        assert_eq!(rig.picked(), [id(number)], "{number}");
    }
    assert_eq!(rig.search(), "");
}

#[test]
fn nine_commands_have_a_number_and_the_tenth_has_none() {
    let rig = open(&["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"]);
    let numbers: Vec<String> = rig.rows().into_iter().map(|row| row.0).collect();
    assert_eq!(numbers, ["1", "2", "3", "4", "5", "6", "7", "8", "9", ""]);
    rig.key("9");
    assert_eq!(rig.picked(), [id(9)]);
}

/// A digit with no command behind it goes to the search box, as on the Mac.
#[test]
fn a_digit_with_no_command_is_typed() {
    let rig = open(&BUILT_INS);
    rig.key("6");
    assert_eq!(rig.search(), "6");
    rig.key("0");
    assert_eq!(rig.search(), "60");
    assert_eq!(rig.picked(), []);
}

/// On a Mac, Slint reports Command as `Control` and Control as `Meta`.
#[test]
fn a_digit_with_command_control_or_option_picks_nothing() {
    for modifier in [Key::Control, Key::Meta, Key::Alt] {
        let rig = open(&BUILT_INS);
        rig.down(modifier);
        rig.key("2");
        rig.up(modifier);
        assert_eq!(rig.picked(), [], "{modifier:?}");
    }
}

#[test]
fn the_arrows_move_and_stop_at_the_ends_and_return_picks() {
    let rig = open(&BUILT_INS);
    rig.key(Key::UpArrow);
    assert_eq!(rig.chosen(), 0);
    for expected in [1, 2, 3, 4, 4, 4] {
        rig.key(Key::DownArrow);
        assert_eq!(rig.chosen(), expected);
    }
    rig.key(Key::UpArrow);
    assert_eq!(rig.chosen(), 3);
    rig.key(Key::Return);
    assert_eq!(rig.picked(), [id(4)]);
}

#[test]
fn typing_searches_and_moves_the_choice_back_to_the_first_row() {
    let rig = open(&BUILT_INS);
    rig.key(Key::DownArrow);
    rig.key(Key::DownArrow);
    rig.type_text("RE");
    assert_eq!(rig.search(), "RE");
    let found = [
        row("1", "Proofread"),
        row("2", "Rewrite"),
        row("4", "More professional"),
    ];
    // "Proofread", "Rewrite" and "More professional" hold "re", whatever the capitals.
    assert_eq!(
        rig.rows(),
        [found[0].clone(), found[1].clone(), found[2].clone()]
    );
    assert_eq!(rig.chosen(), 0);
    rig.key(Key::DownArrow);
    rig.key(Key::DownArrow);
    rig.key(Key::DownArrow);
    assert_eq!(rig.chosen(), 2, "past the last row shown");
    // Return counts in the rows shown.
    rig.key(Key::Return);
    assert_eq!(rig.picked(), [id(4)]);
    // And so does a click.
    rig.panel.invoke_pick_row(1);
    assert_eq!(rig.picked(), [id(2)]);
}

#[test]
fn a_number_picks_from_the_whole_list_even_while_the_search_hides_the_row() {
    let rig = open(&BUILT_INS);
    rig.type_text("short");
    assert_eq!(rig.rows(), [row("5", "Shorter")]);
    rig.key("2");
    assert_eq!(rig.picked(), [id(2)]);
    assert_eq!(rig.search(), "short");
    assert!(rig.panel.invoke_pick_number(1));
    assert_eq!(rig.picked(), [id(1)]);
    assert!(!rig.panel.invoke_pick_number(6));
    assert_eq!(rig.picked(), []);
}

#[test]
fn a_search_that_finds_nothing_says_so_and_return_does_nothing() {
    let rig = open(&BUILT_INS);
    rig.type_text("zzz");
    assert_eq!(rig.rows(), []);
    assert!(rig.shows_nothing_found());
    rig.key(Key::DownArrow);
    rig.key(Key::UpArrow);
    rig.key(Key::Return);
    assert_eq!(rig.picked(), []);
    // The panel's own Return, which replaces text, is not reached either.
    assert_eq!(rig.replaced.get(), 0);
}

#[test]
fn esc_dismisses() {
    let rig = open(&BUILT_INS);
    rig.key(Key::Escape);
    assert_eq!(rig.dismissed.get(), 1);
    assert_eq!(rig.picked(), []);
}

#[test]
fn opening_again_starts_with_an_empty_search_and_the_first_row() {
    let rig = open(&BUILT_INS);
    rig.type_text("re");
    rig.key(Key::DownArrow);
    rig.list.open(commands(&["Only"]));
    assert_eq!((rig.search().as_str(), rig.chosen()), ("", 0));
    assert_eq!(rig.rows(), [row("1", "Only")]);
    rig.panel.invoke_take_keys();
    rig.key("1");
    assert_eq!(rig.picked(), [id(1)]);
}

/// The panel is one window: a review's keys must not pick from the list behind it.
#[test]
fn the_list_keys_work_only_while_the_list_shows() {
    let rig = open(&BUILT_INS);
    rig.panel.set_kind(PanelKind::Review);
    rig.panel.invoke_take_keys();
    rig.key("1");
    rig.key(Key::DownArrow);
    assert_eq!(rig.picked(), []);
    assert_eq!(rig.chosen(), 0);
    rig.key(Key::Return);
    assert_eq!(rig.picked(), []);
    assert_eq!(rig.replaced.get(), 1);
}
