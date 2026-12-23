//! The clipboard rules, against the fake desktop: one test for each row of the failure table in the plan,
//! except the late-copy gap, the crash and Quit (a screen test), then the reading order.

use std::process::Command;
use std::time::Duration;

use fix_my_words_poc::log;
use fix_my_words_poc::platform::Desktop;
use fix_my_words_poc::text_flow::{paste, read_selection, settle_unanswered};
use fix_my_words_poc::types::*;

#[allow(dead_code)] // each test file uses a different part of the fakes
mod support;
use support::desktop::{Contents, FakeDesktop, SetText, TARGET};

const NEW: &str = "the cat";

fn ms(time: u64) -> Duration {
    Duration::from_millis(time)
}

/// A box with no direct read, so the selection is read by Copy. The app answers after 40 ms.
fn copy_only() -> FakeDesktop {
    let fake = FakeDesktop::new();
    fake.state().direct = DirectRead::Unavailable;
    fake.state().after_copy = vec![(ms(40), Contents::text("teh cat"))];
    fake
}

/// `text` as the first item's text, with these other formats beside it.
fn with_formats(text: &str, formats: &[&str]) -> Contents {
    let mut contents = Contents::text(text);
    for format in formats {
        contents.items[0].push((format.to_string(), vec![1, 2, 3]));
    }
    contents
}

fn selected(outcome: &ReadOutcome, expected: &str) -> bool {
    matches!(&outcome.result, ReadResult::Text(text) if text == expected)
}

fn nothing_selected(outcome: &ReadOutcome) -> bool {
    matches!(outcome.result, ReadResult::NothingSelected { .. })
}

fn unanswered(outcome: ReadOutcome) -> UnansweredCopy {
    assert!(outcome.clipboard_back);
    let ReadResult::NothingSelected {
        unanswered: Some(copy),
    } = outcome.result
    else {
        panic!("an unanswered Copy should be reported");
    };
    copy
}

fn done(result: PasteResult) -> PasteOutcome {
    PasteOutcome {
        result,
        clipboard_back: true,
    }
}

fn refused(why: NotPasted) -> PasteOutcome {
    done(PasteResult::Refused(why))
}

fn clipboard_is(fake: &FakeDesktop, expected: &Contents) -> bool {
    fake.state().clipboard == *expected
}

/// Nobody has written to the clipboard: not even to put the same thing back.
fn untouched(fake: &FakeDesktop) -> bool {
    let state = fake.state();
    state.clipboard == Contents::text("old") && state.count == 1
}

fn sent(fake: &FakeDesktop) -> Vec<Chord> {
    fake.state().sent.clone()
}

// ---- The failure table, one test per row ----

#[test]
fn row_01_an_empty_clipboard_is_empty_again() {
    let fake = copy_only();
    fake.state().clipboard = Contents::default();
    let read = read_selection(&fake, TARGET);
    assert!(selected(&read, "teh cat") && read.clipboard_back);
    assert!(sent(&fake) == [Chord::Copy]);
    assert!(clipboard_is(&fake, &Contents::default()));

    assert_eq!(paste(&fake, TARGET, NEW), done(PasteResult::Pasted));
    assert!(sent(&fake) == [Chord::Copy, Chord::Paste]);
    assert!(fake.state().pasted == [Some(NEW.to_string())]);
    assert!(fake.state().brought_to_front == [TARGET]);
    assert!(clipboard_is(&fake, &Contents::default()));
}

#[test]
fn row_02_a_busy_clipboard_while_reading_sends_nothing() {
    let fake = copy_only();
    fake.state().cannot_save = true;
    let read = read_selection(&fake, TARGET);
    assert!(matches!(read.result, ReadResult::ClipboardUnsafe));
    assert!(read.clipboard_back);
    assert!(sent(&fake).is_empty());
    assert!(untouched(&fake));
}

#[test]
fn row_03_a_busy_clipboard_while_pasting_sends_nothing() {
    let fake = FakeDesktop::new();
    fake.state().cannot_save = true;
    assert_eq!(
        paste(&fake, TARGET, NEW),
        refused(NotPasted::ClipboardUnsafe)
    );
    assert!(sent(&fake).is_empty());
    assert!(untouched(&fake));
}

