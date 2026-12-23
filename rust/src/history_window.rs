//! Joins the History window, and the history part of Settings, to the rules in `history`. Both work on any
//! window of their kind, so a test needs no app and no screen.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::core::commands::shown_name;
use crate::history::{self, History, HistoryList, HistorySwitch, Question, Side};
use crate::platform;
use crate::ui::{HistoryRow, HistoryWindow, SettingsWindow};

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
        window: &HistoryWindow,
        history: Arc<History>,
        copy: impl Fn(&str) + 'static,
    ) -> Rc<HistoryScreen> {
        let screen = Rc::new(HistoryScreen {
            window: window.as_weak(),
            list: RefCell::new(HistoryList::new(history)),
            copy: Box::new(copy),
        });
        // The window holds these, so they must not hold the screen.
        let weak = Rc::downgrade(&screen);
        window.on_search_edited(move |text| {
            if let Some(screen) = weak.upgrade() {
                screen.list.borrow_mut().set_search(&text);
                screen.fill();
            }
        });
        let weak = Rc::downgrade(&screen);
        window.on_copy_original(move |row| copy_row(&weak, row, Side::Original));
        let weak = Rc::downgrade(&screen);
        window.on_copy_result(move |row| copy_row(&weak, row, Side::Result));
        window.set_search("".into());
        screen.fill();
        screen
    }

    /// Reads the fixes again, so that one made or cleared while the window is open shows.
    pub fn refresh(&self) {
        self.list.borrow_mut().refresh();
        self.fill();
    }

    fn fill(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let list = self.list.borrow();
        let rows = list.rows().into_iter().map(|entry| HistoryRow {
            name: shown_name(&entry.command_name).into(),
            time: platform::short_date(entry.date).into(),
            original: entry.original.as_str().into(),
            result: entry.result.as_str().into(),
        });
        window.set_rows(ModelRc::new(VecModel::from_iter(rows)));
        window.set_empty_line(list.empty_line().unwrap_or_default().into());
        window.set_problem(list.problem_line().unwrap_or_default().into());
    }
}

fn copy_row(screen: &Weak<HistoryScreen>, row: i32, side: Side) {
    let Some(screen) = screen.upgrade() else {
        return;
    };
    let text = usize::try_from(row)
        .ok()
        .and_then(|row| screen.list.borrow().text(row, side).map(String::from));
    if let Some(text) = text {
        (screen.copy)(&text);
    }
}

/// Fills the history properties of a Settings window and answers its callbacks.
pub struct SwitchScreen {
    window: slint::Weak<SettingsWindow>,
    switch: RefCell<HistorySwitch>,
}

impl SwitchScreen {
    /// Connects and fills. `history-shown` follows `history::AVAILABLE`.
    pub fn new(window: &SettingsWindow, switch: HistorySwitch) -> Rc<SwitchScreen> {
        let screen = Rc::new(SwitchScreen {
            window: window.as_weak(),
            switch: RefCell::new(switch),
        });
        fn on(
            screen: &Rc<SwitchScreen>,
            step: impl Fn(&mut HistorySwitch) + 'static,
        ) -> impl Fn() + 'static {
            let screen = Rc::downgrade(screen);
            move || {
                if let Some(screen) = screen.upgrade() {
                    step(&mut screen.switch.borrow_mut());
                    screen.refresh();
                }
            }
        }
        let weak = Rc::downgrade(&screen);
        window.on_history_toggled(move |turned_on| {
            if let Some(screen) = weak.upgrade() {
                screen.switch.borrow_mut().turn(turned_on);
                screen.refresh();
            }
        });
        window.on_history_clear(on(&screen, HistorySwitch::ask_clear));
        window.on_history_confirmed(on(&screen, HistorySwitch::confirm));
        window.on_history_cancelled(on(&screen, HistorySwitch::cancel));
        window.on_history_alert_closed(on(&screen, HistorySwitch::close_alert));
        window.set_history_shown(history::AVAILABLE);
        screen.refresh();
        screen
    }

    /// Fills again, for Settings opening.
    pub fn refresh(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let switch = self.switch.borrow();
        let question = switch.question();
        let words = |word: fn(Question) -> &'static str| question.map(word).unwrap_or_default();
        window.set_history_on(switch.is_on());
        window.set_history_question_yes(words(Question::yes).into());
        window.set_history_question_no(words(Question::no).into());
        // Last: the title makes the card.
        window.set_history_question_title(words(Question::title).into());
        window.set_history_alert(switch.alert().unwrap_or_default().into());
    }

    /// Settings closes: an open question is cancelled and the alert forgotten.
    pub fn close(&self) {
        {
            let mut switch = self.switch.borrow_mut();
            switch.cancel();
            switch.close_alert();
        }
        self.refresh();
    }
}
