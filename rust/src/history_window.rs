//! Joins the History window, and the history part of Settings, to the rules in `history`. Both work on any
//! window of their kind, so a test needs no app and no screen.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use crate::history::{History, HistoryList, HistorySwitch};
use crate::ui::{HistoryWindow, SettingsWindow};

/// Fills a History window and answers its search and Copy. It holds the fixes, so the app drops it when
/// the window closes. `close-wanted` is the app's to answer.
pub struct HistoryScreen {
    window: slint::Weak<HistoryWindow>,
    list: RefCell<HistoryList>,
    copy: Box<dyn Fn(&str)>,
}

impl HistoryScreen {
    /// Connects and fills the window, rows with the system's short date. `copy` gets the whole text of the
    /// Copy button that was pressed.
    pub fn new(
        _window: &HistoryWindow,
        _history: Arc<History>,
        _copy: impl Fn(&str) + 'static,
    ) -> Rc<HistoryScreen> {
        todo!()
    }

    /// Reads the fixes again, so that one made or cleared while the window is open shows.
    pub fn refresh(&self) {
        todo!()
    }
}

/// Fills the history properties of a Settings window and answers its callbacks.
pub struct SwitchScreen {
    window: slint::Weak<SettingsWindow>,
    switch: RefCell<HistorySwitch>,
}

impl SwitchScreen {
    /// Connects and fills. `history-shown` follows `history::AVAILABLE`.
    pub fn new(_window: &SettingsWindow, _switch: HistorySwitch) -> Rc<SwitchScreen> {
        todo!()
    }

    /// Fills again, for Settings opening.
    pub fn refresh(&self) {
        todo!()
    }

    /// Settings closes: an open question is cancelled and the alert forgotten.
    pub fn close(&self) {
        todo!()
    }
}
