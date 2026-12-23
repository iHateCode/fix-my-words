//! Start and support: the rules of the first-start permission window and of "Start at login", over a small
//! interface to the system that a test can replace.

use std::path::Path;
use std::time::Duration;

/// How often the open permission window looks for the permission.
pub const CHECK_EVERY: Duration = Duration::from_secs(1);

/// What macOS says about the app as a login item.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoginItem {
    On,
    /// Registered, but the person must still allow it in System Settings.
    NeedsApproval,
    Off,
    /// This system or this build cannot be a login item.
    NotAvailable,
}

/// What this part of the app asks of the system. Window thread. `platform::start_system` gives the real one.
pub trait System {
    /// May the app read and paste in other apps? Asks macOS each time and shows nothing. Windows: true.
    fn may_read_other_apps(&self) -> bool;
    /// macOS's own question, which also adds the app to the list in System Settings.
    fn ask_for_permission(&self);
    /// Opens System Settings at Privacy & Security, Accessibility.
    fn open_permission_page(&self);
    /// What the system says now. Nothing is saved by the app.
    fn login_item(&self) -> LoginItem;
    /// Registers or unregisters the app. The error is the system's text, for the screen only, never the log.
    fn set_login_item(&self, on: bool) -> Result<(), String>;
    /// For the diagnostics, such as "Version 15.5 (Build 24F74)".
    fn os_version(&self) -> String;
    /// False: `copy_text` and `open_folder` do not work, so the screen hides the diagnostics.
    fn can_share_diagnostics(&self) -> bool;
    /// An ordinary copy to the clipboard. False: it failed.
    fn copy_text(&self, text: &str) -> bool;
    /// Shows the folder in the file manager. False: it failed.
    fn open_folder(&self, folder: &Path) -> bool;
}

/// What the app must do next about the permission window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Nothing,
    /// Make the window, show it, and call `tick` every `CHECK_EVERY` while it is open.
    ShowPermission,
    /// Close the window, then call `closed`.
    ClosePermission,
    /// Open Settings, because no key can be used.
    OpenSettings,
}

/// When the permission window shows and closes. It shows at most once in a run.
#[derive(Default)]
pub struct PermissionGate {}

impl PermissionGate {
    /// At the app's start. `ShowPermission` only without the permission, and only the first time. A missing key
    /// alone opens nothing at start: the first shortcut press does that, as before.
    pub fn start(&mut self, granted: bool, key_missing: bool) -> Step {
        todo!()
    }

    /// `ClosePermission` once, when the window is open and the permission is there; otherwise `Nothing`.
    pub fn tick(&mut self, granted: bool) -> Step {
        todo!()
    }

    /// The window has closed, by the app or by the person. `OpenSettings` once, if the key was missing at
    /// start; otherwise `Nothing`. After this, `tick` gives `Nothing`.
    pub fn closed(&mut self) -> Step {
        todo!()
    }
}

/// The window's button "Open System Settings": asks for the permission, then opens the page.
pub fn open_system_settings(system: &dyn System) {
    todo!()
}

/// The "Start at login" row as the screen shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LoginRow {
    /// False only for `NotAvailable`: then there is no row.
    pub shown: bool,
    /// True for `On` and `NeedsApproval`.
    pub on: bool,
    /// Shows "Allow Fix My Words in System Settings → General → Login Items."
    pub needs_approval: bool,
    /// "Couldn't change the login item: <the system's text>", or empty.
    pub error: String,
}

/// The "Start at login" switch. It always shows what the system says, and is off until the person turns it on:
/// the app never registers by itself.
#[derive(Default)]
pub struct LoginSwitch {}

impl LoginSwitch {
    /// When Settings opens: reads the system, with no error left from before.
    pub fn open(&mut self, system: &dyn System) -> LoginRow {
        todo!()
    }

    /// The person turned the switch: asks the system, then shows what the system says afterwards, which may
    /// differ from `on`. A refusal gives `error`; success clears it.
    pub fn set(&mut self, system: &dyn System, on: bool) -> LoginRow {
        todo!()
    }
}
