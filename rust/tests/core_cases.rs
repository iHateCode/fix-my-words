//! The shared cases for the brain, with exact counts so that a skipped case fails the run, then the
//! server choice and the failure messages.

use std::time::Duration;

use fix_my_words_poc::core::endpoint::{self, OVERRIDE_ALLOWED, STUB_KEY, Server};
use fix_my_words_poc::core::openrouter::OPENROUTER_BASE;
use fix_my_words_poc::core::{commands as command_list, diff, failure, prompt, resources, session};
use fix_my_words_poc::types::*;
use serde_json::Value;

#[allow(dead_code)] // each test file uses a different part of the fakes
mod support;
use support::ai::FakeAi;

fn json(path: &str) -> Value {
    let path = format!("{}/../{path}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&path).expect(&path)).expect(&path)
}

fn shared(file: &str) -> Value {
    json(&format!("shared/tests/{file}"))
}

fn list(value: &Value) -> &[Value] {
    value.as_array().expect("a list")
}

fn text(value: &Value) -> &str {
    value.as_str().expect("a text")
}

fn span(value: &Value) -> DiffSpan {
    let kind = match text(&value["kind"]) {
        "same" => DiffKind::Same,
        "removed" => DiffKind::Removed,
        "added" => DiffKind::Added,
        other => panic!("unknown kind {other}"),
    };
    DiffSpan {
        kind,
        text: text(&value["text"]).into(),
    }
}

fn spans(value: &Value) -> Vec<DiffSpan> {
    list(value).iter().map(span).collect()
}

// ---- word-diff.json and the Swift answers ----

#[test]
fn the_shared_word_diff_cases() {
    let suite = shared("word-diff.json");
    let cases = list(&suite["cases"]);
    assert_eq!(cases.len(), 16);
    for case in cases {
        let input = &case["input"];
        let got = diff::spans(text(&input["old"]), text(&input["new"]));
        assert!(got == spans(&case["expected"]), "{}", case["id"]);
    }
}

/// Runs of whitespace and runs of the rest.
fn tokens(text: &str) -> usize {
    let mut last = None;
    let mut count = 0;
    for c in text.chars() {
        if last != Some(c.is_whitespace()) {
            count += 1;
            last = Some(c.is_whitespace());
        }
    }
    count
}

fn changed(spans: &[DiffSpan]) -> usize {
    let changes = spans.iter().filter(|s| s.kind != DiffKind::Same);
    changes.map(|s| tokens(&s.text)).sum()
}

/// The spans without one kind, joined: without the added ones this is the old text.
fn without(spans: &[DiffSpan], kind: DiffKind) -> String {
    let kept = spans.iter().filter(|s| s.kind != kind);
    kept.map(|s| s.text.as_str()).collect()
}

/// The C# rule, `SwiftDiffTieTests`.
#[test]
fn every_swift_answer_is_equally_short_and_at_least_440_are_identical() {
    let suite = json("windows/tests/FixMyWords.Core.Tests/Data/swift-word-diff.json");
    let cases = list(&suite["cases"]);
    assert_eq!(cases.len(), 500);
    let mut exact = 0;
    for (number, case) in cases.iter().enumerate() {
        let (old, new) = (text(&case["old"]), text(&case["new"]));
        let swift = spans(&case["spans"]);
        let got = diff::spans(old, new);
        assert!(changed(&got) == changed(&swift), "case {number}");
        assert!(without(&got, DiffKind::Added) == old, "case {number}");
        assert!(without(&got, DiffKind::Removed) == new, "case {number}");
        exact += usize::from(got == swift);
    }
    assert!(exact >= 440, "only {exact} of 500 match");
}

/// Over 2,000 edits the changed middle is shown as one removed and one added span.
#[test]
fn over_2000_edits_the_changes_are_no_longer_matched_word_by_word() {
    let words = |letter: &str, count: usize| {
        let words: Vec<String> = (0..count).map(|n| format!("{letter}{n}")).collect();
        words.join(" ")
    };
    // Every word differs and every space stays, so there are two edits for each word.
    let (old, new) = (words("a", 1000), words("b", 1000));
    assert!(diff::spans(&old, &new).len() > 1000, "2,000 edits");
    let (old, new) = (words("a", 1001), words("b", 1001));
    let got = diff::spans(&old, &new);
    let whole = |kind, text| DiffSpan { kind, text };
    assert!(
        got == [whole(DiffKind::Removed, old), whole(DiffKind::Added, new)],
        "2,002 edits gave {} spans",
        got.len()
    );
}

// ---- clean-up.json ----

#[test]
fn the_shared_clean_up_cases() {
    let suite = shared("clean-up.json");
    let cases = |name: &str, count: usize| {
        let cases = list(&suite[name]["cases"]).to_vec();
        assert_eq!(cases.len(), count, "{name}");
        cases
    };
    for case in cases("clean", 18) {
        let got = prompt::clean(text(&case["input"]));
        assert!(got == text(&case["expected"]), "clean {}", case["id"]);
    }
    for case in cases("split_edges", 8) {
        let got = prompt::split_edges(text(&case["input"]));
        let want = &case["expected"];
        assert!(
            [got.lead.as_str(), got.core.as_str(), got.trail.as_str()]
                == [
                    text(&want["lead"]),
                    text(&want["core"]),
                    text(&want["trail"])
                ],
            "split_edges {}",
            case["id"]
        );
    }
    for case in cases("straighten_quotes", 5) {
        let input = &case["input"];
        let got = prompt::straighten_quotes(text(&input["answer"]), text(&input["original"]));
        assert!(got == text(&case["expected"]), "straighten {}", case["id"]);
    }
    for case in cases("clean_if_safe", 8) {
        let input = &case["input"];
        let got = prompt::clean_if_safe(text(&input["answer"]), text(&input["original"]));
        assert!(
            got == text(&case["expected"]),
            "clean_if_safe {}",
            case["id"]
        );
    }
}

#[test]
fn blank_means_only_whitespace_or_zero_width_spaces() {
    for blank in [
        "",
        " ",
        " \t\r\n",
        "\u{200B}",
        " \u{200B}\n",
        "\u{00A0}\u{3000}",
    ] {
        assert!(prompt::is_blank(blank), "{blank:?}");
    }
    for full in ["a", " . ", "\u{200B}a", "0"] {
        assert!(!prompt::is_blank(full), "{full:?}");
    }
}

#[test]
fn proofread_and_the_models_come_from_the_current_app() {
    let commands = shared_root("commands.json");
    let proofread = list(&commands["commands"])
        .iter()
        .find(|command| command["builtInID"] == "proofread")
        .expect("proofread");
    assert_eq!(
        command_list::built_in()[0].instruction,
        text(&proofread["instruction"])
    );
    let model = |id: &str, effort: &str| Model {
        id: id.into(),
        effort: Some(effort.into()),
    };
    assert_eq!(
        resources::models(),
        Models {
            primary: model("openai/gpt-6-luna", "none"),
            backup: model("google/gemini-3.8-flash", "low"),
        }
    );
}

fn shared_root(file: &str) -> Value {
    json(&format!("shared/{file}"))
}

// ---- session.json ----

fn model(value: &Value) -> Model {
    Model {
        id: text(&value["id"]).into(),
        effort: value["effort"].as_str().map(Into::into),
    }
}

fn error(attempt: &Value) -> AiError {
    let reason = || text(&attempt["reason"]).to_string();
    match text(&attempt["error"]) {
        "noKey" => AiError::NoKey,
        "unauthorized" => AiError::Unauthorized,
        "outOfCredit" => AiError::OutOfCredit,
        "badRequest" => AiError::BadRequest(reason()),
        "blocked" => AiError::Blocked(reason()),
        "rateLimited" => AiError::RateLimited,
        "server" => AiError::Server(attempt["code"].as_u64().unwrap() as u16),
        "timedOut" => AiError::TimedOut,
        "network" => AiError::Network,
        "emptyAnswer" => AiError::EmptyAnswer,
        "incomplete" => AiError::Incomplete,
        "badResponse" => AiError::BadResponse,
        other => panic!("unknown error {other}"),
    }
}

fn button(action: &Value) -> Option<Button> {
    action.as_str().map(|action| match action {
        "openSettings" => Button::OpenSettings,
        "openOpenRouter" => Button::OpenOpenRouter,
        "openSystemSettings" => Button::OpenSystemSettings,
        "retry" => Button::Retry,
        other => panic!("unknown action {other}"),
    })
}

fn job(selection: &str, instruction: &str, models: Models, quiet_retry: bool) -> FixJob {
    FixJob {
        key: ApiKey::new("test-key"),
        selection: selection.into(),
        instruction: instruction.into(),
        models,
        quiet_retry,
        retry_pause: Duration::ZERO,
    }
}

/// Runs one job, and also returns what the panel was given while it ran.
async fn run(ai: &FakeAi, job: &FixJob) -> (PanelState, Vec<String>) {
    let mut partials = vec![];
    let state = session::run(ai, job, &mut |partial| partials.push(partial.to_string())).await;
    (state, partials)
}

#[tokio::test(flavor = "current_thread")]
async fn the_shared_session_cases() {
    // Apply instantly is out of scope. The two accept cases paste, so `controller.rs` runs them.
    const SKIPPED: [&str; 6] = [
        "apply-instantly",
        "apply-instantly-keeps-edges",
        "apply-instantly-no-changes",
        "paste-refused-instant",
        "accept-review",
        "accept-review-paste-refused",
    ];
    let suite = shared("session.json");
    let (mut ran, mut skipped) = (0, 0);
    for case in list(&suite["cases"]) {
        let id = text(&case["id"]);
        if SKIPPED.contains(&id) {
            skipped += 1;
            continue;
        }
        ran += 1;
        let (input, expected) = (&case["input"], &case["expected"]);
        let ai = FakeAi::default();
        for attempt in list(&input["attempts"]) {
            match attempt.get("chunks") {
                Some(chunks) => {
                    let chunks: Vec<&str> = list(chunks).iter().map(text).collect();
                    ai.reply(&chunks, Some(Ok(())));
                }
                None => ai.reply(&[""; 0], Some(Err(error(attempt)))),
            }
        }
        let selection = text(&input["selection"]);
        let instruction = text(&input["command"]["instruction"]);
        let models = Models {
            primary: model(&input["primary"]),
            backup: model(&input["backup"]),
        };
        let quiet_retry = text(&input["start"]) == "start";
        let (state, _) = run(&ai, &job(selection, instruction, models, quiet_retry)).await;

        let requests = &ai.state().requests;
        let called: Vec<&str> = requests.iter().map(|r| r.model.id.as_str()).collect();
        let wanted: Vec<&str> = list(&expected["models_called"]).iter().map(text).collect();
        assert!(called == wanted, "{id}: {called:?}");
        for request in requests {
            assert!(request.text == selection.trim(), "{id}");
            assert!(request.instruction == instruction, "{id}");
        }
        match text(&expected["state"]) {
            "review" => {
                let PanelState::Review {
                    result,
                    diff,
                    used_backup,
                } = state
                else {
                    panic!("{id}: not a review");
                };
                assert!(result == text(&expected["result"]), "{id}");
                assert!(diff == spans(&expected["diff"]), "{id}");
                assert!(
                    Some(used_backup) == expected["used_backup"].as_bool(),
                    "{id}"
                );
            }
            "noChanges" => assert!(state == PanelState::NoChanges, "{id}"),
            "failed" => {
                let failure = Failure {
                    message: text(&expected["message"]).into(),
                    button: button(&expected["action"]),
                };
                assert!(state == PanelState::Failed(failure), "{id}");
            }
            other => panic!("{id}: unknown state {other}"),
        }
    }
    assert_eq!((ran, skipped), (30, 6));
}

#[tokio::test(flavor = "current_thread")]
async fn the_answer_so_far_is_given_and_each_attempt_starts_empty() {
    let ai = FakeAi::default();
    ai.reply(&["th"], Some(Err(AiError::RateLimited)));
    ai.reply(&["the", " cat"], Some(Ok(())));
    let (_, partials) = run(&ai, &job("teh cat", "Fix", resources::models(), true)).await;
    assert!(partials == ["", "th", "", "the", "the cat"], "{partials:?}");
}

#[tokio::test(flavor = "current_thread")]
async fn the_shared_20000_character_limit_cases() {
    let suite = shared("word-diff.json");
    let cases = list(&suite["limit_cases"]["cases"]);
    assert_eq!(cases.len(), 2);
    for case in cases {
        let id = text(&case["id"]);
        let (input, expected) = (&case["input"], &case["expected"]);
        let build = &input["core_build"];
        let word = text(&build["word"]);
        let count = build["count"].as_u64().unwrap() as usize;
        let selection = format!("{word}{}", text(&build["separator"])).repeat(count)
            + text(&build["then_append"]);
        assert_eq!(
            selection.len() as u64,
            input["core_length"].as_u64().unwrap()
        );
        let answer = selection.replacen(word, text(&input["answer_replaces_first_word_with"]), 1);
        let ai = FakeAi::default();
        ai.reply(&[&answer], Some(Ok(())));
        let (state, _) = run(&ai, &job(&selection, "Fix", resources::models(), true)).await;
        let PanelState::Review { result, diff, .. } = state else {
            panic!("{id}: not a review");
        };
        assert!(result == answer, "{id}");
        if expected["highlighted"] == true {
            assert!(diff.len() as u64 == expected["span_count"].as_u64().unwrap());
            assert!(diff[..2] == spans(&expected["first_two_spans"])[..], "{id}");
            let last = &expected["last_span"];
            assert!(diff[2].kind == DiffKind::Same);
            assert!(diff[2].text.len() as u64 == last["length"].as_u64().unwrap());
        } else {
            assert!(diff.is_empty(), "{id}");
        }
    }
}

/// The limit counts what a person sees as one character, not bytes or code points.
#[tokio::test(flavor = "current_thread")]
async fn the_limit_counts_characters_not_bytes() {
    let selection = "e\u{301} ".repeat(9_000) + "end"; // 18,003 characters, 36,003 bytes
    let ai = FakeAi::default();
    let answer = selection.clone() + ".";
    ai.reply(&[&answer], Some(Ok(())));
    let (state, _) = run(&ai, &job(&selection, "Fix", resources::models(), true)).await;
    assert!(matches!(state, PanelState::Review { diff, .. } if !diff.is_empty()));
}

// ---- The server ----

#[test]
fn only_http_to_this_computer_is_taken_as_a_test_server() {
    for value in [
        "http://localhost:8123/x/api/v1",
        "http://127.0.0.1:8123/x/api/v1",
    ] {
        let server = endpoint::server(Some(value), true);
        assert!(
            matches!(&server, Server::Test(url) if url.as_str() == value),
            "{value}"
        );
        assert!(
            matches!(endpoint::server(Some(value), false), Server::OpenRouter),
            "{value}"
        );
    }
    for value in [
        "",
        "not a url",
        "https://localhost/api/v1",
        "https://127.0.0.1/api/v1",
        "http://example.com/api/v1",
        "https://example.com/api/v1",
        "http://localhost.example.com/api/v1",
        "http://127.0.0.1.example.com/api/v1",
        "http://localhost@example.com/api/v1",
        "http://user@localhost/api/v1",
        "http://user:word@127.0.0.1/api/v1",
        "http://:word@localhost/api/v1",
        "http://192.168.1.2/api/v1",
        "file://localhost/api/v1",
        "ftp://127.0.0.1/api/v1",
    ] {
        assert!(
            matches!(endpoint::server(Some(value), true), Server::OpenRouter),
            "{value}"
        );
    }
    assert!(matches!(endpoint::server(None, true), Server::OpenRouter));
}

/// Run with `--release` too: there the override must be off.
#[test]
fn the_override_is_allowed_only_in_debug_builds() {
    assert_eq!(OVERRIDE_ALLOWED, cfg!(debug_assertions));
    assert_eq!(STUB_KEY, "sk-or-stub");
}

/// The real key goes here and nowhere else.
#[test]
fn the_real_address_is_openrouter_over_https() {
    assert_eq!(OPENROUTER_BASE, "https://openrouter.ai/api/v1");
}

// ---- The messages ----

#[test]
fn every_failure_message_comes_from_errors_json() {
    let errors = shared_root("errors.json");
    let system = if cfg!(target_os = "windows") {
        "windows"
    } else {
        "mac"
    };
    let entry = |kind: &str| {
        let entry = list(&errors["errors"])
            .iter()
            .find(|entry| entry["kind"] == kind)
            .expect(kind);
        let entry = entry.get("perSystem").map_or(entry, |per| &per[system]);
        Failure {
            message: text(&entry["message"]).into(),
            button: button(&entry["action"]),
        }
    };
    for (error, kind) in [
        (AiError::NoKey, "noKey"),
        (AiError::Unauthorized, "unauthorized"),
        (AiError::OutOfCredit, "outOfCredit"),
        (AiError::BadRequest(String::new()), "refused"),
        (AiError::Blocked(String::new()), "refused"),
        (AiError::RateLimited, "noAnswer"),
        (AiError::Server(500), "noAnswer"),
        (AiError::Network, "noAnswer"),
        (AiError::EmptyAnswer, "noAnswer"),
        (AiError::Incomplete, "noAnswer"),
        (AiError::BadResponse, "noAnswer"),
        (AiError::TimedOut, "timedOut"),
    ] {
        assert!(failure::from_ai(&error) == entry(kind), "{error:?}");
    }
    assert!(failure::nothing_selected() == entry("nothingSelected"));
    assert!(failure::no_access() == entry("noPermission"));
    assert!(failure::other() == entry("other"));
    let refused = failure::from_ai(&AiError::Blocked("Flagged".into()));
    assert!(refused.message == "OpenRouter refused this request: Flagged");
}
