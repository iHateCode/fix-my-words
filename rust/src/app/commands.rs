//! The Commands tab in the running app: the real files and dialogs.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use crate::commands_window::CommandsScreen;
use crate::core::commands::CommandList;
use crate::core::preferences::Preferences;
use crate::platform;
use crate::store::Kept;
use crate::ui::SettingsWindow;

/// Makes the tab with `platform::file_dialogs`. The caller also saves it at Quit.
pub(super) fn connect(
    window: &SettingsWindow,
    commands: Arc<Kept<CommandList>>,
    preferences: Arc<Kept<Preferences>>,
    folder: Option<PathBuf>,
) -> Rc<CommandsScreen> {
    CommandsScreen::new(
        window,
        commands,
        preferences,
        folder,
        platform::file_dialogs(),
    )
}
