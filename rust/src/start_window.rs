//! Joins the "Start at login" switch and the diagnostics buttons of the General tab to their rules in `start`.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::start::System;
use crate::ui::SettingsWindow;

/// Fills the `Support` global of one Settings window and answers its callbacks.
pub struct SupportScreen {}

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
        todo!()
    }

    /// Call it each time Settings opens: reads the login item again and takes "copied" away.
    pub fn refresh(&self) {
        todo!()
    }
}
