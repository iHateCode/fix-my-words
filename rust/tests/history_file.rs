//! Piece 4, what `history.json` holds: the two forms that are read, the one that is written, the 30 days,
//! the search, and the sentence about the switch. No file is touched, so this also runs on Windows.

use std::time::Duration;

use fix_my_words_poc::core::document::{Document, Parsed};
use fix_my_words_poc::core::history::{
    Entries, Entry, RETENTION, SWIFT_EPOCH, now, recent, search,
};
use fix_my_words_poc::core::preferences::Preferences;
use serde_json::{Value, json};

#[allow(dead_code)]
mod history_support;
use history_support::{bare, swift_now, texts, versioned};

fn one(id: &str, date: f64, original: &str) -> Value {
    json!({"id": id, "date": date, "commandName": "Shorter", "original": original, "result": "r"})
}

fn entry(date: f64, name: &str, original: &str, result: &str) -> Entry {
    Entry {
        id: format!("{original}-{date}"),
        date,
        command_name: name.into(),
        original: original.into(),
        result: result.into(),
    }
}

fn kind(text: &str) -> (&'static str, Entries) {
    match Entries::parse(text) {
        Parsed::Good(entries) => ("good", entries),
        Parsed::Damaged(entries) => ("damaged", entries),
        Parsed::Newer(entries) => ("newer", entries),
    }
}

fn originals(entries: &Entries) -> Vec<&str> {
    entries.0.iter().map(|e| e.original.as_str()).collect()
}

/// Whether a type can be printed with `{:?}`, which would put the person's text into a log.
macro_rules! has_debug {
    ($type:ty) => {{
        struct Probe<T>(std::marker::PhantomData<T>);
        #[allow(dead_code)]
        trait Without {
            const DEBUG: bool = false;
        }
        impl<T> Without for Probe<T> {}
        #[allow(dead_code)]
        impl<T: std::fmt::Debug> Probe<T> {
            const DEBUG: bool = true;
        }
        <Probe<$type>>::DEBUG
    }};
}

#[test]
fn a_fix_cannot_be_printed() {
    assert!(has_debug!(String), "the probe itself");
    assert!(!has_debug!(Entry));
    assert!(!has_debug!(Entries));
}

#[test]
fn the_numbers_are_thirty_days_and_swifts_first_day() {
    assert_eq!(RETENTION, Duration::from_secs(2_592_000));
    assert_eq!(SWIFT_EPOCH, 978_307_200);
    assert_eq!((Entries::FILE, Entries::WHAT), ("history.json", "fixes"));
    assert!((now() - swift_now()).abs() < 5.0, "{}", now());
}

#[test]
fn the_versioned_form_and_the_mac_apps_bare_list_are_both_good() {
    // As `JSONEncoder` writes `[HistoryEntry]`: a date is seconds since 2001 with a fraction.
    let id = "6F1C2B3A-0000-4000-8000-000000000001";
    let list = [
        one(id, 788_000_000.123_456, "  two\nlines é🙂 "),
        one("B", 787_000_000.0, "older"),
    ];
    for text in [versioned(&list), bare(&list)] {
        let (kind, entries) = kind(&text);
        assert_eq!(kind, "good", "{text}");
        assert_eq!(originals(&entries), ["  two\nlines é🙂 ", "older"]);
        let first = &entries.0[0];
        assert_eq!(first.id, id);
        assert_eq!(first.date, 788_000_000.123_456);
        assert_eq!(first.command_name, "Shorter");
        assert_eq!(first.result, "r");
    }
    for text in [versioned(&[]), bare(&[])] {
        let (kind, entries) = kind(&text);
        assert!(kind == "good" && entries.0.is_empty(), "{text}");
    }
}

#[test]
fn a_version_below_one_counts_as_one_and_a_higher_one_is_newer() {
    let list = [one("A", 1.0, "kept")];
    for version in [0, -1] {
        let text = json!({"version": version, "entries": list}).to_string();
        let (kind, entries) = kind(&text);
        assert_eq!(kind, "good", "{text}");
        assert_eq!(originals(&entries), ["kept"]);
    }
    let (first, entries) = kind(&json!({"version": 2, "entries": list}).to_string());
    assert_eq!(first, "newer");
    assert_eq!(originals(&entries), ["kept"], "what this build understands");
    for text in [r#"{"version":7}"#, r#"{"version":2,"entries":"moved"}"#] {
        let (kind, entries) = kind(text);
        assert!(kind == "newer" && entries.0.is_empty(), "{text}");
    }
}

