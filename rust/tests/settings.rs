//! The rules behind the Settings window: the key, the models, the file on disk, and the two requests.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fix_my_words_poc::core::catalogue::{self, Choices, ModelChoice};
use fix_my_words_poc::core::endpoint::{STUB_KEY, Server};
use fix_my_words_poc::core::resources;
use fix_my_words_poc::settings::{Answer, Keep, Part, Request, SavedKey, Settings, Slot, ask};
use fix_my_words_poc::settings_file::{self, Stored};
use fix_my_words_poc::store::{Kept, Store};
use fix_my_words_poc::types::*;

#[allow(dead_code)]
mod support;
use support::key_store::FakeKeyStore;

#[allow(dead_code)]
#[path = "../examples/stub_openrouter.rs"]
mod stub;

const OLD: &str = "sk-or-made-up-old1";
const NEW: &str = "sk-or-made-up-new2";

/// A new folder that is left for the system to clear.
fn folder() -> PathBuf {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let count = COUNT.fetch_add(1, Ordering::SeqCst);
    let name = format!("fmw-settings-{}-{count}", std::process::id());
    std::env::temp_dir().join(name)
}

struct Rig {
    settings: Settings<FakeKeyStore>,
    keys: FakeKeyStore,
    models: Arc<Mutex<Models>>,
    file: PathBuf,
}

fn rig_with(saved: Option<&str>, test_server: bool, file: PathBuf) -> Rig {
    let keys = FakeKeyStore::default();
    keys.state().key = saved.and_then(ApiKey::new);
    let models = Arc::new(Mutex::new(resources::models()));
    let folder = file.parent().unwrap().to_path_buf();
    let store = Arc::new(Store::open(Some(folder)).unwrap());
    let keep = Keep {
        preferences: Arc::new(Kept::open(store)),
        models: models.clone(),
    };
    Rig {
        settings: Settings::new(keys.clone(), test_server, keep),
        keys,
        models,
        file,
    }
}

fn rig(saved: Option<&str>) -> Rig {
    rig_with(saved, false, folder().join("settings.json"))
}

fn sends(key: &str) -> Option<Request> {
    Some(Request::CheckKey(ApiKey::new(key).unwrap()))
}

fn list() -> Vec<catalogue::Model> {
    catalogue::parse_models(stub::MODELS_JSON).unwrap()
}

impl Rig {
    fn stored(&self) -> Option<String> {
        let state = self.keys.state();
        state.key.as_ref().map(|key| key.expose().to_string())
    }
    fn checked(&mut self, result: Result<(), AiError>) -> Option<Request> {
        self.settings.answer(Answer::KeyChecked(result))
    }
    fn draft(&self) -> (bool, &str) {
        let status = self.settings.draft_status().expect("a line under the box");
        (status.ok, &status.text)
    }
    fn saved(&self) -> (bool, &str) {
        let status = self.settings.saved_status().expect("a line under the key");
        (status.ok, &status.text)
    }
    fn ending(&self) -> &str {
        match self.settings.saved() {
            SavedKey::Ending(ending) => ending,
            _ => panic!("no saved key is shown"),
        }
    }
    fn has_list(&mut self) {
        self.settings.answer(Answer::ModelsLoaded(Ok(list())));
    }
    fn on_disk(&self) -> Choices {
        read_back(&self.file)
    }
}

fn read_back(file: &std::path::Path) -> Choices {
    match settings_file::read(file) {
        Stored::Good(choices) => choices,
        other => panic!("not a good file: {other:?}"),
    }
}

fn choice(id: &str, effort: Option<&str>) -> ModelChoice {
    ModelChoice {
        id: id.into(),
        effort: effort.map(Into::into),
    }
}

// ---- The key ----