/// The fake has one switch for this and for a busy clipboard, as `Saved` has one answer for both.
#[test]
fn row_04_a_main_form_that_cannot_be_saved_stops_both_ways() {
    let fake = copy_only();
    let image = Contents::of("public.png", &[9; 64]);
    fake.state().clipboard = image.clone();
    fake.state().cannot_save = true;
    let read = read_selection(&fake, TARGET);
    assert!(matches!(read.result, ReadResult::ClipboardUnsafe));
    assert_eq!(
        paste(&fake, TARGET, NEW),
        refused(NotPasted::ClipboardUnsafe)
    );
    assert!(sent(&fake).is_empty());
    assert!(clipboard_is(&fake, &image) && fake.state().count == 1);
}

#[test]
fn row_05_losing_only_extra_forms_goes_ahead_and_logs_no_invented_name() {
    const CHILD: &str = "FMW_POC_LOST_FORMS_CHILD";
    const INVENTED: &str = "marker-invented-format";
    let lost = ["public.rtf", INVENTED];
    let fake = copy_only();
    fake.state().clipboard = with_formats("marker-old", &lost);
    fake.state().cannot_keep = lost.map(String::from).to_vec();
    fake.state().after_copy = vec![(ms(40), Contents::text("marker-selection"))];
    let child = std::env::var_os(CHILD).is_some();
    if child {
        log::hide_panic_messages();
    }

    let read = read_selection(&fake, TARGET);
    assert!(selected(&read, "marker-selection") && read.clipboard_back);
    assert!(clipboard_is(&fake, &Contents::text("marker-old")));
    if child {
        return;
    }

    fake.state().clipboard = with_formats("marker-old", &lost);
    assert_eq!(
        paste(&fake, TARGET, "marker-result"),
        done(PasteResult::Pasted)
    );
    assert!(clipboard_is(&fake, &Contents::text("marker-old")));

    // The log goes to standard error, so this test starts itself again to read it.
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "row_05_losing_only_extra_forms_goes_ahead_and_logs_no_invented_name",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(output.status.success());
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(log.contains("public.rtf"), "{log}");
    assert!(log.contains("=2"), "{log}");
    assert!(!log.contains("marker-"), "{log}");
}

#[test]
fn row_06_nothing_selected_leaves_the_clipboard_alone() {
    let fake = copy_only();
    fake.state().after_copy.clear();
    let copy = unanswered(read_selection(&fake, TARGET));
    assert!(sent(&fake) == [Chord::Copy]);
    assert!(untouched(&fake));
    // Nothing came, so closing the message writes nothing either.
    assert!(settle_unanswered(&fake, copy, true));
    assert!(untouched(&fake));
}

#[test]
fn row_07_a_copy_that_arrives_while_the_message_shows_is_put_back() {
    for had_keyboard in [true, false] {
        let fake = copy_only();
        fake.state().after_copy = vec![(ms(1500), Contents::text("teh cat"))];
        let copy = unanswered(read_selection(&fake, TARGET));
        assert!(untouched(&fake));
        fake.pause(ms(1000)); // the message shows, and the copy arrives
        assert!(fake.state().text() == Some("teh cat".into()));

        assert!(settle_unanswered(&fake, copy, had_keyboard));
        // Without the keyboard the change may be the person's own, so it stays.
        let expected = if had_keyboard { "old" } else { "teh cat" };
        assert!(
            fake.state().text() == Some(expected.into()),
            "{had_keyboard}"
        );
        assert!(sent(&fake) == [Chord::Copy]);
    }
}

#[test]
fn row_07_an_empty_clipboard_is_cleared_again_after_a_copy_that_came_late() {
    let fake = copy_only();
    fake.state().clipboard = Contents::default();
    fake.state().after_copy = vec![(ms(1500), Contents::text("teh cat"))];
    let copy = unanswered(read_selection(&fake, TARGET));
    fake.pause(ms(1000));
    assert!(settle_unanswered(&fake, copy, true));
    assert!(clipboard_is(&fake, &Contents::default()));
}

