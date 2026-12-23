//! Piece 6, plan test 19: full fixes with a marker key, sentence, command and error, then a search of the
//! log and the diagnostics. One test only, because `write_to` belongs to the process.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fix_my_words_poc::controller::{Command, KeepNothing, Library, Screen, Setup, run};
use fix_my_words_poc::core::commands::{CommandId, FixCommand, built_in};
use fix_my_words_poc::diagnostics::{Facts, LOG_LINES, text};
use fix_my_words_poc::log::{self, FILE};
use fix_my_words_poc::platform::Desktop;
use fix_my_words_poc::types::*;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

#[allow(dead_code)]
mod support;
use support::ai::FakeAi;
use support::desktop::FakeDesktop;
use support::key_store::FakeKeyStore;
#[allow(dead_code)]
mod start_support;
use start_support::folder;

const KEY: &str = "sk-or-v1-4c1f0d9a7b2e8f6513aa";
const SELECTION: &str = "zqselection my salary is 90000";
const RESULT: &str = "zqresult My salary is 90,000.";
const NAME: &str = "zqname Letter to Dr Jones";
const INSTRUCTION: &str = "zqinstruction write to my doctor";
const ERRORS: [&str; 2] = [
    "zqbadrequest echo of the text",
    "zqblocked echo of the text",
];
const MAIN: &str = "zqmain my private model note";
const BACKUP: &str = "zqbackup/sk-or-v1-77aa";
const APP: &str = "com.example.Editor";

/// The fake desktop, with a front app.
struct Named(FakeDesktop);

impl Desktop for Named {
    fn front_target(&self) -> Option<Target> {
        self.0.front_target()
    }
    fn app_id(&self, _target: Target) -> Option<String> {
        Some(APP.into())
    }
    fn access(&self, target: Target) -> Access {
        self.0.access(target)
    }
    fn anchor(&self, target: Target) -> Rect {
        self.0.anchor(target)
    }
    fn read_direct(&self, target: Target) -> DirectRead {
        self.0.read_direct(target)
    }
    fn bring_to_front(&self, target: Target) {
        self.0.bring_to_front(target)
    }
    fn is_focused(&self, target: Target) -> bool {
        self.0.is_focused(target)
    }
    fn modifiers_down(&self) -> bool {
        self.0.modifiers_down()
    }
    fn send(&self, chord: Chord) -> Sent {
        self.0.send(chord)
    }
    fn clipboard_count(&self) -> u64 {
        self.0.clipboard_count()
    }
    fn save_clipboard(&self) -> Saved {
        self.0.save_clipboard()
    }
    fn clipboard_text(&self) -> Result<Option<String>, Busy> {
        self.0.clipboard_text()
    }
    fn set_clipboard_text(&self, text: &str, private: bool) -> Result<(), SetTextError> {
        self.0.set_clipboard_text(text, private)
    }
    fn restore_clipboard(&self, saved: &Snapshot) -> Result<(), Busy> {
        self.0.restore_clipboard(saved)
    }
    fn clear_clipboard(&self) -> Result<(), Busy> {
        self.0.clear_clipboard()
    }
    fn forget_copy(&self, text: &str) {
        self.0.forget_copy(text)
    }
    fn pause(&self, time: Duration) {
        self.0.pause(time)
    }
}

struct Commands(FixCommand);

impl Library for Commands {
    fn commands(&self) -> Vec<FixCommand> {
        vec![self.0.clone()]
    }
}

/// Sends each state on; "Closed" for a hidden panel is not sent.
struct States(UnboundedSender<Option<PanelState>>);

impl Screen for States {
    fn show(&self, update: PanelUpdate, _anchor: Rect, _take_keyboard: bool) {
        let _ = self.0.send(Some(update.state));
    }
    fn hide(&self) {}
    fn accept_if_kept(&self, _number: u64) {}
    fn focus_panel(&self) {}
    fn open_settings(&self) {}
    fn quit(&self) {
        let _ = self.0.send(None);
    }
}

