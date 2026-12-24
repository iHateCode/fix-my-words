//! A small window for something the person must know at start.

use std::cell::RefCell;

use slint::{CloseRequestResponse, ComponentHandle, PlatformError};

use crate::core::document::Document;
use crate::platform;
use crate::store::{self, Kept, Store};
use crate::ui::NoticeWindow;

thread_local! {
    static OPEN: RefCell<Option<NoticeWindow>> = const { RefCell::new(None) };
}

/// Says what is wrong with a saved file. None: all is well.
pub(super) fn problem<T: Document>(kept: &Kept<T>, store: &Store) -> Option<String> {
    let mut text = store::message::<T>(kept.problem()?, store.folder());
    if let Some(note) = kept.get().note() {
        text = format!("{text} {note}");
    }
    Some(text)
}

/// `then` runs once the person has closed the window. The window comes to the front without the keyboard:
/// it can open while the person types elsewhere, and a key meant for that app must not close it unread.
pub(super) fn show(text: &str, then: fn()) -> Result<(), PlatformError> {
    let window = platform::as_panel(NoticeWindow::new)?;
    window.set_text(text.into());
    window.on_ok(move || close(then));
    window.window().on_close_requested(move || {
        close(then);
        CloseRequestResponse::HideWindow
    });
    platform::show_without_keyboard(window.window())?;
    OPEN.with(|open| *open.borrow_mut() = Some(window));
    // From the loop: at start, the system's window does not exist before the loop runs. Without a loop
    // there is nothing to do.
    let _ = slint::invoke_from_event_loop(|| {
        OPEN.with(|open| {
            if let Some(window) = open.borrow().as_ref() {
                platform::show_over_full_screen(window.window());
            }
        });
    });
    Ok(())
}

/// Later, because the window cannot be dropped inside its own callback.
fn close(then: fn()) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(window) = OPEN.with(|open| open.borrow_mut().take()) {
            let _ = window.hide();
            then();
        }
    });
}

/// For the end of the app: Slint must still be there when its windows go.
pub(super) fn drop_open() {
    OPEN.with(|open| open.borrow_mut().take());
}

#[cfg(test)]
pub(super) fn open_text() -> Option<String> {
    OPEN.with(|open| Some(open.borrow().as_ref()?.get_text().into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use slint::platform::{Platform, WindowAdapter};
    use std::rc::Rc;

    thread_local! {
        static MADE_AS_PANEL: RefCell<Vec<bool>> = const { RefCell::new(vec![]) };
    }

    struct NoScreen;

    impl Platform for NoScreen {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            MADE_AS_PANEL.with(|made| made.borrow_mut().push(platform::making_panel()));
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer))
        }
    }

    /// Only a panel refuses the keyboard until it is clicked.
    #[test]
    fn the_message_is_a_panel() {
        slint::platform::set_platform(Box::new(NoScreen)).unwrap();
        show("Something is wrong.", || {}).unwrap();
        MADE_AS_PANEL.with(|made| assert_eq!(*made.borrow(), [true]));
        drop_open();
    }
}
