//! Piece 6: the text of "Copy diagnostics", by `Diagnostics.swift`.

use fix_my_words_poc::diagnostics::{Facts, LOG_LINES, text};
use fix_my_words_poc::types::{Model, Models};

fn model(id: &str, effort: Option<&str>) -> Model {
    Model {
        id: id.into(),
        effort: effort.map(String::from),
    }
}

fn report(models: &Models, processor: &str, test_server: bool, key_stored: bool) -> String {
    let lines = [
        "1 ------ app.start".to_string(),
        "2 ------ app.exit".to_string(),
    ];
    text(&Facts {
        version: "1.2.3",
        os: "Version 15.5 (Build 24F74)",
        processor,
        models,
        test_server,
        key_stored,
        lines: &lines,
    })
}

#[test]
fn the_report_has_the_lines_of_the_mac_app_in_its_order() {
    let models = Models {
        primary: model("openai/gpt-5", Some("high")),
        backup: model("anthropic/claude-sonnet-4.5", None),
    };
    let system = if cfg!(windows) { "Windows" } else { "macOS" };
    assert_eq!(
        report(&models, "aarch64", false, true),
        format!(
            "Fix My Words 1.2.3\n\
             {system}: Version 15.5 (Build 24F74)\n\
             Architecture: arm64\n\
             Main model: openai/gpt-5 (thinking high)\n\
             Backup model: anthropic/claude-sonnet-4.5\n\
             Server: OpenRouter\n\
             Key stored: yes\n\
             \n\
             Last log lines (steps, notes and errors; no text, key or results):\n\
             1 ------ app.start\n\
             2 ------ app.exit\n"
        )
    );
    let other = report(&models, "x86_64", true, false);
    assert!(other.contains("\nArchitecture: x86_64\n"));
    assert!(other.contains("\nServer: test server (debug build)\n"));
    assert!(other.contains("\nKey stored: no\n"));
    assert!(!other.contains("http"));
    assert!(report(&models, "riscv64", false, true).contains("\nArchitecture: riscv64\n"));
    assert_eq!(LOG_LINES, 100);
}

#[test]
fn a_model_or_level_the_person_typed_is_not_named() {
    let models = Models {
        primary: model("sk-or-v1-9f8e7d6c5b4a", Some("zebra salary")),
        backup: model("my own words", Some("sk-or-v1-1a2b3c")),
    };
    let report = report(&models, "aarch64", false, true);
    assert!(
        report.contains("\nMain model: (custom) (thinking (custom))\n"),
        "{report}"
    );
    assert!(
        report.contains("\nBackup model: (custom) (thinking (custom))\n"),
        "{report}"
    );
    for part in ["sk-or", "9f8e7d", "zebra", "salary", "own", "1a2b3c"] {
        assert!(!report.contains(part), "{part}: {report}");
    }
}

#[test]
fn empty_models_and_every_known_level() {
    let models = Models {
        primary: model("", Some("low")),
        backup: model("  ", Some("")),
    };
    let report_ = report(&models, "aarch64", false, true);
    assert!(report_.contains("\nMain model: (built-in default) (thinking low)\n"));
    assert!(report_.contains("\nBackup model: (built-in default)\n"));
    for level in ["max", "xhigh", "high", "medium", "low", "minimal", "none"] {
        let models = Models {
            primary: model("a/b", Some(level)),
            backup: model("a/b", None),
        };
        let report = report(&models, "aarch64", false, true);
        assert!(report.contains(&format!("\nMain model: a/b (thinking {level})\n")));
    }
}
