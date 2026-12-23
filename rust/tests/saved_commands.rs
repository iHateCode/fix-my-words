//! Part 1B, the command data: every case in `shared/tests/command-files.json`, `commands.json` on disk,
//! and the search of the list.
//!
//! `CommandList` and `FixCommand` have no `Debug`, so that an instruction cannot reach a log. These
//! tests therefore compare them with `==` and name the case.

use std::path::Path;
use std::sync::Arc;

use fix_my_words_poc::core::commands::{
    self, CommandFileError, CommandId, CommandList, FixCommand, INSTRUCTION_LIMIT,
};
use fix_my_words_poc::core::document::{Document, Parsed};
use fix_my_words_poc::store::{Kept, Problem, Store};
use serde_json::Value;

#[allow(dead_code)]
mod saved_support;
use saved_support::*;

const CASES: &str = include_str!("../../shared/tests/command-files.json");
const BUILT_INS: &str = include_str!("../../shared/commands.json");
const FILE: &str = "commands.json";

fn suite() -> Value {
    serde_json::from_str(CASES).unwrap()
}

fn cases(kind: &str, count: usize) -> Vec<Value> {
    let cases = suite()[kind].as_array().unwrap().clone();
    assert_eq!(cases.len(), count, "{kind}");
    cases
}

/// Writes out "@repeat:X:N".
fn expand(value: &Value) -> Value {
    match value {
        Value::String(text) => match text.strip_prefix("@repeat:") {
            Some(rest) => {
                let (part, times) = rest.rsplit_once(':').unwrap();
                Value::String(part.repeat(times.parse().unwrap()))
            }
            None => value.clone(),
        },
        Value::Array(values) => values.iter().map(expand).collect(),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(name, value)| (name.clone(), expand(value)))
                .collect(),
        ),
        _ => value.clone(),
    }
}

fn id(text: &str) -> CommandId {
    CommandId(uuid::Uuid::parse_str(text).unwrap())
}

fn command(value: &Value) -> FixCommand {
    let text = |name: &str| value[name].as_str().unwrap().to_string();
    FixCommand {
        id: id(&text("id")),
        name: text("name"),
        instruction: text("instruction"),
        apply_instantly: value["applyInstantly"].as_bool().unwrap(),
        built_in_id: value
            .get("builtInID")
            .map(|id| id.as_str().unwrap().to_string()),
    }
}

fn list(value: &Value) -> Vec<FixCommand> {
    expand(value)
        .as_array()
        .unwrap()
        .iter()
        .map(command)
        .collect()
}

/// A command file as JSON, with the ids in lower case: the cases compare them ignoring case.
fn file(text: &str) -> Value {
    let mut file: Value = serde_json::from_str(text).unwrap();
    for command in file["commands"].as_array_mut().unwrap() {
        command["id"] = command["id"].as_str().unwrap().to_lowercase().into();
    }
    file
}

fn input(input: &Value) -> Option<String> {
    match (input.get("file"), input.get("file_raw")) {
        (_, Some(raw)) => Some(raw.as_str().unwrap().to_string()),
        (Some(Value::String(absent)), _) if absent == "absent" => None,
        (Some(file), _) => Some(expand(file).to_string()),
        _ => panic!("no file in {input}"),
    }
}

fn start(folder: &Path) -> Kept<CommandList> {
    Kept::open(Arc::new(Store::open(Some(folder.to_path_buf())).unwrap()))
}

fn good(text: &str) -> Vec<FixCommand> {
    match CommandList::parse(text) {
        Parsed::Good(list) => list.0,
        _ => panic!("not a good file: {text}"),
    }
}

// ---- The shared cases ----

