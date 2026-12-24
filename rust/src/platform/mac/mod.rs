//! The Mac side of `Desktop`. The calls come from the worker thread. Only finding and activating the front
//! app, and the modifier keys, go to the window thread; a hung app can hold up the worker, never the window.

mod clipboard;
mod files;
mod icon;
mod keys;
mod start;
mod text;
mod window;

pub use files::*;
pub use icon::*;
pub use start::*;
pub use window::*;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use objc2::rc::autoreleasepool;

use objc2::rc::Retained;
use objc2_foundation::{NSDate, NSDateFormatter, ns_string};

use super::Desktop;
use crate::types::*;

const WINDOW_THREAD_LIMIT: Duration = Duration::from_millis(500);

/// Called once, on the worker thread.
pub fn desktop() -> Box<dyn Desktop> {
    text::limit_message_time();
    Box::new(MacDesktop {
        boxes: Default::default(),
    })
}

struct MacDesktop {
    boxes: text::Boxes,
}

// A Rust thread has no autorelease pool of its own, so every call makes one.
impl Desktop for MacDesktop {
    fn front_target(&self) -> Option<Target> {
        autoreleasepool(|_| self.boxes.front())
    }
    fn app_id(&self, target: Target) -> Option<String> {
        autoreleasepool(|_| self.boxes.app_id(target))
    }
    fn access(&self, target: Target) -> Access {
        self.boxes.access(target)
    }
    fn anchor(&self, target: Target) -> Rect {
        autoreleasepool(|_| self.boxes.anchor(target))
    }
    fn read_direct(&self, target: Target) -> DirectRead {
        autoreleasepool(|_| self.boxes.read(target))
    }
    fn bring_to_front(&self, target: Target) {
        autoreleasepool(|_| self.boxes.bring_to_front(target))
    }
    fn is_focused(&self, target: Target) -> bool {
        autoreleasepool(|_| self.boxes.is_focused(target))
    }
    fn modifiers_down(&self) -> bool {
        on_window_thread(keys::modifiers_down).unwrap_or(true)
    }
    fn send(&self, chord: Chord) -> Sent {
        autoreleasepool(|_| keys::send(chord))
    }
    fn clipboard_count(&self) -> u64 {
        autoreleasepool(|_| clipboard::count())
    }
    fn save_clipboard(&self) -> Saved {
        autoreleasepool(|_| clipboard::save())
    }
    fn clipboard_text(&self) -> Result<Option<String>, Busy> {
        autoreleasepool(|_| clipboard::text())
    }
    fn set_clipboard_text(&self, text: &str, private: bool) -> Result<(), SetTextError> {
        autoreleasepool(|_| clipboard::set_text(text, private))
    }
    fn restore_clipboard(&self, saved: &Snapshot) -> Result<(), Busy> {
        autoreleasepool(|_| clipboard::restore(saved))
    }
    fn clear_clipboard(&self) -> Result<(), Busy> {
        autoreleasepool(|_| clipboard::clear())
    }
    fn forget_copy(&self, _text: &str) {} // the Mac keeps no clipboard history of its own
    fn pause(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// Runs `work` on the window thread and waits for its answer, at most 500 ms. `work` does nothing if its
/// turn comes after that.
fn on_window_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let deadline = Instant::now() + WINDOW_THREAD_LIMIT;
    let (answer, answered) = mpsc::sync_channel(1);
    slint::invoke_from_event_loop(move || {
        if Instant::now() < deadline {
            let _ = answer.send(work());
        }
    })
    .ok()?;
    answered.recv_timeout(WINDOW_THREAD_LIMIT).ok()
}

/// A date for the person, from seconds since 2001-01-01 UTC: the system's day, month, hour and minute.
pub fn short_date(seconds: f64) -> String {
    thread_local! {
        static FORMAT: Retained<NSDateFormatter> = {
            let format = NSDateFormatter::new();
            format.setLocalizedDateFormatFromTemplate(ns_string!("dMMMjm"));
            format
        };
    }
    autoreleasepool(|_| {
        // The reference date is 2001-01-01 UTC.
        let date = NSDate::dateWithTimeIntervalSinceReferenceDate(seconds);
        FORMAT.with(|format| format.stringFromDate(&date).to_string())
    })
}
