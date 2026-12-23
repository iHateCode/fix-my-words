//! What the Settings window knows and does, apart from drawing it: the rules of `AISettingsView.swift`.
//! A step that needs OpenRouter returns a `Request`; its `Answer` comes back later.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use crate::core::catalogue::{self, ALL_EFFORTS, Choices, ModelChoice};
use crate::core::endpoint::{STUB_KEY, Server};
use crate::core::failure;
use crate::core::openrouter::OpenRouter;
use crate::log;
use crate::settings_file::{self, Stored};
use crate::types::*;

const KEY_PLACE: &str = if cfg!(target_os = "windows") {
    "Windows Credential Manager"
} else {
    "the Keychain"
};

pub enum SavedKey {
    None,
    /// The last four characters, or nothing for a short key.
    Ending(String),
    /// The store did not answer, so a key may or may not be saved.
    Unreadable,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Status {
    pub ok: bool,
    pub text: String,
}

fn good(text: impl Into<String>) -> Option<Status> {
    let text = text.into();
    Some(Status { ok: true, text })
}

fn bad(text: impl Into<String>) -> Option<Status> {
    let text = text.into();
    Some(Status { ok: false, text })
}

/// Which of the two keys is being tested.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Saved,
    Draft,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Main,
    Backup,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Request {
    CheckKey(ApiKey),
    LoadModels,
}

pub enum Answer {
    KeyChecked(Result<(), AiError>),
    ModelsLoaded(Result<Vec<catalogue::Model>, AiError>),
}

/// Asks OpenRouter and waits, so it runs on a thread of its own.
pub fn ask(server: &Server, request: Request) -> Answer {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let Ok(runtime) = runtime else {
        return no_answer(&request);
    };
    let client = OpenRouter::new(server);
    match request {
        Request::CheckKey(key) => Answer::KeyChecked(runtime.block_on(client.check_key(&key))),
        Request::LoadModels => Answer::ModelsLoaded(runtime.block_on(client.models())),
    }
}

/// For a request that could not even start.
pub fn no_answer(request: &Request) -> Answer {
    match request {
        Request::CheckKey(_) => Answer::KeyChecked(Err(AiError::Network)),
        Request::LoadModels => Answer::ModelsLoaded(Err(AiError::Network)),
    }
}

/// Where the choices are kept.
pub struct Keep {
    /// None: there is no folder to keep them in.
    pub file: Option<PathBuf>,
    /// What the next fix uses.
    pub models: Arc<Mutex<Models>>,
}

pub struct Settings<K> {
    keys: K,
    /// True: every request carries the stub key, so a real one never reaches a test server.
    test_server: bool,
    keep: Keep,
    typed: String,
    saved: SavedKey,
    saved_status: Option<Status>,
    draft_status: Option<Status>,
    /// OpenRouter refused what is in the box.
    draft_rejected: bool,
    checking: Option<Slot>,
    /// The key to save once its test ends. None for a test alone.
    to_save: Option<ApiKey>,
    models: Vec<catalogue::Model>,
    loading: bool,
    list_failed: bool,
    choices: Choices,
    not_kept: bool,
    /// The settings file could not be read.
    file_unreadable: bool,
    /// The settings file holds broken text, a copy of which is kept before the first write.
    file_broken: bool,
    /// Nothing more is written in this run.
    no_writes: bool,
    /// The window was closed, so nothing typed is kept.
    closed: bool,
}

impl<K: KeyStore> Settings<K> {
    pub fn new(keys: K, test_server: bool, keep: Keep) -> Settings<K> {
        let stored = keep.file.as_deref().map(settings_file::read);
        let file_unreadable = stored == Some(Stored::Unreadable);
        let file_broken = stored == Some(Stored::Broken);
        let choices = match stored {
            Some(Stored::Good(choices)) => choices,
            _ => Choices::default(),
        };
        let settings = Settings {
            keys,
            test_server,
            keep,
            typed: String::new(),
            saved: SavedKey::None,
            saved_status: None,
            draft_status: None,
            draft_rejected: false,
            checking: None,
            to_save: None,
            models: vec![],
            loading: false,
            list_failed: false,
            choices,
            not_kept: false,
            file_unreadable,
            file_broken,
            no_writes: file_unreadable,
            closed: false,
        };
        settings.use_choices(settings.choices.clone());
        settings
    }

