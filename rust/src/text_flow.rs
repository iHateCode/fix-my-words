//! Reading the selection and pasting the fix, with the person's clipboard kept safe. The rules are the
//! same on both systems. Two hold everywhere:
//! - no keys are sent unless the clipboard was saved, or was read and found empty;
//! - the old clipboard goes back only if nobody else has written to the clipboard since we last did.

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use crate::log;
use crate::platform::Desktop;
use crate::types::*;

/// How often a wait looks again.
const STEP: Duration = Duration::from_millis(10);
const KEYS_LIMIT: Duration = Duration::from_secs(1);
const COPY_LIMIT: Duration = Duration::from_secs(1);
/// Apps write a copy in several steps: it is complete once the count has been still this long.
const COPY_STILL: Duration = Duration::from_millis(50);
const COPY_STILL_LIMIT: Duration = Duration::from_millis(300);
const AFTER_ACTIVATING: Duration = Duration::from_millis(80);
/// The target reads the clipboard some time after the keys arrive.
const AFTER_PASTE: Duration = Duration::from_millis(600);

pub fn read_selection(desktop: &dyn Desktop, target: Target) -> ReadOutcome {
    match desktop.access(target) {
        Access::Allowed => {}
        denied => return untouched(ReadResult::NoAccess(denied)),
    }
    match desktop.read_direct(target) {
        // Chrome and Edge may answer the first read with nothing.
        DirectRead::Text(text) if text.is_empty() => {}
        DirectRead::Text(text) if is_blank(&text) => return untouched(nothing_selected()),
        DirectRead::Text(text) => return untouched(ReadResult::Text(text)),
        DirectRead::Password => return untouched(nothing_selected()),
        DirectRead::Unavailable => {}
    }
    read_by_copy(desktop, target)
}

/// Reads the selection of an earlier `target` once more, before a paste. A copy needs its app in front, and
/// some apps show their selection only then.
pub fn read_again(desktop: &dyn Desktop, target: Target) -> ReadOutcome {
    desktop.bring_to_front(target);
    desktop.pause(AFTER_ACTIVATING);
    read_selection(desktop, target)
}

fn read_by_copy(desktop: &dyn Desktop, target: Target) -> ReadOutcome {
    if !wait_for_keys(desktop) {
        return untouched(nothing_selected());
    }
    let saved = save(desktop);
    if saved == Saved::Unsafe {
        return untouched(ReadResult::ClipboardUnsafe);
    }
    // Saving can move the count, so it is taken only now.
    let count = desktop.clipboard_count();
    if !desktop.is_focused(target) {
        return untouched(nothing_selected());
    }
    // The focus check can take a second. What someone wrote meanwhile was not saved, so do not replace it.
    if desktop.clipboard_count() != count {
        return untouched(ReadResult::ClipboardUnsafe);
    }
    let crashed = IfCrashed {
        desktop,
        saved: &saved,
        held: Cell::new(Held::Since(count)),
    };
    if desktop.send(Chord::Copy) == Sent::None {
        return untouched(nothing_selected());
    }
    if !wait_until(desktop, COPY_LIMIT, || desktop.clipboard_count() != count) {
        drop(crashed);
        let unanswered = Some(UnansweredCopy { saved, count });
        return untouched(ReadResult::NothingSelected { unanswered });
    }
    wait_until_still(desktop);

    let before_read = desktop.clipboard_count();
    let copied = desktop.clipboard_text();
    let ours = desktop.clipboard_count();
    // Some apps deliver their copy only when it is read, which moves the count too. Then the text is the
    // same on a second look, and the count stays. Otherwise someone else has just written: leave theirs.
    // Without a text there is nothing to compare.
    let still_ours = ours == before_read
        || (matches!(copied, Ok(Some(_)))
            && desktop.clipboard_text() == copied
            && desktop.clipboard_count() == ours);
    if let (true, Ok(Some(text))) = (still_ours, &copied) {
        desktop.forget_copy(text);
    }
    let clipboard_back = !still_ours || put_back_if_ours(desktop, &saved, ours);

    let result = match copied {
        Ok(Some(text)) if !is_blank(&text) => ReadResult::Text(text),
        _ => nothing_selected(),
    };
    ReadOutcome {
        result,
        clipboard_back,
    }
}

