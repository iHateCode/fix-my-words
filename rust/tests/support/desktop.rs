//! A desktop with a clipboard, one text box and a clock that only `pause` moves. A new one behaves well:
//! its box answers a direct read with "teh cat". Change `state()` to script each failure.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use fix_my_words_poc::platform::Desktop;
use fix_my_words_poc::types::*;

/// The one format this fake reads and writes as text.
pub const TEXT: &str = "text";
pub const TARGET: Target = Target(1);

/// What is on the clipboard: each item as (format name, bytes) pairs.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Contents {
    pub items: Vec<Vec<(String, Vec<u8>)>>,
    pub secret: bool,
}

impl Contents {
    pub fn text(text: &str) -> Contents {
        Contents::of(TEXT, text.as_bytes())
    }

    /// One item in one format, such as an image with no text.
    pub fn of(format: &str, bytes: &[u8]) -> Contents {
        let items = vec![vec![(format.to_string(), bytes.to_vec())]];
        Contents {
            items,
            secret: false,
        }
    }
}

/// How `set_clipboard_text` goes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SetText {
    Works,
    /// Busy, and the clipboard is as it was.
    Fails,
    /// Busy, but the old contents are already gone and the count has moved.
    FailsPartWay,
    /// Someone else writes "newer" while we are writing, so our text is not set.
    Overtaken,
}

#[derive(Clone)]
pub struct FakeDesktop(Arc<Mutex<DesktopState>>);

pub struct DesktopState {
    // ---- What a test scripts ----
    pub front: Option<Target>,
    pub access: Access,
    pub anchor: Rect,
    pub direct: DirectRead,
    pub clipboard: Contents,
    /// Busy, unreadable, or a main form that cannot be saved in full.
    pub cannot_save: bool,
    /// Saving moves the count by itself, as Windows can.
    pub saving_moves_count: bool,
    /// Extra forms that a save leaves out and reports.
    pub cannot_keep: Vec<String>,
    /// Reading the clipboard as text answers `Busy`.
    pub cannot_read_text: bool,
    /// Written by someone else, in order, straight after the next `clipboard_text`, with no pause between.
    pub after_text_read: Vec<Contents>,
    pub set_text: SetText,
    /// Putting the old contents back, or clearing, answers `Busy`.
    pub cannot_put_back: bool,
    /// The person lets go of the modifier keys at this time on the fake's clock.
    pub keys_held_until: Duration,
    /// The focus check with this number, counted from 1, and all later ones answer "no".
    pub focus_lost_at_check: Option<usize>,
    /// How many of the key presses the system takes.
    pub copy_keys: Sent,
    pub paste_keys: Sent,
    /// What the app writes after Copy, each a time after the keys. None: nothing was selected.
    pub after_copy: Vec<(Duration, Contents)>,
    /// What someone else writes after Paste, each a time after the keys.
    pub after_paste: Vec<(Duration, Contents)>,

    // ---- What a test looks at ----
    pub now: Duration,
    pub count: u64,
    /// Every chord sent, whether or not the system took it.
    pub sent: Vec<Chord>,
    /// The text on the clipboard each time Paste arrived.
    pub pasted: Vec<Option<String>>,
    /// Every text the app tried to put on the clipboard, with whether it asked for it to be private.
    pub set_texts: Vec<(String, bool)>,
    pub brought_to_front: Vec<Target>,
    pub forgotten: Vec<String>,
    /// How many times the text box was read directly.
    pub direct_reads: usize,
    pub focus_checks: usize,
    /// Writes still to come, each at a time on the fake's clock.
    pub coming: Vec<(Duration, Contents)>,
}

impl DesktopState {
    pub fn write(&mut self, contents: Contents) {
        self.clipboard = contents;
        self.count += 1;
    }

    pub fn text(&self) -> Option<String> {
        let mut forms = self.clipboard.items.iter().flatten();
        let (_, bytes) = forms.find(|(format, _)| format == TEXT)?;
        Some(String::from_utf8(bytes.clone()).unwrap())
    }
}

impl FakeDesktop {
    pub fn new() -> FakeDesktop {
        FakeDesktop(Arc::new(Mutex::new(DesktopState {
            front: Some(TARGET),
            access: Access::Allowed,
            anchor: Rect {
                x: 100,
                y: 100,
                width: 80,
                height: 20,
            },
            direct: DirectRead::Text("teh cat".into()),
            clipboard: Contents::text("old"),
            cannot_save: false,
            saving_moves_count: false,
            cannot_keep: vec![],
            cannot_read_text: false,
            after_text_read: vec![],
            set_text: SetText::Works,
            cannot_put_back: false,
            keys_held_until: Duration::ZERO,
            focus_lost_at_check: None,
            copy_keys: Sent::All,
            paste_keys: Sent::All,
            after_copy: vec![],
            after_paste: vec![],
            now: Duration::ZERO,
            count: 1,
            sent: vec![],
            pasted: vec![],
            set_texts: vec![],
            brought_to_front: vec![],
            forgotten: vec![],
            direct_reads: 0,
            focus_checks: 0,
            coming: vec![],
        })))
    }