#[test]
fn row_09_a_copy_with_no_text_or_unreadable_text_is_put_back() {
    let image = copy_only();
    image.state().after_copy = vec![(ms(40), Contents::of("public.png", &[7]))];
    let unreadable = copy_only();
    unreadable.state().cannot_read_text = true;

    for fake in [image, unreadable] {
        let read = read_selection(&fake, TARGET);
        assert!(nothing_selected(&read) && read.clipboard_back);
        assert!(sent(&fake) == [Chord::Copy]);
        assert!(clipboard_is(&fake, &Contents::text("old")));
    }
}

/// An early count would take the old clipboard text for the selection.
#[test]
fn row_10_saving_that_moves_the_count_is_never_taken_as_the_selection() {
    let fake = copy_only();
    fake.state().saving_moves_count = true;
    fake.state().after_copy.clear();
    let copy = unanswered(read_selection(&fake, TARGET));
    assert!(sent(&fake) == [Chord::Copy]);
    assert!(clipboard_is(&fake, &Contents::text("old")));
    let before = fake.state().count;
    assert!(settle_unanswered(&fake, copy, true));
    assert!(fake.state().count == before, "nothing was copied");
}

#[test]
fn row_11_a_write_by_someone_else_after_our_paste_stays() {
    let fake = FakeDesktop::new();
    fake.state().after_paste = vec![(ms(590), Contents::text("newer"))];
    assert_eq!(paste(&fake, TARGET, NEW), done(PasteResult::Pasted));
    assert!(sent(&fake) == [Chord::Paste]);
    assert!(clipboard_is(&fake, &Contents::text("newer")));
}

#[test]
fn row_12_a_password_is_not_put_back_once_a_key_was_sent() {
    for (keys, result, left) in [
        (Sent::All, PasteResult::Pasted, NEW),
        (Sent::Partly, PasteResult::MayHavePasted, NEW),
        (
            Sent::None,
            PasteResult::Refused(NotPasted::KeysRefused),
            "old",
        ),
    ] {
        let fake = FakeDesktop::new();
        fake.state().clipboard.secret = true;
        fake.state().paste_keys = keys;
        assert_eq!(paste(&fake, TARGET, NEW), done(result));
        assert!(sent(&fake) == [Chord::Paste]);
        assert!(fake.state().text() == Some(left.into()));
        assert!(fake.state().clipboard.secret == (keys == Sent::None));
    }
}

#[test]
fn row_13_a_changed_target_gets_no_paste() {
    for check in [1, 2] {
        let fake = FakeDesktop::new();
        fake.state().focus_lost_at_check = Some(check);
        assert_eq!(
            paste(&fake, TARGET, NEW),
            refused(NotPasted::TargetChanged),
            "check {check}"
        );
        assert!(sent(&fake).is_empty(), "check {check}");
        assert!(clipboard_is(&fake, &Contents::text("old")));
        // Before the first check our text was never set.
        assert!(check == 2 || untouched(&fake));
    }
}

#[test]
fn row_14_a_key_held_too_long_while_reading_sends_nothing() {
    let fake = copy_only();
    fake.state().keys_held_until = ms(1200);
    let read = read_selection(&fake, TARGET);
    assert!(nothing_selected(&read) && read.clipboard_back);
    assert!(sent(&fake).is_empty());
    assert!(untouched(&fake));

    // Released within the second: the read goes ahead.
    let fake = copy_only();
    fake.state().keys_held_until = ms(900);
    assert!(selected(&read_selection(&fake, TARGET), "teh cat"));
}

#[test]
fn row_15_a_key_held_too_long_while_pasting_sends_nothing() {
    let fake = FakeDesktop::new();
    fake.state().keys_held_until = ms(1500);
    assert_eq!(paste(&fake, TARGET, NEW), refused(NotPasted::KeysHeld));
    assert!(sent(&fake).is_empty());
    assert!(untouched(&fake));

    let fake = FakeDesktop::new();
    fake.state().keys_held_until = ms(900);
    assert_eq!(paste(&fake, TARGET, NEW), done(PasteResult::Pasted));
}

