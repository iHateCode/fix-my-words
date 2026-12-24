//! Rule 1: after the panel has lost the keyboard, Replace reads the selection again before it pastes.
//! Replace is the same command for the button and for Return.

use std::sync::atomic::Ordering;
use std::time::Duration;

use fix_my_words_poc::app::keyboard::KeptKeyboard;
use fix_my_words_poc::controller::Command;
use fix_my_words_poc::types::*;

#[allow(dead_code)] // each test file uses a different part of the rig
mod safety_support;
use safety_support::desktop::{Contents, DesktopState};
use safety_support::*;

/// How the text box is read.
#[derive(Clone, Copy, Debug)]
enum Way {
    Direct,
    ByCopy,
}
const WAYS: [Way; 2] = [Way::Direct, Way::ByCopy];

/// The box holds `text` from now on. None: nothing is selected.
fn select(state: &mut DesktopState, way: Way, text: Option<&str>) {
    match way {
        Way::Direct => {
            // An empty direct answer is looked at again through Copy, which then finds nothing.
            state.direct = DirectRead::Text(text.unwrap_or_default().into());
            state.after_copy = vec![];
        }
        Way::ByCopy => {
            state.direct = DirectRead::Unavailable;
            state.after_copy = text
                .map(|text| (Duration::from_millis(30), Contents::text(text)))
                .into_iter()
                .collect();
        }
    }
}

fn reviewed(way: Way) -> Rig {
    let rig = Rig::new();
    select(&mut rig.desktop.state(), way, Some(SELECTED));
    rig.review();
    rig
}

/// How often the text box has been read, by either way.
fn reads(rig: &Rig) -> (usize, usize) {
    let state = rig.desktop.state();
    let copies = state.sent.iter().filter(|chord| **chord == Chord::Copy);
    (state.direct_reads, copies.count())
}

fn assert_refused(rig: &Rig, from: usize, case: &str) {
    assert!(rig.pasted().is_empty(), "{case}: pasted {:?}", rig.pasted());
    assert!(
        !rig.desktop.state().sent.contains(&Chord::Paste),
        "{case}: Paste was pressed"
    );
    assert_eq!(rig.refusals(from), 1, "{case}: no refused panel");
    assert!(rig.kept.lock().unwrap().is_empty(), "{case}: in history");
}

/// Copy on the refused panel gives the result, and nothing else was lost on the way.
fn assert_copy_works(rig: &Rig) {
    assert!(rig.send(Command::Copy {
        had_keyboard: false
    }));
    rig.settled();
    assert_eq!(rig.clipboard().as_deref(), Some(RESULT));
}

#[test]
fn the_same_text_is_read_again_and_pasted() {
    for way in WAYS {
        let rig = reviewed(way);
        let before = reads(&rig);
        rig.replace(false);
        assert_eq!(rig.pasted(), [Some(RESULT.into())], "{way:?}");
        match way {
            Way::Direct => assert!(reads(&rig).0 > before.0, "no second read"),
            Way::ByCopy => assert!(reads(&rig).1 > before.1, "no second read"),
        }
        assert_eq!(rig.clipboard().as_deref(), Some("old"), "{way:?}");
        assert_eq!(
            *rig.kept.lock().unwrap(),
            [(SELECTED.into(), RESULT.into())]
        );
    }
}

#[test]
fn another_text_is_not_pasted_over() {
    for way in WAYS {
        for other in ["a dog", "teh cat ", " teh cat", "teh ca", "Teh cat", RESULT] {
            let rig = reviewed(way);
            select(&mut rig.desktop.state(), way, Some(other));
            let from = rig.len();
            rig.replace(false);
            assert_refused(&rig, from, &format!("{way:?} {other:?}"));
            assert_eq!(rig.clipboard().as_deref(), Some("old"), "{way:?}");
            assert_copy_works(&rig);
        }
    }
}

#[test]
fn an_empty_selection_is_not_pasted_into() {
    for way in WAYS {
        for nothing in [None, Some("  \n")] {
            let rig = reviewed(way);
            select(&mut rig.desktop.state(), way, nothing);
            let from = rig.len();
            rig.replace(false);
            assert_refused(&rig, from, &format!("{way:?} {nothing:?}"));
            assert_eq!(rig.clipboard().as_deref(), Some("old"));
            assert_copy_works(&rig);
        }
    }
}

#[test]
fn a_selection_that_cannot_be_read_is_not_pasted_into() {
    type Break = fn(&mut DesktopState);
    let cases: [(&str, Way, Break); 7] = [
        ("password box", Way::Direct, |s| {
            s.direct = DirectRead::Password
        }),
        ("no access", Way::Direct, |s| s.access = Access::Blocked),
        ("clipboard unsafe", Way::ByCopy, |s| s.cannot_save = true),
        ("copy refused", Way::ByCopy, |s| s.copy_keys = Sent::None),
        ("clipboard busy", Way::ByCopy, |s| s.cannot_read_text = true),
        ("keys held", Way::ByCopy, |s| {
            s.keys_held_until = s.now + Duration::from_secs(60)
        }),
        ("an image", Way::ByCopy, |s| {
            s.after_copy = vec![(Duration::from_millis(30), Contents::of("image", b"png"))]
        }),
    ];
    for (case, way, spoil) in cases {
        let rig = reviewed(way);
        spoil(&mut rig.desktop.state());
        let from = rig.len();
        rig.replace(false);
        assert_refused(&rig, from, case);
        assert_eq!(rig.clipboard().as_deref(), Some("old"), "{case}");
    }
}