#[test]
fn a_rejected_key_is_never_saved() {
    for (saved, words) in [
        (None, "OpenRouter didn't accept this key."),
        (
            Some(OLD),
            "OpenRouter didn't accept this key. Your saved key hasn't changed.",
        ),
    ] {
        let mut rig = rig(saved);
        rig.settings.open();
        rig.settings.type_key(NEW);
        assert_eq!(rig.settings.use_draft(), sends(NEW));
        assert_eq!(rig.checked(Err(AiError::Unauthorized)), None);
        assert_eq!(rig.draft(), (false, words));
        assert_eq!(rig.stored().as_deref(), saved);
        assert_eq!(rig.settings.typed(), NEW);

        // The same text cannot be tried again, until it changes.
        assert_eq!(rig.settings.use_draft(), None);
        rig.settings.type_key("sk-or-another");
        assert!(rig.settings.draft_status().is_none());
        assert_eq!(rig.settings.use_draft(), sends("sk-or-another"));
    }
}

#[test]
fn a_key_that_works_is_saved_after_its_test() {
    let mut rig = rig(None);
    rig.settings.open();
    assert_eq!(rig.settings.use_label(), "Add key");
    rig.settings.type_key(&format!("  {NEW}\n"));
    assert_eq!(rig.settings.use_draft(), sends(NEW));
    assert_eq!(rig.settings.checking(), Some(Slot::Draft));
    assert_eq!(rig.stored(), None, "saved before the test ended");

    assert_eq!(rig.checked(Ok(())), Some(Request::LoadModels));
    assert_eq!(rig.stored().as_deref(), Some(NEW));
    assert_eq!((rig.settings.typed(), rig.ending()), ("", "new2"));
    assert_eq!(rig.saved(), (true, "Key works"));
    assert_eq!(rig.settings.use_label(), "Replace key");
}

#[test]
fn without_an_answer_the_key_is_saved_and_the_message_says_why_the_test_failed() {
    let mut rig = rig(None);
    rig.settings.open();
    rig.settings.type_key(NEW);
    rig.settings.use_draft();
    rig.checked(Err(AiError::Network));
    assert_eq!(rig.stored().as_deref(), Some(NEW));
    let words = "Saved, but the test failed. OpenRouter didn't answer.";
    assert_eq!(rig.saved(), (false, words));
}

#[test]
fn a_test_alone_saves_nothing() {
    let mut rig = rig(Some(OLD));
    rig.settings.open();
    rig.settings.type_key(NEW);
    assert_eq!(rig.settings.test_draft(), sends(NEW));
    assert_eq!(rig.checked(Ok(())), None);
    assert_eq!(rig.stored().as_deref(), Some(OLD));
    let words = "This key works. Click Replace key to use it.";
    assert_eq!(rig.draft(), (true, words));

    rig.settings.test_draft();
    rig.checked(Err(AiError::OutOfCredit));
    let words = "Your OpenRouter credit or spending limit has run out.";
    assert_eq!(rig.draft(), (false, words));
    assert!(
        rig.settings.can_use_draft(),
        "only a refused key is blocked"
    );
}

#[test]
fn a_store_that_refuses_the_key_is_reported() {
    let mut rig = rig(None);
    rig.settings.open();
    rig.settings.type_key(NEW);
    rig.settings.use_draft();
    rig.keys.state().error = Some(KeyStoreError::Failed);
    assert_eq!(rig.checked(Ok(())), None);
    assert!(rig.draft().1.starts_with("Couldn't save the key to "));
    assert_eq!(rig.settings.typed(), NEW, "the person can try again");
}

#[test]
fn text_that_cannot_be_a_key_is_not_sent() {
    let mut rig = rig(None);
    rig.settings.open();
    rig.settings.type_key("   ");
    assert_eq!(rig.settings.test_draft(), None);
    assert!(rig.settings.draft_status().is_none());
    rig.settings.type_key("two\nlines");
    assert_eq!(rig.settings.test_draft(), None);
    assert!(!rig.draft().0 && !rig.settings.can_use_draft());
}