#[test]
fn row_16_a_failed_clipboard_write_sends_nothing_and_puts_back() {
    for how in [SetText::Fails, SetText::FailsPartWay] {
        let fake = FakeDesktop::new();
        fake.state().set_text = how;
        let outcome = paste(&fake, TARGET, NEW);
        assert!(matches!(outcome.result, PasteResult::Refused(_)));
        assert!(outcome.clipboard_back);
        assert!(sent(&fake).is_empty());
        assert!(clipboard_is(&fake, &Contents::text("old")));
        // A clean failure changed nothing, so there is nothing to put back.
        assert!(how == SetText::FailsPartWay || untouched(&fake));
    }
}

#[test]
fn row_17_keys_the_system_refuses_put_the_clipboard_back() {
    let fake = FakeDesktop::new();
    fake.state().paste_keys = Sent::None;
    assert_eq!(paste(&fake, TARGET, NEW), refused(NotPasted::KeysRefused));
    assert!(sent(&fake) == [Chord::Paste]);
    assert!(fake.state().pasted.is_empty());
    assert!(clipboard_is(&fake, &Contents::text("old")));
}

#[test]
fn row_18_keys_taken_in_part_may_have_pasted() {
    let fake = FakeDesktop::new();
    fake.state().paste_keys = Sent::Partly;
    // A write at 590 ms shows that the old clipboard is not put back before 600 ms.
    fake.state().after_paste = vec![(ms(590), Contents::text("newer"))];
    assert_eq!(paste(&fake, TARGET, NEW), done(PasteResult::MayHavePasted));
    assert!(sent(&fake) == [Chord::Paste]);
    assert!(clipboard_is(&fake, &Contents::text("newer")));

    let fake = FakeDesktop::new();
    fake.state().paste_keys = Sent::Partly;
    assert_eq!(paste(&fake, TARGET, NEW), done(PasteResult::MayHavePasted));
    assert!(clipboard_is(&fake, &Contents::text("old")));
}

#[test]
fn row_19_a_put_back_that_fails_is_reported_whatever_the_result() {
    let fake = copy_only();
    fake.state().cannot_put_back = true;
    let read = read_selection(&fake, TARGET);
    assert!(selected(&read, "teh cat") && !read.clipboard_back);
    assert!(sent(&fake) == [Chord::Copy]);
    assert!(fake.state().text() == Some("teh cat".into()));

    let outcome = paste(&fake, TARGET, NEW);
    assert!(outcome.result == PasteResult::Pasted && !outcome.clipboard_back);
    assert!(fake.state().text() == Some(NEW.into()));

    let fake = FakeDesktop::new();
    fake.state().cannot_put_back = true;
    fake.state().paste_keys = Sent::None;
    let outcome = paste(&fake, TARGET, NEW);
    assert!(outcome.result == PasteResult::Refused(NotPasted::KeysRefused));
    assert!(!outcome.clipboard_back);

    let fake = copy_only();
    fake.state().cannot_put_back = true;
    fake.state().after_copy = vec![(ms(1500), Contents::text("teh cat"))];
    let copy = unanswered(read_selection(&fake, TARGET));
    fake.pause(ms(1000));
    assert!(!settle_unanswered(&fake, copy, true));
}

// ---- The reading order ----

#[test]
fn without_access_nothing_is_read_or_sent() {
    for access in [Access::NoPermission, Access::Blocked] {
        let fake = copy_only();
        fake.state().access = access;
        let read = read_selection(&fake, TARGET);
        assert!(matches!(read.result, ReadResult::NoAccess(got) if got == access));
        assert!(fake.state().direct_reads == 0);
        assert!(sent(&fake).is_empty());
        assert!(untouched(&fake));
    }
}

#[test]
fn a_direct_read_touches_neither_keys_nor_clipboard() {
    let fake = FakeDesktop::new();
    let read = read_selection(&fake, TARGET);
    assert!(selected(&read, "teh cat") && read.clipboard_back);
    assert!(sent(&fake).is_empty());
    assert!(untouched(&fake));
}