    // ---- The key ----

    /// The window opens. A test that still runs is left alone.
    pub fn open(&mut self) -> Option<Request> {
        self.closed = false;
        if self.checking.is_none() {
            self.type_key("");
            self.saved_status = None;
            self.read_key();
        }
        self.load_models()
    }

    /// Settings is chosen while the window is open: the key is read again, and the box is left alone.
    pub fn open_again(&mut self) -> Option<Request> {
        if self.checking.is_none() {
            self.read_key();
        }
        self.load_models()
    }

    /// The AI tab comes into view.
    pub fn show_ai(&mut self) -> Option<Request> {
        self.load_models()
    }

    /// The window closes. While a test runs the box is kept, and cleared when the answer comes.
    pub fn close(&mut self) {
        self.closed = true;
        if self.checking.is_none() {
            self.type_key("");
        }
    }

    fn read_key(&mut self) {
        // A good read ends the "can't be read" state, and its message.
        if matches!(self.saved, SavedKey::Unreadable) {
            self.saved_status = None;
        }
        match self.keys.read() {
            Ok(None) => self.saved = SavedKey::None,
            Ok(Some(key)) => self.show_key(&key),
            Err(error) => {
                self.saved = SavedKey::Unreadable;
                self.saved_status = bad(describe(error));
            }
        }
    }

    /// Keeps only the ending; the key itself stays in the store.
    fn show_key(&mut self, key: &ApiKey) {
        self.saved = SavedKey::Ending(catalogue::key_ending(key.expose()));
    }

    /// The text in the box changed.
    pub fn type_key(&mut self, text: &str) {
        self.typed = text.to_string();
        self.draft_status = None;
        self.draft_rejected = false;
    }

    fn check(&mut self, slot: Slot, key: ApiKey) -> Option<Request> {
        self.checking = Some(slot);
        let key = if self.test_server {
            ApiKey::new(STUB_KEY)?
        } else {
            key
        };
        Some(Request::CheckKey(key))
    }

    pub fn test_saved(&mut self) -> Option<Request> {
        if self.checking.is_some() {
            return None;
        }
        match self.keys.read() {
            Ok(Some(key)) => {
                self.show_key(&key);
                self.saved_status = None;
                self.check(Slot::Saved, key)
            }
            _ => {
                self.read_key();
                None
            }
        }
    }

    /// The key in the box. Text that cannot be a key is refused here and never sent.
    fn draft(&mut self) -> Option<ApiKey> {
        if self.checking.is_some() || self.typed.trim().is_empty() {
            return None;
        }
        let key = ApiKey::new(&self.typed);
        if key.is_none() {
            self.draft_rejected = true;
            self.draft_status = bad("That is not a key. Paste it again, on one line.");
        }
        key
    }

    pub fn test_draft(&mut self) -> Option<Request> {
        let key = self.draft()?;
        self.check(Slot::Draft, key)
    }

    /// Tests the key and then saves it, so a mistyped key never replaces one that works.
    pub fn use_draft(&mut self) -> Option<Request> {
        if !self.can_use_draft() {
            return None;
        }
        let key = self.draft()?;
        self.to_save = Some(key.clone());
        self.check(Slot::Draft, key)
    }

    fn key_checked(&mut self, result: Result<(), AiError>) -> Option<Request> {
        log::event(
            "settings_key_tested",
            &[("works", i64::from(result.is_ok()))],
        );
        let to_save = self.to_save.take();
        match (self.checking.take()?, to_save) {
            (Slot::Saved, _) => {
                self.saved_status = match result {
                    Ok(()) => good("Key works"),
                    Err(error) => bad(failure::from_ai(&error).message),
                };
                None
            }
            // Only a refused key is not saved: without a network, say, it is saved, and the message says why
            // the test failed.
            (Slot::Draft, Some(key)) if result != Err(AiError::Unauthorized) => {
                self.save(&key, result)
            }
            (Slot::Draft, _) => {
                self.draft_status = match result {
                    Ok(()) => good(format!(
                        "This key works. Click {} to use it.",
                        self.use_label()
                    )),
                    Err(AiError::Unauthorized) => {
                        self.draft_rejected = true;
                        let unchanged = match self.saved {
                            SavedKey::None => "",
                            _ => " Your saved key hasn't changed.",
                        };
                        bad(format!("OpenRouter didn't accept this key.{unchanged}"))
                    }
                    Err(error) => bad(failure::from_ai(&error).message),
                };
                None
            }
        }
    }