#[test]
fn anything_else_is_damaged() {
    for text in [
        "",
        "not json",
        "7",
        "null",
        "{}",
        r#"{"entries":[]}"#,
        r#"{"version":"1","entries":[]}"#,
        r#"{"version":1.5,"entries":[]}"#,
        r#"{"version":1}"#,
        r#"{"version":1,"entries":{}}"#,
        r#"[{"id":"A""#,
    ] {
        let (kind, entries) = kind(text);
        assert!(kind == "damaged" && entries.0.is_empty(), "{text}: {kind}");
    }
}

#[test]
fn a_damaged_file_gives_the_entries_that_can_be_used() {
    let good = one("A", 2.0, "first");
    let last = one("B", 1.0, "last");
    let mut broken = vec![json!(7), json!(null), json!("text")];
    for name in ["id", "date", "commandName", "original", "result"] {
        let mut without = one("C", 1.5, "missing");
        without.as_object_mut().unwrap().remove(name);
        broken.push(without);
        let mut wrong = one("D", 1.5, "wrong");
        wrong[name] = json!([true]);
        broken.push(wrong);
    }
    for bad in broken {
        let list = [good.clone(), bad.clone(), last.clone()];
        for text in [versioned(&list), bare(&list)] {
            let (kind, entries) = kind(&text);
            assert_eq!(kind, "damaged", "{bad}");
            assert_eq!(originals(&entries), ["first", "last"], "{bad}");
        }
    }
}

#[test]
fn what_is_written_is_the_versioned_form_and_reads_back_unchanged() {
    let written = Entries(vec![
        Entry {
            id: "6F1C2B3A-0000-4000-8000-000000000001".into(),
            date: 788_000_000.123_456_7,
            command_name: "Name \"quoted\"".into(),
            original: " a\r\n\tb \u{0} é🙂 ".into(),
            result: "</entries>".into(),
        },
        entry(1.5, "", "", ""),
    ]);
    let file: Value = serde_json::from_str(&written.text()).unwrap();
    assert_eq!(file["version"], json!(1));
    let first = &file["entries"][0];
    assert_eq!(first["id"], json!("6F1C2B3A-0000-4000-8000-000000000001"));
    assert_eq!(first["date"].as_f64(), Some(788_000_000.123_456_7));
    assert_eq!(first["commandName"], json!("Name \"quoted\""));
    assert_eq!(first["original"], json!(" a\r\n\tb \u{0} é🙂 "));
    assert_eq!(first["result"], json!("</entries>"));
    let (kind, read) = kind(&written.text());
    assert!(kind == "good" && read == written);
    assert!(
        serde_json::from_str::<Value>(&Entries::default().text()).unwrap()["entries"] == json!([])
    );
}

#[test]
fn a_fix_of_exactly_thirty_days_stays_and_one_second_more_goes() {
    let now = 800_000_000.0;
    let month = 2_592_000.0;
    let all = Entries(vec![
        entry(now + 60.0, "n", "from a clock ahead", "r"),
        entry(now, "n", "now", "r"),
        entry(now - month + 1.0, "n", "a second less", "r"),
        entry(now - month, "n", "exactly", "r"),
        entry(now - month - 1.0, "n", "a second more", "r"),
        entry(now - 10.0, "n", "recent again", "r"),
        entry(0.0, "n", "ancient", "r"),
    ]);
    assert_eq!(
        originals(&recent(all, now)),
        [
            "from a clock ahead",
            "now",
            "a second less",
            "exactly",
            "recent again"
        ]
    );
}

#[test]
fn search_looks_in_both_texts_ignoring_capitals_and_never_in_the_name() {
    let all = [
        entry(3.0, "Rewrite", "Teh Cat", "the dog"),
        entry(2.0, "Shorter", "ÉCOLE ΑΒΓ", "x"),
        entry(1.0, "Proofread", "y", "A CAT"),
    ];
    let found = |text: &str| {
        search(&all, text)
            .iter()
            .map(|e| e.original.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(found(""), ["Teh Cat", "ÉCOLE ΑΒΓ", "y"]);
    assert_eq!(found("cat"), ["Teh Cat", "y"]);
    assert_eq!(found("DOG"), ["Teh Cat"]);
    assert_eq!(found("école αβγ"), ["ÉCOLE ΑΒΓ"]);
    assert_eq!(found("ecole"), [""; 0], "an accent counts, as on the Mac");
    for name in ["Rewrite", "Shorter", "Proofread"] {
        assert_eq!(found(name), [""; 0]);
    }
    assert_eq!(texts(&all).len(), 3);
}

/// Test 40.
#[test]
fn the_message_says_that_history_is_off_only_when_it_is() {
    let mut preferences = Preferences::default();
    assert_eq!(preferences.note(), None);
    preferences.keep_history = false;
    assert_eq!(
        preferences.note(),
        Some("History is off until you switch it on.")
    );
    assert_eq!(
        Preferences::unread().note(),
        Some("History is off until you switch it on.")
    );
}
