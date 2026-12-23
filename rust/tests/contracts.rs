//! Uses each contract once through its fake, and proves that a panic does not print its message.

use std::process::Command;
use std::time::Duration;

use fix_my_words_poc::log;
use fix_my_words_poc::platform::Desktop;
use fix_my_words_poc::types::*;

#[allow(dead_code)] // each test file uses a different part of the fakes
mod support;
use support::ai::FakeAi;
use support::desktop::{Contents, FakeDesktop, TARGET};
use support::key_store::FakeKeyStore;

#[test]
fn a_copy_and_a_paste_work_through_the_desktop_interface() {
    let fake = FakeDesktop::new();
    fake.state().after_copy = vec![(Duration::from_millis(40), Contents::text("teh cat"))];
    let desktop: Box<dyn Desktop> = Box::new(fake.clone());

    assert!(desktop.front_target() == Some(TARGET));
    let Saved::Kept { snapshot, .. } = desktop.save_clipboard() else {
        panic!("the clipboard should be saved");
    };
    let before = desktop.clipboard_count();
    assert!(desktop.send(Chord::Copy) == Sent::All);
    desktop.pause(Duration::from_millis(39));
    assert!(desktop.clipboard_count() == before);
    desktop.pause(Duration::from_millis(1));
    assert!(desktop.clipboard_count() == before + 1);
    assert!(desktop.clipboard_text() == Ok(Some("teh cat".into())));

    assert!(desktop.set_clipboard_text("the cat", true).is_ok());
    assert!(desktop.send(Chord::Paste) == Sent::All);
    assert!(desktop.restore_clipboard(&snapshot).is_ok());
    let state = fake.state();
    assert!(state.pasted == [Some("the cat".to_string())]);
    assert!(state.clipboard == Contents::text("old"));
}

#[test]
fn a_direct_read_is_counted_and_someone_can_copy_straight_after_a_text_read() {
    let desktop = FakeDesktop::new();
    assert!(desktop.state().direct_reads == 0);
    assert!(desktop.read_direct(TARGET) == DirectRead::Text("teh cat".into()));
    assert!(desktop.state().direct_reads == 1);

    desktop.state().after_text_read = vec![Contents::text("newer")];
    let before = desktop.clipboard_count();
    assert!(desktop.clipboard_text() == Ok(Some("old".into())));
    assert!(desktop.clipboard_count() == before + 1);
    assert!(desktop.clipboard_text() == Ok(Some("newer".into())));
    assert!(desktop.clipboard_count() == before + 1);
}

#[tokio::test(flavor = "current_thread")]
async fn an_answer_arrives_in_pieces_and_a_request_can_be_cancelled() {
    let ai = FakeAi::default();
    let read_while_running: Vec<String> = "the |cat".split('|').map(String::from).collect();
    ai.reply(&read_while_running, Some(Ok(())));
    ai.reply(&["the "], None);
    let key = ApiKey::new(" test-key ").unwrap();
    let model = Model {
        id: "a/model".into(),
        effort: None,
    };
    let ask = |key| Ask {
        key,
        text: "teh cat",
        instruction: "Fix it",
        model: &model,
    };

    let mut answer = String::new();
    let result = ai
        .fix(ask(Some(&key)), &mut |piece| answer.push_str(piece))
        .await;
    assert!(result.is_ok());
    assert!(answer == "the cat");

    let mut ignore = |_: &str| {};
    let cancelled = tokio::time::timeout(
        Duration::from_millis(20),
        ai.fix(ask(Some(&key)), &mut ignore),
    );
    assert!(cancelled.await.is_err());

    assert!(ai.fix(ask(None), &mut ignore).await == Err(AiError::NoKey));
    assert!(ai.state().requests.len() == 2);
}

#[test]
fn a_key_is_saved_read_and_removed() {
    let store = FakeKeyStore::default();
    let key = ApiKey::new("test-key").unwrap();
    assert!(store.read() == Ok(None));
    assert!(store.save(&key).is_ok());
    assert!(store.read() == Ok(Some(key)));
    store.state().error = Some(KeyStoreError::Locked);
    assert!(store.remove() == Err(KeyStoreError::Locked));
    store.state().error = None;
    assert!(store.remove().is_ok());
    assert!(store.read() == Ok(None));
}

#[test]
fn the_key_and_openrouters_words_are_not_printed() {
    assert!(ApiKey::new("two\nlines").is_none());
    let key = format!("{:?}", ApiKey::new("marker-key").unwrap());
    let error = format!("{:?}", AiError::Blocked("marker-words".into()));
    assert_eq!(
        (key.as_str(), error.as_str()),
        ("ApiKey(hidden)", "Blocked")
    );
}

#[test]
fn only_well_known_clipboard_formats_are_named() {
    assert_eq!(log::format_name("public.rtf"), "public.rtf");
    assert_eq!(log::format_name("my secret text"), "other");
}

/// The test starts itself again as a second process, which panics with a marker word.
#[test]
fn a_panic_prints_its_place_but_not_its_message() {
    const CHILD: &str = "FMW_POC_PANIC_CHILD";
    if std::env::var_os(CHILD).is_some() {
        log::hide_panic_messages();
        log::event("before.panic", &[("number", 7)]);
        std::thread::spawn(|| panic!("{} on a thread", "marker-word"))
            .join()
            .ok();
        panic!("{}", "marker-word");
    }
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "a_panic_prints_its_place_but_not_its_message",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    let mut output = String::from_utf8_lossy(&child.stdout).into_owned();
    output.push_str(&String::from_utf8_lossy(&child.stderr));

    assert!(!child.status.success());
    assert!(output.contains(" before.panic number=7\n"), "{output}");
    assert_eq!(output.matches("panic at ").count(), 2, "{output}");
    assert!(output.contains("contracts.rs:"), "{output}");
    assert!(!output.contains("marker-word"), "{output}");
}
