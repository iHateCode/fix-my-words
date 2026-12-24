//! Piece 2, the rules of the panel that need no window: the changes in words (test 8), the text and the
//! rectangles of "Changes" (test 9, without the pictures), what Cmd+C copies, the line that says how to
//! reach the panel, and which screen holds a rectangle.

use std::cell::RefCell;
use std::ops::Range;

use fix_my_words_poc::changes::{
    Change, CopyKey, Letter, Mark, Shown, copy_key, even_lines, marks, selected, shown, spoken,
};
use fix_my_words_poc::types::*;
use fix_my_words_poc::view::{go_to_line, screen_of};
use serde_json::Value;
use unicode_segmentation::UnicodeSegmentation;

use DiffKind::{Added, Removed, Same};

fn spans(parts: &[(DiffKind, &str)]) -> Vec<DiffSpan> {
    parts
        .iter()
        .map(|(kind, text)| DiffSpan {
            kind: *kind,
            text: text.to_string(),
        })
        .collect()
}

fn json(path: &str) -> Value {
    let path = format!("{}/../{path}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&path).expect(&path)).expect(&path)
}

fn read_spans(value: &Value) -> Vec<DiffSpan> {
    let spans = value.as_array().expect("spans").iter();
    spans
        .map(|value| DiffSpan {
            kind: match value["kind"].as_str().unwrap() {
                "same" => Same,
                "removed" => Removed,
                "added" => Added,
                other => panic!("unknown kind {other}"),
            },
            text: value["text"].as_str().unwrap().to_string(),
        })
        .collect()
}

/// The 16 shared cases, then the 500 answers of the Swift code.
fn all_cases() -> Vec<Vec<DiffSpan>> {
    let shared = json("shared/tests/word-diff.json");
    let shared = shared["cases"].as_array().unwrap();
    assert_eq!(shared.len(), 16);
    let swift = json("windows/tests/FixMyWords.Core.Tests/Data/swift-word-diff.json");
    let swift = swift["cases"].as_array().unwrap();
    assert_eq!(swift.len(), 500);
    let shared = shared.iter().map(|case| read_spans(&case["expected"]));
    let swift = swift.iter().map(|case| read_spans(&case["spans"]));
    shared.chain(swift).collect()
}

// ---- Test 8: the changes in words ----

#[test]
fn spoken_says_what_the_mac_app_says_for_the_shared_cases() {
    let suite = json("shared/tests/word-diff.json");
    let expected = [
        ("identical", "Hello world"),
        ("both-empty", ""),
        ("from-empty", "{+hi+}"),
        ("to-empty", "[-hi there-]"),
        ("two-word-swaps", "I [-has-]{+have+} [-a-]{+an+} apple"),
        ("word-added-at-end", "Hello world{+ again+}"),
        ("word-removed-at-start", "[-Well -]hello"),
        ("double-space-collapsed", "a[-  -]{+ +}b"),
        ("line-break-kept", "one\n[-two-]{+three+}"),
        ("line-break-to-space", "one[-\n-]{+ +}two"),
    ];
    for (id, words) in expected {
        let cases = suite["cases"].as_array().unwrap();
        let case = cases.iter().find(|case| case["id"] == id).expect(id);
        assert_eq!(spoken(&read_spans(&case["expected"])), words, "{id}");
    }
}

/// `PreviewView.describe`, over every case there is.
#[test]
fn spoken_marks_each_span_and_changes_nothing_else() {
    for case in all_cases() {
        let described: String = case
            .iter()
            .map(|span| match span.kind {
                Same => span.text.clone(),
                Removed => format!("[-{}-]", span.text),
                Added => format!("{{+{}+}}", span.text),
            })
            .collect();
        assert_eq!(spoken(&case), described);
    }
}

#[test]
fn spoken_keeps_line_endings_and_marks_as_they_are() {
    let case = spans(&[(Same, "a\r\n"), (Removed, "[-x-]\r"), (Added, "\t👩‍👩‍👧 ")]);
    assert_eq!(spoken(&case), "a\r\n[-[-x-]\r-]{+\t👩‍👩‍👧 +}");
}

// ---- The text of both boxes ----

#[test]
fn even_lines_turns_each_line_ending_into_one_newline() {
    for (text, even) in [
        ("", ""),
        ("a\r\nb", "a\nb"),
        ("a\rb", "a\nb"),
        ("a\nb", "a\nb"),
        ("a\r\n\r\nb", "a\n\nb"),
        ("a\r\rb", "a\n\nb"),
        ("a\n\rb", "a\n\nb"),
        ("a\r\r\nb", "a\n\nb"),
        ("\r\n", "\n"),
        ("end\r", "end\n"),
    ] {
        assert_eq!(even_lines(text), even, "{text:?}");
    }
}

#[test]
fn even_lines_changes_nothing_else() {
    let text = "  two  spaces \t tab\t\n   \nمرحبا 👩‍👩‍👧 e\u{301} a\u{a0}b \u{2028}\u{b}\u{c} ";
    assert_eq!(even_lines(text), text);
}

// ---- What "Changes" holds ----

/// What always holds, and gives each change with its words.
fn checked(case: &[DiffSpan]) -> (String, Vec<(DiffKind, String)>) {
    let shown = shown(case);
    let mut end = 0;
    let changes = shown.changes.iter().map(|Change { kind, bytes }| {
        assert!(*kind != Same, "a change that is no change");
        assert!(bytes.start >= end && bytes.end > bytes.start, "{bytes:?}");
        end = bytes.end;
        let words = shown.text.get(bytes.clone()).expect("on letter boundaries");
        (*kind, words.to_string())
    });
    let changes = changes.collect();
    (shown.text, changes)
}

#[test]
fn the_text_holds_every_span_and_the_changes_point_at_theirs() {
    for case in all_cases() {
        let joined: String = case.iter().map(|span| span.text.as_str()).collect();
        let (text, changes) = checked(&case);
        assert_eq!(text, even_lines(&joined));
        // A line ending split over two spans belongs to either: the next test.
        let split = case
            .windows(2)
            .any(|pair| pair[0].text.ends_with('\r') && pair[1].text.starts_with('\n'));
        if !split {
            let wanted: Vec<(DiffKind, String)> = case
                .iter()
                .filter(|span| span.kind != Same && !span.text.is_empty())
                .map(|span| (span.kind, even_lines(&span.text)))
                .collect();
            assert_eq!(changes, wanted, "{joined:?}");
        }
    }
}

#[test]
fn removed_words_stay_in_the_text_and_the_bytes_count_emoji_and_arabic() {
    let case = spans(&[
        (Same, "é 👩‍👩‍👧 "),
        (Removed, "مرحبا"),
        (Added, "👍🏽"),
        (Same, "\tz "),
    ]);
    let (text, changes) = checked(&case);
    assert_eq!(text, "é 👩‍👩‍👧 مرحبا👍🏽\tz ");
    assert_eq!(
        changes,
        [(Removed, "مرحبا".to_string()), (Added, "👍🏽".to_string())]
    );
}

#[test]
fn a_line_ending_split_over_two_spans_is_one() {
    for (first, second) in [(Same, Added), (Removed, Same), (Removed, Added)] {
        let (text, _) = checked(&spans(&[(first, "a\r"), (second, "\nb")]));
        assert_eq!(text, "a\nb", "{first:?} {second:?}");
    }
    // The change after it still points at its own words.
    let case = spans(&[(Same, "a\r"), (Same, "\n"), (Added, "b")]);
    assert_eq!(checked(&case), ("a\nb".into(), vec![(Added, "b".into())]));
    // A span that was only the second half leaves no empty change.
    let (text, _) = checked(&spans(&[(Same, "a\r"), (Added, "\n"), (Same, "b")]));
    assert_eq!(text, "a\nb");
}

#[test]
fn empty_spans_make_no_change() {
    let case = spans(&[(Removed, ""), (Same, "a"), (Added, "")]);
    assert_eq!(checked(&case), ("a".into(), vec![]));
    assert_eq!(checked(&[]), (String::new(), vec![]));
}

// ---- The rectangles ----

const HIGH: f32 = 16.;

fn at(left: f32, right: f32, line: u8) -> Option<Letter> {
    Some(Letter {
        left,
        right,
        top: f32::from(line) * HIGH,
        height: HIGH,
    })
}

/// Each letter is 10 wide; `\n` starts a line, and a line also wraps after `columns` letters.
fn grid(text: &str, columns: usize) -> impl Fn(Range<usize>) -> Option<Letter> + '_ {
    move |bytes| {
        let (mut line, mut column) = (0, 0);
        for (start, letter) in text.grapheme_indices(true) {
            if column == columns && letter != "\n" {
                (line, column) = (line + 1, 0);
            }
            if start == bytes.start {
                assert_eq!(letter, &text[bytes.clone()], "one letter at a time");
                return at(column as f32 * 10., column as f32 * 10. + 10., line);
            }
            if letter == "\n" {
                (line, column) = (line + 1, 0);
            } else {
                column += 1;
            }
        }
        panic!("no letter at {bytes:?}");
    }
}

