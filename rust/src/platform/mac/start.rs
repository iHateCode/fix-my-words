//! The Mac's side of `start::System`. Window thread.

use std::path::Path;

use crate::start::{LoginItem, System};

/// The system itself. Login items go through `SMAppService`; outside an `.app` bundle, and before macOS 13,
/// they are `NotAvailable`.
pub fn start_system() -> Box<dyn System> {
    Box::new(MacSystem)
}

struct MacSystem;

impl System for MacSystem {
    fn may_read_other_apps(&self) -> bool {
        todo!()
    }
    fn ask_for_permission(&self) {
        todo!()
    }
    fn open_permission_page(&self) {
        todo!()
    }
    fn login_item(&self) -> LoginItem {
        todo!()
    }
    fn set_login_item(&self, on: bool) -> Result<(), String> {
        todo!()
    }
    fn os_version(&self) -> String {
        todo!()
    }
    fn can_share_diagnostics(&self) -> bool {
        todo!()
    }
    fn copy_text(&self, text: &str) -> bool {
        todo!()
    }
    fn open_folder(&self, folder: &Path) -> bool {
        todo!()
    }
}
