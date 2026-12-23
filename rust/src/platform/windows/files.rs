//! Windows has no file dialogs yet, so "Import…" and "Export…" are hidden there.

use crate::commands_tab::FileDialogs;

/// None: not available.
pub fn file_dialogs() -> Option<Box<dyn FileDialogs>> {
    None
}