/// Test 6.
#[test]
fn every_import_case() {
    for case in cases("import_cases", 23) {
        let name = case["id"].as_str().unwrap();
        let expected = &case["expected"];
        let folder = folder();
        let kept = start(&folder);
        if let Some(before) = case["input"].get("store_before") {
            kept.update(|list_| list_.0 = list(before)).unwrap();
        }
        let before = kept.get();
        let result = commands::import(&input(&case["input"]).unwrap());
        // As the app does: only a whole, valid file changes anything.
        if let Ok(imported) = &result {
            kept.update(|list_| list_.0 = imported.clone()).unwrap();
        }
        match expected.get("error") {
            None => {
                let commands = list(&expected["commands"]);
                assert!(result.ok() == Some(commands.clone()), "{name}");
                assert!(kept.get() == CommandList(commands), "{name}: kept");
            }
            Some(error) => {
                let wanted = match error["kind"].as_str().unwrap() {
                    "unsupportedVersion" => {
                        CommandFileError::UnsupportedVersion(error["version"].as_i64().unwrap())
                    }
                    "empty" => CommandFileError::Empty,
                    "invalidCommand" => {
                        CommandFileError::InvalidCommand(error["name"].as_str().unwrap().into())
                    }
                    "unreadable" => CommandFileError::Unreadable,
                    other => panic!("{name}: unknown error {other}"),
                };
                assert!(result.err() == Some(wanted), "{name}");
                assert!(kept.get() == before, "{name}: changed");
                if let Some(after) = expected.get("commands_after") {
                    assert!(kept.get().0 == list(after), "{name}: after");
                }
            }
        }
    }
}

/// Test 6. An export is the text of the list.
#[test]
fn every_export_case() {
    for case in cases("export_cases", 3) {
        let name = case["id"].as_str().unwrap();
        let text = CommandList(list(&case["input"]["store"])).text();
        let expected = file(&case["expected"]["file"].to_string());
        assert_eq!(file(&text), expected, "{name}");
        if case["input"]["then_import_into_empty_store"] == Value::Bool(true) {
            let after = list(&case["expected"]["commands_after_import"]);
            assert!(commands::import(&text).ok() == Some(after), "{name}");
        }
    }
}

/// Test 6.
#[test]
fn every_reset_case() {
    for case in cases("reset_cases", 3) {
        let name = case["id"].as_str().unwrap();
        let before = list(&case["input"]["store"]);
        let reset = id(case["input"]["reset_id"].as_str().unwrap());
        let after = commands::reset_one(&before, reset);
        assert!(after == list(&case["expected"]["commands"]), "{name}");
    }
}

/// Test 6.
#[test]
fn every_load_case() {
    for case in cases("load_cases", 3) {
        let name = case["id"].as_str().unwrap();
        let folder = folder();
        let text = input(&case["input"]);
        if let Some(text) = &text {
            put(&folder, FILE, text.as_bytes());
        }
        let kept = start(&folder);
        assert!(
            kept.get().0 == list(&case["expected"]["commands"]),
            "{name}"
        );
        let problem = (name == "broken-file").then_some(Problem::DamagedKept);
        assert_eq!(kept.problem(), problem, "{name}");
    }
}

// ---- The rest of the rules ----

#[test]
fn the_built_ins_are_the_shared_ones_and_are_the_default() {
    let shared = list(&suite_of(BUILT_INS)["commands"]);
    assert_eq!(shared.len(), 5);
    assert!(commands::built_in() == shared);
    assert!(CommandList::default() == CommandList(shared.clone()));
    assert!(CommandList::unread() == CommandList(shared));
}

fn suite_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn ids_are_written_in_capitals_and_a_missing_built_in_id_is_not_written() {
    let mut one = commands::built_in().remove(0);
    one.id = id("abcdefab-0000-4000-8000-00000000000a");
    one.built_in_id = None;
    let written = suite_of(&CommandList(vec![one]).text());
    assert_eq!(written["version"], 1);
    assert_eq!(
        written["commands"][0]["id"],
        "ABCDEFAB-0000-4000-8000-00000000000A"
    );
    assert!(written["commands"][0].get("builtInID").is_none());
}

/// The limit counts what a person sees as one character, also when that is several code points.
#[test]
fn the_limit_counts_characters_as_a_person_sees_them() {
    assert_eq!(INSTRUCTION_LIMIT, 4_000);
    for part in ["e\u{301}", "👩‍👩‍👧"] {
        let file = |times| {
            let mut one = commands::built_in().remove(0);
            one.instruction = part.repeat(times);
            CommandList(vec![one]).text()
        };
        assert!(commands::import(&file(4_000)).is_ok(), "{part}");
        let refused = CommandFileError::InvalidCommand("Proofread".into());
        assert!(
            commands::import(&file(4_001)).err() == Some(refused),
            "{part}"
        );
    }
}

