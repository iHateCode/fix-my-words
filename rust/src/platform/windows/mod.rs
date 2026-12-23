//! Windows platform implementation of `Desktop` and window management.

mod clipboard;
mod files;
mod icon;
mod keys;
mod text;
mod window;

pub use files::*;
pub use icon::*;
pub use window::*;

use std::time::Duration;

use super::Desktop;
use crate::types::{
    Access, Busy, Chord, DirectRead, Rect, Saved, Sent, SetTextError, Snapshot, Target,
};

struct WindowsDesktop {
    targets: text::TargetStore,
    clipboard: clipboard::ClipboardClient,
}

/// Called once, on the worker thread.
pub fn desktop() -> Box<dyn Desktop> {
    Box::new(WindowsDesktop {
        targets: text::TargetStore::new(),
        clipboard: clipboard::ClipboardClient::new(),
    })
}

impl Desktop for WindowsDesktop {
    fn front_target(&self) -> Option<Target> {
        self.targets.front_target()
    }

    fn access(&self, target: Target) -> Access {
        self.targets.access(target)
    }

    fn anchor(&self, target: Target) -> Rect {
        self.targets.anchor(target)
    }

    fn read_direct(&self, target: Target) -> DirectRead {
        self.targets.read_direct(target)
    }

    fn bring_to_front(&self, target: Target) {
        self.targets.bring_to_front(target);
    }

    fn is_focused(&self, target: Target) -> bool {
        self.targets.is_focused(target)
    }

    fn modifiers_down(&self) -> bool {
        keys::modifiers_down()
    }

    fn send(&self, chord: Chord) -> Sent {
        keys::send(chord)
    }

    fn clipboard_count(&self) -> u64 {
        self.clipboard.count()
    }

    fn save_clipboard(&self) -> Saved {
        self.clipboard.save()
    }

    fn clipboard_text(&self) -> Result<Option<String>, Busy> {
        self.clipboard.text()
    }

    fn set_clipboard_text(&self, text: &str, private: bool) -> Result<(), SetTextError> {
        self.clipboard.set_text(text, private)
    }

    fn restore_clipboard(&self, saved: &Snapshot) -> Result<(), Busy> {
        self.clipboard.restore(saved)
    }

    fn clear_clipboard(&self) -> Result<(), Busy> {
        self.clipboard.clear()
    }

    fn forget_copy(&self, text: &str) {
        clipboard::forget_copy(text);
    }

    fn pause(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// A date for the person, from seconds since 2001-01-01 UTC: a plain "23 Dec 19:16", in local time.
pub fn short_date(_seconds: f64) -> String {
    todo!()
}
