//! The command list in the panel: joins the screen to the rules in `core::commands`. It works on any
//! `PanelWindow`, so a test needs no app and no screen.

use std::rc::Rc;

use crate::core::commands::{CommandId, FixCommand};
use crate::ui::PanelWindow;

pub struct ListScreen {}

impl ListScreen {
    /// `pick` gets the command that the person chose.
    pub fn new(_panel: &PanelWindow, _pick: impl Fn(CommandId) + 'static) -> Rc<ListScreen> {
        todo!()
    }

    /// Shows these commands, with an empty search and the first row chosen. Also sets `kind` to `list`,
    /// and the heading. The keys of the list work only in that kind.
    pub fn open(&self, _commands: Vec<FixCommand>) {
        todo!()
    }
}