/// The box is not the one it was: not even Copy may be pressed there.
#[test]
fn another_box_is_neither_read_by_keys_nor_pasted_into() {
    for way in WAYS {
        let rig = reviewed(way);
        let before = reads(&rig);
        let next = rig.desktop.state().focus_checks + 1;
        rig.desktop.state().focus_lost_at_check = Some(next);
        let from = rig.len();
        rig.replace(false);
        assert_refused(&rig, from, &format!("{way:?}"));
        assert_eq!(reads(&rig).1, before.1, "{way:?}: Copy in another box");
        assert_eq!(rig.clipboard().as_deref(), Some("old"));
    }
}

/// Else the second Cmd+C would land in our own panel.
#[test]
fn the_second_copy_goes_to_the_target_with_the_panel_out_of_the_way() {
    let rig = reviewed(Way::ByCopy);
    let brought = rig.desktop.state().brought_to_front.len();
    let pressed = rig.chords.lock().unwrap().len();
    rig.replace(false);
    let chords = rig.chords.lock().unwrap()[pressed..].to_vec();
    assert_eq!(chords.first().map(|c| c.0), Some(Chord::Copy), "{chords:?}");
    for (chord, then, hidden) in chords {
        assert!(then > brought, "{chord:?} before the target was in front");
        assert!(hidden, "{chord:?} with the panel on the screen");
    }
    assert!(
        rig.desktop
            .state()
            .brought_to_front
            .iter()
            .all(|to| *to == safety_support::desktop::TARGET)
    );
    // Windows would keep the second copy in Win+V, as it would the first.
    assert_eq!(rig.desktop.state().forgotten, [SELECTED, SELECTED]);
}

#[test]
fn a_clipboard_with_no_text_is_put_back_in_every_case() {
    for way in WAYS {
        for now in [SELECTED, "a dog"] {
            let rig = reviewed(way);
            let image = Contents::of("image", b"png");
            rig.desktop.state().write(image.clone());
            select(&mut rig.desktop.state(), way, Some(now));
            rig.replace(false);
            assert!(rig.desktop.state().clipboard == image, "{way:?} {now:?}");
        }
    }
}

#[test]
fn an_empty_clipboard_stays_empty() {
    let rig = reviewed(Way::ByCopy);
    rig.desktop.state().write(Contents::default());
    select(&mut rig.desktop.state(), Way::ByCopy, Some("a dog"));
    rig.replace(false);
    assert!(rig.desktop.state().clipboard == Contents::default());
}

#[test]
fn a_clipboard_that_cannot_be_put_back_is_said() {
    let rig = reviewed(Way::ByCopy);
    select(&mut rig.desktop.state(), Way::ByCopy, Some("a dog"));
    rig.desktop.state().cannot_put_back = true;
    let from = rig.len();
    rig.replace(false);
    assert_refused(&rig, from, "not put back");
    let said = rig.count(from, |event| {
        matches!(
            event,
            Event::Show {
                clipboard_lost: true,
                ..
            }
        )
    });
    assert!(said > 0, "the loss was not said");
}

#[test]
fn a_panel_that_kept_the_keyboard_pastes_without_a_second_read() {
    for way in WAYS {
        let rig = reviewed(way);
        // Would be refused if it were read.
        select(&mut rig.desktop.state(), way, Some("a dog"));
        let before = reads(&rig);
        rig.replace(true);
        assert_eq!(reads(&rig), before, "{way:?}");
        assert_eq!(rig.pasted(), [Some(RESULT.into())]);
        assert_eq!(rig.clipboard().as_deref(), Some("old"));
    }
}

/// A click on the panel gives the keyboard back, but it was lost, so Replace must be told so.
#[test]
fn a_keyboard_lost_and_regained_was_not_kept() {
    let keyboard = KeptKeyboard::default();
    keyboard.opened(true);
    assert!(keyboard.kept(true));
    keyboard.lost();
    assert!(!keyboard.kept(true));
    keyboard.closed();
    keyboard.opened(false);
    assert!(!keyboard.kept(true));
}

#[test]
fn a_second_replace_after_a_refusal_does_nothing() {
    let rig = reviewed(Way::Direct);
    select(&mut rig.desktop.state(), Way::Direct, Some("a dog"));
    rig.replace(false);
    select(&mut rig.desktop.state(), Way::Direct, Some(SELECTED));
    rig.replace(false);
    rig.replace(true);
    assert!(rig.pasted().is_empty());
}

#[test]
fn an_instant_result_keeps_its_own_rule() {
    for (had_keyboard, pasted) in [(true, 1), (false, 0)] {
        let rig = Rig::new();
        rig.ai.reply(&[RESULT], Some(Ok(())));
        rig.press(Some(INSTANT), false);
        let mut instant = None;
        while instant.is_none() {
            std::thread::sleep(Duration::from_millis(1));
            instant = rig.events.lock().unwrap().iter().find_map(|e| match e {
                Event::AcceptIfKept(number) => Some(*number),
                _ => None,
            });
        }
        rig.settled();
        let before = reads(&rig);
        rig.in_use.store(true, Ordering::SeqCst);
        assert!(rig.send(Command::AcceptInstant {
            number: instant.unwrap(),
            had_keyboard,
        }));
        rig.settled();
        assert_eq!(rig.pasted().len(), pasted);
        assert_eq!(reads(&rig), before);
    }
}
