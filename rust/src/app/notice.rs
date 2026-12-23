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

/// `then` runs once the person has closed the window.
pub(super) fn show(text: &str, then: fn()) -> Result<(), PlatformError> {
    let window = NoticeWindow::new()?;
    window.set_text(text.into());
    window.on_ok(move || close(then));
    window.window().on_close_requested(move || {
        close(then);
        CloseRequestResponse::HideWindow
    });
    window.show()?;
    platform::focus_window(window.window());
    OPEN.with(|open| *open.borrow_mut() = Some(window));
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
