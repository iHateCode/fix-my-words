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
use crate::start::{CHECK_EVERY, PermissionGate, Step, System, open_system_settings};
use crate::start_window::SupportScreen;
use crate::types::{KeyStore, Models};
use crate::ui::{PermissionWindow, SettingsWindow};
use crate::{log, platform};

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
        settings: &SettingsWindow,
        folder: Option<PathBuf>,
        models: Arc<Mutex<Models>>,
        test_server: bool,
        in_use: Arc<AtomicBool>,
    ) -> Start {
        let system: Rc<dyn System> = platform::start_system().into();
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
        *self.window.borrow_mut() = Some(window);
        self.check
            .start(slint::TimerMode::Repeated, CHECK_EVERY, || {
                let Some(app) = app() else { return };
                let granted = app.start.system.may_read_other_apps();
                let step = app.start.gate.borrow_mut().tick(granted);
                if step == Step::ClosePermission {
                    close_later();
                }
            });
        Ok(())
    }
}

/// Later, because the window cannot be dropped inside its own callback.
fn close_later() {
    let _ = slint::invoke_from_event_loop(|| {
        let Some(app) = app() else { return };
        let Some(window) = app.start.window.borrow_mut().take() else {
            return;
        };
        app.start.check.stop();
        let _ = window.hide();
        let step = app.start.gate.borrow_mut().closed();
        if step == Step::OpenSettings {
            app.open_settings();
        }
    });
}

impl App {
    /// At the app's start.
    pub(super) fn ask_for_permission(&self, key_missing: bool) {
        let granted = self.start.system.may_read_other_apps();
        let step = self.start.gate.borrow_mut().start(granted, key_missing);
        if step == Step::ShowPermission && self.start.show().is_err() {
            log::event("permission_window_not_shown", &[]);
        }
    }
}
