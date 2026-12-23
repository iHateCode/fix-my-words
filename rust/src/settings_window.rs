//! Joins the Settings window to its rules in `settings`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use slint::{CloseRequestResponse, ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::settings::{Answer, Part, Request, SavedKey, Settings, Slot, Status};
use crate::types::KeyStore;
use crate::ui::{ModelRows, Search, SettingsTab, SettingsWindow, StatusLine};

pub struct SettingsScreen<K> {
    window: SettingsWindow,
    settings: RefCell<Settings<K>>,
    /// Starts a request without waiting. Its answer comes to `answer`.
    ask: Box<dyn Fn(Request)>,
    closed: RefCell<Option<Box<dyn Fn()>>>,
}

impl<K: KeyStore + 'static> SettingsScreen<K> {
    pub fn new(
        settings: Settings<K>,
        ask: impl Fn(Request) + 'static,
        open_link: impl Fn() + 'static,
    ) -> Result<Rc<SettingsScreen<K>>, slint::PlatformError> {
        let window = SettingsWindow::new()?;
        window.set_shortcut(
            if cfg!(target_os = "macos") {
                "⇧⌘W"
            } else {
                "Ctrl+Shift+F9"
            }
            .into(),
        );
        window.set_key_place(
            if cfg!(target_os = "macos") {
                ". It is stored in this Mac's Keychain."
            } else {
                ". It is stored in Windows Credential Manager."
            }
            .into(),
        );
        window.on_open_link(open_link);
        window.global::<Search>().on_find(|options, typed, at| {
            let options: Vec<SharedString> = options.iter().collect();
            find(&options, &typed, at.max(0) as usize) as i32
        });
        window
            .global::<Search>()
            .on_printable(|text| printable(&text));
        let screen = Rc::new(SettingsScreen {
            window,
            settings: RefCell::new(settings),
            ask: Box::new(ask),
            closed: RefCell::new(None),
        });
        screen.connect();
        screen.fill();
        Ok(screen)
    }

    pub fn window(&self) -> &SettingsWindow {
        &self.window
    }

    /// Reads the key and asks for the model list. Without a usable key, the AI tab opens. The caller shows
    /// the window.
    pub fn open(self: &Rc<Self>) {
        // An open window keeps what the person typed.
        if self.window.window().is_visible() {
            self.act(Settings::open_again);
        } else {
            self.window.set_asking(false);
            self.act(Settings::open);
        }
        if !matches!(self.settings.borrow().saved(), SavedKey::Ending(_)) {
            self.window.set_tab(SettingsTab::Ai);
        }
    }

    /// `then` also runs each time the window is closed, after the AI tab has been told.
    pub fn on_closed(&self, then: impl Fn() + 'static) {
        *self.closed.borrow_mut() = Some(Box::new(then));
    }

    pub fn show_shortcut_problem(&self, problem: &str) {
        self.window.set_shortcut_problem(problem.into());
        self.window.set_tab(SettingsTab::General);
    }

    pub fn answer(&self, answer: Answer) {
        self.act(|settings| settings.answer(answer));
    }

    fn act(&self, step: impl FnOnce(&mut Settings<K>) -> Option<Request>) {
        let request = step(&mut self.settings.borrow_mut());
        self.fill();
        if let Some(request) = request {
            (self.ask)(request);
        }
    }

    fn connect(self: &Rc<Self>) {
        // Weak, so that the window does not hold itself alive.
        fn on<K: KeyStore + 'static, A>(
            screen: &Rc<SettingsScreen<K>>,
            step: impl Fn(&mut Settings<K>, A) -> Option<Request> + 'static,
        ) -> impl Fn(A) + 'static {
            let screen: Weak<SettingsScreen<K>> = Rc::downgrade(screen);
            move |value| {
                if let Some(screen) = screen.upgrade() {
                    screen.act(|settings| step(settings, value));
                }
            }
        }
        fn part(is_backup: bool) -> Part {
            if is_backup { Part::Backup } else { Part::Main }
        }
        let window = &self.window;
        let step = on(self, |settings, ()| settings.show_ai());
        window.on_ai_shown(move || step(()));
        let step = on(self, |settings, ()| {
            settings.close();
            None
        });
        let screen = Rc::downgrade(self);
        window.window().on_close_requested(move || {
            step(());
            if let Some(screen) = screen.upgrade()
                && let Some(then) = screen.closed.borrow().as_ref()
            {
                then();
            }
            CloseRequestResponse::HideWindow
        });
        window.on_key_edited(on(self, |settings, text: SharedString| {
            settings.type_key(&text);
            None
        }));
        let step = on(self, |settings, ()| settings.test_saved());
        window.on_test_saved(move || step(()));
        let step = on(self, |settings, ()| settings.test_draft());
        window.on_test_draft(move || step(()));
        let step = on(self, |settings, ()| settings.use_draft());
        window.on_use_draft(move || step(()));
        let step = on(self, |settings, ()| {
            settings.remove();
            None
        });
        window.on_remove(move || step(()));
        let step = on(self, |settings, (backup, id): (bool, SharedString)| {
            settings.type_model(part(backup), &id);
            None
        });
        window.on_model_edited(move |backup, id| step((backup, id)));
        let step = on(self, |settings, (backup, index): (bool, i32)| {
            settings.pick_model(part(backup), usize::try_from(index).ok()?);
            None
        });
        window.on_model_picked(move |backup, index| step((backup, index)));
        let step = on(self, |settings, (backup, index): (bool, i32)| {
            settings.pick_effort(part(backup), usize::try_from(index).ok()?);
            None
        });
        window.on_effort_picked(move |backup, index| step((backup, index)));
    }

    fn fill(&self) {
        let settings = self.settings.borrow();
        let window = &self.window;
        let saved = match settings.saved() {
            SavedKey::None => String::new(),
            SavedKey::Ending(ending) => format!("sk-or-••••••••{ending}"),
            SavedKey::Unreadable => "Key can't be read".into(),
        };
        let saved_label = match settings.saved() {
            SavedKey::Ending(ending) => format!("Saved key ending in {ending}"),
            _ => saved.clone(),
        };
        window.set_saved_key(saved.into());
        window.set_saved_key_label(saved_label.into());
        window.set_key_unreadable(matches!(settings.saved(), SavedKey::Unreadable));
        if window.get_typed() != settings.typed() {
            window.set_typed(settings.typed().into());
        }
        let checking = settings.checking();
        window.set_checking(checking.is_some());
        window.set_saved_status(line(settings.saved_status(), checking == Some(Slot::Saved)));
        window.set_draft_status(line(settings.draft_status(), checking == Some(Slot::Draft)));
        window.set_can_test_draft(!settings.typed().trim().is_empty());
        window.set_can_use_draft(settings.can_use_draft());
        window.set_use_label(settings.use_label().into());
        window.set_models_problem(settings.models_problem().into());
        let main = rows(&settings, Part::Main);
        if !same(&window.get_main_rows(), &main) {
            window.set_main_rows(main);
        }
        let backup = rows(&settings, Part::Backup);
        if !same(&window.get_backup_rows(), &backup) {
            window.set_backup_rows(backup);
        }
    }
}

