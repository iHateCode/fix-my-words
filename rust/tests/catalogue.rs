//! The model list, the thinking levels, the key ending and the saved choices.

use fix_my_words_poc::core::catalogue::*;
use fix_my_words_poc::core::resources;

const ALL: [&str; 7] = ["max", "xhigh", "high", "medium", "low", "minimal", "none"];

/// The one model in a list whose entry has these extra fields.
fn model(extra: &str) -> Model {
    let json = format!(r#"{{"data":[{{"id":"a/b","name":"B"{extra}}}]}}"#);
    parse_models(&json).unwrap().remove(0)
}

fn listed(id: &str, efforts: &[&str]) -> Model {
    Model {
        id: id.into(),
        name: id.into(),
        efforts: efforts.iter().map(|e| e.to_string()).collect(),
    }
}

fn choice(id: &str, effort: Option<&str>) -> ModelChoice {
    ModelChoice {
        id: id.into(),
        effort: effort.map(Into::into),
    }
}

#[test]
fn the_list_is_sorted_by_name_and_other_fields_are_ignored() {
    let models = parse_models(
        r#"{"data":[{"id":"a/1","name":"beta","pricing":{}},
                    {"id":"b/2","name":"Zed"},
                    {"id":"c/3","name":"alpha"}],"extra":1}"#,
    )
    .unwrap();
    let seen: Vec<_> = models.iter().map(|m| (&*m.id, &*m.name)).collect();
    // By code point, as in Swift: capitals come first.
    assert_eq!(seen, [("b/2", "Zed"), ("c/3", "alpha"), ("a/1", "beta")]);
}

#[test]
fn an_unreadable_list_is_an_error() {
    for json in [
        "<html>",
        "{}",
        r#"{"data":[{"name":"B"}]}"#,
        r#"{"data":[{"id":"a/b"}]}"#,
    ] {
        assert!(
            matches!(parse_models(json), Err(CatalogueError::Unreadable)),
            "{json}"
        );
    }
}

#[test]
fn no_reasoning_object_means_no_levels() {
    for extra in ["", r#","reasoning":null"#] {
        let model = model(extra);
        assert!(model.efforts.is_empty(), "{extra}");
        assert_eq!(model.default_effort(), None, "{extra}");
    }
}

