//! The Settings window itself, without a screen: what its buttons, boxes and lists do.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use fix_my_words_poc::core::{catalogue, resources};
use fix_my_words_poc::settings::{Answer, Keep, Request, Settings};
use fix_my_words_poc::settings_window::SettingsScreen;
use fix_my_words_poc::store::{Kept, Store};
use fix_my_words_poc::types::*;
use fix_my_words_poc::ui::SettingsTab;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use i_slint_core::window::WindowInner;
use slint::platform::{Clipboard, Key, WindowEvent};
use slint::{ComponentHandle, SharedString};

#[allow(dead_code)]
mod support;
use support::key_store::FakeKeyStore;

#[allow(dead_code)]
#[path = "../examples/stub_openrouter.rs"]
mod stub;

const OLD: &str = "sk-or-made-up-old1";
const NEW: &str = "sk-or-made-up-new2";

struct Rig {
    screen: Rc<SettingsScreen<FakeKeyStore>>,
    keys: FakeKeyStore,
    models: Arc<Mutex<Models>>,
    asked: Rc<RefCell<Vec<Request>>>,
}

fn open(saved: Option<&str>) -> Rig {
    i_slint_backend_testing::init_no_event_loop();
    let keys = FakeKeyStore::default();
    keys.state().key = saved.and_then(ApiKey::new);
    let models = Arc::new(Mutex::new(resources::models()));
    let keep = Keep {
        preferences: Arc::new(Kept::open(Arc::new(Store::open(None).unwrap()))),
        models: models.clone(),
    };
    let asked: Rc<RefCell<Vec<Request>>> = Rc::default();
    let note = asked.clone();
    let settings = Settings::new(keys.clone(), false, keep);
    let screen = SettingsScreen::new(
        settings,
        move |request| note.borrow_mut().push(request),
        || {},
    )
    .unwrap();
    screen.open();
    screen.window().show().unwrap();
    let window = screen.window().window();
    window.set_size(slint::LogicalSize::new(620., 576.));
    window.dispatch_event(WindowEvent::WindowActiveChanged(true));
    Rig {
        screen,
        keys,
        models,
        asked,
    }
}

impl Rig {
    fn all(&self, label: &str) -> Vec<ElementHandle> {
        // The text inside a button carries the same words, but is no part of its own to a screen reader.
        ElementHandle::find_by_accessible_label(self.screen.window(), label)
            .filter(|element| {
                !matches!(element.accessible_role(), None | Some(AccessibleRole::None))
            })
            .collect()
    }
    /// The last one with this label: the box's "Test key" comes after the saved key's.
    fn last(&self, label: &str) -> ElementHandle {
        self.all(label)
            .pop()
            .unwrap_or_else(|| panic!("no {label}"))
    }
    fn press(&self, label: &str) {
        self.last(label).invoke_accessible_default_action();
    }
    fn enabled(&self, label: &str) -> bool {
        self.last(label).accessible_enabled().unwrap()
    }
    fn key(&self, text: impl Into<SharedString>) {
        let text = text.into();
        let window = self.screen.window().window();
        window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        window.dispatch_event(WindowEvent::KeyReleased { text });
    }
    fn type_text(&self, text: &str) {
        for letter in text.chars() {
            self.key(letter);
        }
    }
    fn checks(&self, key: &str) -> bool {
        let wanted = Request::CheckKey(ApiKey::new(key).unwrap());
        self.asked.borrow().last() == Some(&wanted)
    }
    fn has_list(&self) {
        let list = catalogue::parse_models(stub::MODELS_JSON).unwrap();
        self.screen.answer(Answer::ModelsLoaded(Ok(list)));
    }
}

#[test]
fn without_a_key_the_ai_tab_opens_and_a_typed_key_can_be_added() {
    let rig = open(None);
    assert!(rig.screen.window().get_tab() == SettingsTab::Ai);
    assert!(rig.all("Remove").is_empty());
    assert!(!rig.enabled("Add key") && !rig.enabled("Test key"));

    let key_box = rig.last("OpenRouter key");
    key_box.set_accessible_value(NEW);
    assert!(rig.enabled("Add key") && rig.enabled("Test key"));
    rig.press("Add key");
    assert!(rig.checks(NEW));
    // Everything about the key waits for the answer.
    assert!(!rig.enabled("Add key") && !rig.enabled("Test key") && !rig.enabled("Paste"));
    rig.screen.answer(Answer::KeyChecked(Ok(())));
    assert!(rig.keys.state().key == ApiKey::new(NEW));
    assert_eq!(key_box.accessible_value().unwrap(), "");
    assert_eq!(rig.all("Saved key ending in new2").len(), 1);
    assert!(rig.enabled("Remove"));
}