#[test]
fn the_apps_own_file_is_read_more_kindly_than_an_imported_one() {
    let one = r#"{"id":"AAAAAAAA-0000-4000-8000-000000000001","name":"N","instruction":"I","applyInstantly":false}"#;
    for version in [0, -1, 1] {
        let text = format!(r#"{{"version":{version},"commands":[{one}]}}"#);
        assert_eq!(good(&text).len(), 1, "{version}");
    }
    // An empty list is allowed, as on the Mac.
    assert!(good(r#"{"version":1,"commands":[]}"#).is_empty());
    // The length limit is for a file the person picked, and for typing.
    let long = one.replace(r#""I""#, &format!("\"{}\"", "a".repeat(4_001)));
    assert_eq!(
        good(&format!(r#"{{"version":1,"commands":[{long}]}}"#)).len(),
        1
    );
}

#[test]
fn an_own_file_that_cannot_be_decoded_gives_the_built_ins() {
    let built_ins = CommandList(commands::built_in());
    for text in [
        "",
        "{ nope",
        "[]",
        r#"{"commands":[]}"#,
        r#"{"version":1}"#,
        r#"{"version":1,"commands":[{"id":"x","name":"N","instruction":"I","applyInstantly":false}]}"#,
    ] {
        assert!(
            matches!(CommandList::parse(text), Parsed::Damaged(list) if list == built_ins),
            "{text:?}"
        );
    }
    assert!(matches!(
        CommandList::parse(r#"{"version":2,"commands":"another shape"}"#),
        Parsed::Newer(list) if list == built_ins
    ));
    let empty = CommandList(vec![]);
    assert!(matches!(
        CommandList::parse(r#"{"version":2,"commands":[]}"#),
        Parsed::Newer(list) if list == empty
    ));
}

/// Test 25.
#[test]
fn a_newer_commands_file_is_the_same_byte_for_byte_after_a_change() {
    let folder = folder();
    let text = br#"{ "version": 2, "commands": [], "later": true }"#;
    put(&folder, FILE, text);
    let kept = start(&folder);
    assert_eq!(kept.problem(), Some(Problem::Newer));
    assert!(kept.update(|list| list.0 = commands::built_in()).is_err());
    assert_eq!(bytes(&folder, FILE), text);
    assert_eq!(names(&folder), [FILE, "lock"]);
}

#[test]
fn a_saved_change_is_there_at_the_next_start() {
    let folder = folder();
    let first = start(&folder);
    first.update(|list| list.0.truncate(2)).unwrap();
    let saved = first.get();
    drop(first);
    let second = start(&folder);
    assert_eq!(second.problem(), None);
    assert!(second.get() == saved);
}

// ---- The search ----

fn named(names: &[&str]) -> Vec<FixCommand> {
    let one = commands::built_in().remove(0);
    names
        .iter()
        .map(|name| FixCommand {
            name: name.to_string(),
            ..one.clone()
        })
        .collect()
}

fn found(commands: &[FixCommand], search: &str) -> Vec<(Option<u8>, String)> {
    commands::matching(commands, search)
        .into_iter()
        .map(|(number, command)| (number, command.name.clone()))
        .collect()
}

#[test]
fn an_empty_search_gives_every_row_numbered_up_to_nine() {
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k"];
    let expected: Vec<(Option<u8>, String)> = names
        .iter()
        .zip(1..)
        .map(|(name, number)| ((number < 10).then_some(number), name.to_string()))
        .collect();
    assert_eq!(found(&named(&names), ""), expected);
}

#[test]
fn a_search_ignores_capitals_and_keeps_each_rows_number_in_the_whole_list() {
    let commands = named(&[
        "Alpha", "Shorter", "beta", "SHORT", "Été", "f", "g", "h", "i", "short j",
    ]);
    let row = |number, name: &str| (number, name.to_string());
    let shorts = vec![
        row(Some(2), "Shorter"),
        row(Some(4), "SHORT"),
        row(None, "short j"),
    ];
    assert_eq!(found(&commands, "short"), shorts);
    assert_eq!(found(&commands, "sHoRt"), shorts);
    // Inside a name, not only at its start.
    assert_eq!(found(&commands, "PH"), [row(Some(1), "Alpha")]);
    assert_eq!(found(&commands, "été"), [row(Some(5), "Été")]);
    assert_eq!(found(&commands, "nothing like it"), []);
}