#[test]
fn a_password_box_and_a_blank_selection_are_never_copied() {
    for direct in [
        DirectRead::Password,
        DirectRead::Text("  \n\t ".into()),
        DirectRead::Text("\u{200B}".into()),
    ] {
        let fake = copy_only();
        fake.state().direct = direct;
        let read = read_selection(&fake, TARGET);
        assert!(matches!(
            read.result,
            ReadResult::NothingSelected { unanswered: None }
        ));
        assert!(sent(&fake).is_empty());
        assert!(untouched(&fake));
    }
}

#[test]
fn an_empty_direct_read_falls_back_to_copy() {
    let fake = copy_only();
    fake.state().direct = DirectRead::Text(String::new());
    assert!(selected(&read_selection(&fake, TARGET), "teh cat"));
    assert!(sent(&fake) == [Chord::Copy]);
}

#[test]
fn a_box_that_lost_the_focus_gets_no_copy() {
    let fake = copy_only();
    fake.state().focus_lost_at_check = Some(1);
    assert!(nothing_selected(&read_selection(&fake, TARGET)));
    assert!(sent(&fake).is_empty());
    assert!(untouched(&fake));
}

#[test]
fn a_copy_is_forgotten_and_the_old_clipboard_put_back_with_every_form() {
    let fake = copy_only();
    let old = with_formats("old", &["public.rtf", "public.html"]);
    fake.state().clipboard = old.clone();
    assert!(selected(&read_selection(&fake, TARGET), "teh cat"));
    assert!(fake.state().forgotten == ["teh cat"]);
    assert!(clipboard_is(&fake, &old));
}

#[test]
fn a_copy_written_in_two_steps_is_read_whole() {
    let fake = copy_only();
    fake.state().after_copy = vec![
        (ms(40), Contents::text("teh")),
        (ms(80), Contents::text("teh cat")),
    ];
    assert!(selected(&read_selection(&fake, TARGET), "teh cat"));
    assert!(clipboard_is(&fake, &Contents::text("old")));
}

#[test]
fn a_clipboard_that_never_settles_does_not_hold_the_read() {
    let fake = copy_only();
    fake.state().after_copy = (1..100)
        .map(|step| (ms(40 * step), Contents::text("teh cat")))
        .collect();
    assert!(selected(&read_selection(&fake, TARGET), "teh cat"));
    let now = fake.state().now;
    assert!(now <= ms(500), "{now:?}");
}

#[test]
fn a_copy_within_one_second_is_still_taken() {
    let fake = copy_only();
    fake.state().after_copy = vec![(ms(900), Contents::text("teh cat"))];
    assert!(selected(&read_selection(&fake, TARGET), "teh cat"));
    assert!(clipboard_is(&fake, &Contents::text("old")));
}

// ---- A write between our read and the restore ----

#[test]
fn a_newer_copy_straight_after_our_read_stays() {
    let fake = copy_only();
    fake.state().after_text_read = vec![Contents::text("newer")];
    let read = read_selection(&fake, TARGET);
    assert!(selected(&read, "teh cat") && read.clipboard_back);
    assert!(clipboard_is(&fake, &Contents::text("newer")));
    assert!(fake.state().forgotten.is_empty(), "it is not our copy");
}

/// Some Windows apps deliver their copy only when it is read, which moves the count.
#[test]
fn a_read_that_moves_the_count_but_gives_the_same_text_is_still_ours() {
    let fake = copy_only();
    fake.state().after_text_read = vec![Contents::text("teh cat")];
    let read = read_selection(&fake, TARGET);
    assert!(selected(&read, "teh cat") && read.clipboard_back);
    assert!(clipboard_is(&fake, &Contents::text("old")));
    assert!(fake.state().forgotten == ["teh cat"]);
}

#[test]
fn a_password_goes_back_after_a_read() {
    let fake = copy_only();
    fake.state().clipboard.secret = true;
    let old = fake.state().clipboard.clone();
    assert!(selected(&read_selection(&fake, TARGET), "teh cat"));
    assert!(clipboard_is(&fake, &old));
}

