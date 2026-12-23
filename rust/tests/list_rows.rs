//! The rows of the command list: only those that show are made, the chosen one stays in view, and a click
//! picks. Also that a Return still held down does not accept a review.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use fix_my_words_poc::core::commands::{CommandId, FixCommand, built_in};
use fix_my_words_poc::list::ListScreen;
use fix_my_words_poc::ui::{PanelKind, PanelWindow};
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, SharedString};

struct Rig {
    panel: PanelWindow,
    _list: Rc<ListScreen>,
    picked: Rc<RefCell<Vec<CommandId>>>,
}

fn id(number: u128) -> CommandId {
    CommandId(uuid::Uuid::from_u128(number))
}

fn open(count: u128) -> Rig {
    i_slint_backend_testing::init_no_event_loop();
    let panel = PanelWindow::new().unwrap();
    panel.set_wanted_width(280.);
    let picked: Rc<RefCell<Vec<CommandId>>> = Rc::default();
    let note = picked.clone();
    let list = ListScreen::new(&panel, move |id| note.borrow_mut().push(id));
    let commands = (1..=count).map(|number| FixCommand {
        id: id(number),
        name: format!("Command {number}."),
        ..built_in().swap_remove(0)
    });
    list.open(commands.collect());
    panel.show().unwrap();
    let height = panel.get_wanted_height().min(panel.get_largest_height());
    let window = panel.window();
    window.set_size(slint::LogicalSize::new(280., height));
    window.dispatch_event(WindowEvent::WindowActiveChanged(true));
    Rig {
        panel,
        _list: list,
        picked,
    }
}

impl Rig {
    fn rows(&self) -> Vec<ElementHandle> {
        ElementQuery::from_root(&self.panel)
            .match_accessible_role(AccessibleRole::ListItem)
            .find_all()
    }

    fn press(&self, key: impl Into<SharedString>) {
        let window = self.panel.window();
        window.dispatch_event(WindowEvent::KeyPressed { text: key.into() });
    }

    fn chosen_top(&self) -> f32 {
        let rows = self.rows();
        let chosen = rows
            .iter()
            .find(|row| row.accessible_item_selected() == Some(true));
        chosen.expect("a chosen row").absolute_position().y
    }

    /// The whole of the chosen row is inside the panel.
    fn chosen_shows(&self, name: &str) -> bool {
        let chosen = self
            .rows()
            .into_iter()
            .find(|row| row.accessible_item_selected() == Some(true));
        chosen.is_some_and(|row| {
            let top = row.absolute_position().y;
            row.accessible_label().as_deref() == Some(name)
                && top >= 60.
                && top + row.size().height <= self.panel.get_largest_height()
        })
    }
}

#[test]
fn a_long_list_makes_only_the_rows_that_show_and_keeps_the_chosen_one_in_view() {
    let rig = open(500);
    assert!(rig.panel.get_wanted_height() <= rig.panel.get_largest_height());
    assert!((10..30).contains(&rig.rows().len()), "{}", rig.rows().len());
    assert!(rig.chosen_shows("Command 1."));
    for number in 2..=40 {
        rig.press(Key::DownArrow);
        assert!(rig.chosen_shows(&format!("Command {number}.")), "{number}");
    }
    assert!(rig.rows().len() < 30);
    // The first press of Up moves the choice, not the list behind it.
    let (bottom, first) = (rig.chosen_top(), rig.rows()[0].accessible_label());
    rig.press(Key::UpArrow);
    assert!(rig.chosen_top() < bottom);
    assert_eq!(rig.rows()[0].accessible_label(), first);
    for number in (1..39).rev() {
        rig.press(Key::UpArrow);
        assert!(rig.chosen_shows(&format!("Command {number}.")), "{number}");
    }
}

#[test]
fn a_search_scrolls_back_to_the_first_row() {
    let rig = open(500);
    for _ in 0..100 {
        rig.press(Key::DownArrow);
    }
    rig.press("c");
    assert!(rig.chosen_shows("Command 1."));
}

#[test]
fn a_click_picks_the_row_under_it() {
    let rig = open(5);
    let row = rig.rows().swap_remove(2);
    let (at, size) = (row.absolute_position(), row.size());
    let position = slint::LogicalPosition::new(at.x + size.width / 2., at.y + 8.);
    let button = PointerEventButton::Left;
    let window = rig.panel.window();
    window.dispatch_event(WindowEvent::PointerPressed { position, button });
    window.dispatch_event(WindowEvent::PointerReleased { position, button });
    assert!(*rig.picked.borrow() == [id(3)]);
}

#[test]
fn a_return_still_held_from_the_list_does_not_accept_the_review() {
    let rig = open(5);
    let replaced = Rc::new(RefCell::new(0));
    let note = replaced.clone();
    rig.panel.on_replace(move || *note.borrow_mut() += 1);
    rig.press(Key::Return);
    assert!(*rig.picked.borrow() == [id(1)]);
    rig.panel.set_kind(PanelKind::Review);
    rig.panel.invoke_take_keys();
    let text: SharedString = Key::Return.into();
    let held = WindowEvent::KeyPressRepeated { text: text.clone() };
    rig.panel.window().dispatch_event(held);
    assert_eq!(*replaced.borrow(), 0);
    let window = rig.panel.window();
    window.dispatch_event(WindowEvent::KeyReleased { text });
    rig.press(Key::Return);
    assert_eq!(*replaced.borrow(), 1);
}

#[test]
fn a_search_that_leaves_fewer_rows_asks_for_a_lower_panel_and_typing_goes_on() {
    let rig = open(5);
    let resized = Rc::new(RefCell::new(0));
    let note = resized.clone();
    rig.panel.on_resized(move || *note.borrow_mut() += 1);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
    *resized.borrow_mut() = 0;
    let before = rig.panel.get_wanted_height();
    rig.press("z");
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(1));
    assert!(rig.panel.get_wanted_height() < before);
    assert_eq!(*resized.borrow(), 1);
    // The app gives the panel its keys again each time it changes the size.
    rig.panel.invoke_take_keys();
    rig.press("y");
    assert_eq!(rig.panel.get_search(), "zy");
}
