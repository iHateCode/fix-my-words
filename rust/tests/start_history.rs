//! History and the start and support parts together: the history's log lines, what the diagnostics say of
//! it, and the clipboard flag that both Copy buttons use. One test writes the log, because `write_to` belongs
//! to the process.
#![cfg(not(target_os = "windows"))]

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fix_my_words_poc::controller::{Command, Library, Screen, Setup, run};
use fix_my_words_poc::core::commands::{FixCommand, built_in};
use fix_my_words_poc::core::resources;
use fix_my_words_poc::diagnostics::{Facts, LOG_LINES, text};
use fix_my_words_poc::history::copy_kept;
use fix_my_words_poc::log;
use fix_my_words_poc::start_window::SupportScreen;
use fix_my_words_poc::types::*;
use fix_my_words_poc::ui::{SettingsWindow, Support};
use slint::ComponentHandle;
use tokio::sync::mpsc::unbounded_channel;

#[allow(dead_code)]
mod history_support;
use history_support::{made, start_with};
#[allow(dead_code)]
mod support;
use support::ai::FakeAi;
use support::desktop::FakeDesktop;
use support::key_store::FakeKeyStore;
#[allow(dead_code)]
mod start_support;
use start_support::FakeSystem;

struct Commands(FixCommand);

impl Library for Commands {
    fn commands(&self) -> Vec<FixCommand> {
        vec![self.0.clone()]
    }
}

#[derive(Clone, Default)]
struct Reviews(Arc<AtomicBool>);

impl Screen for Reviews {
    fn show(&self, update: PanelUpdate, _: Rect, _: bool) {
        if matches!(update.state, PanelState::Review { .. }) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    fn hide(&self) {}
    fn open_settings(&self) {}
    fn quit(&self) {}
    fn accept_if_kept(&self, _: u64) {}
    fn focus_panel(&self) {}
}

/// The run of the one line with this event.
fn run_of(lines: &[String], name: &str) -> String {
    let mut found = lines
        .iter()
        .filter(|line| line.split(' ').nth(2) == Some(name));
    let line = found
        .next()
        .unwrap_or_else(|| panic!("no {name}: {lines:?}"));
    line.split(' ').nth(1).unwrap().into()
}

#[tokio::test(flavor = "current_thread")]
async fn a_history_line_carries_its_fixs_run_and_nothing_of_the_history_is_told() {
    // A file from a newer version is never written, so the fix is not saved and the log says so.
    let kept = made(60, "zqname", "zqstored original", "zqstored result");
    let rig = start_with(&format!(r#"{{"version": 99, "entries": [{kept}]}}"#));
    log::write_to(&rig.folder);

    let mut command = built_in().remove(0);
    command.name = "zqname".into();
    let id = command.id;
    let desktop = FakeDesktop::new();
    desktop.state().direct = DirectRead::Text("zqselection".into());
    let ai = FakeAi::default();
    ai.reply(&["zqanswer"], Some(Ok(())));
    let keys = FakeKeyStore::default();
    keys.state().key = ApiKey::new("sk-made-up");
    let reviews = Reviews::default();
    let (commands, receiver) = unbounded_channel();
    let setup = Setup {
        desktop: Box::new(desktop.clone()),
        ai,
        keys,
        screen: reviews.clone(),
        test_server: false,
        in_use: Arc::default(),
        retry_pause: Duration::ZERO,
        models: Arc::new(Mutex::new(resources::models())),
        library: Box::new(Commands(command)),
        keeper: Box::new(rig.history.clone()),
    };
    let driver = async {
        let press = Command::Shortcut {
            had_keyboard: false,
            has_keyboard: false,
            command: Some(id),
        };
        assert!(commands.send(press).is_ok());
        while !reviews.0.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let _ = commands.send(Command::Accept { had_keyboard: true });
        let _ = commands.send(Command::Quit {
            had_keyboard: false,
        });
    };
    let both = async { tokio::join!(run(setup, receiver), driver) };
    tokio::time::timeout(Duration::from_secs(10), both)
        .await
        .expect("the worker did not end");

    assert_eq!(desktop.state().pasted.len(), 1);
    let lines = log::last_lines(LOG_LINES);
    let run = run_of(&lines, "fix.paste");
    assert_ne!(run, "------");
    assert_eq!(run_of(&lines, "history_not_saved"), run);

    let report = text(&Facts {
        version: "0",
        os: "made up",
        processor: "aarch64",
        models: &resources::models(),
        test_server: false,
        key_stored: true,
        lines: &lines,
    });
    assert!(report.contains("history_not_saved"));
    assert!(!report.contains("zq"), "{report}");
}

#[test]
fn neither_copy_button_writes_while_the_clipboard_is_in_use_and_each_gives_it_back() {
    i_slint_backend_testing::init_no_event_loop();
    let system = Rc::new(FakeSystem::default());
    let in_use = system.in_use.clone();
    let window = SettingsWindow::new().unwrap();
    let _support = SupportScreen::new(&window, system.clone(), None, in_use.clone(), || {
        "report".into()
    });
    let diagnostics = || window.global::<Support>().invoke_copy_diagnostics();
    let desktop = FakeDesktop::new();

    in_use.store(true, Ordering::SeqCst);
    diagnostics();
    assert!(!copy_kept(&desktop, &in_use, "a kept fix"));
    assert!(system.copied.borrow().is_empty());
    assert!(desktop.state().set_texts.is_empty());
    assert!(in_use.load(Ordering::SeqCst), "not theirs to give back");

    in_use.store(false, Ordering::SeqCst);
    diagnostics();
    assert!(!in_use.load(Ordering::SeqCst));
    assert!(copy_kept(&desktop, &in_use, "a kept fix"));
    assert!(!in_use.load(Ordering::SeqCst));
    diagnostics();
    assert_eq!(system.copied.borrow().len(), 2);
}