    pub fn state(&self) -> MutexGuard<'_, DesktopState> {
        self.0.lock().unwrap()
    }
}

/// Time passes only here, so a wait in the shared code must add up its own pauses, not read a clock.
impl Desktop for FakeDesktop {
    fn front_target(&self) -> Option<Target> {
        self.state().front
    }

    fn access(&self, _target: Target) -> Access {
        self.state().access
    }

    fn anchor(&self, _target: Target) -> Rect {
        self.state().anchor
    }

    fn read_direct(&self, _target: Target) -> DirectRead {
        let mut state = self.state();
        state.direct_reads += 1;
        state.direct.clone()
    }

    fn bring_to_front(&self, target: Target) {
        self.state().brought_to_front.push(target);
    }

    fn is_focused(&self, _target: Target) -> bool {
        let mut state = self.state();
        state.focus_checks += 1;
        state
            .focus_lost_at_check
            .is_none_or(|lost| state.focus_checks < lost)
    }

    fn modifiers_down(&self) -> bool {
        let state = self.state();
        state.now < state.keys_held_until
    }

    fn send(&self, chord: Chord) -> Sent {
        let mut state = self.state();
        state.sent.push(chord);
        let (taken, writes) = match chord {
            Chord::Copy => (state.copy_keys, state.after_copy.clone()),
            Chord::Paste => (state.paste_keys, state.after_paste.clone()),
        };
        if taken == Sent::None {
            return taken;
        }
        if chord == Chord::Paste {
            let text = state.text();
            state.pasted.push(text);
        }
        let now = state.now;
        let writes = writes
            .into_iter()
            .map(|(after, contents)| (now + after, contents));
        state.coming.extend(writes);
        taken
    }

    fn clipboard_count(&self) -> u64 {
        self.state().count
    }

    fn save_clipboard(&self) -> Saved {
        let mut state = self.state();
        if state.saving_moves_count {
            state.count += 1;
        }
        if state.cannot_save {
            return Saved::Unsafe;
        }
        if state.clipboard.items.is_empty() {
            return Saved::Empty;
        }
        let mut lost_formats = vec![];
        let mut items = state.clipboard.items.clone();
        for item in &mut items {
            item.retain(|(format, _)| {
                let lost = state.cannot_keep.contains(format);
                if lost {
                    lost_formats.push(format.clone());
                }
                !lost
            });
        }
        let snapshot = Snapshot {
            items,
            secret: state.clipboard.secret,
        };
        Saved::Kept {
            snapshot,
            lost_formats,
        }
    }

    fn clipboard_text(&self) -> Result<Option<String>, Busy> {
        let mut state = self.state();
        let answer = if state.cannot_read_text {
            Err(Busy)
        } else {
            Ok(state.text())
        };
        for contents in std::mem::take(&mut state.after_text_read) {
            state.write(contents);
        }
        answer
    }

    fn set_clipboard_text(&self, text: &str, private: bool) -> Result<(), SetTextError> {
        let mut state = self.state();
        state.set_texts.push((text.to_string(), private));
        match state.set_text {
            SetText::Works => {
                state.write(Contents::text(text));
                Ok(())
            }
            SetText::Fails => Err(SetTextError::Busy),
            SetText::FailsPartWay => {
                state.write(Contents::default());
                Err(SetTextError::Busy)
            }
            SetText::Overtaken => {
                state.write(Contents::text("newer"));
                Err(SetTextError::Overtaken)
            }
        }
    }

    fn restore_clipboard(&self, saved: &Snapshot) -> Result<(), Busy> {
        let mut state = self.state();
        if state.cannot_put_back {
            return Err(Busy);
        }
        state.write(Contents {
            items: saved.items.clone(),
            secret: saved.secret,
        });
        Ok(())
    }

    fn clear_clipboard(&self) -> Result<(), Busy> {
        let mut state = self.state();
        if state.cannot_put_back {
            return Err(Busy);
        }
        state.write(Contents::default());
        Ok(())
    }

    fn forget_copy(&self, text: &str) {
        self.state().forgotten.push(text.to_string());
    }

    fn pause(&self, time: Duration) {
        let mut state = self.state();
        state.now += time;
        let now = state.now;
        let (mut due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut state.coming)
            .into_iter()
            .partition(|(at, _)| *at <= now);
        state.coming = later;
        due.sort_by_key(|(at, _)| *at);
        for (_, contents) in due {
            state.write(contents);
        }
    }
}
