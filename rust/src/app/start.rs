//! The first-start permission window, the login row and the diagnostics of the Settings window.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};

use slint::{CloseRequestResponse, ComponentHandle, PlatformError, Timer};

use super::{App, app, bring_up};
use crate::diagnostics::{self, Facts};
use crate::key_store::SystemKeyStore;
use crate::log::{self, step};
use crate::platform;
use crate::start::{CHECK_EVERY, PermissionGate, Step, System, open_system_settings, shown_name};
use crate::start_window::SupportScreen;
use crate::types::{KeyStore, Models};
use crate::ui::{PermissionWindow, SettingsWindow};

pub(super) struct Start {
    system: Rc<dyn System>,
    support: Rc<SupportScreen>,
    gate: RefCell<PermissionGate>,
    window: RefCell<Option<PermissionWindow>>,
    check: Timer,
}

pub(super) fn key_stored() -> bool {
    matches!(SystemKeyStore.read(), Ok(Some(_)))
}

impl Start {
    pub(super) fn new(
        system: Rc<dyn System>,
        settings: &SettingsWindow,
        folder: Option<PathBuf>,
        models: Arc<Mutex<Models>>,
        test_server: bool,
        in_use: Arc<AtomicBool>,
    ) -> Start {
        let os = system.clone();
        let support = SupportScreen::new(settings, system.clone(), folder, in_use, move || {
            let models = models
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            diagnostics::text(&Facts {
                version: env!("CARGO_PKG_VERSION"),
                os: &os.os_version(),
                processor: std::env::consts::ARCH,
                models: &models,
                test_server,
                // A test server never opens the key store.
                key_stored: !test_server && key_stored(),
                lines: &log::last_lines(diagnostics::LOG_LINES),
            })
        });
        Start {
            system,
            support,
            gate: RefCell::default(),
            window: RefCell::new(None),
            check: Timer::default(),
        }
    }

    pub(super) fn refresh(&self) {
        self.support.refresh();
    }

    /// For the end of the app: Slint must still be there when its windows go.
    pub(super) fn drop_open(&self) {
        self.check.stop();
        self.window.borrow_mut().take();
    }

    fn show(&self) -> Result<(), PlatformError> {
        let window = PermissionWindow::new()?;
        window.set_app_name(shown_name(self.system.bundle_name().as_deref()).into());
        window.on_open_system_settings(|| {
            if let Some(app) = app() {
                open_system_settings(&*app.start.system);
            }
        });
        window.on_dismissed(close_later);
        window.window().on_close_requested(|| {
            close_later();
            CloseRequestResponse::HideWindow
        });
        bring_up(&window);
        focus_later(|app| {
            if let Some(window) = &*app.start.window.borrow() {
                platform::focus_window(window.window());
            }
        });
        *self.window.borrow_mut() = Some(window);
        self.check
            .start(slint::TimerMode::Repeated, CHECK_EVERY, || {
                if app().is_some_and(|app| app.start.granted_now()) {
                    close_later();
                }
            });
        Ok(())
    }

    /// At the app's start. Shows the window if the permission is missing; Settings waits for it to close.
    /// `OpenSettings` if the window cannot be made and the key is missing: nothing will close to open them.
    fn ask(&self, key_missing: bool) -> Step {
        self.ask_with(key_missing, || self.show())
    }

    fn ask_with(
        &self,
        key_missing: bool,
        show: impl FnOnce() -> Result<(), PlatformError>,
    ) -> Step {
        let granted = self.system.may_read_other_apps();
        let step = self.gate.borrow_mut().start(granted, key_missing);
        if step == Step::ShowPermission && show().is_err() {
            log::event("permission_window_not_shown", &[]);
            return self.gate.borrow_mut().closed();
        }
        Step::Nothing
    }

    /// True once: the open window must close.
    fn granted_now(&self) -> bool {
        let granted = self.system.may_read_other_apps();
        self.gate.borrow_mut().tick(granted) == Step::ClosePermission
    }

    /// Closes and drops the window and stops the looking. `OpenSettings` if Settings must open now.
    fn close(&self) -> Step {
        let Some(window) = self.window.borrow_mut().take() else {
            return Step::Nothing;
        };
        self.check.stop();
        let _ = window.hide();
        self.gate.borrow_mut().closed()
    }
}

