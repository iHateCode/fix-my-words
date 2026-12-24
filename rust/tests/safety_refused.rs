//! Rule 2: a refused result is not thrown away by the next press of any shortcut.

use fix_my_words_poc::controller::Command;
use fix_my_words_poc::types::*;

#[allow(dead_code)] // each test file uses a different part of the rig
mod safety_support;
use safety_support::*;

const PRESSES: [(&str, Option<usize>); 3] = [
    ("the main shortcut", None),
    ("the command's own", Some(0)),
    ("another command's own", Some(1)),
];

fn forwards(rig: &Rig, from: usize) -> usize {
    rig.count(from, |event| matches!(event, Event::FocusPanel))
}

/// The press of `number` did nothing but bring the panel forward.
fn assert_only_forward(rig: &Rig, number: Option<usize>, case: &str) {
    let (from, requests) = (rig.len(), rig.requests());
    let (reads, sent) = {
        let state = rig.desktop.state();
        (state.direct_reads, state.sent.len())
    };
    rig.press(number, false);
    rig.settled();
    assert_eq!(forwards(rig, from), 1, "{case}: not brought forward");
    assert_eq!(rig.len(), from + 1, "{case}: the screen was touched");
    assert_eq!(rig.requests(), requests, "{case}: a request");
    let state = rig.desktop.state();
    assert_eq!(
        (state.direct_reads, state.sent.len()),
        (reads, sent),
        "{case}"
    );
}

fn copy(rig: &Rig) {
    assert!(rig.send(Command::Copy {
        had_keyboard: false
    }));
    rig.settled();
}

#[test]
fn the_first_press_of_any_shortcut_only_brings_the_panel_forward() {
    for (case, number) in PRESSES {
        let rig = Rig::new();
        rig.refused();
        assert_only_forward(&rig, number, case);
        copy(&rig);
        assert_eq!(rig.clipboard().as_deref(), Some(RESULT), "{case}");
    }
}

#[test]
fn a_second_press_with_the_keyboard_starts_a_new_fix() {
    for (case, number) in PRESSES {
        let rig = Rig::new();
        rig.refused();
        assert_only_forward(&rig, number, case);
        let (from, requests) = (rig.len(), rig.requests());
        rig.ai.reply(&["again"], Some(Ok(())));
        rig.press(number, true);
        match number {
            Some(_) => {
                rig.shows(
                    from,
                    "a new review",
                    |state| matches!(state, PanelState::Review { result, .. } if result == "again"),
                );
                assert_eq!(rig.requests(), requests + 1, "{case}");
            }
            None => rig.shows(from, "the list", |state| {
                matches!(state, PanelState::List { .. })
            }),
        }
        assert_eq!(forwards(&rig, from), 0, "{case}");
    }
}

/// The first press may be one shortcut and the second another.
#[test]
fn the_two_presses_may_be_of_different_shortcuts() {
    for (first, second) in [(None, Some(0)), (Some(1), None)] {
        let rig = Rig::new();
        rig.refused();
        assert_only_forward(&rig, first, "first");
        let from = rig.len();
        rig.ai.reply(&["again"], Some(Ok(())));
        rig.press(second, true);
        rig.shows(from, "something new", |state| {
            !matches!(state, PanelState::NotPasted { .. })
        });
        assert_eq!(forwards(&rig, from), 0);
    }
}

#[test]
fn a_panel_that_already_has_the_keyboard_is_not_brought_forward() {
    for (case, number) in PRESSES {
        let rig = Rig::new();
        rig.refused();
        let from = rig.len();
        rig.ai.reply(&["again"], Some(Ok(())));
        rig.press(number, true);
        rig.shows(from, case, |state| {
            !matches!(state, PanelState::NotPasted { .. })
        });
        assert_eq!(forwards(&rig, from), 0, "{case}");
    }
}

#[test]
fn each_refused_result_gets_its_own_first_press() {
    let rig = Rig::new();
    rig.refused();
    assert_only_forward(&rig, Some(0), "first panel");
    assert!(rig.send(Command::Dismiss {
        had_keyboard: false
    }));
    rig.settled();
    rig.review();
    let next = rig.desktop.state().focus_checks + 1;
    rig.desktop.state().focus_lost_at_check = Some(next);
    rig.replace(true);
    rig.desktop.state().focus_lost_at_check = None;
    assert_only_forward(&rig, Some(0), "second panel");
}

#[test]
fn the_panel_comes_forward_even_when_no_new_fix_could_start() {
    let rig = Rig::new();
    rig.refused();
    rig.keys.state().key = None;
    rig.desktop.state().front = None;
    assert_only_forward(&rig, Some(0), "no key, no target");
    copy(&rig);
    assert_eq!(rig.clipboard().as_deref(), Some(RESULT));
}

#[test]
fn a_copied_or_dismissed_result_holds_no_press_back() {
    for dismiss in [false, true] {
        let rig = Rig::new();
        rig.refused();
        if dismiss {
            assert!(rig.send(Command::Dismiss {
                had_keyboard: false
            }));
            rig.settled();
        } else {
            copy(&rig);
        }
        let from = rig.len();
        rig.ai.reply(&["again"], Some(Ok(())));
        rig.press(Some(0), false);
        rig.shows(from, "a new review", |state| {
            matches!(state, PanelState::Review { .. })
        });
        assert_eq!(forwards(&rig, from), 0);
    }
}

/// Panels that paste nothing and hold no result: the next press starts afresh, as today.
#[test]
fn a_panel_without_a_result_holds_no_press_back() {
    type Spoil = fn(&Rig);
    let cases: [(&str, Spoil); 4] = [
        ("unsafe clipboard", |rig| {
            let mut state = rig.desktop.state();
            state.direct = DirectRead::Unavailable;
            state.cannot_save = true;
        }),
        ("no access", |rig| {
            rig.desktop.state().access = Access::Blocked
        }),
        ("nothing selected", |rig| {
            rig.desktop.state().direct = DirectRead::Text("  ".into())
        }),
        ("a failed request", |rig| {
            rig.ai.reply(&[""; 0], Some(Err(AiError::Unauthorized)))
        }),
    ];
    for (case, spoil) in cases {
        let rig = Rig::new();
        spoil(&rig);
        let from = rig.len();
        rig.press(Some(0), false);
        rig.shows(from, case, |state| {
            matches!(state, PanelState::Failed(_) | PanelState::ClipboardUnsafe)
        });
        rig.settled();
        {
            let mut state = rig.desktop.state();
            state.direct = DirectRead::Text(SELECTED.into());
            state.cannot_save = false;
            state.access = Access::Allowed;
        }
        let from = rig.len();
        rig.ai.reply(&[RESULT], Some(Ok(())));
        rig.press(Some(0), false);
        rig.shows(from, case, |state| {
            matches!(state, PanelState::Review { .. })
        });
        assert_eq!(forwards(&rig, from), 0, "{case}");
    }
}

#[test]
fn a_review_that_was_never_refused_holds_no_press_back() {
    let rig = Rig::new();
    rig.review();
    let from = rig.len();
    rig.ai.reply(&["again"], Some(Ok(())));
    rig.press(Some(0), false);
    rig.shows(
        from,
        "a new review",
        |state| matches!(state, PanelState::Review { result, .. } if result == "again"),
    );
    assert_eq!(forwards(&rig, from), 0);
}
