//! The start-up message, without a screen.

use std::cell::Cell;
use std::rc::Rc;

use fix_my_words_poc::ui::NoticeWindow;
use i_slint_backend_testing::ElementHandle;
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, SharedString};

#[test]
fn it_shows_the_text_and_closes_with_the_button_return_escape_and_command_w() {
    i_slint_backend_testing::init_no_event_loop();
    let window = NoticeWindow::new().unwrap();
    let closed = Rc::new(Cell::new(0));
    let count = closed.clone();
    window.on_ok(move || count.set(count.get() + 1));
    window.set_text("Something is wrong.".into());
    window.show().unwrap();
    window
        .window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    let find = |label| ElementHandle::find_by_accessible_label(&window, label).next();
    assert!(find("Something is wrong.").is_some());

    find("OK").unwrap().invoke_accessible_default_action();
    assert_eq!(closed.get(), 1);
    let press = |text: SharedString| {
        window
            .window()
            .dispatch_event(WindowEvent::KeyPressed { text })
    };
    let release = |text: SharedString| {
        window
            .window()
            .dispatch_event(WindowEvent::KeyReleased { text })
    };
    press(Key::Return.into());
    assert_eq!(closed.get(), 2);
    press(Key::Escape.into());
    assert_eq!(closed.get(), 3);
    press("w".into());
    assert_eq!(closed.get(), 3, "a letter alone closes nothing");
    // Slint calls the Mac's Command key Control.
    press(Key::Control.into());
    press("w".into());
    release(Key::Control.into());
    assert_eq!(closed.get(), 4);
}