#[test]
fn the_saved_key_can_be_tested() {
    let mut rig = rig(Some(OLD));
    rig.settings.open();
    assert_eq!(rig.settings.test_saved(), sends(OLD));
    assert_eq!(rig.settings.checking(), Some(Slot::Saved));
    rig.checked(Ok(()));
    assert_eq!(rig.saved(), (true, "Key works"));
    rig.settings.test_saved();
    rig.checked(Err(AiError::Unauthorized));
    assert_eq!(rig.saved(), (false, "OpenRouter didn't accept your key."));
    assert_eq!(rig.stored().as_deref(), Some(OLD));
}

#[test]
fn one_test_at_a_time_and_opening_the_window_does_not_disturb_it() {
    let mut rig = rig(Some(OLD));
    rig.settings.open();
    rig.settings.type_key(NEW);
    rig.settings.use_draft();
    assert_eq!(rig.settings.test_saved(), None);
    assert_eq!(rig.settings.test_draft(), None);
    rig.settings.remove();
    assert_eq!(rig.stored().as_deref(), Some(OLD));
    rig.settings.open();
    assert_eq!(rig.settings.typed(), NEW);
    rig.checked(Ok(()));
    assert_eq!(rig.stored().as_deref(), Some(NEW));
}

#[test]
fn choosing_settings_again_during_a_test_reads_no_key() {
    let mut rig = rig(Some(OLD));
    rig.settings.open();
    rig.settings.type_key(NEW);
    rig.settings.use_draft();
    let reads = rig.keys.state().reads;
    assert_eq!(rig.settings.open_again(), None);
    assert_eq!(rig.keys.state().reads, reads);
    assert_eq!(rig.settings.typed(), NEW);
    rig.checked(Ok(()));
    assert_eq!(rig.stored().as_deref(), Some(NEW));
}

#[test]
fn a_key_refused_after_the_window_is_opened_again_stays_in_the_box() {
    let mut rig = rig(Some(OLD));
    rig.settings.open();
    rig.settings.type_key(NEW);
    rig.settings.use_draft();
    rig.settings.close();
    rig.settings.open();
    rig.checked(Err(AiError::Unauthorized));
    assert_eq!(rig.settings.typed(), NEW);
    assert!(!rig.draft().0);
    assert_eq!(rig.stored().as_deref(), Some(OLD));
}

#[test]
fn opening_the_window_again_clears_the_box_and_the_old_message() {
    let mut rig = rig(Some(OLD));
    rig.settings.open();
    rig.settings.test_saved();
    rig.checked(Ok(()));
    rig.settings.type_key(NEW);
    rig.settings.open();
    assert_eq!(rig.settings.typed(), "");
    assert!(rig.settings.saved_status().is_none());
}

#[test]
fn removing_the_key() {
    let mut rig = rig(Some(OLD));
    rig.settings.open();
    rig.settings.type_key(NEW);
    rig.settings.test_draft();
    rig.checked(Ok(()));
    rig.settings.remove();
    assert_eq!(rig.stored(), None);
    assert!(matches!(rig.settings.saved(), SavedKey::None));
    assert!(rig.settings.saved_status().is_none());
    // It named the Replace key button.
    assert!(rig.settings.draft_status().is_none());
}

#[test]
fn a_store_that_does_not_answer_is_not_the_same_as_no_key() {
    let mut rig = rig(Some(OLD));
    rig.keys.state().error = Some(KeyStoreError::Locked);
    assert_eq!(rig.settings.open(), None);
    assert!(matches!(rig.settings.saved(), SavedKey::Unreadable));
    let words = "The system's key store is locked. Unlock it and try again.";
    assert_eq!(rig.saved(), (false, words));
    rig.settings.remove();
    assert!(rig.saved().1.starts_with("Couldn't remove the key from "));
    rig.keys.state().error = None;
    rig.settings.open();
    assert_eq!(rig.ending(), "old1");
}

#[test]
fn nothing_is_asked_before_a_key_is_saved() {
    let mut empty = rig(None);
    assert_eq!(empty.settings.open(), None);
    empty.settings.type_key(NEW);
    empty.settings.test_draft();
    assert_eq!(empty.checked(Ok(())), None);
    assert_eq!(empty.settings.open(), None);

    let mut rig = rig(Some(OLD));
    assert_eq!(rig.settings.open(), Some(Request::LoadModels));
    assert_eq!(rig.settings.open(), None, "it is already on its way");
    rig.has_list();
    assert_eq!(rig.settings.open(), None, "it is already here");
}