pub fn paste(desktop: &dyn Desktop, target: Target, text: &str) -> PasteOutcome {
    desktop.bring_to_front(target);
    desktop.pause(AFTER_ACTIVATING);
    if !desktop.is_focused(target) {
        return refused(NotPasted::TargetChanged, true);
    }
    if !wait_for_keys(desktop) {
        return refused(NotPasted::KeysHeld, true);
    }
    let saved = save(desktop);
    if saved == Saved::Unsafe {
        return refused(NotPasted::ClipboardUnsafe, true);
    }

    let before = desktop.clipboard_count();
    let crashed = IfCrashed {
        desktop,
        saved: &saved,
        held: Cell::new(Held::Since(before)),
    };
    if let Err(error) = desktop.set_clipboard_text(text, true) {
        // It can fail after the old contents are gone.
        let back = error == SetTextError::Overtaken
            || desktop.clipboard_count() == before
            || put_back(desktop, &saved);
        return refused(NotPasted::ClipboardUnsafe, back);
    }
    let mut ours = desktop.clipboard_count();
    crashed.held.set(Held::Ours(ours));
    if !desktop.is_focused(target) {
        let back = put_back_if_ours(desktop, &saved, ours);
        return refused(NotPasted::TargetChanged, back);
    }
    let now = desktop.clipboard_count();
    if now != ours {
        // A clipboard tool may have written our own text again. Anything else is newer, and stays.
        let same = desktop
            .clipboard_text()
            .is_ok_and(|found| found.as_deref() == Some(text));
        if !same || desktop.clipboard_count() != now {
            return refused(NotPasted::ClipboardUnsafe, true);
        }
        ours = now;
    }

    crashed.held.set(Held::Sent(ours));
    let result = match desktop.send(Chord::Paste) {
        Sent::None => {
            let back = put_back_if_ours(desktop, &saved, ours);
            return refused(NotPasted::KeysRefused, back);
        }
        Sent::All => PasteResult::Pasted,
        Sent::Partly => PasteResult::MayHavePasted,
    };
    desktop.pause(AFTER_PASTE);
    let clipboard_back = put_back_after_paste(desktop, &saved, ours);
    PasteOutcome {
        result,
        clipboard_back,
    }
}

/// What may be on the clipboard instead of the person's own. Each holds a count of the clipboard.
#[derive(Clone, Copy)]
enum Held {
    /// Ours, or the answer to our Copy, once the count is no longer this.
    Since(u64),
    /// Ours, while the count is this.
    Ours(u64),
    /// The same, and Paste may have been sent.
    Sent(u64),
}

/// Puts the person's clipboard back if the thread crashes in the middle of a read or a paste.
struct IfCrashed<'a> {
    desktop: &'a dyn Desktop,
    saved: &'a Saved,
    held: Cell<Held>,
}

impl Drop for IfCrashed<'_> {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            return;
        }
        let (desktop, saved) = (self.desktop, self.saved);
        // A second crash that left this function would end the whole app at once.
        let _ = catch_unwind(AssertUnwindSafe(|| match self.held.get() {
            Held::Since(count) => {
                if wait_until(desktop, COPY_LIMIT, || desktop.clipboard_count() != count) {
                    wait_until_still(desktop);
                    put_back(desktop, saved);
                }
            }
            Held::Ours(count) => {
                put_back_if_ours(desktop, saved, count);
            }
            Held::Sent(count) => {
                desktop.pause(AFTER_PASTE);
                put_back_after_paste(desktop, saved, count);
            }
        }));
    }
}