#[test]
fn the_window_comes_forward_and_gets_80_ms_before_the_focus_check() {
    let fake = FakeDesktop::new();
    fake.state().focus_lost_at_check = Some(1);
    assert_eq!(paste(&fake, TARGET, NEW), refused(NotPasted::TargetChanged));
    assert!(fake.state().brought_to_front == [TARGET]);
    assert!(fake.state().now >= ms(80));
}

#[test]
fn a_refused_copy_is_not_waited_for() {
    let fake = copy_only();
    fake.state().copy_keys = Sent::None;
    let read = read_selection(&fake, TARGET);
    assert!(matches!(
        read.result,
        ReadResult::NothingSelected { unanswered: None }
    ));
    assert!(sent(&fake) == [Chord::Copy]);
    assert!(untouched(&fake));
    assert!(fake.state().now < ms(1000));
}

// ---- A write at a moment that only a wrapper can reach ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum Moment {
    TextRead,
    Forget,
    /// Straight after the focus check with this number, counted from 1.
    FocusCheck(usize),
    /// As the keys are sent.
    Send,
}

/// The fake desktop, with someone else writing to the clipboard at one kind of moment.
struct Meddled {
    fake: FakeDesktop,
    at: Moment,
    writes: &'static str,
}

impl Meddled {
    fn meddle(&self, now: Moment) {
        if now == self.at {
            self.fake.state().write(Contents::text(self.writes));
        }
    }
}

impl Desktop for Meddled {
    fn front_target(&self) -> Option<Target> {
        self.fake.front_target()
    }
    fn access(&self, target: Target) -> Access {
        self.fake.access(target)
    }
    fn anchor(&self, target: Target) -> Rect {
        self.fake.anchor(target)
    }
    fn read_direct(&self, target: Target) -> DirectRead {
        self.fake.read_direct(target)
    }
    fn bring_to_front(&self, target: Target) {
        self.fake.bring_to_front(target)
    }
    fn is_focused(&self, target: Target) -> bool {
        let focused = self.fake.is_focused(target);
        let check = self.fake.state().focus_checks;
        self.meddle(Moment::FocusCheck(check));
        focused
    }
    fn modifiers_down(&self) -> bool {
        self.fake.modifiers_down()
    }
    fn send(&self, chord: Chord) -> Sent {
        let sent = self.fake.send(chord);
        self.meddle(Moment::Send);
        sent
    }
    fn clipboard_count(&self) -> u64 {
        self.fake.clipboard_count()
    }
    fn save_clipboard(&self) -> Saved {
        self.fake.save_clipboard()
    }
    fn clipboard_text(&self) -> Result<Option<String>, Busy> {
        let text = self.fake.clipboard_text();
        self.meddle(Moment::TextRead);
        text
    }
    fn set_clipboard_text(&self, text: &str, private: bool) -> Result<(), SetTextError> {
        self.fake.set_clipboard_text(text, private)
    }
    fn restore_clipboard(&self, saved: &Snapshot) -> Result<(), Busy> {
        self.fake.restore_clipboard(saved)
    }
    fn clear_clipboard(&self) -> Result<(), Busy> {
        self.fake.clear_clipboard()
    }
    fn forget_copy(&self, text: &str) {
        self.fake.forget_copy(text);
        self.meddle(Moment::Forget);
    }
    fn pause(&self, time: Duration) {
        self.fake.pause(time)
    }
}

/// The last moment before the old clipboard goes back.
#[test]
fn a_write_while_our_copy_is_forgotten_stays() {
    let fake = copy_only();
    let desktop = Meddled {
        fake: fake.clone(),
        at: Moment::Forget,
        writes: "newer",
    };
    assert!(selected(&read_selection(&desktop, TARGET), "teh cat"));
    assert!(clipboard_is(&fake, &Contents::text("newer")));
}

/// The same text both times, but the count moved during the second read too: it is not our copy.
#[test]
fn a_count_that_moves_again_on_the_second_look_leaves_the_clipboard_alone() {
    let fake = copy_only();
    let desktop = Meddled {
        fake: fake.clone(),
        at: Moment::TextRead,
        writes: "teh cat",
    };
    let read = read_selection(&desktop, TARGET);
    assert!(selected(&read, "teh cat") && read.clipboard_back);
    assert!(clipboard_is(&fake, &Contents::text("teh cat")));
    assert!(fake.state().forgotten.is_empty());
}

