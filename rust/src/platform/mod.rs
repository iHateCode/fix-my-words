use crate::types::*;
use std::time::Duration;

/// Everything the shared code needs from the system. Called only from the worker thread.
/// A call that cannot get an answer in time gives the careful answer noted beside it.
pub trait Desktop: Send {
    fn front_target(&self) -> Option<Target>; // None
    fn access(&self, target: Target) -> Access; // Blocked
    fn anchor(&self, target: Target) -> Rect; // selection, caret, or else the pointer
    fn read_direct(&self, target: Target) -> DirectRead; // Password if the box gives no answer (800 ms limit), so nothing is copied
    fn bring_to_front(&self, target: Target);
    fn is_focused(&self, target: Target) -> bool; // false
    fn modifiers_down(&self) -> bool; // true
    fn send(&self, chord: Chord) -> Sent;
    fn clipboard_count(&self) -> u64;
    fn save_clipboard(&self) -> Saved; // Unsafe
    fn clipboard_text(&self) -> Result<Option<String>, Busy>;
    fn set_clipboard_text(&self, text: &str) -> Result<(), SetTextError>; // plain text plus privacy markers
    fn restore_clipboard(&self, saved: &Snapshot) -> Result<(), Busy>;
    fn clear_clipboard(&self) -> Result<(), Busy>; // only to put back Saved::Empty
    fn forget_copy(&self, text: &str); // Windows: delete from Win+V history. Mac: nothing
    fn pause(&self, time: Duration); // tests return at once
}

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;
#[cfg(target_os = "windows")]
mod windows;
/// Named here, and not in `windows`, so that its tests also run on the Mac.
#[cfg(any(target_os = "windows", test))]
#[path = "windows/rules.rs"]
mod windows_rules;
#[cfg(target_os = "windows")]
pub use windows::*;