fn changed(text: &str, changes: &[(DiffKind, Range<usize>)]) -> Shown {
    Shown {
        text: text.into(),
        changes: changes
            .iter()
            .map(|(kind, bytes)| Change {
                kind: *kind,
                bytes: bytes.clone(),
            })
            .collect(),
    }
}

/// (kind, x, width, line), by line and then from the left.
fn rows(marks: &[Mark]) -> Vec<(DiffKind, f32, f32, f32)> {
    let mut rows: Vec<_> = marks
        .iter()
        .map(|mark| {
            assert_eq!(mark.height, HIGH);
            (mark.kind, mark.x, mark.width, mark.y / HIGH)
        })
        .collect();
    rows.sort_by(|a, b| (a.3, a.1).partial_cmp(&(b.3, b.1)).unwrap());
    rows
}

#[test]
fn a_short_change_has_one_rectangle_and_each_change_its_own_colour() {
    // Removed and added stand side by side, with nothing between.
    let shown = changed("I hashave it", &[(Removed, 2..5), (Added, 5..9)]);
    let got = marks(&shown, 400., grid(&shown.text, 100));
    assert_eq!(
        got.iter().map(|m| m.kind).collect::<Vec<_>>(),
        [Removed, Added]
    );
    assert_eq!(rows(&got), [(Removed, 20., 30., 0.), (Added, 50., 40., 0.)]);
}

