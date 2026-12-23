#![allow(unused, dead_code)]
//! Stub. Piece 2 writes this file and removes the line above.

use crate::platform::Desktop;
use crate::types::*;

pub fn read_selection(desktop: &dyn Desktop, target: Target) -> ReadOutcome {
    todo!()
}
pub fn paste(desktop: &dyn Desktop, target: Target, text: &str) -> PasteOutcome {
    todo!()
}
/// Call once, when "Select some text first." closes. False only when putting it back failed.
pub fn settle_unanswered(
    desktop: &dyn Desktop,
    copy: UnansweredCopy,
    panel_had_keyboard: bool,
) -> bool {
    todo!()
}
