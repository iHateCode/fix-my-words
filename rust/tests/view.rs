//! The two jobs of `view`: where the panel goes, and how the changes are drawn without the user's text
//! acting as markup.

use fix_my_words_poc::types::*;
use fix_my_words_poc::view::{markup, place};
use i_slint_core::styled_text::get_raw_text;
use serde_json::Value;
use slint::StyledText;

// ---- The text of the picture ----

/// What may differ between the text and its picture: line endings, no-break spaces, tabs, what is on a
/// blank line, and Slint's placeholder character.
fn even(text: &str) -> String {
    let text = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace(['\u{00A0}', '\t'], " ")
        .replace('\u{E541}', "\u{FFFD}");
    let lines: Vec<&str> = text
        .split('\n')
        .map(|line| if line.trim().is_empty() { "" } else { line })
        .collect();
    lines.join("\n")
}

fn span(kind: DiffKind, text: &str) -> DiffSpan {
    DiffSpan {
        kind,
        text: text.into(),
    }
}

/// The picture shows the text of every span, removed ones too, and holds no link.
fn draws(spans: &[DiffSpan]) -> StyledText {
    let picture = markup(spans);
    let wanted: String = spans.iter().map(|s| s.text.as_str()).collect();
    let got = get_raw_text(&picture).into_owned();
    assert!(
        even(&got) == even(&wanted),
        "{wanted:?} was drawn as {got:?}"
    );
    let debug = format!("{picture:?}");
    assert!(!debug.contains("style: Link"), "{wanted:?} made a link");
    picture
}

/// When the parser fails, `markup` falls back to plain text, which has no colour. So a change that
/// comes out as plain text did not parse.
fn parses(spans: &[DiffSpan]) {
    let picture = draws(spans);
    let plain = StyledText::from_plain_text(&get_raw_text(&picture));
    let text = get_raw_text(&picture);
    assert!(picture != plain, "drawn without any mark: {text:?}");
}

/// A change with something to see must be marked, so it may not fall back to plain text.
fn drawn(spans: &[DiffSpan]) {
    let visible = |s: &DiffSpan| s.kind != DiffKind::Same && !s.text.trim().is_empty();
    if spans.iter().any(visible) {
        parses(spans);
    } else {
        draws(spans);
    }
}

