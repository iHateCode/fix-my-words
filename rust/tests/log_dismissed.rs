//! Only a result that was waiting for the person is logged as a dismissed review. One test only, because
//! `write_to` belongs to the process.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use fix_my_words_poc::controller::{Command, KeepNothing, Library, Screen, Setup, run};
use fix_my_words_poc::core::commands::{FixCommand, built_in};
use fix_my_words_poc::core::resources;
use fix_my_words_poc::log;
use fix_my_words_poc::types::*;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

#[allow(dead_code)]
mod support;
use support::ai::FakeAi;
use support::desktop::FakeDesktop;
use support::key_store::FakeKeyStore;
#[allow(dead_code)]
mod start_support;
use start_support::folder;

/// Whether this is the state that a case waits for.
type Wanted = fn(&PanelState) -> bool;

struct Commands(FixCommand);

impl Library for Commands {
    fn commands(&self) -> Vec<FixCommand> {
        vec![self.0.clone()]
    }
}

struct States(UnboundedSender<PanelState>);

impl Screen for States {
    fn show(&self, update: PanelUpdate, _: Rect, _: bool) {
        let _ = self.0.send(update.state);
    }
    fn hide(&self) {}
    fn open_settings(&self) {}
    fn quit(&self) {}
    fn accept_if_kept(&self, _: u64) {}
    fn focus_panel(&self) {}
}

#[tokio::test(flavor = "current_thread")]
async fn a_closed_list_error_or_cancelled_fix_is_not_a_dismissed_review() {
    log::write_to(&folder());
    let command = built_in().remove(0);
    let id = command.id;
    let desktop = FakeDesktop::new();
    let ai = FakeAi::default();
    let keys = FakeKeyStore::default();
    keys.state().key = ApiKey::new("sk-made-up");
    let (states, mut shown) = unbounded_channel();
    let (commands, receiver) = unbounded_channel();
    let setup = Setup {
        desktop: Box::new(desktop.clone()),
        ai: ai.clone(),
        keys,
        screen: States(states),
        test_server: false,
        in_use: Arc::default(),
        retry_pause: Duration::ZERO,
        models: Arc::new(Mutex::new(resources::models())),
        library: Box::new(Commands(command)),
        keeper: Box::new(KeepNothing),
    };
    let dismissed = || {
        log::last_lines(1000)
            .iter()
            .filter(|line| line.ends_with(" fix.review dismissed=1"))
            .count()
    };
    let driver = async {
        let cases: [(&str, Wanted, usize); 4] = [
            ("list", |s| matches!(s, PanelState::List { .. }), 0),
            ("error", |s| matches!(s, PanelState::Failed(_)), 0),
            ("working", |s| matches!(s, PanelState::Working { .. }), 0),
            ("review", |s| matches!(s, PanelState::Review { .. }), 1),
        ];
        for (case, wanted, lines) in cases {
            let text = match case {
                "error" => "",
                _ => "teh cat",
            };
            desktop.state().direct = DirectRead::Text(text.into());
            match case {
                "error" => desktop.state().direct = DirectRead::Password,
                "working" => ai.reply(&["the"], None),
                "review" => ai.reply(&["the cat"], Some(Ok(()))),
                _ => {}
            }
            let command = matches!(case, "working" | "review").then_some(id);
            let press = Command::Shortcut {
                had_keyboard: false,
                has_keyboard: false,
                command,
            };
            assert!(commands.send(press).is_ok());
            while !wanted(&shown.recv().await.unwrap()) {}
            let _ = commands.send(Command::Dismiss { had_keyboard: true });
            // A press after it shows that it has been done: the worker takes commands in order.
            desktop.state().direct = DirectRead::Password;
            let after = Command::Shortcut {
                had_keyboard: false,
                has_keyboard: false,
                command: None,
            };
            assert!(commands.send(after).is_ok());
            while !matches!(shown.recv().await.unwrap(), PanelState::Failed(_)) {}
            assert_eq!(dismissed(), lines, "{case}");
        }
        let _ = commands.send(Command::Quit {
            had_keyboard: false,
        });
    };
    let both = async { tokio::join!(run(setup, receiver), driver) };
    tokio::time::timeout(Duration::from_secs(10), both)
        .await
        .expect("the worker did not end");
}
