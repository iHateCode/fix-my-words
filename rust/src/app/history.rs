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

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::sync::Mutex;

    use slint::platform::WindowEvent;
    use slint::{Model, Timer};
    use tokio::sync::mpsc::unbounded_channel;

    use super::*;
    use crate::app::keyboard::KeptKeyboard;
    use crate::app::tray;
    use crate::app::{APP, close_together, commands, start};
    use crate::controller::Keeper;
    use crate::core::resources;
    use crate::history::HistorySwitch;
    use crate::history_window::SwitchScreen;
    use crate::key_store::SystemKeyStore;
    use crate::list::ListScreen;
    use crate::settings::{Keep, Settings};
    use crate::settings_window::SettingsScreen;
    use crate::store::{Kept, Store};
    use crate::types::Rect;
    use crate::ui::{AboutWindow, CommandsQuestion, PanelWindow};

    /// The app without its tray, shortcut and worker, over a new folder. The saved key is never read:
    /// that happens when Settings opens, and it is not opened here.
    fn app() -> Rc<App> {
        let folder = std::env::temp_dir().join(format!("fmw-app-{}", uuid::Uuid::new_v4()));
        let store = Arc::new(Store::open(Some(folder)).unwrap());
        let preferences = Arc::new(Kept::open(store.clone()));
        let commands_file = Arc::new(Kept::open(store.clone()));
        let history = Arc::new(History::open(store, preferences.clone()));
        let keep = Keep {
            preferences: preferences.clone(),
            models: Arc::new(Mutex::new(resources::models())),
        };
        let settings = Settings::new(SystemKeyStore, true, keep);
        let settings = SettingsScreen::new(settings, |_| {}, || {}).unwrap();
        let shortcut_preferences = preferences.clone();
        let shortcut_commands = commands_file.clone();
        let commands_tab =
            commands::connect(settings.window(), commands_file, preferences.clone(), None);
        let history_switch = SwitchScreen::new(
            settings.window(),
            HistorySwitch::new(history.clone(), preferences),
        );
        // No manager: this test never registers a shortcut.
        let shortcuts = crate::app::shortcuts::connect(
            settings.window(),
            None,
            shortcut_preferences,
            shortcut_commands,
        );
        close_together(
            &settings,
            commands_tab.clone(),
            history_switch.clone(),
            shortcuts.clone(),
        );
        // A made-up system: this test never asks the real one for anything.
        let start = start::Start::new(
            Rc::new(start::tests::Made::default()),
            settings.window(),
            None,
            Arc::new(Mutex::new(resources::models())),
            true,
            Arc::default(),
        );
        let panel = PanelWindow::new().unwrap();
        let list = ListScreen::new(&panel, |_| {});
        Rc::new(App {
            panel,
            list,
            settings,
            commands_tab,
            shortcuts,
            start,
            about: AboutWindow::new().unwrap(),
            history,
            history_switch,
            history_window: RefCell::new(None),
            commands: unbounded_channel().0,
            in_use: Arc::default(),
            at: RefCell::new(None),
            anchor: Cell::new(Rect {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
            }),
            keyboard: KeptKeyboard::default(),
            action: RefCell::new(None),
            close_timer: Timer::default(),
            settle_timer: Timer::default(),
            quit_timer: Timer::default(),
        })
    }

    /// Runs what was left for the event loop.
    fn settle() {
        slint::invoke_from_event_loop(|| {
            let _ = slint::quit_event_loop();
        })
        .unwrap();
        slint::run_event_loop_until_quit().unwrap();
    }

    fn rows(app: &App) -> usize {
        let open = app.history_window.borrow();
        open.as_ref().unwrap().0.get_rows().row_count()
    }

    /// One test, because a process has only one event loop.
    #[test]
    fn the_windows_in_the_running_app() {
        i_slint_backend_testing::init_integration_test_with_mock_time();
        let app = app();
        APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));

        // A fix made while the window is open appears in it, and opening again keeps the window.
        app.open_history();
        assert_eq!(rows(&app), 0);
        app.history.add("Proofread", "teh cat", "the cat");
        app.refresh_history();
        assert_eq!(rows(&app), 1);
        let first = app.history_window.borrow().as_ref().unwrap().1.clone();
        app.open_history();
        let again = app.history_window.borrow().as_ref().unwrap().1.clone();
        assert!(Rc::ptr_eq(&first, &again));
        drop((first, again));

        // The window's Copy holds the clipboard flag that the shortcut and the paste look at. Pressing Copy
        // here would write the real clipboard, so this counts who holds the flag.
        let held = Arc::strong_count(&app.in_use);
        app.history_window.borrow_mut().take();
        let without = Arc::strong_count(&app.in_use);
        app.open_history();
        assert_eq!((held, Arc::strong_count(&app.in_use)), (without + 1, held));

        // Closed by its button, or by Esc and Cmd+W, the window and its fixes are dropped.
        for by_key in [false, true] {
            app.open_history();
            let screen = {
                let open = app.history_window.borrow();
                let (window, screen) = open.as_ref().unwrap();
                if by_key {
                    window.invoke_close_wanted();
                } else {
                    window.window().dispatch_event(WindowEvent::CloseRequested);
                }
                Rc::downgrade(screen)
            };
            settle();
            assert!(app.history_window.borrow().is_none(), "by key: {by_key}");
            assert!(screen.upgrade().is_none(), "by key: {by_key}");
        }
        app.refresh_history(); // nothing open: nothing to do

        // Closing Settings closes both of its pages.
        let window = app.settings.window();
        window.invoke_history_clear();
        window.invoke_commands_reset_all();
        assert_ne!(window.get_history_question_title(), "");
        assert!(window.get_commands_question() != CommandsQuestion::None);
        window.window().dispatch_event(WindowEvent::CloseRequested);
        assert_eq!(window.get_history_question_title(), "");
        assert!(window.get_commands_question() == CommandsQuestion::None);

        // Closing Settings and Quit end a recording, so that the shortcuts come back.
        window.invoke_shortcut_record(false);
        assert!(window.get_shortcut_recording());
        window.window().dispatch_event(WindowEvent::CloseRequested);
        assert!(!window.get_shortcut_recording(), "closed");
        window.invoke_shortcut_record(false);
        assert!(window.get_shortcut_recording());
        app.quit();
        assert!(!window.get_shortcut_recording(), "quit");

        // A change on the Commands tab reaches the shortcuts: the recording command is deleted.
        window.invoke_command_picked(0);
        window.invoke_shortcut_record(true);
        assert!(window.get_command_shortcut_recording());
        window.invoke_command_delete();
        window.invoke_command_picked(0);
        assert!(!window.get_command_shortcut_recording(), "deleted");

        // The menu's Pause. No turn of the event loop follows, so no menu bar icon is made.
        let tray = crate::ui::Tray::new().unwrap();
        tray::connect(&tray);
        tray.invoke_pause_toggled(true);
        assert!(app.shortcuts.paused());
        tray.invoke_pause_toggled(false);
        assert!(!app.shortcuts.paused());

        APP.with(|slot| slot.borrow_mut().take());
    }
}