fn json(path: &str) -> Value {
    let path = format!("{}/../{path}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&path).expect(&path)).expect(&path)
}

fn spans(value: &Value) -> Vec<DiffSpan> {
    let spans = value.as_array().expect("spans").iter();
    spans
        .map(|value| {
            let kind = match value["kind"].as_str().unwrap() {
                "same" => DiffKind::Same,
                "removed" => DiffKind::Removed,
                "added" => DiffKind::Added,
                other => panic!("unknown kind {other}"),
            };
            span(kind, value["text"].as_str().unwrap())
        })
        .collect()
}

#[test]
fn the_shared_word_diff_cases_are_drawn() {
    let suite = json("shared/tests/word-diff.json");
    let cases = suite["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 16);
    for case in cases {
        drawn(&spans(&case["expected"]));
    }
}

#[test]
fn the_500_swift_answers_are_drawn() {
    let suite = json("windows/tests/FixMyWords.Core.Tests/Data/swift-word-diff.json");
    let cases = suite["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 500);
    for case in cases {
        drawn(&spans(&case["spans"]));
    }
}

const HOSTILE: &[&str] = &[
    "[click](https://example.com)",
    "![picture](https://example.com/a.png)",
    "<https://example.com>",
    "https://example.com",
    "[a]: https://example.com",
    "<b>bold</b> <u>under</u>",
    "<font color=\"#ff0000\">red</font>",
    "<!-- hidden -->",
    "<script>alert(1)</script>",
    "&amp; &lt; &#65;",
    "```\ncode\n```",
    "~~~\ncode\n~~~",
    "`code` and ``more``",
    "    four spaces first",
    "- one\n- two",
    "* one\n+ two",
    "1. one\n2) two",
    "# heading",
    "heading\n===",
    "heading\n---",
    "> quote",
    "***",
    "| a | b |\n|---|---|",
    "**strong** *em* __strong__ _em_ ~~struck~~",
    "back\\slash \\* and a last one\\",
    "a\u{E541}b",
    "one\n\ntwo\n\n\nthree",
    "\n\nstarts and ends with blank lines\n\n",
    "one\r\ntwo\rthree",
    "space at the end   \nnext   ",
    "   space at the start",
    "a\tb\n\tc",
    "two  spaces  inside",
    "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~",
    "émoji 👩‍👩‍👧 and e\u{301}",
];

#[test]
fn hostile_strings_stay_plain_text() {
    for text in HOSTILE {
        let picture = draws(&[span(DiffKind::Same, text)]);
        let debug = format!("{picture:?}");
        assert!(!debug.contains("style:"), "{text:?} acted as markup");
    }
}

#[test]
fn hostile_strings_stay_text_when_they_are_changes() {
    for text in HOSTILE {
        parses(&[span(DiffKind::Removed, text)]);
        parses(&[span(DiffKind::Added, text)]);
        parses(&[
            span(DiffKind::Same, "before "),
            span(DiffKind::Removed, text),
            span(DiffKind::Added, text),
            span(DiffKind::Same, " after"),
        ]);
    }
}

/// Markdown ignores marks beside a space, or between punctuation and a letter.
#[test]
fn marks_work_beside_spaces_punctuation_and_line_breaks() {
    use DiffKind::{Added, Removed, Same};
    for changes in [
        [(Removed, "big "), (Same, "cat")],
        [(Same, "a"), (Removed, " big")],
        [(Removed, "end."), (Added, "end!")],
        [(Same, "a"), (Removed, "(")],
        [(Removed, "("), (Same, "word")],
        [(Removed, "one\ntwo"), (Added, "three\n\nfour")],
        [(Removed, "\n"), (Added, " ")],
    ] {
        let changes: Vec<DiffSpan> = changes.iter().map(|(k, t)| span(*k, t)).collect();
        drawn(&changes);
    }
}

fn colours(picture: &StyledText) -> Vec<(u8, u8, u8)> {
    let debug = format!("{picture:?}");
    let values = debug.split("Color(").skip(1);
    values
        .map(|rest| {
            let number: u32 = rest.split(')').next().unwrap().parse().unwrap();
            let [_, r, g, b] = number.to_be_bytes();
            (r, g, b)
        })
        .collect()
}

#[test]
fn removed_words_are_red_and_struck_and_added_words_are_green() {
    let same = format!("{:?}", draws(&[span(DiffKind::Same, "word")]));
    assert!(!same.contains("style:"));

    let removed = draws(&[span(DiffKind::Removed, "word")]);
    assert!(format!("{removed:?}").contains("Strikethrough"));
    let red = colours(&removed);
    assert!(!red.is_empty() && red.iter().all(|(r, g, b)| r > g && r > b));

    let added = draws(&[span(DiffKind::Added, "word")]);
    assert!(!format!("{added:?}").contains("Strikethrough"));
    let green = colours(&added);
    assert!(!green.is_empty() && green.iter().all(|(r, g, b)| g > r && g > b));
}

// ---- Where the panel goes ----

const SCREEN: Rect = Rect {
    x: 0,
    y: 25,
    width: 1440,
    height: 875,
};
const SIZE: (i32, i32) = (400, 200);
const LARGEST: (i32, i32) = (600, 400);

fn anchor(x: i32, y: i32) -> Rect {
    Rect {
        x,
        y,
        width: 80,
        height: 20,
    }
}

/// Places the panel and checks what always holds: its size is kept and it is inside the screen.
fn placed(anchor: Rect, size: (i32, i32), visible: Rect) -> Rect {
    let at = place(anchor, size, LARGEST, visible, None);
    assert_eq!((at.width, at.height), size);
    assert!(
        at.x >= visible.x && at.x + at.width <= visible.x + visible.width,
        "{at:?}"
    );
    assert!(
        at.y >= visible.y && at.y + at.height <= visible.y + visible.height,
        "{at:?}"
    );
    at
}

/// A small gap is left to the builder.
fn is_below(at: Rect, anchor: Rect) -> bool {
    (0..=16).contains(&(at.y - (anchor.y + anchor.height)))
}

fn is_above(at: Rect, anchor: Rect) -> bool {
    (0..=16).contains(&(anchor.y - (at.y + at.height)))
}

#[test]
fn the_panel_hangs_below_the_anchor() {
    let anchor = anchor(100, 100);
    let at = placed(anchor, SIZE, SCREEN);
    assert!(is_below(at, anchor) && at.x == 100, "{at:?}");
}

#[test]
fn with_no_room_below_it_sits_above() {
    let anchor = anchor(100, 800);
    let at = placed(anchor, SIZE, SCREEN);
    assert!(is_above(at, anchor) && at.x == 100, "{at:?}");
}

/// The small panel would fit below here, but the largest would not, so it starts above and stays.
#[test]
fn the_side_is_chosen_once_for_the_largest_size() {
    let anchor = anchor(100, 600);
    for size in [SIZE, LARGEST] {
        let at = placed(anchor, size, SCREEN);
        assert!(is_above(at, anchor), "{at:?}");
    }
}

#[test]
fn it_is_always_moved_inside_the_screen() {
    for (x, y) in [(1430, 100), (-200, 100), (100, -300), (100, 2000)] {
        placed(anchor(x, y), SIZE, SCREEN);
        placed(anchor(x, y), LARGEST, SCREEN);
    }
    let whole = Rect {
        x: 0,
        y: 25,
        width: 1440,
        height: 875,
    };
    placed(whole, LARGEST, SCREEN);
}

#[test]
fn a_second_screen_left_of_the_main_one_works() {
    let screen = Rect {
        x: -1920,
        y: -200,
        width: 1920,
        height: 1080,
    };
    let anchor = anchor(-1500, 0);
    let at = placed(anchor, SIZE, screen);
    assert!(is_below(at, anchor) && at.x == -1500, "{at:?}");
}

/// A tall selection near the top leaves no room on either side, so the panel is pushed over it. The push
/// must not become the edge that the panel keeps.
#[test]
fn a_panel_with_no_room_on_either_side_keeps_its_top_edge_when_it_shrinks() {
    let tall = Rect {
        x: 100,
        y: 120,
        width: 700,
        height: 600,
    };
    let mut before = None;
    // The list, a search that leaves one row, the search cleared. Then the fix: working, a long text, and
    // a short error.
    for (size, widest) in [
        ((280, 207), 280),
        ((280, 95), 280),
        ((280, 207), 280),
        ((440, 100), 840),
        ((440, 430), 840),
        ((440, 130), 840),
    ] {
        let at = place(tall, size, (widest, 500), SCREEN, before);
        assert_eq!((at.x, at.y), (100, SCREEN.y), "{size:?}");
        before = Some(at);
    }
}