#[test]
fn with_a_key_the_general_tab_opens_first() {
    let rig = open(Some(OLD));
    assert!(rig.screen.window().get_tab() == SettingsTab::General);
    assert_eq!(rig.all("Fix the selected text:").len(), 1);
    rig.press("AI");
    assert_eq!(rig.all("Saved key ending in old1").len(), 1);
    assert!(rig.all("Fix the selected text:").is_empty());
}

#[test]
fn paste_replaces_what_is_in_the_box() {
    let rig = open(None);
    let key_box = rig.last("OpenRouter key");
    let context = WindowInner::from_pub(rig.screen.window().window())
        .context()
        .clone();
    context
        .platform()
        .set_clipboard_text(NEW, Clipboard::DefaultClipboard);
    key_box.set_accessible_value("something else");
    rig.press("Paste");
    assert_eq!(key_box.accessible_value().unwrap(), NEW);
    // The box now has the keyboard. Slint calls the Mac's Command key Control.
    let window = rig.screen.window().window();
    key_box.set_accessible_value("");
    let text: SharedString = Key::Control.into();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    rig.key('v');
    window.dispatch_event(WindowEvent::KeyReleased { text });
    assert_eq!(key_box.accessible_value().unwrap(), NEW);
    // Return in the box is Add key.
    rig.key(Key::Return);
    assert!(rig.checks(NEW));
}

#[test]
fn remove_asks_first() {
    let rig = open(Some(OLD));
    rig.press("AI");
    let has_key = || rig.keys.state().key.is_some();
    rig.press("Remove");
    assert!(has_key() && !rig.enabled("Remove"));
    rig.press("Cancel");
    assert!(has_key() && rig.all("Remove key").is_empty());
    rig.press("Remove");
    rig.key(Key::Escape);
    assert!(has_key() && rig.all("Remove key").is_empty());
    // Return presses the button that is safe.
    rig.press("Remove");
    rig.key(Key::Return);
    assert!(has_key() && rig.all("Remove key").is_empty());
    rig.press("Remove");
    rig.press("Remove key");
    assert!(!has_key());
    assert!(rig.all("Remove").is_empty() && !rig.enabled("Add key"));
}

#[test]
fn a_model_is_picked_from_the_list_with_the_keyboard() {
    let rig = open(Some(OLD));
    rig.press("AI");
    rig.has_list();
    let main = rig
        .all("Model")
        .into_iter()
        .find(|e| e.accessible_value().is_some());
    let main = main.expect("the main model's list");
    assert_eq!(main.accessible_value().unwrap(), "OpenAI: GPT-6 Luna");
    main.invoke_accessible_expand_action();
    rig.type_text("goo");
    rig.key(Key::Return);
    assert_eq!(main.accessible_value().unwrap(), "Google: Gemini 3.8 Flash");
    let chosen = rig.models.lock().unwrap().primary.clone();
    assert_eq!(chosen.id, "google/gemini-3.8-flash");
    assert_eq!(chosen.effort.as_deref(), Some("low"));

    main.invoke_accessible_expand_action();
    rig.key(Key::UpArrow);
    rig.key(Key::Escape);
    assert_eq!(rig.models.lock().unwrap().primary, chosen);
    main.invoke_accessible_expand_action();
    rig.key(Key::UpArrow);
    rig.key(Key::Return);
    assert_eq!(rig.models.lock().unwrap().primary.id, "example/plain");
}

#[test]
fn without_a_list_the_backup_id_can_be_typed() {
    let rig = open(None);
    let ids = rig.all("Model id");
    ids.last().unwrap().set_accessible_value("a/typed");
    let models = rig.models.lock().unwrap().clone();
    assert_eq!(models.backup.id, "a/typed");
    assert_eq!(models.primary, resources::models().primary);
}

#[test]
fn a_taken_shortcut_is_shown_on_the_general_tab() {
    let rig = open(None);
    rig.screen.show_shortcut_problem("It is taken.");
    assert!(rig.screen.window().get_tab() == SettingsTab::General);
    assert_eq!(rig.all("It is taken.").len(), 1);
}

impl Rig {
    fn close(&self) {
        let window = self.screen.window().window();
        window.dispatch_event(WindowEvent::CloseRequested);
        assert!(!window.is_visible());
    }
    fn typed(&self) -> SharedString {
        self.last("OpenRouter key").accessible_value().unwrap()
    }
}

