//! Joins the "Start at login" switch and the diagnostics buttons of the General tab to their rules in `start`.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use slint::ComponentHandle;

use crate::log;
use crate::start::{LoginRow, LoginSwitch, System, shown_name};
use crate::ui::{SettingsWindow, Support};

/// Fills the `Support` global of one Settings window and answers its callbacks.
pub struct SupportScreen {
    window: slint::Weak<SettingsWindow>,
    system: Rc<dyn System>,
    log_folder: Option<PathBuf>,
    in_use: Arc<AtomicBool>,
    diagnostics: Box<dyn Fn() -> String>,
    login: RefCell<LoginSwitch>,
}

impl SupportScreen {
    /// Fills the global at once. `log_folder` None: "Open log folder" does nothing and is hidden. `in_use` is the app's "clipboard in
    /// use" flag. "Copy diagnostics" takes it, copies the text of `diagnostics` and gives it back; while a read
    /// or a paste holds it, nothing is copied and nothing says "copied", so the report can never be pasted into
    /// the person's text. The callbacks hold no strong reference to the screen.
    pub fn new(
        window: &SettingsWindow,
        system: Rc<dyn System>,
        log_folder: Option<PathBuf>,
        in_use: Arc<AtomicBool>,
        diagnostics: impl Fn() -> String + 'static,
    ) -> Rc<SupportScreen> {
        let screen = Rc::new(SupportScreen {
            window: window.as_weak(),
            system,
            log_folder,
            in_use,
            diagnostics: Box::new(diagnostics),
            login: RefCell::default(),
        });
        let support = window.global::<Support>();
        // Weak, so that the window does not hold the screen alive.
        fn on(screen: &Rc<SupportScreen>, act: fn(&SupportScreen)) -> impl Fn() + 'static {
            let screen: Weak<SupportScreen> = Rc::downgrade(screen);
            move || {
                if let Some(screen) = screen.upgrade() {
                    act(&screen);
                }
            }
        }
        let weak = Rc::downgrade(&screen);
        support.on_login_toggled(move |on| {
            if let Some(screen) = weak.upgrade() {
                let row = screen.login.borrow_mut().set(&*screen.system, on);
                screen.show_login(row);
            }
        });
        support.on_copy_diagnostics(on(&screen, SupportScreen::copy));
        support.on_open_log_folder(on(&screen, SupportScreen::open_folder));
        screen.refresh();
        screen
    }

    /// Call it each time Settings opens: reads the login item again and takes "copied" away.
    pub fn refresh(&self) {
        let row = self.login.borrow_mut().open(&*self.system);
        self.show_login(row);
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let support = window.global::<Support>();
        support.set_app_name(shown_name(self.system.bundle_name().as_deref()).into());
        let shown = self.system.can_share_diagnostics();
        support.set_diagnostics_shown(shown);
        support.set_log_folder_shown(shown && self.log_folder.is_some());
        support.set_diagnostics_copied(false);
    }

    fn show_login(&self, row: LoginRow) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let support = window.global::<Support>();
        support.set_login_shown(row.shown);
        support.set_login_on(row.on);
        support.set_login_needs_approval(row.needs_approval);
        support.set_login_error(row.error.into());
    }

    fn copy(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let support = window.global::<Support>();
        support.set_diagnostics_copied(false);
        if !self.system.can_share_diagnostics() {
            return;
        }
        // Built before the flag is taken: it asks the key store, which may wait for the person.
        let report = (self.diagnostics)();
        if self.in_use.swap(true, Ordering::SeqCst) {
            return;
        }
        let copied = self.system.copy_text(&report);
        self.in_use.store(false, Ordering::SeqCst);
        if !copied {
            log::event("diagnostics_not_copied", &[]);
        }
        support.set_diagnostics_copied(copied);
    }

    fn open_folder(&self) {
        if let Some(folder) = &self.log_folder
            && !self.system.open_folder(folder)
        {
            log::event("log_folder_not_opened", &[]);
        }
    }
}