#[test]
fn listed_levels_are_kept_in_their_order() {
    let model = model(r#","reasoning":{"supported_efforts":["low","high","medium"]}"#);
    assert_eq!(model.efforts, ["low", "high", "medium"]);
}

#[test]
fn null_or_absent_levels_mean_every_level() {
    for extra in [
        r#","reasoning":{}"#,
        r#","reasoning":{"supported_efforts":null}"#,
    ] {
        assert_eq!(model(extra).efforts, ALL, "{extra}");
    }
}

#[test]
fn mandatory_thinking_cannot_be_off() {
    let mandatory = model(r#","reasoning":{"mandatory":true}"#);
    assert_eq!(mandatory.efforts, ALL[..6]);
    let optional = model(r#","reasoning":{"mandatory":false,"supported_efforts":["low","none"]}"#);
    assert_eq!(optional.efforts, ["low", "none"]);
}

#[test]
fn the_default_level_is_off_where_offered() {
    // Not last, so that "the last one" does not pass.
    assert_eq!(listed("a", &["none", "low"]).default_effort(), Some("none"));
}

#[test]
fn without_off_the_default_level_is_the_last_listed() {
    assert_eq!(listed("a", &["high", "low"]).default_effort(), Some("low"));
}

#[test]
fn a_saved_level_of_a_model_not_in_the_list_is_left_alone() {
    let models = [listed("a", &["low"])];
    for saved in [Some("high"), None] {
        assert_eq!(
            corrected_effort(&models, "gone", saved).as_deref(),
            saved,
            "{saved:?}"
        );
    }
}

#[test]
fn a_saved_level_the_model_offers_is_kept() {
    let models = [listed("a", &["high", "low"])];
    assert_eq!(
        corrected_effort(&models, "a", Some("high")).as_deref(),
        Some("high")
    );
}

#[test]
fn a_level_the_model_does_not_offer_becomes_its_default() {
    let models = [listed("other", &["max"]), listed("a", &["high", "low"])];
    for saved in [Some("max"), None] {
        assert_eq!(
            corrected_effort(&models, "a", saved).as_deref(),
            Some("low"),
            "{saved:?}"
        );
    }
}

#[test]
fn a_model_without_levels_gets_none() {
    let models = [listed("a", &[])];
    for saved in [Some("low"), None] {
        assert_eq!(corrected_effort(&models, "a", saved), None, "{saved:?}");
    }
}

#[test]
fn a_key_of_12_characters_shows_its_last_four() {
    assert_eq!(key_ending("made-up-WXYZ"), "WXYZ");
}

#[test]
fn a_shorter_key_shows_nothing() {
    assert_eq!(key_ending("made-up-XYZ"), "");
    // 11 characters in 12 bytes.
    assert_eq!(key_ending("made-up-XYé"), "");
}

#[test]
fn the_default_choices_are_the_two_fixed_models() {
    let fixed = resources::models();
    let default = Choices::default();
    assert_eq!(
        default.main,
        choice(&fixed.primary.id, fixed.primary.effort.as_deref())
    );
    assert_eq!(
        default.backup,
        choice(&fixed.backup.id, fixed.backup.effort.as_deref())
    );
}

#[test]
fn written_choices_are_read_back() {
    let choices = Choices {
        main: choice("made/main", Some("high")),
        backup: choice("made/backup", None),
    };
    assert_eq!(read_choices(Some(&write_choices(&choices))), choices);
}

#[test]
fn a_missing_file_gives_the_defaults() {
    assert_eq!(read_choices(None), Choices::default());
}

#[test]
fn a_broken_file_gives_the_defaults() {
    for text in ["", r#"{"main":{"id":"a/b""#] {
        assert_eq!(read_choices(Some(text)), Choices::default(), "{text}");
    }
}

#[test]
fn a_missing_part_gets_its_default_and_the_other_is_kept() {
    let read = read_choices(Some(r#"{"main":{"id":"a/b","effort":"low"}}"#));
    assert_eq!(read.main, choice("a/b", Some("low")));
    assert_eq!(read.backup, Choices::default().backup);

    let read = read_choices(Some(r#"{"backup":{"id":"c/d","effort":"high"}}"#));
    assert_eq!(read.main, Choices::default().main);
    assert_eq!(read.backup, choice("c/d", Some("high")));
}

#[test]
fn an_unusable_part_gets_its_default_id_and_level_together() {
    let read = read_choices(Some(
        r#"{"main":{"id":"","effort":"high"},"backup":{"id":"c/d","effort":null}}"#,
    ));
    assert_eq!(read.main, Choices::default().main);
    assert_eq!(read.backup, choice("c/d", None));
}

#[test]
fn a_wrong_type_of_id_or_level_gets_the_whole_default() {
    for part in [r#"{"id":7,"effort":"high"}"#, r#"{"id":"a/b","effort":7}"#] {
        let text = format!(r#"{{"main":{part}}}"#);
        assert_eq!(
            read_choices(Some(&text)).main,
            Choices::default().main,
            "{part}"
        );
    }
}

#[test]
fn an_absent_level_means_no_level() {
    let read = read_choices(Some(r#"{"main":{"id":"a/b"}}"#));
    assert_eq!(read.main, choice("a/b", None));
}

#[test]
fn unknown_fields_are_ignored() {
    let read = read_choices(Some(
        r#"{"new":[1],"main":{"id":"a/b","effort":"low","new":true},
            "backup":{"id":"c/d","effort":null}}"#,
    ));
    assert_eq!(read.main, choice("a/b", Some("low")));
    assert_eq!(read.backup, choice("c/d", None));
}
