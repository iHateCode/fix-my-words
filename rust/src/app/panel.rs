//! The panel: what it shows, where it sits, and whether it has the keyboard.

use std::time::Duration;

use slint::ComponentHandle;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit};

use super::{App, app};
use crate::controller::Command;
use crate::types::*;
use crate::ui::PanelKind;
use crate::{log, platform, view};

/// The widest and tallest the panel gets, in logical pixels.
const LARGEST: (f32, f32) = (840., 500.);

impl App {
    pub(super) fn had_keyboard(&self) -> bool {
        self.keyboard.kept(self.has_keyboard())
    }

    /// At this moment, whatever happened before.
    pub(super) fn has_keyboard(&self) -> bool {
        platform::has_keyboard(self.panel.window())
    }

    pub(super) fn show(&self, update: PanelUpdate, anchor: Rect, take_keyboard: bool) {
        self.fill(&update);
        self.anchor.set(anchor);
        self.position(take_keyboard);
        // The height of the new content is known only after a turn of the event loop.
        self.settle_timer.start(
            slint::TimerMode::SingleShot,
            Duration::from_millis(30),
            || {
                if let Some(app) = app()
                    && app.at.borrow().is_some()
                {
                    app.position(false);
                }
            },
        );
    }

    /// Sizes and places the panel for what it holds now. `take_keyboard` counts only when it opens.
    fn position(&self, take_keyboard: bool) {
        let window = self.panel.window();
        let anchor = self.anchor.get();
        // Points on a Mac, physical pixels on Windows.
        let scale = if cfg!(target_os = "windows") {
            window.scale_factor()
        } else {
            1.
        };
        let width = self.panel.get_wanted_width();
        let height = self.panel.get_wanted_height().min(LARGEST.1);
        window.set_size(slint::LogicalSize::new(width, height));
        let pixels = |length: f32| (length * scale).ceil() as i32;
        let rect = view::place(
            anchor,
            (pixels(width), pixels(height)),
            (pixels(LARGEST.0), pixels(LARGEST.1)),
            platform::visible_area(anchor),
            None,
        );
        let before = *self.at.borrow();
        let take = match before {
            Some(before) if before == rect => return,
            // An open panel keeps what it has: an update must not take the keyboard back.
            Some(_) => platform::has_keyboard(window),
            None => {
                self.keyboard.opened(take_keyboard);
                take_keyboard
            }
        };
        if platform::show_panel(window, rect, take).is_err() {
            // A panel that did not open has not had the keyboard.
            if before.is_none() {
                self.keyboard.closed();
            }
            return log::event("panel_show_failed", &[]);
        }
        *self.at.borrow_mut() = Some(rect);
        self.watch_keyboard();
        self.panel.invoke_take_keys();
    }

    /// The window exists only once shown, so the watch starts then. Setting it again replaces it.
    fn watch_keyboard(&self) {
        self.panel.window().on_winit_window_event(|_, event| {
            if let winit::event::WindowEvent::Focused(false) = event
                && let Some(app) = app()
            {
                app.keyboard.lost();
            }
            EventResult::Propagate
        });
    }

    fn fill(&self, update: &PanelUpdate) {
        let panel = &self.panel;
        let mut kind = PanelKind::Message;
        let mut message = String::new();
        let mut body = None;
        let mut changes = None;
        let mut used_backup = false;
        let mut too_long = false;
        let mut has_copy = false;
        let mut action = None;
        let mut closes_after = None;
        let two_seconds = Some(Duration::from_secs(2));
        match &update.state {
            PanelState::List { .. } => todo!(),
            PanelState::Working { partial } => {
                kind = PanelKind::Working;
                body = Some(partial.as_str()).filter(|partial| !partial.is_empty());
            }
            PanelState::Review {
                result,
                diff,
                used_backup: backup,
            } => {
                kind = PanelKind::Review;
                body = Some(result.as_str());
                changes = Some(diff).filter(|diff| !diff.is_empty());
                too_long = diff.is_empty();
                used_backup = *backup;
            }
            PanelState::NoChanges => {
                message = "No changes needed.".into();
                closes_after = Some(Duration::from_millis(1500));
            }
            PanelState::Failed(failure) => {
                message = failure.message.clone();
                action = failure.button;
                if action.is_none() {
                    closes_after = two_seconds;
                }
            }
            PanelState::NotPasted { result, why } => {
                message = match why {
                    NotPasted::TargetChanged => {
                        "Nothing was pasted, because your text box changed or couldn't be confirmed."
                    }
                    NotPasted::LostKeyboard => {
                        "Nothing was pasted, because you left this panel while it was working."
                    }
                    NotPasted::KeysHeld => "Nothing was pasted, because a key was held down.",
                    NotPasted::KeysRefused => {
                        "Nothing was pasted, because the system didn't take the key presses."
                    }
                    NotPasted::ClipboardUnsafe => {
                        "Nothing was pasted, because your clipboard couldn't be saved."
                    }
                }
                .into();
                body = Some(result.as_str());
                has_copy = true;
            }
            PanelState::MayHavePasted => {
                message = "The text may have been pasted. Check it.".into();
                closes_after = two_seconds;
            }
            PanelState::ClipboardUnsafe => {
                message =
                    "Your clipboard couldn't be saved, so nothing was copied. Try again.".into();
                closes_after = two_seconds;
            }
            PanelState::Closed => closes_after = two_seconds,
        }

        panel.set_kind(kind);
        panel.set_message(message.into());
        panel.set_has_body(body.is_some());
        panel.set_body(body.unwrap_or_default().into());
        panel.set_has_changes(changes.is_some());
        panel.set_changes(changes.map(|diff| view::markup(diff)).unwrap_or_default());
        panel.set_wanted_width(if changes.is_some() { LARGEST.0 } else { 440. });
        panel.set_used_backup(used_backup);
        panel.set_too_long(too_long);
        panel.set_clipboard_lost(update.clipboard_lost);
        panel.set_has_copy(has_copy);
        panel.set_action(action.map(title).unwrap_or_default().into());
        *self.action.borrow_mut() = action;

        match closes_after {
            Some(after) => self
                .close_timer
                .start(slint::TimerMode::SingleShot, after, || {
                    if let Some(app) = app() {
                        let had_keyboard = app.had_keyboard();
                        app.hide();
                        app.send(Command::MessageClosed { had_keyboard });
                    }
                }),
            None => self.close_timer.stop(),
        }
    }

    pub(super) fn hide(&self) {
        self.close_timer.stop();
        self.keyboard.closed();
        if self.at.borrow_mut().take().is_some()
            && platform::hide_panel(self.panel.window()).is_err()
        {
            log::event("panel_hide_failed", &[]);
        }
    }
}

fn title(button: Button) -> &'static str {
    match button {
        Button::OpenSettings => "Open Settings",
        Button::OpenOpenRouter => "Open OpenRouter",
        Button::OpenSystemSettings => "Open System Settings",
        Button::Retry => "Retry",
    }
}