#[test]
fn two_changes_of_one_kind_that_touch_do_not_share_a_rectangle() {
    let shown = changed("abcd", &[(Added, 0..2), (Added, 2..4)]);
    let got = marks(&shown, 400., grid(&shown.text, 100));
    assert_eq!(rows(&got), [(Added, 0., 20., 0.), (Added, 20., 20., 0.)]);
}

#[test]
fn a_change_that_wraps_has_a_rectangle_on_each_line() {
    let shown = changed("abcdefghijkl", &[(Added, 3..10)]);
    let got = marks(&shown, 40., grid(&shown.text, 4));
    assert_eq!(
        rows(&got),
        [
            (Added, 30., 10., 0.),
            (Added, 0., 40., 1.),
            (Added, 0., 20., 2.),
        ]
    );
}

#[test]
fn a_line_ending_is_never_asked_for_and_has_no_rectangle() {
    let shown = changed("ab\n\ncd", &[(Removed, 1..5)]);
    let asked = RefCell::new(Vec::new());
    let letter = grid(&shown.text, 100);
    let got = marks(&shown, 400., |bytes| {
        asked
            .borrow_mut()
            .push(shown.text[bytes.clone()].to_string());
        letter(bytes)
    });
    assert!(asked.borrow().iter().all(|l| l != "\n"), "{asked:?}");
    assert_eq!(
        rows(&got),
        [(Removed, 10., 10., 0.), (Removed, 0., 10., 2.)]
    );
    let only = changed("a\nb", &[(Removed, 1..2)]);
    assert!(marks(&only, 400., |_| panic!("asked for a line ending")).is_empty());
}

