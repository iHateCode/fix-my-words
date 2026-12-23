#![allow(unused, dead_code)]
//! Stub. Piece 2 writes this file and removes the line above.
//! These functions run on the window thread.

use crate::types::Rect;

pub fn init_backend() -> Result<(), slint::PlatformError> {
    todo!()
}
/// Runs `create` so that the window it makes is the floating panel. Window thread.
pub fn as_panel<T>(create: impl FnOnce() -> T) -> T {
    create()
}
/// The usable part of the screen that holds the anchor.
pub fn visible_area(anchor: Rect) -> Rect {
    todo!()
}
pub fn show_panel(
    window: &slint::Window,
    at: Rect,
    take_keyboard: bool,
) -> Result<(), slint::PlatformError> {
    todo!()
}
pub fn hide_panel(window: &slint::Window) -> Result<(), slint::PlatformError> {
    todo!()
}
pub fn has_keyboard(window: &slint::Window) -> bool {
    todo!()
}
