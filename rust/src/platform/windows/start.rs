//! Windows needs no permission and has no login item or diagnostics buttons yet, so those are hidden there.

use std::path::Path;

use crate::start::{LoginItem, System};

/// Everything here is "allowed" or "not available".
pub fn start_system() -> Box<dyn System> {
    Box::new(WindowsSystem)
}

struct WindowsSystem;

impl System for WindowsSystem {
    fn may_read_other_apps(&self) -> bool {
        true
    }
    fn ask_for_permission(&self) {}
    fn open_permission_page(&self) {}
    fn login_item(&self) -> LoginItem {
        LoginItem::NotAvailable
    }
    fn set_login_item(&self, _on: bool) -> Result<(), String> {
        Err("not available".into())
    }
    fn os_version(&self) -> String {
        "unknown".into()
    }
    fn can_share_diagnostics(&self) -> bool {
        false
    }
    fn copy_text(&self, _text: &str) -> bool {
        false
    }
    fn open_folder(&self, _folder: &Path) -> bool {
        false
    }
}
