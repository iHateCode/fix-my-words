//! Joins the Commands tab of the Settings window to its rules in `commands_tab`.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use crate::commands_tab::{CommandsTab, FileDialogs};
use crate::core::commands::CommandList;
use crate::core::preferences::Preferences;
use crate::store::Kept;
use crate::ui::SettingsWindow;

/// Fills the tab's properties and answers its callbacks. It owns the half-second timer, a `slint::Timer`,
/// so a test moves it with Slint's mock time.
pub struct CommandsScreen {
    window: slint::Weak<SettingsWindow>,
    tab: RefCell<CommandsTab>,
    dialogs: Option<Box<dyn FileDialogs>>,
}

impl CommandsScreen {
    /// Connects and fills the tab. `dialogs` None hides "Import…" and "Export…".
    pub fn new(
        window: &SettingsWindow,
        commands: Arc<Kept<CommandList>>,
        preferences: Arc<Kept<Preferences>>,
        folder: Option<PathBuf>,
        dialogs: Option<Box<dyn FileDialogs>>,
    ) -> Rc<CommandsScreen> {
        todo!()
    }

    /// `CommandsTab::save_now`, for Quit.
    pub fn save_now(&self) {
        todo!()
    }

    /// `CommandsTab::close`, for the window closing.
    pub fn close(&self) {
        todo!()
    }
}