#[test]
fn a_test_server_only_ever_gets_the_stub_key() {
    let mut rig = rig_with(Some(OLD), true, folder().join("settings.json"));
    rig.settings.open();
    assert_eq!(rig.settings.test_saved(), sends(STUB_KEY));
    rig.checked(Ok(()));
    rig.settings.type_key(NEW);
    assert_eq!(rig.settings.test_draft(), sends(STUB_KEY));
    rig.checked(Ok(()));
    assert_eq!(rig.settings.use_draft(), sends(STUB_KEY));
}

// ---- The models ----

#[test]
fn a_saved_level_that_the_model_lacks_is_corrected_once_the_list_is_here() {
    let file = folder().join("settings.json");
    let saved = Choices {
        main: choice("google/gemini-3.8-flash", Some("none")),
        backup: choice("not/listed", Some("max")),
    };
    settings_file::write(&file, &saved).unwrap();
    let mut rig = rig_with(Some(OLD), false, file);
    assert_eq!(rig.models.lock().unwrap().primary.id, saved.main.id);
    rig.settings.open();
    rig.has_list();
    let corrected = Choices {
        main: choice("google/gemini-3.8-flash", Some("low")),
        backup: saved.backup,
    };
    assert_eq!(rig.on_disk(), corrected);
    assert_eq!(*rig.models.lock().unwrap(), corrected.into());
}

#[test]
fn a_picked_model_starts_at_its_lowest_level_and_is_used_and_kept() {
    let mut rig = rig(Some(OLD));
    rig.settings.open();
    rig.has_list();
    let options = rig.settings.model_options(Part::Backup);
    let index = |id: &str| options.iter().position(|(listed, _)| listed == id).unwrap();
    rig.settings
        .pick_model(Part::Backup, index("openai/gpt-6-luna"));
    let level = |rig: &Rig| rig.settings.choice(Part::Backup).effort.clone();
    assert_eq!(level(&rig).as_deref(), Some("none"));
    rig.settings.pick_effort(Part::Backup, 0);
    assert_eq!(level(&rig).as_deref(), Some("high"));
    // The same model again is no change, so its level stays.
    rig.settings
        .pick_model(Part::Backup, index("openai/gpt-6-luna"));
    assert_eq!(level(&rig).as_deref(), Some("high"));

    let wanted = Choices {
        backup: choice("openai/gpt-6-luna", Some("high")),
        ..Choices::default()
    };
    assert_eq!(rig.on_disk(), wanted);
    assert_eq!(*rig.models.lock().unwrap(), wanted.into());

    rig.settings
        .pick_model(Part::Backup, index("example/plain"));
    assert_eq!(level(&rig), None);
    assert!(rig.settings.effort_options(Part::Backup).is_empty());
}

#[test]
fn a_chosen_model_that_is_not_listed_is_offered_first_without_levels() {
    let mut rig = rig(Some(OLD));
    rig.settings.type_model(Part::Main, "not/listed");
    rig.settings.open();
    rig.has_list();
    let options = rig.settings.model_options(Part::Main);
    assert_eq!(options.len(), 4);
    assert_eq!(options[0], ("not/listed".into(), "not/listed".into()));
    assert!(rig.settings.effort_options(Part::Main).is_empty());
    assert_eq!(rig.settings.model_options(Part::Backup).len(), 3);
}

