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
pub(super) mod tests {
    use std::cell::{Cell, RefCell};
    use std::sync::Mutex;
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    use global_hotkey::hotkey::HotKey;
    use slint::platform::WindowEvent;
    use slint::{Model, Timer};
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

    use super::*;
    use crate::app::keyboard::KeptKeyboard;
    use crate::app::{APP, close_together, commands, notice, panel, start, tray};
    use crate::controller::{Command, Keeper};
    use crate::core::preferences::Preferences;
    use crate::core::resources;
    use crate::history::HistorySwitch;
    use crate::history_window::SwitchScreen;
    use crate::key_store::SystemKeyStore;
    use crate::list::ListScreen;
    use crate::platform::Desktop;
    use crate::settings::{Keep, Settings};
    use crate::settings_window::SettingsScreen;
    use crate::shortcuts::{Refused, Registrar};
    use crate::store::{Kept, Store};
    use crate::types::*;
    use crate::ui::{AboutWindow, CommandsQuestion, PanelWindow};

    /// What was put on the pretend clipboard: the text, and whether it was marked private.
    pub type Clipboard = Arc<Mutex<Vec<(String, bool)>>>;

    /// A system with nothing but a clipboard that can be written to.
    struct OnlyClipboard(Clipboard);
    impl Desktop for OnlyClipboard {
        fn front_target(&self) -> Option<Target> {
            None
        }
        fn access(&self, _: Target) -> Access {
            Access::Blocked
        }
        fn anchor(&self, _: Target) -> Rect {
            unreachable!()
        }
        fn read_direct(&self, _: Target) -> DirectRead {
            DirectRead::Password
        }
        fn bring_to_front(&self, _: Target) {}
        fn is_focused(&self, _: Target) -> bool {
            false
        }
        fn modifiers_down(&self) -> bool {
            true
        }
        fn send(&self, _: Chord) -> Sent {
            Sent::None
        }
        fn clipboard_count(&self) -> u64 {
            0
        }
        fn save_clipboard(&self) -> Saved {
            Saved::Unsafe
        }
        fn clipboard_text(&self) -> Result<Option<String>, Busy> {
            Err(Busy)
        }
        fn set_clipboard_text(&self, text: &str, private: bool) -> Result<(), SetTextError> {
            self.0.lock().unwrap().push((text.into(), private));
            Ok(())
        }
        fn restore_clipboard(&self, _: &Snapshot) -> Result<(), Busy> {
            Err(Busy)
        }
        fn clear_clipboard(&self) -> Result<(), Busy> {
            Err(Busy)
        }
        fn forget_copy(&self, _: &str) {}
        fn pause(&self, _: Duration) {}
    }

    /// Grants every shortcut and asks the real system for none.
    struct Granted;
    impl Registrar for Granted {
        fn register(&mut self, _: HotKey) -> Result<(), Refused> {
            Ok(())
        }
        fn unregister(&mut self, _: HotKey) {}
    }

    /// The app without its tray and worker, over a new folder, its settings file, and the commands that the
    /// worker would get: without them the worker counts as crashed. The saved key is never
    /// read: that happens when Settings opens, and it is not opened here.
    pub fn app(
        clipboard: Clipboard,
    ) -> (Rc<App>, Arc<Kept<Preferences>>, UnboundedReceiver<Command>) {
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
        let shortcuts = crate::app::shortcuts::connect(
            settings.window(),
            Granted,
            shortcut_preferences.clone(),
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
        let in_use: Arc<AtomicBool> = Arc::default();
        let (commands, sent) = unbounded_channel();
        let desktop = Box::new(OnlyClipboard(clipboard));
        let text = panel::text(&panel, desktop, in_use.clone(), commands.clone());
        let app = App {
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
            commands,
            in_use,
            stopped: Cell::new(false),
            text,
            spot: RefCell::default(),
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
        };
        (Rc::new(app), shortcut_preferences, sent)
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
        let (app, _, sent) = app(Arc::default());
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

        // If the worker crashes before it gets to Quit, the app ends at once and says nothing.
        assert!(app.quit_timer.running());
        drop(sent);
        app.worker_crashed();
        let late = Arc::new(AtomicBool::new(false));
        let set_late = late.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(5));
            set_late.store(true, Ordering::SeqCst);
            let _ = slint::quit_event_loop();
        });
        slint::run_event_loop_until_quit().unwrap();
        assert!(
            !late.load(Ordering::SeqCst),
            "the crash did not end the loop"
        );
        assert_eq!(notice::open_text(), None);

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

        // A clipboard that cannot be saved: the refusal says what helps.
        let anchor = Rect {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
        let refusal = PanelUpdate {
            state: PanelState::ClipboardUnsafe,
            clipboard_lost: false,
            title: String::new(),
        };
        app.show(refusal, anchor, false);
        assert_eq!(
            app.panel.get_message(),
            "Your clipboard couldn't be saved, so nothing was copied. Copy something small, then try again."
        );

        APP.with(|slot| slot.borrow_mut().take());
    }
}