    fn save(&mut self, key: &ApiKey, tested: Result<(), AiError>) -> Option<Request> {
        if self.keys.save(key).is_err() {
            log::event("settings_key_not_saved", &[]);
            self.draft_status = bad(format!("Couldn't save the key to {KEY_PLACE}."));
            return None;
        }
        log::event("settings_key_saved", &[]);
        self.type_key("");
        self.show_key(key);
        self.saved_status = match tested {
            Ok(()) => good("Key works"),
            Err(error) => bad(format!(
                "Saved, but the test failed. {}",
                failure::from_ai(&error).message
            )),
        };
        self.load_models()
    }

    /// The person has already said yes.
    pub fn remove(&mut self) {
        if self.checking.is_some() {
            return;
        }
        let removed = self.keys.remove().is_ok();
        log::event("settings_key_removed", &[("done", i64::from(removed))]);
        self.saved_status = None;
        self.read_key();
        if !removed {
            self.saved_status = bad(format!("Couldn't remove the key from {KEY_PLACE}."));
        }
        self.draft_status = None; // its message may name the Replace key button
    }

    pub fn answer(&mut self, answer: Answer) -> Option<Request> {
        match answer {
            Answer::KeyChecked(result) => {
                let request = self.key_checked(result);
                if self.closed {
                    self.type_key("");
                }
                request
            }
            Answer::ModelsLoaded(result) => {
                self.models_loaded(result);
                None
            }
        }
    }

    // ---- The models ----

    /// Nothing goes to OpenRouter, the model list included, until a key is saved.
    fn load_models(&mut self) -> Option<Request> {
        let wanted =
            matches!(self.saved, SavedKey::Ending(_)) && self.models.is_empty() && !self.loading;
        wanted.then(|| {
            self.loading = true;
            Request::LoadModels
        })
    }

    fn models_loaded(&mut self, result: Result<Vec<catalogue::Model>, AiError>) {
        self.loading = false;
        self.list_failed = result.is_err();
        self.models = result.unwrap_or_default();
        log::event(
            "settings_models_loaded",
            &[("count", self.models.len() as i64)],
        );
        if self.models.is_empty() {
            return;
        }
        let before = self.choices.clone();
        for part in [Part::Main, Part::Backup] {
            let models = &self.models;
            let choice = choice_mut(&mut self.choices, part);
            choice.effort =
                catalogue::corrected_effort(models, &choice.id, choice.effort.as_deref());
        }
        if self.choices != before {
            self.keep_choices();
        }
    }

    pub fn choice(&self, part: Part) -> &ModelChoice {
        match part {
            Part::Main => &self.choices.main,
            Part::Backup => &self.choices.backup,
        }
    }

    fn model(&self, part: Part) -> Option<&catalogue::Model> {
        let id = &self.choice(part).id;
        self.models.iter().find(|model| model.id == *id)
    }

    /// The (id, name) of each model to offer. A chosen model that the list lacks comes first, by its id.
    /// Empty while there is no list: then the id is typed by hand.
    pub fn model_options(&self, part: Part) -> Vec<(String, String)> {
        let id = self.choice(part).id.clone();
        let unlisted =
            (!self.models.is_empty() && self.model(part).is_none()).then(|| (id.clone(), id));
        let listed = self.models.iter().map(|m| (m.id.clone(), m.name.clone()));
        unlisted.into_iter().chain(listed).collect()
    }

    /// The levels to offer; None is "Not sent". Empty when the model has no such setting.
    pub fn effort_options(&self, part: Part) -> Vec<Option<String>> {
        match self.model(part) {
            Some(model) => model.efforts.iter().cloned().map(Some).collect(),
            None if self.models.is_empty() => std::iter::once(None)
                .chain(ALL_EFFORTS.map(|effort| Some(effort.to_string())))
                .collect(),
            None => vec![],
        }
    }

