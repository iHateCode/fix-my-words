//! Test 16: the worker with the real history behind it. Only a fix that the person used is saved.
#![cfg(not(target_os = "windows"))]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fix_my_words_poc::controller::{Command, Library, Screen, Setup, run};
use fix_my_words_poc::core::commands::{FixCommand, built_in};
use fix_my_words_poc::core::resources;
use fix_my_words_poc::types::*;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

#[allow(dead_code)]
mod history_support;
use history_support::*;
#[allow(dead_code)]
mod support;
use support::ai::FakeAi;
use support::desktop::FakeDesktop;
use support::key_store::FakeKeyStore;

struct Commands(Vec<FixCommand>);

impl Library for Commands {
    fn commands(&self) -> Vec<FixCommand> {
        self.0.clone()
    }
}

/// Notes only that a review is up.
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

struct Worker {
    commands: UnboundedSender<Command>,
    in_use: Arc<AtomicBool>,
}

impl Worker {
    /// As the window thread does it: the flag first for what uses the clipboard, then the command.
    async fn send(&self, command: Command) {
        if !matches!(command, Command::Dismiss { .. }) {
            self.in_use.store(true, Ordering::SeqCst);
        }
        assert!(self.commands.send(command).is_ok());
        self.until(|| !self.in_use.load(Ordering::SeqCst)).await;
    }

    async fn until(&self, done: impl Fn() -> bool) {
        for _ in 0..3000 {
            if done() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        panic!("timed out");
    }
}

/// One fix of "  teh cat \n" as far as the review, then what the person does.
async fn fix(rig: &Rig, desktop: &FakeDesktop, then: impl FnOnce(&FakeDesktop) -> Command) {
    let (commands, receiver) = unbounded_channel();
    let in_use = Arc::new(AtomicBool::new(false));
    let ai = FakeAi::default();
    ai.reply(&["the cat"], Some(Ok(())));
    let keys = FakeKeyStore::default();
    keys.state().key = ApiKey::new("sk-made-up");
    let reviews = Reviews::default();
    let command = built_in().remove(0);
    assert!(!command.apply_instantly);
    let id = command.id;
    desktop.state().direct = DirectRead::Text("  teh cat \n".into());
    let setup = Setup {
        desktop: Box::new(desktop.clone()),
        ai,
        keys,
        screen: reviews.clone(),
        test_server: false,
        in_use: in_use.clone(),
        retry_pause: Duration::ZERO,
        models: Arc::new(Mutex::new(resources::models())),
        library: Box::new(Commands(vec![command])),
        keeper: Box::new(rig.history.clone()),
    };
    let worker = Worker { commands, in_use };
    let driver = async {
        worker
            .send(Command::Shortcut {
                had_keyboard: false,
                has_keyboard: false,
                command: Some(id),
            })
            .await;
        worker.until(|| reviews.0.load(Ordering::SeqCst)).await;
        assert!(
            history_names(&rig.folder).is_empty(),
            "saved before the person chose"
        );
        let next = then(desktop);
        worker.send(next).await;
        // Commands are taken in order, so after this one the last has been done.
        worker
            .send(Command::AcceptInstant {
                number: u64::MAX,
                had_keyboard: true,
            })
            .await;
        let _ = worker.commands.send(Command::Quit {
            had_keyboard: false,
        });
    };
    let both = async { tokio::join!(run(setup, receiver), driver) };
    tokio::time::timeout(Duration::from_secs(10), both)
        .await
        .expect("the worker did not end");
}

fn accept(_: &FakeDesktop) -> Command {
    Command::Accept { had_keyboard: true }
}

#[tokio::test(flavor = "current_thread")]
async fn a_fix_that_was_pasted_is_saved_with_its_edge_spaces() {
    let rig = start_empty();
    let desktop = FakeDesktop::new();
    fix(&rig, &desktop, accept).await;
    assert_eq!(desktop.state().pasted.len(), 1);
    let kept = rig.history.entries();
    assert_eq!(
        texts(&kept.0),
        [(
            "Proofread".to_string(),
            "  teh cat \n".to_string(),
            "  the cat \n".to_string()
        )]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn with_history_off_a_paste_saves_nothing() {
    let rig = start_empty();
    rig.switch(false);
    let desktop = FakeDesktop::new();
    fix(&rig, &desktop, accept).await;
    assert_eq!(desktop.state().pasted.len(), 1);
    assert!(history_names(&rig.folder).is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn a_refused_paste_a_dismissal_and_a_doubtful_paste_save_nothing() {
    for what in ["refused", "dismissed", "doubtful"] {
        let rig = start_empty();
        let desktop = FakeDesktop::new();
        fix(&rig, &desktop, |desktop| {
            let mut state = desktop.state();
            match what {
                "refused" => state.focus_lost_at_check = Some(state.focus_checks + 1),
                "doubtful" => state.paste_keys = Sent::Partly,
                _ => return Command::Dismiss { had_keyboard: true },
            }
            Command::Accept { had_keyboard: true }
        })
        .await;
        assert_eq!(
            desktop.state().pasted.len(),
            usize::from(what == "doubtful"),
            "{what}"
        );
        assert!(history_names(&rig.folder).is_empty(), "{what}");
    }
}