async fn until(
    states: &mut UnboundedReceiver<Option<PanelState>>,
    wanted: fn(&PanelState) -> bool,
) {
    let found = async {
        loop {
            match states.recv().await.expect("the worker ended") {
                Some(state) if wanted(&state) => break,
                _ => {}
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(10), found)
        .await
        .expect("the state never came");
}

fn review(state: &PanelState) -> bool {
    matches!(state, PanelState::Review { .. })
}

fn shortcut(command: Option<CommandId>) -> Command {
    Command::Shortcut {
        had_keyboard: false,
        has_keyboard: false,
        command,
    }
}

/// The run and the name of each line.
fn steps(lines: &[String]) -> Vec<(String, String)> {
    lines
        .iter()
        .map(|line| {
            let mut words = line.split(' ').skip(1);
            (words.next().unwrap().into(), words.next().unwrap().into())
        })
        .collect()
}

/// Every one of `names` is logged with one run number, and it gives that number.
fn one_run(lines: &[String], names: &[&str]) -> String {
    let steps = steps(lines);
    let run = steps
        .iter()
        .find(|(_, name)| name == names[0])
        .unwrap_or_else(|| panic!("no {}: {lines:?}", names[0]))
        .0
        .clone();
    assert_ne!(run, "------", "{lines:?}");
    for name in names {
        assert!(
            steps.iter().any(|step| step.0 == run && step.1 == *name),
            "no {name} in run {run}: {lines:?}"
        );
    }
    run
}

#[test]
fn full_fixes_leave_no_key_text_command_or_error_message_behind() {
    let folder = folder();
    log::write_to(&folder);

    let mut command = built_in()[0].clone();
    command.name = NAME.into();
    command.instruction = INSTRUCTION.into();
    let id = command.id;

    let desktop = FakeDesktop::new();
    desktop.state().direct = DirectRead::Text(SELECTION.into());
    let ai = FakeAi::default();
    let keys = FakeKeyStore::default();
    keys.state().key = ApiKey::new(KEY);
    let good = Model {
        id: "openai/gpt-5".into(),
        effort: None,
    };
    let models = Arc::new(Mutex::new(Models {
        primary: good.clone(),
        backup: good.clone(),
    }));
    let (states_in, mut states) = unbounded_channel();
    let (send, commands) = unbounded_channel();
    let setup = Setup {
        desktop: Box::new(Named(desktop.clone())),
        ai: ai.clone(),
        keys,
        screen: States(states_in),
        test_server: false,
        in_use: Arc::new(AtomicBool::new(false)),
        retry_pause: Duration::ZERO,
        models: models.clone(),
        library: Box::new(Commands(command)),
        keeper: Box::new(KeepNothing),
    };

    let mut first = Vec::new();
    let mut second = Vec::new();
    let mut third = Vec::new();
    let drive = async {
        // A command's own shortcut, then Replace.
        ai.reply(&[RESULT], Some(Ok(())));
        send.send(shortcut(Some(id))).unwrap();
        until(&mut states, review).await;
        send.send(Command::Accept { had_keyboard: true }).unwrap();
        // Through the list, with a main and a backup model that may not be named, and two errors that
        // quote the text.
        *models.lock().unwrap() = Models {
            primary: Model {
                id: MAIN.into(),
                effort: Some("zqeffort".into()),
            },
            backup: Model {
                id: BACKUP.into(),
                effort: None,
            },
        };
        ai.reply(&[""; 0], Some(Err(AiError::BadRequest(ERRORS[0].into()))));
        ai.reply(&[""; 0], Some(Err(AiError::Blocked(ERRORS[1].into()))));
        send.send(shortcut(None)).unwrap();
        until(&mut states, |s| matches!(s, PanelState::List { .. })).await;
        first = log::last_lines(1000);
        send.send(Command::Pick(id)).unwrap();
        until(&mut states, |s| matches!(s, PanelState::Failed(_))).await;
        second = log::last_lines(1000);
        // Through the list, then Replace.
        *models.lock().unwrap() = Models {
            primary: good.clone(),
            backup: good.clone(),
        };
        ai.reply(&[RESULT], Some(Ok(())));
        send.send(shortcut(None)).unwrap();
        until(&mut states, |s| matches!(s, PanelState::List { .. })).await;
        send.send(Command::Pick(id)).unwrap();
        until(&mut states, review).await;
        send.send(Command::Accept { had_keyboard: true }).unwrap();
        send.send(Command::Quit {
            had_keyboard: false,
        })
        .unwrap();
        while states.recv().await.expect("the worker ended").is_some() {}
        third = log::last_lines(1000);
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async { tokio::join!(run(setup, commands), drive) });
    assert_eq!(desktop.state().pasted.len(), 2);

    const FIXED: [&str; 7] = [
        "fix.shortcut",
        "fix.read",
        "fix.request",
        "fix.first_text",
        "fix.end",
        "fix.review",
        "fix.paste",
    ];
    // The first fix: the lines before the second press.
    let second_press = first
        .iter()
        .rposition(|line| line.contains("fix.shortcut"))
        .expect("no shortcut line");
    let run_1 = one_run(&first[..second_press], &FIXED);
    let run_2 = one_run(
        &second[second_press..],
        &["fix.shortcut", "fix.read", "fix.request", "fix.failure"],
    );
    let run_3 = one_run(&third[second.len()..], &FIXED);
    assert!(run_1 != run_2 && run_2 != run_3 && run_1 != run_3);

    let all = third.join("\n");
    assert!(all.contains(&format!("app={APP}")), "{all}");
    assert!(all.contains("model=openai/gpt-5"), "{all}");
    assert!(all.contains("model=(custom)"), "{all}");

    let models = models.lock().unwrap().clone();
    let typed = Models {
        primary: Model {
            id: MAIN.into(),
            effort: Some(INSTRUCTION.into()),
        },
        backup: Model {
            id: BACKUP.into(),
            effort: Some(KEY.into()),
        },
    };
    let last = log::last_lines(LOG_LINES);
    let reports: String = [&models, &typed]
        .map(|models| {
            text(&Facts {
                version: "1",
                os: "os",
                processor: "aarch64",
                models,
                test_server: false,
                key_stored: true,
                lines: &last,
            })
        })
        .concat();
    let file = std::fs::read_to_string(folder.join(FILE)).unwrap();
    for part in [
        "zq", "sk-", "4c1f0d9a", "salary", "90000", "Jones", "doctor", "echo", "teh cat",
    ] {
        assert!(!file.contains(part), "{part} in the log: {file}");
        assert!(!reports.contains(part), "{part} in the report: {reports}");
    }
}