#[test]
fn without_a_list_the_id_is_typed_and_no_level_is_sent_until_one_is_picked() {
    let mut rig = rig(Some(OLD));
    rig.settings.open();
    rig.settings
        .answer(Answer::ModelsLoaded(Err(AiError::Network)));
    let words = "Couldn't load OpenRouter's model list, so model ids are typed by hand.";
    assert_eq!(rig.settings.models_problem(), words);
    assert!(rig.settings.model_options(Part::Main).is_empty());

    rig.settings.type_model(Part::Main, " a/b ");
    assert_eq!(rig.models.lock().unwrap().primary.id, "a/b");
    assert_eq!(rig.on_disk().main, choice("a/b", None));
    let levels = rig.settings.effort_options(Part::Main);
    assert_eq!((levels.len(), &levels[0]), (8, &None));
    rig.settings.pick_effort(Part::Main, 5);
    assert_eq!(rig.on_disk().main, choice("a/b", Some("low")));

    // An empty box means the default, now as well as after a restart.
    rig.settings.type_model(Part::Main, "");
    assert_eq!(
        rig.models.lock().unwrap().primary,
        resources::models().primary
    );

    // The next opening tries again.
    assert_eq!(rig.settings.open(), Some(Request::LoadModels));
    rig.has_list();
    assert_eq!(rig.settings.models_problem(), "");
}

#[test]
fn choices_that_cannot_be_kept_are_still_used_and_the_window_says_so() {
    let file = folder();
    std::fs::write(&file, "a file where the folder should be").unwrap();
    let mut rig = rig_with(None, false, file.join("settings.json"));
    rig.settings.type_model(Part::Main, "a/b");
    assert_eq!(rig.models.lock().unwrap().primary.id, "a/b");
    assert!(rig.settings.models_problem().starts_with("Couldn't save"));
}

// ---- A file that cannot be used ----

const BROKEN: &[u8] = br#"{"main":{"id":"a/old"},}"#;
const UNSAVED: &str = "Couldn't save your choice of models";

