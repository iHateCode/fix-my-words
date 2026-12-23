//! The Mac's open and save dialogs. Window thread.

use crate::commands_tab::FileDialogs;

/// `NSOpenPanel` and `NSSavePanel`, opened without blocking.
pub fn file_dialogs() -> Option<Box<dyn FileDialogs>> {
    todo!()
}