/// Asks again from the event loop for a window to come to the front: one shown before the loop runs does
/// not exist yet, so the first request is dropped.
pub(super) fn focus_later(focus: fn(&App)) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(app) = app() {
            focus(&app);
        }
    });
}

pub(super) fn focus_settings_later() {
    focus_later(|app| platform::focus_window(app.settings.window().window()));
}

/// The two lines of a start. The first is written before the key store is read, so that a start which waits
/// for macOS's question leaves a trace.
pub(super) fn log_start(history_on: bool, key_missing: impl FnOnce() -> bool) -> bool {
    log::event(step::START, &[("history", i64::from(history_on))]);
    let missing = key_missing();
    log::event(step::KEY, &[("key_missing", i64::from(missing))]);
    missing
}

/// Later, because the window cannot be dropped inside its own callback.
fn close_later() {
    let _ = slint::invoke_from_event_loop(|| {
        if let Some(app) = app()
            && app.start.close() == Step::OpenSettings
        {
            app.open_settings();
        }
    });
}

impl App {
    /// At the app's start.
    pub(super) fn ask_for_permission(&self, key_missing: bool) {
        if self.start.ask(key_missing) == Step::OpenSettings {
            self.open_settings();
            focus_settings_later();
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::cell::Cell;
    use std::path::Path;

    use super::*;
    use crate::core::resources;
    use crate::start::LoginItem;

    /// Only the permission changes.
    #[derive(Default)]
    pub(in crate::app) struct Made {
        granted: Cell<bool>,
    }

    impl System for Made {
        fn may_read_other_apps(&self) -> bool {
            self.granted.get()
        }
        fn ask_for_permission(&self) {}
        fn open_permission_page(&self) {}
        fn login_item(&self) -> LoginItem {
            LoginItem::Off
        }
        fn set_login_item(&self, _: bool) -> Result<(), String> {
            Ok(())
        }
        fn os_version(&self) -> String {
            String::new()
        }
        fn can_share_diagnostics(&self) -> bool {
            false
        }
        fn copy_text(&self, _: &str) -> bool {
            false
        }
        fn open_folder(&self, _: &Path) -> bool {
            false
        }
    }

    #[test]
    fn a_window_that_cannot_be_made_leaves_settings_to_open_for_a_missing_key() {
        i_slint_backend_testing::init_no_event_loop();
        let settings = SettingsWindow::new().unwrap();
        for (key_missing, step) in [(true, Step::OpenSettings), (false, Step::Nothing)] {
            let start = Start::new(
                Rc::new(Made::default()),
                &settings,
                None,
                Arc::new(Mutex::new(resources::models())),
                true,
                Arc::default(),
            );
            let failed = || Err(PlatformError::Other("no window".into()));
            assert_eq!(start.ask_with(key_missing, failed), step);
            assert!(!start.check.running());
        }
    }

    /// The only test in this program that writes the log to a file.
    #[test]
    fn the_start_is_logged_before_the_key_store_is_read() {
        let folder = std::env::temp_dir().join(format!("fmw-start-line-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        log::write_to(&folder);
        let has = |line: &str| {
            log::last_lines(1000)
                .iter()
                .any(|logged| logged.ends_with(line))
        };

        let missing = log_start(true, || {
            assert!(has(" app.start history=1"), "nothing logged yet");
            assert!(!has(" app.key key_missing=1"));
            true
        });
        assert!(missing);
        assert!(has(" app.key key_missing=1"));
    }

    #[test]
    fn the_permission_window_comes_first_then_settings_and_the_looking_stops() {
        i_slint_backend_testing::init_no_event_loop();
        let system = Rc::new(Made::default());
        let settings = SettingsWindow::new().unwrap();
        let start = Start::new(
            system.clone(),
            &settings,
            None,
            Arc::new(Mutex::new(resources::models())),
            true,
            Arc::default(),
        );

        start.ask(true);
        assert!(start.window.borrow().is_some());
        assert!(start.check.running());
        assert!(!start.granted_now());

        system.granted.set(true);
        assert!(start.granted_now());
        assert!(!start.granted_now());
        assert_eq!(start.close(), Step::OpenSettings);
        assert!(start.window.borrow().is_none());
        assert!(!start.check.running());
        assert_eq!(start.close(), Step::Nothing);
    }
}