/// A rig whose settings file holds these bytes before the app starts.
fn rig_on(text: &[u8]) -> Rig {
    let file = folder().join("settings.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, text).unwrap();
    rig_with(Some(OLD), false, file)
}

fn bytes(file: &std::path::Path) -> Vec<u8> {
    std::fs::read(file).unwrap()
}

/// Opens the window and loads the list, which by itself corrects the default main level.
fn corrects(rig: &mut Rig) {
    rig.settings.open();
    // A list in which the default main model has no level "none".
    let list = r#"{"data":[{"id":"openai/gpt-6-luna","name":"L","reasoning":{"supported_efforts":["low"]}}]}"#;
    let list = catalogue::parse_models(list).unwrap();
    rig.settings.answer(Answer::ModelsLoaded(Ok(list)));
    let used = rig.models.lock().unwrap().primary.clone();
    assert_ne!(used, resources::models().primary, "nothing was corrected");
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_is_never_written() {
    use std::os::unix::fs::PermissionsExt;
    let file = folder().join("settings.json");
    settings_file::write(&file, &some_choices("a/mine")).unwrap();
    let before = bytes(&file);
    let mode = |mode| std::fs::set_permissions(&file, PermissionsExt::from_mode(mode)).unwrap();
    mode(0o000);
    let mut rig = rig_with(Some(OLD), false, file.clone());
    let words =
        "Couldn't read your settings file, so the defaults are used and nothing is saved to it.";
    assert_eq!(rig.settings.models_problem(), words);
    assert_eq!(*rig.models.lock().unwrap(), resources::models());
    corrects(&mut rig);
    rig.settings.type_model(Part::Backup, "a/clicked");
    assert_eq!(rig.models.lock().unwrap().backup.id, "a/clicked");
    assert_eq!(rig.settings.models_problem(), words);
    mode(0o600);
    assert_eq!(bytes(&file), before);
}

#[test]
fn broken_text_is_copied_before_the_first_write() {
    for text in [BROKEN, &b"\xff\xfe not text"[..], b""] {
        let mut rig = rig_on(text);
        // A copy from an earlier time is not replaced.
        let first = rig.file.with_extension("broken-1");
        std::fs::write(&first, "earlier").unwrap();
        assert_eq!(rig.settings.models_problem(), "");
        assert_eq!(bytes(&rig.file), text, "touched before a write");
        rig.settings.type_model(Part::Main, "a/b");
        assert_eq!(rig.on_disk().main, choice("a/b", None));
        assert_eq!(bytes(&rig.file.with_extension("broken-2")), text);
        assert_eq!(bytes(&first), b"earlier");
        // Only once.
        rig.settings.type_model(Part::Main, "a/c");
        assert!(!rig.file.with_extension("broken-3").exists());
    }
}

#[test]
fn the_automatic_correction_copies_broken_text_too() {
    let mut rig = rig_on(BROKEN);
    corrects(&mut rig);
    assert_eq!(bytes(&rig.file.with_extension("broken-1")), BROKEN);
    assert_eq!(rig.on_disk().main.id, resources::models().primary.id);
}

#[test]
fn without_a_copy_broken_text_is_not_written_over() {
    let mut rig = rig_on(BROKEN);
    let copy = |number| rig.file.with_extension(format!("broken-{number}"));
    for number in 1..=100 {
        std::fs::write(copy(number), "taken").unwrap();
    }
    rig.settings.type_model(Part::Main, "a/b");
    assert_eq!(bytes(&rig.file), BROKEN);
    assert!(rig.settings.models_problem().starts_with(UNSAVED));
    // A name that comes free later does not matter: nothing more is written in this run.
    std::fs::rename(
        rig.file.with_extension("broken-7"),
        rig.file.with_extension("moved"),
    )
    .unwrap();
    rig.settings.type_model(Part::Main, "a/c");
    assert_eq!(bytes(&rig.file), BROKEN);
    assert!(rig.settings.models_problem().starts_with(UNSAVED));
}

#[test]
fn a_write_that_fails_after_the_copy_leaves_the_broken_file() {
    let mut rig = rig_on(BROKEN);
    let second = rig.file.with_extension("new");
    std::fs::create_dir(&second).unwrap();
    rig.settings.type_model(Part::Main, "a/b");
    assert_eq!(bytes(&rig.file), BROKEN);
    assert_eq!(bytes(&rig.file.with_extension("broken-1")), BROKEN);
    assert!(rig.settings.models_problem().starts_with(UNSAVED));
    std::fs::rename(&second, rig.file.with_extension("moved")).unwrap();
    rig.settings.type_model(Part::Main, "a/c");
    assert_eq!(bytes(&rig.file), BROKEN);
    assert_eq!(rig.models.lock().unwrap().primary.id, "a/c");
}

#[test]
fn a_part_that_cannot_be_used_in_good_json_is_not_broken_text() {
    let mut rig = rig_on(br#"{"main":{"id":""},"backup":{"id":"c/d","effort":null}}"#);
    let kept = Choices {
        backup: choice("c/d", None),
        ..Choices::default()
    };
    assert_eq!(rig.on_disk(), kept);
    rig.settings.type_model(Part::Main, "a/b");
    assert_eq!(rig.on_disk().backup, kept.backup);
    assert!(!rig.file.with_extension("broken-1").exists());
}

#[test]
fn no_file_is_no_problem() {
    let mut rig = rig(Some(OLD));
    assert_eq!(rig.settings.models_problem(), "");
    corrects(&mut rig);
    assert_eq!(rig.settings.models_problem(), "");
    assert_eq!(rig.on_disk().main.id, resources::models().primary.id);
}

// ---- A key store that was locked ----

fn locked() -> Rig {
    let mut rig = rig(Some(OLD));
    rig.keys.state().error = Some(KeyStoreError::Locked);
    rig.settings.open();
    assert!(matches!(rig.settings.saved(), SavedKey::Unreadable));
    rig.keys.state().error = None;
    rig
}

#[test]
fn choosing_settings_again_reads_the_key_again() {
    let mut rig = locked();
    assert_eq!(rig.settings.open_again(), Some(Request::LoadModels));
    assert_eq!(rig.ending(), "old1");
    assert!(rig.settings.saved_status().is_none());
}

#[test]
fn test_key_reads_the_key_again() {
    let mut rig = locked();
    assert_eq!(rig.settings.test_saved(), sends(OLD));
    assert_eq!(rig.ending(), "old1");
    assert!(rig.settings.saved_status().is_none());
}

// ---- The file ----

fn some_choices(id: &str) -> Choices {
    Choices {
        main: choice(id, None),
        backup: choice("c/d", Some("low")),
    }
}

#[test]
fn the_file_comes_back_as_it_was_written() {
    let file = folder().join("deeper").join("settings.json");
    assert_eq!(read_back(&file), Choices::default());
    for id in ["a/first", "a/second"] {
        settings_file::write(&file, &some_choices(id)).unwrap();
        assert_eq!(read_back(&file), some_choices(id));
    }
    let names: Vec<_> = std::fs::read_dir(file.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["settings.json"]);
}

/// The new text goes to a second file, so stopping at any point leaves a whole one.
#[test]
fn a_write_that_stops_half_way_leaves_the_old_file() {
    let file = folder().join("settings.json");
    settings_file::write(&file, &some_choices("a/old")).unwrap();
    // What a crash leaves behind: it is neither read nor in the way.
    std::fs::write(file.with_extension("new"), "{\"main\":{\"id\":").unwrap();
    assert_eq!(read_back(&file), some_choices("a/old"));
    settings_file::write(&file, &some_choices("a/new")).unwrap();
    assert_eq!(read_back(&file), some_choices("a/new"));

    // Here the second file cannot be written at all.
    std::fs::create_dir(file.with_extension("new")).unwrap();
    assert!(settings_file::write(&file, &some_choices("a/lost")).is_err());
    assert_eq!(read_back(&file), some_choices("a/new"));
}

#[cfg(unix)]
#[test]
fn only_the_user_can_read_the_file() {
    use std::os::unix::fs::PermissionsExt;
    let file = folder().join("settings.json");
    settings_file::write(&file, &some_choices("a/b")).unwrap();
    let mode =
        |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&file), 0o600);
    assert_eq!(mode(file.parent().unwrap()), 0o700);
}

// ---- The requests ----

fn server(stub: &stub::Stub, route: &str) -> Server {
    Server::Test(stub.base(route).parse().unwrap())
}

fn check(server: &Server) -> Result<(), AiError> {
    match ask(server, Request::CheckKey(ApiKey::new(NEW).unwrap())) {
        Answer::KeyChecked(result) => result,
        Answer::ModelsLoaded(_) => panic!("the wrong answer"),
    }
}

fn load(server: &Server) -> Result<Vec<catalogue::Model>, AiError> {
    match ask(server, Request::LoadModels) {
        Answer::ModelsLoaded(result) => result,
        Answer::KeyChecked(_) => panic!("the wrong answer"),
    }
}

#[test]
fn a_key_is_tested_with_its_own_request() {
    let stub = stub::start(0, Duration::ZERO);
    assert_eq!(check(&server(&stub, "echo")), Ok(()));
    let request = &stub.requests()[0];
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, "/echo/api/v1/key");
    let bearer = format!("Bearer {NEW}");
    let sent = |(name, value): &(String, String)| {
        name.eq_ignore_ascii_case("authorization") && *value == bearer
    };
    assert!(request.headers.iter().any(sent));

    for (route, error) in [
        ("status-401", AiError::Unauthorized),
        ("status-402", AiError::OutOfCredit),
        ("status-429", AiError::RateLimited),
        ("status-500", AiError::Server(500)),
    ] {
        assert_eq!(check(&server(&stub, route)), Err(error));
    }
}

#[test]
fn the_model_list_is_asked_for_without_the_key() {
    let stub = stub::start(0, Duration::ZERO);
    assert_eq!(load(&server(&stub, "echo")), Ok(list()));
    let request = &stub.requests()[0];
    assert_eq!(
        (&*request.method, &*request.path),
        ("GET", "/echo/api/v1/models")
    );
    let has_key = |(name, _): &(String, String)| name.eq_ignore_ascii_case("authorization");
    assert!(!request.headers.iter().any(has_key));

    assert_eq!(load(&server(&stub, "broken")), Err(AiError::BadResponse));
    assert_eq!(
        load(&server(&stub, "status-503")),
        Err(AiError::Server(503))
    );
}