// ---- A write by someone else between our steps ----

#[test]
fn a_write_after_the_save_and_before_our_copy_stops_the_read() {
    let fake = copy_only();
    let desktop = Meddled {
        fake: fake.clone(),
        at: Moment::FocusCheck(1),
        writes: "newer",
    };
    let read = read_selection(&desktop, TARGET);
    assert!(matches!(read.result, ReadResult::ClipboardUnsafe));
    assert!(read.clipboard_back);
    assert!(sent(&fake).is_empty());
    assert!(clipboard_is(&fake, &Contents::text("newer")));
}

#[test]
fn other_text_written_before_our_paste_stays_and_refuses_it() {
    let fake = FakeDesktop::new();
    let desktop = Meddled {
        fake: fake.clone(),
        at: Moment::FocusCheck(2),
        writes: "newer",
    };
    assert_eq!(
        paste(&desktop, TARGET, NEW),
        refused(NotPasted::ClipboardUnsafe)
    );
    assert!(sent(&fake).is_empty());
    assert!(clipboard_is(&fake, &Contents::text("newer")));
}

/// A clipboard tool may write our text again: that moves the count, and the paste goes on.
#[test]
fn our_own_text_written_again_before_our_paste_is_still_pasted() {
    let fake = FakeDesktop::new();
    let desktop = Meddled {
        fake: fake.clone(),
        at: Moment::FocusCheck(2),
        writes: NEW,
    };
    assert_eq!(paste(&desktop, TARGET, NEW), done(PasteResult::Pasted));
    assert!(sent(&fake) == [Chord::Paste]);
    assert!(fake.state().pasted == [Some(NEW.to_string())]);
    assert!(clipboard_is(&fake, &Contents::text("old")));
}

#[test]
fn a_different_image_written_straight_after_our_read_stays() {
    let fake = copy_only();
    let newer = Contents::of("public.png", &[8]);
    fake.state().after_copy = vec![(ms(40), Contents::of("public.png", &[7]))];
    fake.state().after_text_read = vec![newer.clone()];
    let read = read_selection(&fake, TARGET);
    assert!(matches!(
        read.result,
        ReadResult::NothingSelected { unanswered: None }
    ));
    assert!(read.clipboard_back);
    assert!(clipboard_is(&fake, &newer));
    assert!(fake.state().forgotten.is_empty(), "it is not our copy");
}

#[test]
fn a_write_before_a_failed_second_focus_check_stays() {
    let fake = FakeDesktop::new();
    fake.state().focus_lost_at_check = Some(2);
    let desktop = Meddled {
        fake: fake.clone(),
        at: Moment::FocusCheck(2),
        writes: "newer",
    };
    assert_eq!(
        paste(&desktop, TARGET, NEW),
        refused(NotPasted::TargetChanged)
    );
    assert!(sent(&fake).is_empty());
    assert!(clipboard_is(&fake, &Contents::text("newer")));
}

#[test]
fn a_write_before_the_system_refuses_our_paste_keys_stays() {
    let fake = FakeDesktop::new();
    fake.state().paste_keys = Sent::None;
    let desktop = Meddled {
        fake: fake.clone(),
        at: Moment::Send,
        writes: "newer",
    };
    assert_eq!(
        paste(&desktop, TARGET, NEW),
        refused(NotPasted::KeysRefused)
    );
    assert!(sent(&fake) == [Chord::Paste]);
    assert!(clipboard_is(&fake, &Contents::text("newer")));
}

/// `clipboard_back` stays true: nothing of the person's was lost.
#[test]
fn an_overtaken_write_of_our_text_leaves_the_newer_content() {
    let fake = FakeDesktop::new();
    fake.state().set_text = SetText::Overtaken;
    let outcome = paste(&fake, TARGET, NEW);
    assert!(matches!(outcome.result, PasteResult::Refused(_)));
    assert!(outcome.clipboard_back);
    assert!(sent(&fake).is_empty());
    assert!(clipboard_is(&fake, &Contents::text("newer")));
}
