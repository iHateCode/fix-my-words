//! The history in the running app: the window, made when it opens and dropped when it closes.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use slint::{CloseRequestResponse, ComponentHandle};

use super::{App, bring_up};
use crate::history::{History, copy_kept};
use crate::history_window::HistoryScreen;
use crate::ui::HistoryWindow;
use crate::{log, platform};

/// The window that is open, and what fills it.
pub(super) type Open = (HistoryWindow, Rc<HistoryScreen>);

/// A new window, filled and connected. The caller shows it.
fn make(history: Arc<History>, in_use: Arc<AtomicBool>) -> Result<Open, slint::PlatformError> {
    let window = HistoryWindow::new()?;
    let desktop = platform::desktop();
    let screen = HistoryScreen::new(&window, history, move |text| {
        if !copy_kept(&*desktop, &in_use, text) {
            log::event("history_not_copied", &[]);
        }
    });
    window.on_close_wanted(close);
    window.window().on_close_requested(|| {
        close();
        CloseRequestResponse::HideWindow
    });
    Ok((window, screen))
}

/// Later, because the window cannot be dropped inside its own callback.
fn close() {
    let _ = slint::invoke_from_event_loop(|| {
        let open = super::app().and_then(|app| app.history_window.borrow_mut().take());
        if let Some((window, _)) = open {
            let _ = window.hide();
        }
    });
}

impl App {
    pub(super) fn open_history(&self) {
        let mut open = self.history_window.borrow_mut();
        match &*open {
            Some((_, screen)) => screen.refresh(),
            None => match make(self.history.clone(), self.in_use.clone()) {
                Ok(made) => *open = Some(made),
                Err(_) => return log::event("window_show_failed", &[]),
            },
        }
        if let Some((window, _)) = &*open {
            bring_up(window);
            window.invoke_take_keys();
        }
    }

    /// A fix was added or the history cleared, perhaps while the window is open.
    pub(super) fn refresh_history(&self) {
        if let Some((_, screen)) = &*self.history_window.borrow() {
            screen.refresh();
        }
    }
}