#[test]
fn choosing_settings_while_it_is_open_keeps_the_typed_key_and_after_closing_does_not() {
    let rig = open(None);
    rig.last("OpenRouter key").set_accessible_value(NEW);
    rig.screen.open();
    assert_eq!(rig.typed(), NEW);
    rig.screen.window().hide().unwrap();
    rig.screen.open();
    assert_eq!(rig.typed(), "");
}

#[test]
fn test_key_and_the_menu_work_after_the_key_store_is_unlocked() {
    let rig = open(None);
    rig.screen.window().hide().unwrap();
    rig.keys.state().key = ApiKey::new(OLD);
    rig.keys.state().error = Some(KeyStoreError::Locked);
    rig.screen.open();
    rig.screen.window().show().unwrap();
    let saved_test = rig.all("Test key").remove(0);
    assert_eq!(saved_test.accessible_enabled(), Some(true));
    rig.keys.state().error = None;
    rig.screen.open();
    assert_eq!(rig.all("Saved key ending in old1").len(), 1);
}

#[test]
fn closing_the_window_forgets_the_typed_key() {
    let rig = open(None);
    rig.last("OpenRouter key").set_accessible_value(NEW);
    rig.close();
    assert_eq!(rig.typed(), "");
}

#[test]
fn a_key_refused_after_the_window_closed_is_forgotten() {
    let rig = open(None);
    rig.last("OpenRouter key").set_accessible_value(NEW);
    rig.press("Add key");
    rig.close();
    assert_eq!(rig.typed(), NEW, "the test still runs");
    rig.screen
        .answer(Answer::KeyChecked(Err(AiError::Unauthorized)));
    assert_eq!(rig.typed(), "");
}

#[test]
fn the_ai_tab_asks_again_for_a_list_that_did_not_come() {
    let rig = open(Some(OLD));
    rig.screen
        .answer(Answer::ModelsLoaded(Err(AiError::Network)));
    let asked = || rig.asked.borrow().len();
    let before = asked();
    rig.press("AI");
    assert_eq!(asked(), before + 1);
    assert_eq!(rig.asked.borrow().last(), Some(&Request::LoadModels));
    rig.has_list();
    rig.press("General");
    rig.press("AI");
    assert_eq!(asked(), before + 1, "the list is here");
}

#[test]
fn a_capital_letter_finds_a_model_in_the_open_list() {
    let rig = open(Some(OLD));
    rig.press("AI");
    rig.has_list();
    let backup = rig.all("Model").pop().unwrap();
    backup.invoke_accessible_expand_action();
    let window = rig.screen.window().window();
    let shift: SharedString = Key::Shift.into();
    window.dispatch_event(WindowEvent::KeyPressed {
        text: shift.clone(),
    });
    // Not the model that is chosen already.
    rig.key("E");
    window.dispatch_event(WindowEvent::KeyReleased { text: shift });
    rig.key(Key::Return);
    assert_eq!(rig.models.lock().unwrap().backup.id, "example/plain");
}

/// Text boxes, buttons and pick lists each draw one around themselves when they have the keyboard.
#[test]
fn every_focus_ring_has_the_size_of_its_control() {
    let rig = open(Some(OLD));
    rig.screen.window().set_tab(SettingsTab::Ai);
    let rings: Vec<_> =
        ElementHandle::find_by_element_type_name(rig.screen.window(), "FocusRing").collect();
    assert!(rings.len() >= 5, "{}", rings.len());
    for ring in rings {
        let size = ring.size();
        assert!(size.width > 20. && size.height == 24., "{size:?}");
    }
}

#[test]
fn no_key_reaches_the_page_behind_the_remove_question() {
    for tabs in 1..=10 {
        // A thread each, for a new window.
        let case = move || {
            let rig = open(Some(OLD));
            let window = rig.screen.window();
            window.set_tab(SettingsTab::Ai);
            window.set_asking(true);
            let asked = rig.asked.borrow().len();
            let key = |key: Key| {
                let text: SharedString = key.into();
                let window = window.window();
                window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
                window.dispatch_event(WindowEvent::KeyReleased { text });
            };
            // The card is made, and takes the keys, on the first event.
            i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(20));
            for _ in 0..tabs {
                key(Key::Tab);
            }
            key(Key::Space);
            assert!(!window.get_asking(), "{tabs}: a button of the card");
            assert!(window.get_tab() == SettingsTab::Ai, "{tabs}");
            assert_eq!(rig.asked.borrow().len(), asked, "{tabs}");
        };
        let ran = std::thread::spawn(case).join();
        assert!(ran.is_ok(), "{tabs}");
    }
}