#[test]
fn each_user_perceived_letter_is_asked_for_whole() {
    let text = "x e\u{301}👩‍👩‍👧👍🏽 لا";
    let shown = changed(text, &[(Added, 2..text.len())]);
    let asked = RefCell::new(Vec::new());
    marks(&shown, 400., |bytes| {
        asked.borrow_mut().push(text[bytes].to_string());
        at(0., 10., 0)
    });
    let mut asked = asked.into_inner();
    let mut wanted: Vec<&str> = text[2..].graphemes(true).collect();
    asked.sort();
    asked.dedup();
    wanted.sort();
    assert_eq!(asked, wanted);
}

#[test]
fn a_letter_without_a_place_is_left_out() {
    let shown = changed("abc", &[(Added, 0..3)]);
    assert!(marks(&shown, 400., |_| None).is_empty());
    let got = marks(&shown, 400., |bytes| match bytes.start {
        1 => None,
        start => at(start as f32 * 10., start as f32 * 10. + 10., 0),
    });
    assert_eq!(rows(&got), [(Added, 0., 10., 0.), (Added, 20., 10., 0.)]);
}

/// Where the second letter starts, after a first one from 0 to 10.
fn with_gap(second: f32) -> usize {
    let shown = changed("ab", &[(Added, 0..2)]);
    marks(&shown, 400., |bytes| match bytes.start {
        0 => at(0., 10., 0),
        _ => at(second, second + 10., 0),
    })
    .len()
}

#[test]
fn letters_less_than_a_pixel_apart_share_a_rectangle() {
    assert_eq!(with_gap(10.), 1);
    assert_eq!(with_gap(10.75), 1);
    assert_eq!(with_gap(9.5), 1);
    assert_eq!(with_gap(11.5), 2);
    assert_eq!(with_gap(40.), 2);
}

/// In Arabic each next letter is to the left of the one before.
#[test]
fn right_to_left_letters_share_a_rectangle() {
    let shown = changed("مرحبا", &[(Removed, 0..10)]);
    let got = marks(&shown, 400., |bytes| {
        let right = 200. - bytes.start as f32 * 5.;
        at(right - 10., right, 0)
    });
    assert_eq!(rows(&got), [(Removed, 150., 50., 0.)]);
}

/// "ab " then Arabic, with the change over the space and the first Arabic letter, which is drawn at the
/// far end of the Arabic run.
#[test]
fn mixed_directions_give_more_than_one_rectangle() {
    let shown = changed("ab مر", &[(Added, 1..5)]);
    let got = marks(&shown, 400., |bytes| match bytes.start {
        1 => at(10., 20., 0),
        2 => at(20., 30., 0),
        _ => at(40., 50., 0),
    });
    assert_eq!(rows(&got), [(Added, 10., 20., 0.), (Added, 40., 10., 0.)]);
}

#[test]
fn nothing_reaches_past_the_width_and_nothing_is_without_one() {
    // The hanging spaces of a wrapped line.
    let shown = changed("ab     ", &[(Removed, 0..7)]);
    let got = marks(&shown, 35., grid(&shown.text, 100));
    assert_eq!(rows(&got), [(Removed, 0., 35., 0.)]);
    // All of it past the width, or with no width of its own.
    let past = changed("abcdef", &[(Added, 4..6)]);
    assert!(marks(&past, 40., grid(&past.text, 100)).is_empty());
    let flat = changed("a", &[(Added, 0..1)]);
    assert!(marks(&flat, 40., |_| at(10., 10., 0)).is_empty());
}

// ---- What Cmd+C copies ----

#[test]
fn a_selection_is_exactly_its_letters_from_either_end() {
    let text = "a\t👩‍👩‍👧  مرحبا\n e\u{301}é ";
    let ends: Vec<usize> = text
        .char_indices()
        .map(|(start, _)| start)
        .chain([text.len()])
        .collect();
    for &from in &ends {
        for &to in &ends {
            let wanted = (from != to).then(|| &text[from.min(to)..from.max(to)]);
            assert_eq!(
                selected(text, from as i32, to as i32),
                wanted,
                "{from}..{to}"
            );
        }
    }
}