/// Call once, when "Select some text first." closes. False only when putting it back failed.
/// If our panel had the keyboard the whole time, a change was the late answer to our own Copy.
pub fn settle_unanswered(
    desktop: &dyn Desktop,
    copy: UnansweredCopy,
    panel_had_keyboard: bool,
) -> bool {
    !panel_had_keyboard || desktop.clipboard_count() == copy.count || put_back(desktop, &copy.saved)
}

/// The clipboard is as we found it.
fn untouched(result: ReadResult) -> ReadOutcome {
    ReadOutcome {
        result,
        clipboard_back: true,
    }
}

fn nothing_selected() -> ReadResult {
    ReadResult::NothingSelected { unanswered: None }
}

fn refused(why: NotPasted, clipboard_back: bool) -> PasteOutcome {
    PasteOutcome {
        result: PasteResult::Refused(why),
        clipboard_back,
    }
}

/// Only whitespace or zero-width spaces.
fn is_blank(text: &str) -> bool {
    text.chars()
        .all(|character| character.is_whitespace() || character == '\u{200b}')
}

fn save(desktop: &dyn Desktop) -> Saved {
    let saved = desktop.save_clipboard();
    match &saved {
        Saved::Unsafe => log::event("clipboard.unsafe", &[]),
        Saved::Kept { lost_formats, .. } if !lost_formats.is_empty() => {
            let mut numbers = vec![("forms", lost_formats.len() as i64)];
            for format in lost_formats {
                let name = log::format_name(format);
                match numbers[1..].iter_mut().find(|(known, _)| *known == name) {
                    Some((_, times)) => *times += 1,
                    None => numbers.push((name, 1)),
                }
            }
            log::event("clipboard.lost", &numbers);
        }
        _ => {}
    }
    saved
}

/// False only when it was tried and failed.
fn put_back_if_ours(desktop: &dyn Desktop, saved: &Saved, ours: u64) -> bool {
    desktop.clipboard_count() != ours || put_back(desktop, saved)
}

/// A slow app could still paste what is on the clipboard now, so a password never goes back.
fn put_back_after_paste(desktop: &dyn Desktop, saved: &Saved, ours: u64) -> bool {
    let secret = matches!(saved, Saved::Kept { snapshot, .. } if snapshot.secret);
    secret || put_back_if_ours(desktop, saved, ours)
}

fn put_back(desktop: &dyn Desktop, saved: &Saved) -> bool {
    let done = match saved {
        Saved::Empty => desktop.clear_clipboard(),
        Saved::Kept { snapshot, .. } => desktop.restore_clipboard(snapshot),
        Saved::Unsafe => Ok(()), // nothing was sent or changed
    };
    if done.is_err() {
        log::event("clipboard.not_put_back", &[]);
    }
    done.is_ok()
}

fn wait_for_keys(desktop: &dyn Desktop) -> bool {
    wait_until(desktop, KEYS_LIMIT, || !desktop.modifiers_down())
}

/// Looks at once, then after every step until the limit. The pauses are added up, because time in the tests
/// is not real. Real time counts too, because one look can take long when the system is slow to answer.
fn wait_until(desktop: &dyn Desktop, limit: Duration, done: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    let mut waited = Duration::ZERO;
    while !done() {
        if waited >= limit || start.elapsed() >= limit {
            return false;
        }
        desktop.pause(STEP);
        waited += STEP;
    }
    true
}

fn wait_until_still(desktop: &dyn Desktop) {
    let mut count = desktop.clipboard_count();
    let (mut still, mut waited) = (Duration::ZERO, Duration::ZERO);
    while still < COPY_STILL && waited < COPY_STILL_LIMIT {
        desktop.pause(STEP);
        waited += STEP;
        still += STEP;
        let now = desktop.clipboard_count();
        if now != count {
            count = now;
            still = Duration::ZERO;
        }
    }
}