fn line(status: Option<&Status>, testing: bool) -> StatusLine {
    match status {
        _ if testing => StatusLine {
            testing: true,
            ..Default::default()
        },
        Some(status) => StatusLine {
            testing: false,
            ok: status.ok,
            text: status.text.as_str().into(),
        },
        None => StatusLine::default(),
    }
}

/// False for Shift, the arrows, function keys and the like: Slint sends them as control characters or
/// private-use characters.
fn printable(text: &str) -> bool {
    !text
        .chars()
        .any(|c| c.is_control() || ('\u{F700}'..='\u{F8FF}').contains(&c))
}

fn find(options: &[SharedString], typed: &str, at: usize) -> usize {
    let order = (at..options.len()).chain(0..at.min(options.len()));
    order
        .into_iter()
        .find(|index| options[*index].to_lowercase().starts_with(typed))
        .unwrap_or(at)
}

fn list(items: impl Iterator<Item = SharedString>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from_iter(items))
}

fn rows<K: KeyStore>(settings: &Settings<K>, part: Part) -> ModelRows {
    let choice = settings.choice(part);
    let models = settings.model_options(part);
    let efforts = settings.effort_options(part);
    let index = |found: Option<usize>| found.map_or(-1, |index| index as i32);
    ModelRows {
        has_list: settings.has_list(),
        id: choice.id.as_str().into(),
        model_index: index(models.iter().position(|(id, _)| *id == choice.id)),
        models: list(models.iter().map(|(_, name)| name.as_str().into())),
        effort_index: index(efforts.iter().position(|effort| *effort == choice.effort)),
        efforts: list(efforts.iter().map(|effort| level(effort.as_deref()))),
    }
}

fn level(effort: Option<&str>) -> SharedString {
    match effort {
        None => "Not sent".into(),
        Some("none") => "Off".into(),
        Some(effort) => {
            let mut letters = effort.chars();
            let first = letters.next().map(|first| first.to_uppercase().to_string());
            format!("{}{}", first.unwrap_or_default(), letters.as_str()).into()
        }
    }
}

/// Two lists with the same words are the same: setting them again would close an open list.
fn same(a: &ModelRows, b: &ModelRows) -> bool {
    let equal = |a: &ModelRc<SharedString>, b: &ModelRc<SharedString>| a.iter().eq(b.iter());
    a.has_list == b.has_list
        && a.id == b.id
        && a.model_index == b.model_index
        && a.effort_index == b.effort_index
        && equal(&a.models, &b.models)
        && equal(&a.efforts, &b.efforts)
}