#[test]
fn a_bad_end_selects_nothing() {
    for (text, bad) in [("é", 1), ("م", 1), ("👍", 2), ("abc", 4), ("abc", -1)] {
        for (anchor, cursor) in [(0, bad), (bad, 0)] {
            assert_eq!(selected(text, anchor, cursor), None, "{text} {bad}");
        }
    }
    assert_eq!(selected("", 0, 0), None);
    assert_eq!(selected("abc", i32::MIN, i32::MAX), None);
}

#[test]
fn a_selection_wins_and_without_one_the_whole_result_if_offered() {
    for has_result in [true, false] {
        assert_eq!(
            copy_key(Some(" a\n"), has_result),
            CopyKey::Part(" a\n"),
            "{has_result}"
        );
    }
    assert_eq!(copy_key(None, true), CopyKey::Whole);
    assert_eq!(copy_key(None, false), CopyKey::Nothing);
}

// ---- "Press ⌘⇧W to go to this panel." ----

fn refused(why: NotPasted) -> PanelState {
    PanelState::NotPasted {
        result: "r".into(),
        why,
    }
}

#[test]
fn a_refused_paste_without_the_keyboard_says_how_to_reach_the_panel() {
    for why in [
        NotPasted::TargetChanged,
        NotPasted::LostKeyboard,
        NotPasted::KeysHeld,
        NotPasted::KeysRefused,
        NotPasted::ClipboardUnsafe,
    ] {
        for (shortcut, line) in [
            ("⌘⇧W", "Press ⌘⇧W to go to this panel."),
            ("Ctrl+Alt+F", "Press Ctrl+Alt+F to go to this panel."),
        ] {
            let got = go_to_line(&refused(why), false, Some(shortcut));
            assert_eq!(got.as_deref(), Some(line), "{why:?}");
        }
        assert_eq!(go_to_line(&refused(why), true, Some("⌘⇧W")), None);
        assert_eq!(go_to_line(&refused(why), false, Some("")), None);
        assert_eq!(go_to_line(&refused(why), false, None), None);
    }
}

#[test]
fn no_other_panel_has_that_line() {
    let states = [
        PanelState::List { commands: vec![] },
        PanelState::Working {
            partial: "r".into(),
        },
        PanelState::Review {
            result: "r".into(),
            diff: vec![],
            used_backup: false,
        },
        PanelState::NoChanges,
        PanelState::Failed(Failure {
            message: "m".into(),
            button: Some(Button::Retry),
        }),
        PanelState::MayHavePasted,
        PanelState::ClipboardUnsafe,
        PanelState::Closed,
    ];
    for (number, state) in states.iter().enumerate() {
        assert_eq!(go_to_line(state, false, Some("⌘⇧W")), None, "{number}");
    }
}

// ---- Which screen holds a rectangle ----

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn a_rectangle_belongs_to_the_screen_with_its_centre_else_the_most_of_it() {
    let screens = [rect(0, 0, 1000, 800), rect(-800, -200, 800, 600)];
    assert_eq!(screen_of(rect(100, 100, 50, 50), &screens), Some(0));
    assert_eq!(screen_of(rect(-700, -100, 50, 50), &screens), Some(1));
    // Half off: the centre decides.
    assert_eq!(screen_of(rect(-140, 100, 200, 100), &screens), Some(1));
    assert_eq!(screen_of(rect(-60, 100, 200, 100), &screens), Some(0));
    // The centre is below both screens, and most of it is over the second in the list.
    let under = [rect(0, 0, 100, 100), rect(100, 0, 300, 100)];
    assert_eq!(screen_of(rect(80, 90, 200, 100), &under), Some(1));
    // On no screen at all.
    assert_eq!(screen_of(rect(5000, 5000, 10, 10), &screens), Some(0));
    assert_eq!(screen_of(rect(0, 0, 10, 10), &[]), None);
}