    /// `index` counts in `model_options`. The new model starts at the lowest level it allows.
    pub fn pick_model(&mut self, part: Part, index: usize) {
        let Some((id, _)) = self.model_options(part).into_iter().nth(index) else {
            return;
        };
        if id == self.choice(part).id {
            return;
        }
        choice_mut(&mut self.choices, part).id = id;
        let effort = self.model(part).and_then(|model| model.default_effort());
        choice_mut(&mut self.choices, part).effort = effort.map(String::from);
        self.keep_choices();
    }

    /// Typed by hand: the old model's level may not apply, so none is sent until the list can be checked.
    pub fn type_model(&mut self, part: Part, id: &str) {
        *choice_mut(&mut self.choices, part) = ModelChoice {
            id: id.to_string(),
            effort: None,
        };
        self.keep_choices();
    }

    /// `index` counts in `effort_options`.
    pub fn pick_effort(&mut self, part: Part, index: usize) {
        if let Some(effort) = self.effort_options(part).into_iter().nth(index) {
            choice_mut(&mut self.choices, part).effort = effort;
            self.keep_choices();
        }
    }

    fn keep_choices(&mut self) {
        let mut choices = self.choices.clone();
        for choice in [&mut choices.main, &mut choices.backup] {
            choice.id = choice.id.trim().to_string();
        }
        // Read back, so that the next fix uses what a restart would: an empty box means the default model.
        let choices = catalogue::read_choices(Some(&catalogue::write_choices(&choices)));
        if !self.no_writes {
            self.not_kept = !self.write(&choices);
            if self.not_kept {
                log::event("settings_file_not_written", &[]);
            }
        }
        self.use_choices(choices);
    }

    /// False: the choices are not on disk.
    fn write(&mut self, choices: &Choices) -> bool {
        let Some(file) = self.keep.file.as_deref() else {
            return false;
        };
        let broken = self.file_broken;
        let written = (!broken || settings_file::keep_copy(file).is_ok())
            && settings_file::write(file, choices).is_ok();
        // A broken file that could not be replaced is left as it is until the next run.
        self.no_writes = broken && !written;
        self.file_broken = broken && !written;
        written
    }

    fn use_choices(&self, choices: Choices) {
        let mut models = self
            .keep
            .models
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *models = choices.into();
    }

    // ---- What the window shows ----

    pub fn typed(&self) -> &str {
        &self.typed
    }
    pub fn saved(&self) -> &SavedKey {
        &self.saved
    }
    pub fn checking(&self) -> Option<Slot> {
        self.checking
    }
    pub fn saved_status(&self) -> Option<&Status> {
        self.saved_status.as_ref()
    }
    pub fn draft_status(&self) -> Option<&Status> {
        self.draft_status.as_ref()
    }
    pub fn can_use_draft(&self) -> bool {
        !self.typed.trim().is_empty() && !self.draft_rejected && self.checking.is_none()
    }
    pub fn use_label(&self) -> &'static str {
        match self.saved {
            SavedKey::None => "Add key",
            _ => "Replace key",
        }
    }
    pub fn has_list(&self) -> bool {
        !self.models.is_empty()
    }
    /// The line under the models; empty when all is well.
    pub fn models_problem(&self) -> &'static str {
        if self.file_unreadable {
            "Couldn't read your settings file, so the defaults are used and nothing is saved to it."
        } else if self.not_kept {
            "Couldn't save your choice of models, so it lasts only until Fix My Words quits."
        } else if self.list_failed {
            "Couldn't load OpenRouter's model list, so model ids are typed by hand."
        } else {
            ""
        }
    }
}

fn choice_mut(choices: &mut Choices, part: Part) -> &mut ModelChoice {
    match part {
        Part::Main => &mut choices.main,
        Part::Backup => &mut choices.backup,
    }
}

fn describe(error: KeyStoreError) -> &'static str {
    match error {
        KeyStoreError::Locked => "The system's key store is locked. Unlock it and try again.",
        KeyStoreError::Failed => "The system's key store didn't answer.",
    }
}
