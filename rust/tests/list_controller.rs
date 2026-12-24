//! Part 1C, the worker: the list, the pick, instant paste, Retry, the refused panel and the history hook,
//! over the fake desktop, AI and key store. The window thread is played by the test: it answers
//! `accept_if_kept` with `AcceptInstant`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fix_my_words_poc::controller::{Command, KeepNothing, Keeper, Library, Screen, Setup, run};
use fix_my_words_poc::core::commands::{CommandId, CommandList, FixCommand};
use fix_my_words_poc::core::document::{Document, Parsed};
use fix_my_words_poc::core::resources;
use fix_my_words_poc::platform::Desktop;
use fix_my_words_poc::store::{Kept, Store};
use fix_my_words_poc::types::*;
use serde_json::Value;
use tokio::sync::Semaphore;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

#[allow(dead_code)] // each test file uses a different part of the fakes
mod support;
use support::ai::FakeAi;
use support::desktop::{Contents, FakeDesktop, SetText, TARGET};
use support::key_store::FakeKeyStore;

const KEY: &str = "sk-test-saved";
const APP: &str = "Fix My Words";
/// A number that no instant result has.
const NO_RESULT: u64 = u64::MAX;

// ---- The commands ----

/// The five from `shared/commands.json`.
fn built_ins() -> Vec<FixCommand> {
    let file: Value = serde_json::from_str(include_str!("../../shared/commands.json")).unwrap();
    let commands: Vec<FixCommand> = file["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| FixCommand {
            id: CommandId(uuid::Uuid::parse_str(c["id"].as_str().unwrap()).unwrap()),
            name: c["name"].as_str().unwrap().into(),
            instruction: c["instruction"].as_str().unwrap().into(),
            apply_instantly: c["applyInstantly"].as_bool().unwrap(),
            built_in_id: c["builtInID"].as_str().map(Into::into),
        })
        .collect();
    assert_eq!(commands.len(), 5);
    commands
}

/// The place of "Shorter", which these tests make apply instantly.
const SHORTER: usize = 4;

fn with_instant_shorter() -> Vec<FixCommand> {
    let mut commands = built_ins();
    assert_eq!(commands[SHORTER].name, "Shorter");
    commands[SHORTER].apply_instantly = true;
    commands
}

fn reviewed() -> CommandId {
    built_ins()[0].id
}

fn instant() -> CommandId {
    built_ins()[SHORTER].id
}

#[derive(Clone)]
struct FakeLibrary(Arc<Mutex<Vec<FixCommand>>>);

impl Library for FakeLibrary {
    fn commands(&self) -> Vec<FixCommand> {
        self.0.lock().unwrap().clone()
    }
}

/// (command name, original, result), in order.
type History = Arc<Mutex<Vec<(String, String, String)>>>;

struct FakeKeeper(History);

impl Keeper for FakeKeeper {
    fn add(&self, command_name: &str, original: &str, result: &str) {
        let entry = (command_name.into(), original.into(), result.into());
        self.0.lock().unwrap().push(entry);
    }
}

// ---- The recording screen ----

enum Event {
    Show {
        update: PanelUpdate,
        anchor: Rect,
        take_keyboard: bool,
    },
    Hide,
    OpenSettings,
    Quit,
    AcceptIfKept(u64),
    FocusPanel,
}

#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<Event>>>);

impl Recorder {
    fn record(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

impl Screen for Recorder {
    fn show(&self, update: PanelUpdate, anchor: Rect, take_keyboard: bool) {
        self.record(Event::Show {
            update,
            anchor,
            take_keyboard,
        });
    }
    fn hide(&self) {
        self.record(Event::Hide);
    }
    fn open_settings(&self) {
        self.record(Event::OpenSettings);
    }
    fn quit(&self) {
        self.record(Event::Quit);
    }
    fn accept_if_kept(&self, number: u64) {
        self.record(Event::AcceptIfKept(number));
    }
    fn focus_panel(&self) {
        self.record(Event::FocusPanel);
    }
}

/// True for an event after which no panel is on the screen.
fn closes(event: &Event) -> bool {
    match event {
        Event::Hide => true,
        Event::Show { update, .. } => update.state == PanelState::Closed && !update.clipboard_lost,
        _ => false,
    }
}

// ---- A desktop that lets a test act in the middle of a paste, and an AI behind a gate ----

type Hook = Box<dyn Fn(Chord, &AtomicBool, &UnboundedSender<Command>) + Send>;

struct Watched {
    fake: FakeDesktop,
    on_send: Box<dyn Fn(Chord) + Send>,
}

impl Desktop for Watched {
    fn front_target(&self) -> Option<Target> {
        self.fake.front_target()
    }
    fn access(&self, target: Target) -> Access {
        self.fake.access(target)
    }
    fn anchor(&self, target: Target) -> Rect {
        self.fake.anchor(target)
    }
    fn read_direct(&self, target: Target) -> DirectRead {
        self.fake.read_direct(target)
    }
    fn bring_to_front(&self, target: Target) {
        self.fake.bring_to_front(target)
    }
    fn is_focused(&self, target: Target) -> bool {
        self.fake.is_focused(target)
    }
    fn modifiers_down(&self) -> bool {
        self.fake.modifiers_down()
    }
    fn send(&self, chord: Chord) -> Sent {
        (self.on_send)(chord);
        self.fake.send(chord)
    }
    fn clipboard_count(&self) -> u64 {
        self.fake.clipboard_count()
    }
    fn save_clipboard(&self) -> Saved {
        self.fake.save_clipboard()
    }
    fn clipboard_text(&self) -> Result<Option<String>, Busy> {
        self.fake.clipboard_text()
    }
    fn set_clipboard_text(&self, text: &str, private: bool) -> Result<(), SetTextError> {
        self.fake.set_clipboard_text(text, private)
    }
    fn restore_clipboard(&self, saved: &Snapshot) -> Result<(), Busy> {
        self.fake.restore_clipboard(saved)
    }
    fn clear_clipboard(&self) -> Result<(), Busy> {
        self.fake.clear_clipboard()
    }
    fn forget_copy(&self, text: &str) {
        self.fake.forget_copy(text)
    }
    fn pause(&self, time: Duration) {
        self.fake.pause(time)
    }
}

struct Gated {
    fake: FakeAi,
    gate: Arc<Semaphore>,
}

impl Ai for Gated {
    async fn fix(&self, ask: Ask<'_>, on_piece: &mut dyn FnMut(&str)) -> Result<(), AiError> {
        drop(self.gate.acquire().await);
        self.fake.fix(ask, on_piece).await
    }
}

// ---- The rig ----

struct Rig {
    desktop: FakeDesktop,
    ai: FakeAi,
    keys: FakeKeyStore,
    library: FakeLibrary,
    history: History,
    screen: Recorder,
    in_use: Arc<AtomicBool>,
    commands: UnboundedSender<Command>,
    gate: Arc<Semaphore>,
}

impl Rig {
    fn send(&self, command: Command) {
        assert!(self.commands.send(command).is_ok(), "the worker has ended");
    }

    /// As the window thread does it: the flag first, then the command.
    fn press_as(&self, had_keyboard: bool, has_keyboard: bool, command: Option<CommandId>) {
        self.in_use.store(true, Ordering::SeqCst);
        self.send(Command::Shortcut {
            had_keyboard,
            has_keyboard,
            command,
        });
    }

    /// The main shortcut, or a command's own, while the person is in another window.
    fn press(&self, command: Option<CommandId>) {
        self.press_as(false, false, command);
    }

    /// The Replace button.
    fn accept(&self) {
        self.in_use.store(true, Ordering::SeqCst);
        self.send(Command::Accept { had_keyboard: true });
    }

    /// The window thread's answer to `accept_if_kept`.
    fn answer(&self, number: u64, had_keyboard: bool) {
        self.in_use.store(true, Ordering::SeqCst);
        self.send(Command::AcceptInstant {
            number,
            had_keyboard,
        });
    }

    fn events(&self) -> usize {
        self.screen.0.lock().unwrap().len()
    }

    fn count(&self, from: usize, wanted: impl Fn(&Event) -> bool) -> usize {
        let events = self.screen.0.lock().unwrap();
        events[from..].iter().filter(|e| wanted(e)).count()
    }

    async fn until<T>(&self, what: &str, find: impl Fn(&[Event]) -> Option<T>) -> T {
        for _ in 0..2000 {
            if let Some(found) = find(&self.screen.0.lock().unwrap()) {
                return found;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        panic!("timed out waiting for {what}");
    }

    /// The first panel update from event `from` on that is wanted.
    async fn shows(
        &self,
        from: usize,
        what: &str,
        wanted: impl Fn(&PanelState) -> bool,
    ) -> (PanelUpdate, Rect, bool) {
        self.until(what, |events| {
            events[from..].iter().find_map(|event| match event {
                Event::Show {
                    update,
                    anchor,
                    take_keyboard,
                } if wanted(&update.state) => Some((update.clone(), *anchor, *take_keyboard)),
                _ => None,
            })
        })
        .await
    }

    async fn review(&self, from: usize) -> PanelUpdate {
        let wanted = |state: &PanelState| matches!(state, PanelState::Review { .. });
        self.shows(from, "a review", wanted).await.0
    }

    async fn list(&self, from: usize) -> (PanelUpdate, Rect, bool) {
        let wanted = |state: &PanelState| matches!(state, PanelState::List { .. });
        let shown = self.shows(from, "the list", wanted).await;
        self.flag_is_cleared().await;
        shown
    }

    async fn not_pasted(&self, from: usize, why: NotPasted) -> (PanelUpdate, bool) {
        let shown = self
            .shows(
                from,
                "not pasted",
                |state| matches!(state, PanelState::NotPasted { why: got, .. } if *got == why),
            )
            .await;
        (shown.0, shown.2)
    }

    /// The number of the instant result that is ready, from event `from` on.
    async fn ready(&self, from: usize) -> u64 {
        let number = self
            .until("an instant result", |events| {
                events[from..].iter().find_map(|event| match event {
                    Event::AcceptIfKept(number) => Some(*number),
                    _ => None,
                })
            })
            .await;
        self.flag_is_cleared().await;
        number
    }

    async fn closed(&self, from: usize) {
        self.until("the panel to close", |events| {
            events[from..].iter().any(closes).then_some(())
        })
        .await;
    }

    async fn settings_opened(&self, from: usize) {
        self.until("Settings", |events| {
            events[from..]
                .iter()
                .any(|e| matches!(e, Event::OpenSettings))
                .then_some(())
        })
        .await;
    }

    async fn flag_is_cleared(&self) {
        for _ in 0..2000 {
            if !self.in_use.load(Ordering::SeqCst) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        panic!("the clipboard-in-use flag stayed set: the shortcut is dead");
    }

    /// Commands are handled in order, and an answer for no result does nothing but clear the flag, so
    /// after this every earlier command has been taken.
    async fn all_handled(&self) {
        self.flag_is_cleared().await;
        self.answer(NO_RESULT, true);
        self.flag_is_cleared().await;
    }

    fn requests(&self) -> usize {
        self.ai.state().requests.len()
    }

    fn instruction(&self, request: usize) -> String {
        self.ai.state().requests[request].instruction.clone()
    }

    fn reads(&self) -> usize {
        self.desktop.state().direct_reads
    }

    fn sent(&self) -> Vec<Chord> {
        self.desktop.state().sent.clone()
    }

    fn pasted(&self) -> Vec<Option<String>> {
        self.desktop.state().pasted.clone()
    }

    fn brought(&self) -> Vec<Target> {
        self.desktop.state().brought_to_front.clone()
    }

    fn clipboard(&self) -> Option<String> {
        self.desktop.state().text()
    }

    fn history(&self) -> Vec<(String, String, String)> {
        self.history.lock().unwrap().clone()
    }

    fn ok(&self, answer: &str) {
        self.ai.reply(&[answer], Some(Ok(())));
    }

    /// The main model, its one retry and the backup.
    fn fail_all(&self) {
        for _ in 0..3 {
            self.ai.reply(&[""; 0], Some(Err(AiError::RateLimited)));
        }
    }

    /// An answer that sends one piece and never ends.
    fn hang(&self) {
        self.ai.reply(&["the "], None);
    }

    /// Waits until the focus check after this moment answers "no", or stops doing so.
    fn lose_focus(&self) {
        let mut desktop = self.desktop.state();
        desktop.focus_lost_at_check = Some(desktop.focus_checks + 1);
    }

    fn keep_focus(&self) {
        self.desktop.state().focus_lost_at_check = None;
    }

    /// A review that the person replaced after their text box had changed: "Nothing was pasted".
    async fn refused_panel(&self) {
        let from = self.events();
        self.ok("the cat");
        self.press(Some(reviewed()));
        self.review(from).await;
        self.flag_is_cleared().await;
        self.lose_focus();
        self.accept();
        self.not_pasted(from, NotPasted::TargetChanged).await;
        self.flag_is_cleared().await;
        self.keep_focus();
    }

    /// An instant fix whose answer is in, and whose number the window thread has.
    async fn instant_result(&self) -> u64 {
        let from = self.events();
        self.ok("the cat");
        self.press(Some(instant()));
        self.ready(from).await
    }
}

struct Start {
    desktop: FakeDesktop,
    keys: FakeKeyStore,
    commands: Vec<FixCommand>,
    models: Arc<Mutex<Models>>,
    on_send: Hook,
}

fn start() -> Start {
    let keys = FakeKeyStore::default();
    keys.state().key = ApiKey::new(KEY);
    Start {
        desktop: FakeDesktop::new(),
        keys,
        commands: with_instant_shorter(),
        models: Arc::new(Mutex::new(resources::models())),
        on_send: Box::new(|_, _, _| {}),
    }
}

/// Runs the controller beside `script`, then quits and checks that Quit was the last call.
async fn with(start: Start, script: impl AsyncFnOnce(&Rig)) {
    let (commands, receiver) = unbounded_channel();
    let in_use = Arc::new(AtomicBool::new(false));
    let ai = FakeAi::default();
    let gate = Arc::new(Semaphore::new(Semaphore::MAX_PERMITS));
    let screen = Recorder::default();
    let library = FakeLibrary(Arc::new(Mutex::new(start.commands)));
    let history = History::default();
    let on_send = {
        let (in_use, commands, hook) = (in_use.clone(), commands.clone(), start.on_send);
        Box::new(move |chord| hook(chord, &in_use, &commands))
    };
    let setup = Setup {
        desktop: Box::new(Watched {
            fake: start.desktop.clone(),
            on_send,
        }),
        ai: Gated {
            fake: ai.clone(),
            gate: gate.clone(),
        },
        keys: start.keys.clone(),
        screen: screen.clone(),
        test_server: false,
        in_use: in_use.clone(),
        retry_pause: Duration::ZERO,
        models: start.models.clone(),
        library: Box::new(library.clone()),
        keeper: Box::new(FakeKeeper(history.clone())),
    };
    let rig = Rig {
        desktop: start.desktop,
        ai,
        keys: start.keys,
        library,
        history,
        screen,
        in_use,
        commands,
        gate,
    };
    let driver = async {
        script(&rig).await;
        let _ = rig.commands.send(Command::Quit {
            had_keyboard: false,
        });
    };
    let both = async { tokio::join!(run(setup, receiver), driver) };
    tokio::time::timeout(Duration::from_secs(10), both)
        .await
        .expect("the worker did not end after Quit");
    let events = rig.screen.0.lock().unwrap();
    assert!(matches!(events.last(), Some(Event::Quit)));
}

fn entry(name: &str, original: &str, result: &str) -> (String, String, String) {
    (name.into(), original.into(), result.into())
}

fn working(state: &PanelState) -> bool {
    matches!(state, PanelState::Working { .. })
}

// ---- The list and the pick ----

/// Test 1.
#[tokio::test(flavor = "current_thread")]
async fn each_built_in_picked_from_the_list_sends_its_instruction_under_its_name() {
    for command in built_ins() {
        let mut start = start();
        start.commands = built_ins();
        let anchor = start.desktop.state().anchor;
        with(start, async |rig| {
            rig.press(None);
            let (list, at, take_keyboard) = rig.list(0).await;
            assert!(list.title == APP && at == anchor && take_keyboard);
            assert!(
                list.state
                    == PanelState::List {
                        commands: built_ins()
                    }
            );
            assert!(rig.reads() == 1 && rig.requests() == 0);

            let from = rig.events();
            rig.ok("the cat");
            rig.send(Command::Pick(command.id));
            let review = rig.review(from).await;
            assert!(review.title == command.name, "{}", command.name);
            assert!(
                rig.instruction(0) == command.instruction,
                "{}",
                command.name
            );
            assert!(rig.ai.state().requests[0].text == "teh cat");
            // The same panel, and the text is not read a second time.
            assert!(rig.count(from, closes) == 0);
            assert!(rig.reads() == 1);
            let events = rig.screen.0.lock().unwrap();
            for event in &events[from..] {
                if let Event::Show {
                    update,
                    take_keyboard,
                    ..
                } = event
                {
                    assert!(update.title == command.name && *take_keyboard);
                }
            }
        })
        .await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_commands_own_shortcut_starts_it_without_the_list() {
    with(start(), async |rig| {
        let command = built_ins()[2].clone();
        rig.ok("the cat");
        rig.press(Some(command.id));
        let (first, _, take_keyboard) = rig.shows(0, "a panel", |_| true).await;
        assert!(working(&first.state) && take_keyboard && first.title == command.name);
        rig.review(0).await;
        assert!(rig.instruction(0) == command.instruction);
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_shortcut_for_a_command_that_is_gone_shows_the_list() {
    with(start(), async |rig| {
        rig.library.0.lock().unwrap().remove(1);
        rig.press(Some(built_ins()[1].id));
        let (list, ..) = rig.list(0).await;
        assert!(matches!(list.state, PanelState::List { commands } if commands.len() == 4));
        assert!(rig.requests() == 0);
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn the_commands_are_read_fresh_at_each_press() {
    with(start(), async |rig| {
        rig.press(None);
        rig.list(0).await;
        rig.library.0.lock().unwrap()[0].name = "Renamed".into();
        let from = rig.events();
        rig.press(None);
        let (list, ..) = rig.list(from).await;
        assert!(
            matches!(list.state, PanelState::List { commands } if commands[0].name == "Renamed")
        );
        // The second press closed the list and read again.
        assert!(rig.count(from, closes) > 0);
        assert!(rig.reads() == 2);
    })
    .await;
}

#[test]
fn the_apps_library_is_the_live_command_file() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let folder = std::env::temp_dir().join(format!("fmw-list-{}-{nanos}", std::process::id()));
    let kept: Arc<Kept<CommandList>> =
        Arc::new(Kept::open(Arc::new(Store::open(Some(folder)).unwrap())));
    let library: Box<dyn Library> = Box::new(kept.clone());
    assert!(library.commands() == built_ins());
    kept.change(|list| list.0.truncate(1));
    assert!(library.commands() == built_ins()[..1]);
    // Until piece 4.
    KeepNothing.add("Proofread", "teh cat", "the cat");
}

#[tokio::test(flavor = "current_thread")]
async fn a_read_that_gives_no_text_shows_why_and_no_list() {
    for command in [None, Some(reviewed())] {
        let start = start();
        start.desktop.state().direct = DirectRead::Password;
        with(start, async |rig| {
            rig.press(command);
            let wanted = |state: &PanelState| {
                matches!(state, PanelState::Failed(f) if f.message == "Select some text first.")
            };
            let (message, ..) = rig.shows(0, "the message", wanted).await;
            assert!(message.title == APP);
            rig.all_handled().await;
            let listed = |e: &Event| {
                matches!(e, Event::Show { update, .. }
                    if matches!(update.state, PanelState::List { .. }))
            };
            assert!(rig.count(0, listed) == 0);
            assert!(rig.requests() == 0);
        })
        .await;
    }
}

/// Decision #13.
#[tokio::test(flavor = "current_thread")]
async fn with_no_key_either_shortcut_opens_settings_and_reads_nothing() {
    for command in [None, Some(reviewed()), Some(instant())] {
        let start = start();
        start.keys.state().key = None;
        with(start, async |rig| {
            rig.press(command);
            rig.settings_opened(0).await;
            rig.all_handled().await;
            assert!(rig.reads() == 0 && rig.sent().is_empty() && rig.requests() == 0);
            assert!(rig.count(0, |e| matches!(e, Event::Show { .. })) == 0);
        })
        .await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_pick_reads_the_key_again() {
    with(start(), async |rig| {
        rig.press(None);
        rig.list(0).await;
        rig.keys.state().key = ApiKey::new("sk-test-newer");
        rig.ok("the cat");
        rig.send(Command::Pick(reviewed()));
        rig.review(0).await;
        assert!(rig.ai.state().requests[0].key.expose() == "sk-test-newer");
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_pick_with_no_key_opens_settings() {
    with(start(), async |rig| {
        rig.press(None);
        rig.list(0).await;
        rig.keys.state().key = None;
        let from = rig.events();
        rig.send(Command::Pick(reviewed()));
        rig.settings_opened(from).await;
        rig.all_handled().await;
        assert!(rig.count(from, closes) > 0);
        assert!(rig.requests() == 0);
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_pick_of_an_unknown_command_does_nothing_and_the_list_still_works() {
    with(start(), async |rig| {
        rig.press(None);
        rig.list(0).await;
        let from = rig.events();
        rig.send(Command::Pick(CommandId(uuid::Uuid::from_u128(7))));
        rig.all_handled().await;
        assert!(rig.events() == from);
        assert!(rig.requests() == 0);
        rig.ok("the cat");
        rig.send(Command::Pick(reviewed()));
        rig.review(from).await;
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn dismissing_the_list_gives_the_focus_back_only_if_the_panel_kept_it() {
    for had_keyboard in [true, false] {
        with(start(), async |rig| {
            rig.press(None);
            rig.list(0).await;
            let from = rig.events();
            rig.send(Command::Dismiss { had_keyboard });
            rig.closed(from).await;
            rig.all_handled().await;
            let expected: &[Target] = if had_keyboard { &[TARGET] } else { &[] };
            assert!(rig.brought() == expected);
            // A click that was on its way picks nothing.
            rig.send(Command::Pick(reviewed()));
            rig.all_handled().await;
            assert!(rig.requests() == 0);
        })
        .await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn nothing_is_pasted_copied_or_closed_from_the_list() {
    with(start(), async |rig| {
        rig.press(None);
        rig.list(0).await;
        let from = rig.events();
        rig.accept();
        rig.answer(0, true);
        rig.answer(1, true);
        rig.send(Command::Copy { had_keyboard: true });
        rig.send(Command::Retry);
        rig.send(Command::MessageClosed { had_keyboard: true });
        rig.all_handled().await;
        assert!(rig.events() == from);
        assert!(rig.sent().is_empty() && rig.requests() == 0);
        assert!(rig.clipboard() == Some("old".into()));
        assert!(rig.history().is_empty());
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_second_pick_does_not_start_over() {
    with(start(), async |rig| {
        rig.press(None);
        rig.list(0).await;
        rig.hang();
        rig.send(Command::Pick(reviewed()));
        rig.shows(0, "working", working).await;
        rig.send(Command::Pick(instant()));
        rig.all_handled().await;
        assert!(rig.requests() == 1);

        let from = rig.events();
        rig.ok("the cat");
        rig.press(Some(reviewed()));
        rig.review(from).await;
        rig.flag_is_cleared().await;
        let from = rig.events();
        rig.send(Command::Pick(instant()));
        rig.all_handled().await;
        assert!(rig.events() == from && rig.requests() == 2);
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_picked_fix_is_pasted_into_the_window_that_was_read() {
    with(start(), async |rig| {
        rig.press(None);
        rig.list(0).await;
        rig.desktop.state().front = Some(Target(2));
        rig.ok("the cat");
        rig.send(Command::Pick(reviewed()));
        rig.review(0).await;
        let from = rig.events();
        rig.accept();
        rig.closed(from).await;
        rig.flag_is_cleared().await;
        assert!(rig.brought() == [TARGET]);
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_clipboard_lost_while_reading_is_said_on_the_list() {
    let start = start();
    {
        let mut desktop = start.desktop.state();
        desktop.direct = DirectRead::Unavailable;
        desktop.after_copy = vec![(Duration::from_millis(40), Contents::text("teh cat"))];
        desktop.cannot_put_back = true;
    }
    with(start, async |rig| {
        rig.press(None);
        assert!(rig.list(0).await.0.clipboard_lost);
    })
    .await;
}

// ---- Instant paste ----

#[tokio::test(flavor = "current_thread")]
async fn an_instant_result_asks_about_the_keyboard_and_shows_no_review() {
    with(start(), async |rig| {
        rig.ai.reply(&["the ", "cat"], Some(Ok(())));
        rig.press(Some(instant()));
        rig.ready(0).await;
        rig.all_handled().await;
        // The text arrives on the panel while the person waits.
        let partial = |e: &Event| {
            matches!(e, Event::Show { update, .. }
                if matches!(&update.state, PanelState::Working { partial } if partial == "the "))
        };
        assert!(rig.count(0, partial) == 1);
        let other = |e: &Event| matches!(e, Event::Show { update, .. } if !working(&update.state));
        assert!(rig.count(0, other) == 0);
        assert!(rig.count(0, |e| matches!(e, Event::AcceptIfKept(_))) == 1);
        // Nothing moves before the answer.
        assert!(rig.sent().is_empty() && rig.brought().is_empty());
        assert!(rig.clipboard() == Some("old".into()));
        assert!(rig.history().is_empty());
    })
    .await;
}

/// Test 30: the keyboard kept.
#[tokio::test(flavor = "current_thread")]
async fn an_instant_result_is_pasted_when_the_panel_kept_the_keyboard() {
    with(start(), async |rig| {
        let number = rig.instant_result().await;
        let from = rig.events();
        rig.answer(number, true);
        rig.closed(from).await;
        rig.flag_is_cleared().await;
        assert!(rig.pasted() == [Some("the cat".to_string())]);
        assert!(rig.brought() == [TARGET]);
        assert!(rig.clipboard() == Some("old".into()));
        assert!(rig.desktop.state().set_texts == [("the cat".to_string(), true)]);
        assert!(rig.history() == [entry("Shorter", "teh cat", "the cat")]);

        // The same answer again pastes nothing again.
        rig.answer(number, true);
        rig.all_handled().await;
        assert!(rig.sent() == [Chord::Paste]);
    })
    .await;
}

/// Test 30: the keyboard lost.
#[tokio::test(flavor = "current_thread")]
async fn an_instant_result_is_not_pasted_when_the_person_left_the_panel() {
    with(start(), async |rig| {
        let number = rig.instant_result().await;
        let from = rig.events();
        rig.answer(number, false);
        let (update, take_keyboard) = rig.not_pasted(from, NotPasted::LostKeyboard).await;
        rig.flag_is_cleared().await;
        assert!(
            matches!(&update.state, PanelState::NotPasted { result, .. } if result == "the cat")
        );
        assert!(update.title == "Shorter");
        assert!(!take_keyboard);
        // The open panel stays open, so it keeps the keyboard if it has it.
        assert!(rig.count(from, closes) == 0);
        // No keys, no clipboard, and no window pulled forward.
        assert!(rig.sent().is_empty() && rig.brought().is_empty());
        assert!(rig.desktop.state().set_texts.is_empty());
        assert!(rig.clipboard() == Some("old".into()));
        assert!(rig.history().is_empty());

        // A later "yes" about the same result pastes nothing, and neither does Replace.
        rig.answer(number, true);
        rig.all_handled().await;
        rig.accept();
        rig.all_handled().await;
        assert!(rig.sent().is_empty());

        // Copy is offered.
        let from = rig.events();
        rig.send(Command::Copy {
            had_keyboard: false,
        });
        rig.closed(from).await;
        rig.all_handled().await;
        assert!(rig.clipboard() == Some("the cat".into()));
        assert!(rig.desktop.state().set_texts == [("the cat".to_string(), false)]);
        assert!(rig.brought().is_empty());
        assert!(rig.history() == [entry("Shorter", "teh cat", "the cat")]);
    })
    .await;
}

/// Test 30: a text that waits for review is never pasted by an answer about an instant one.
#[tokio::test(flavor = "current_thread")]
async fn no_answer_about_an_instant_result_pastes_a_text_that_waits_for_review() {
    with(start(), async |rig| {
        let old = rig.instant_result().await;
        let from = rig.events();
        rig.ok("the cat");
        rig.press(Some(reviewed()));
        rig.review(from).await;
        rig.flag_is_cleared().await;
        let from = rig.events();
        for number in [old, old + 1, old.wrapping_sub(1), 0, 1, NO_RESULT] {
            for had_keyboard in [true, false] {
                rig.answer(number, had_keyboard);
                rig.flag_is_cleared().await;
            }
        }
        assert!(rig.events() == from);
        assert!(rig.sent().is_empty() && rig.history().is_empty());
        // The review is still there.
        rig.accept();
        rig.closed(from).await;
        rig.flag_is_cleared().await;
        assert!(rig.pasted() == [Some("the cat".to_string())]);
    })
    .await;
}

/// Test 30.
#[tokio::test(flavor = "current_thread")]
async fn replace_does_nothing_for_an_instant_result() {
    with(start(), async |rig| {
        let number = rig.instant_result().await;
        let from = rig.events();
        rig.accept();
        rig.flag_is_cleared().await;
        assert!(rig.events() == from && rig.sent().is_empty());
        rig.answer(number, true);
        rig.closed(from).await;
        rig.flag_is_cleared().await;
        assert!(rig.pasted().len() == 1);
    })
    .await;
}

/// Test 30 and point C of the recheck: an old answer pastes nothing and does not leave the shortcut dead.
#[tokio::test(flavor = "current_thread")]
async fn an_answer_about_an_earlier_result_pastes_nothing_and_clears_the_flag() {
    with(start(), async |rig| {
        let first = rig.instant_result().await;
        let from = rig.events();
        rig.ai.reply(&["the dog"], Some(Ok(())));
        rig.press(Some(instant()));
        let second = rig.ready(from).await;
        assert!(first != second);

        let from = rig.events();
        rig.answer(first, true);
        rig.flag_is_cleared().await;
        rig.answer(first, false);
        rig.flag_is_cleared().await;
        assert!(rig.events() == from && rig.sent().is_empty());

        rig.answer(second, true);
        rig.closed(from).await;
        rig.flag_is_cleared().await;
        assert!(rig.pasted() == [Some("the dog".to_string())]);
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn an_answer_while_the_next_fix_runs_pastes_nothing_and_clears_the_flag() {
    with(start(), async |rig| {
        let old = rig.instant_result().await;
        let from = rig.events();
        rig.hang();
        rig.press(Some(instant()));
        rig.shows(from, "working", working).await;
        rig.flag_is_cleared().await;
        for had_keyboard in [true, false] {
            rig.answer(old, had_keyboard);
            rig.flag_is_cleared().await;
        }
        assert!(rig.sent().is_empty() && rig.history().is_empty());
        let other = |e: &Event| matches!(e, Event::Show { update, .. } if !working(&update.state));
        assert!(rig.count(from, other) == 0);
        // And the shortcut still works.
        rig.ok("the cat");
        let from = rig.events();
        rig.press(Some(reviewed()));
        rig.review(from).await;
    })
    .await;
}

/// Esc just before the result, and just after it.
#[tokio::test(flavor = "current_thread")]
async fn after_dismiss_an_instant_result_is_never_pasted() {
    with(start(), async |rig| {
        let permits = rig.gate.forget_permits(Semaphore::MAX_PERMITS);
        rig.ok("the cat");
        rig.press(Some(instant()));
        rig.shows(0, "working", working).await;
        let from = rig.events();
        rig.send(Command::Dismiss { had_keyboard: true });
        rig.closed(from).await;
        rig.gate.add_permits(permits);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(rig.count(0, |e| matches!(e, Event::AcceptIfKept(_))) == 0);
        assert!(rig.sent().is_empty());
    })
    .await;

    with(start(), async |rig| {
        let number = rig.instant_result().await;
        let from = rig.events();
        rig.send(Command::Dismiss { had_keyboard: true });
        rig.closed(from).await;
        assert!(rig.brought() == [TARGET]);
        rig.answer(number, true);
        rig.all_handled().await;
        assert!(rig.sent().is_empty() && rig.history().is_empty());
    })
    .await;
}

/// A message's close timer that fires late must not throw the waiting result away.
#[tokio::test(flavor = "current_thread")]
async fn a_late_message_closed_leaves_an_instant_result_waiting() {
    with(start(), async |rig| {
        let number = rig.instant_result().await;
        let from = rig.events();
        rig.send(Command::MessageClosed { had_keyboard: true });
        rig.all_handled().await;
        assert!(rig.events() == from);
        rig.answer(number, true);
        rig.closed(from).await;
        rig.flag_is_cleared().await;
        assert!(rig.pasted().len() == 1);
    })
    .await;
}

/// Both checks of the paste stay, as for Replace.
#[tokio::test(flavor = "current_thread")]
async fn an_instant_paste_is_checked_like_any_other() {
    // The text box changed before the paste, or between setting the clipboard and the keys.
    for check in [1, 2] {
        with(start(), async |rig| {
            let number = rig.instant_result().await;
            {
                let mut desktop = rig.desktop.state();
                desktop.focus_lost_at_check = Some(desktop.focus_checks + check);
            }
            let from = rig.events();
            rig.answer(number, true);
            let (update, take_keyboard) = rig.not_pasted(from, NotPasted::TargetChanged).await;
            rig.flag_is_cleared().await;
            assert!(update.title == "Shorter" && !take_keyboard);
            assert!(rig.sent().is_empty() && rig.history().is_empty());
            assert!(rig.clipboard() == Some("old".into()));
        })
        .await;
    }

    with(start(), async |rig| {
        let number = rig.instant_result().await;
        {
            let mut desktop = rig.desktop.state();
            desktop.keys_held_until = desktop.now + Duration::from_secs(5);
        }
        let from = rig.events();
        rig.answer(number, true);
        let (_, take_keyboard) = rig.not_pasted(from, NotPasted::KeysHeld).await;
        assert!(take_keyboard);
        assert!(rig.sent().is_empty() && rig.history().is_empty());
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_doubtful_instant_paste_is_not_kept_and_a_lossy_one_is() {
    for (lossy, state) in [
        (false, PanelState::MayHavePasted),
        (true, PanelState::Closed),
    ] {
        let start = start();
        if lossy {
            start.desktop.state().cannot_put_back = true;
        } else {
            start.desktop.state().paste_keys = Sent::Partly;
        }
        with(start, async |rig| {
            let number = rig.instant_result().await;
            let from = rig.events();
            rig.answer(number, true);
            rig.shows(from, "the report", |got| *got == state).await;
            rig.flag_is_cleared().await;
            let expected = if lossy {
                vec![entry("Shorter", "teh cat", "the cat")]
            } else {
                vec![]
            };
            assert!(rig.history() == expected);
        })
        .await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_press_during_an_instant_paste_is_dropped() {
    let mut start = start();
    start.on_send = Box::new(|_, in_use, commands| {
        // The window thread drops a press while the flag is set.
        if !in_use.swap(true, Ordering::SeqCst) {
            let _ = commands.send(Command::Shortcut {
                had_keyboard: false,
                has_keyboard: false,
                command: None,
            });
        }
    });
    with(start, async |rig| {
        let number = rig.instant_result().await;
        let from = rig.events();
        rig.answer(number, true);
        rig.closed(from).await;
        rig.flag_is_cleared().await;
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(rig.sent() == [Chord::Paste]);
        assert!(rig.reads() == 1);
    })
    .await;
}

// ---- Retry ----

/// Test 31.
#[tokio::test(flavor = "current_thread")]
async fn retry_runs_the_command_as_it_was_at_the_pick() {
    for (pick, removed) in [(instant(), false), (instant(), true), (reviewed(), false)] {
        with(start(), async |rig| {
            let picked = with_instant_shorter()
                .into_iter()
                .find(|c| c.id == pick)
                .unwrap();
            rig.press(None);
            rig.list(0).await;
            rig.fail_all();
            rig.send(Command::Pick(pick));
            let failed = |state: &PanelState| matches!(state, PanelState::Failed(_));
            assert!(rig.shows(0, "an error", failed).await.0.title == picked.name);
            rig.flag_is_cleared().await;
            {
                let mut commands = rig.library.0.lock().unwrap();
                let at = commands.iter().position(|c| c.id == pick).unwrap();
                if removed {
                    commands.remove(at);
                } else {
                    commands[at].name = "Edited".into();
                    commands[at].instruction = "Do something else.".into();
                    commands[at].apply_instantly = !picked.apply_instantly;
                }
            }
            let from = rig.events();
            rig.ok("the cat");
            rig.send(Command::Retry);
            if picked.apply_instantly {
                let number = rig.ready(from).await;
                rig.answer(number, true);
                rig.closed(from).await;
                rig.flag_is_cleared().await;
                assert!(rig.pasted() == [Some("the cat".to_string())]);
                assert!(rig.history() == [entry(&picked.name, "teh cat", "the cat")]);
            } else {
                rig.review(from).await;
                assert!(rig.count(from, |e| matches!(e, Event::AcceptIfKept(_))) == 0);
            }
            assert!(rig.instruction(3) == picked.instruction);
            let events = rig.screen.0.lock().unwrap();
            for event in &events[from..] {
                if let Event::Show { update, .. } = event
                    && !closes(event)
                {
                    assert!(update.title == picked.name);
                }
            }
        })
        .await;
    }
}

// ---- A refused panel ----

fn focuses(rig: &Rig, from: usize) -> usize {
    rig.count(from, |e| matches!(e, Event::FocusPanel))
}

/// Test 5: the first press of any shortcut brings the panel forward, the second starts a fix.
#[tokio::test(flavor = "current_thread")]
async fn a_refused_panel_without_the_keyboard_is_brought_forward_once() {
    for (first, second, second_had_keyboard) in [
        (None, None, false),
        (None, None, true),
        (Some(reviewed()), None, false),
        (None, Some(reviewed()), false),
        (Some(reviewed()), Some(reviewed()), true),
    ] {
        with(start(), async |rig| {
            rig.refused_panel().await;
            let from = rig.events();
            let before = (rig.reads(), rig.requests());
            rig.press(first);
            rig.until("focus", |events| {
                events[from..]
                    .iter()
                    .any(|e| matches!(e, Event::FocusPanel))
                    .then_some(())
            })
            .await;
            rig.all_handled().await;
            // Only that: the panel stays, and nothing is read.
            assert!(rig.events() == from + 1);
            assert!((rig.reads(), rig.requests()) == before);

            // `had_keyboard` may still be false: the panel only now came forward.
            rig.ok("the cat");
            rig.press_as(second_had_keyboard, false, second);
            if second.is_some() {
                rig.review(from).await;
            } else {
                rig.list(from).await;
            }
            assert!(rig.reads() == before.0 + 1);
            assert!(focuses(rig, from) == 1);
        })
        .await;
    }
}

/// Test 5.
#[tokio::test(flavor = "current_thread")]
async fn a_refused_panel_with_the_keyboard_starts_at_once() {
    for command in [None, Some(reviewed())] {
        for (had, has) in [(false, true), (true, false), (true, true)] {
            with(start(), async |rig| {
                rig.refused_panel().await;
                let from = rig.events();
                rig.ok("the cat");
                rig.press_as(had, has, command);
                if command.is_some() {
                    rig.review(from).await;
                } else {
                    rig.list(from).await;
                }
                assert!(focuses(rig, 0) == 0);
                assert!(rig.reads() == 2);
            })
            .await;
        }
    }
}

/// Test 5: an instant result was refused, and the person has come back to the panel.
#[tokio::test(flavor = "current_thread")]
async fn after_a_refused_instant_result_the_shortcut_is_never_dead() {
    for has_keyboard in [true, false] {
        with(start(), async |rig| {
            let number = rig.instant_result().await;
            let from = rig.events();
            rig.answer(number, false);
            rig.not_pasted(from, NotPasted::LostKeyboard).await;
            rig.flag_is_cleared().await;
            let from = rig.events();
            rig.press_as(false, has_keyboard, None);
            if !has_keyboard {
                rig.flag_is_cleared().await;
                assert!(focuses(rig, from) == 1 && rig.reads() == 1);
                rig.press(None);
            }
            rig.list(from).await;
            assert!(focuses(rig, from) == usize::from(!has_keyboard));
            assert!(rig.reads() == 2);
        })
        .await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn each_refused_panel_is_brought_forward_once_and_still_offers_copy() {
    with(start(), async |rig| {
        for round in 1..=2 {
            rig.refused_panel().await;
            rig.press(None);
            rig.all_handled().await;
            assert!(focuses(rig, 0) == round);
        }
        let from = rig.events();
        rig.send(Command::Copy { had_keyboard: true });
        rig.closed(from).await;
        assert!(rig.clipboard() == Some("the cat".into()));
    })
    .await;
}

/// Only "Nothing was pasted" is brought forward.
#[tokio::test(flavor = "current_thread")]
async fn a_review_or_a_doubtful_paste_is_not_brought_forward() {
    for doubtful in [false, true] {
        let start = start();
        start.desktop.state().paste_keys = Sent::Partly;
        with(start, async |rig| {
            rig.ok("the cat");
            rig.press(Some(reviewed()));
            rig.review(0).await;
            rig.flag_is_cleared().await;
            if doubtful {
                rig.accept();
                rig.shows(0, "may have pasted", |s| *s == PanelState::MayHavePasted)
                    .await;
                rig.flag_is_cleared().await;
            }
            let from = rig.events();
            rig.press(None);
            rig.list(from).await;
            assert!(focuses(rig, 0) == 0);
        })
        .await;
    }
}

// ---- The history hook and the two kinds of copy ----

/// Test 3: the four shared cases that apply instantly.
#[tokio::test(flavor = "current_thread")]
async fn the_shared_session_cases_that_apply_instantly() {
    let suite: Value =
        serde_json::from_str(include_str!("../../shared/tests/session.json")).unwrap();
    let mut ran = 0;
    for case in suite["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        let input = &case["input"];
        if input["command"]["applyInstantly"] != true {
            continue;
        }
        ran += 1;
        let text = |value: &Value| value.as_str().unwrap().to_string();
        let expected = &case["expected"];
        let command = FixCommand {
            id: instant(),
            name: text(&input["command"]["name"]),
            instruction: text(&input["command"]["instruction"]),
            apply_instantly: true,
            built_in_id: None,
        };
        let model = |value: &Value| Model {
            id: text(&value["id"]),
            effort: value["effort"].as_str().map(Into::into),
        };
        let mut start = start();
        start.commands = vec![command.clone()];
        start.models = Arc::new(Mutex::new(Models {
            primary: model(&input["primary"]),
            backup: model(&input["backup"]),
        }));
        start.desktop.state().direct = DirectRead::Text(text(&input["selection"]));
        with(start, async |rig| {
            for attempt in input["attempts"].as_array().unwrap() {
                let chunks: Vec<String> = attempt["chunks"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(text)
                    .collect();
                rig.ai.reply(&chunks, Some(Ok(())));
            }
            rig.press(Some(command.id));
            if expected["state"] == "noChanges" {
                rig.shows(0, id, |s| *s == PanelState::NoChanges).await;
                rig.all_handled().await;
                assert!(rig.count(0, |e| matches!(e, Event::AcceptIfKept(_))) == 0);
            } else {
                let number = rig.ready(0).await;
                if input["paste"] == "refuse" {
                    rig.lose_focus();
                }
                let from = rig.events();
                rig.answer(number, true);
                if expected["state"] == "pasteRefused" {
                    let (update, _) = rig.not_pasted(from, NotPasted::TargetChanged).await;
                    let result = text(&expected["result"]);
                    assert!(
                        matches!(update.state, PanelState::NotPasted { result: got, .. } if got == result),
                        "{id}"
                    );
                } else {
                    assert!(expected["state"] == "done", "{id}");
                    rig.closed(from).await;
                }
                rig.flag_is_cleared().await;
            }
            let called: Vec<String> = rig
                .ai
                .state()
                .requests
                .iter()
                .map(|r| r.model.id.clone())
                .collect();
            let want: Vec<String> = expected["models_called"]
                .as_array()
                .unwrap()
                .iter()
                .map(text)
                .collect();
            assert!(called == want, "{id}");
            let pasted: Vec<Option<String>> = expected["pasted"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| Some(text(p)))
                .collect();
            assert!(rig.pasted() == pasted, "{id}");
            let history: Vec<_> = expected["history"]
                .as_array()
                .unwrap()
                .iter()
                .map(|h| {
                    (
                        text(&h["commandName"]),
                        text(&h["original"]),
                        text(&h["result"]),
                    )
                })
                .collect();
            assert!(rig.history() == history, "{id}");
        })
        .await;
    }
    assert_eq!(ran, 4);
}

/// Test 33, and the history hook for a review.
#[tokio::test(flavor = "current_thread")]
async fn replace_and_copy_are_kept_and_only_a_paste_is_private() {
    for copy in [false, true] {
        let start = start();
        start.desktop.state().direct = DirectRead::Text("  teh cat \n".into());
        with(start, async |rig| {
            rig.ok("the cat");
            rig.press(Some(built_ins()[1].id));
            rig.review(0).await;
            rig.flag_is_cleared().await;
            assert!(rig.history().is_empty(), "kept before the person chose");
            let from = rig.events();
            if copy {
                rig.send(Command::Copy { had_keyboard: true });
            } else {
                rig.accept();
            }
            rig.closed(from).await;
            rig.all_handled().await;
            assert!(rig.desktop.state().set_texts == [("  the cat \n".to_string(), !copy)]);
            assert!(rig.history() == [entry("Rewrite", "  teh cat \n", "  the cat \n")]);
        })
        .await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_copy_after_a_refused_paste_is_ordinary_and_kept() {
    with(start(), async |rig| {
        rig.refused_panel().await;
        assert!(rig.history().is_empty());
        let from = rig.events();
        rig.send(Command::Copy { had_keyboard: true });
        rig.closed(from).await;
        assert!(rig.desktop.state().set_texts == [("the cat".to_string(), false)]);
        assert!(rig.history() == [entry("Proofread", "teh cat", "the cat")]);
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_dismissal_or_a_copy_that_failed_is_not_kept() {
    for set_text in [SetText::Fails, SetText::Works] {
        let start = start();
        start.desktop.state().set_text = set_text;
        with(start, async |rig| {
            rig.ok("the cat");
            rig.press(Some(reviewed()));
            rig.review(0).await;
            rig.flag_is_cleared().await;
            if set_text == SetText::Fails {
                rig.send(Command::Copy { had_keyboard: true });
            } else {
                rig.send(Command::Dismiss { had_keyboard: true });
            }
            rig.all_handled().await;
            assert!(rig.history().is_empty());
        })
        .await;
    }
}

/// Two commands with one id, as a copied block in `commands.json` gives: each row still runs its own.
#[tokio::test(flavor = "current_thread")]
async fn the_second_of_two_equal_ids_in_the_file_runs_itself() {
    let id = "AAAAAAAA-0000-4000-8000-000000000001";
    let command = |name: &str, instruction: &str| {
        serde_json::json!({
            "id": id, "name": name, "instruction": instruction, "applyInstantly": false,
        })
    };
    let commands = [command("First", "FIRST"), command("Second\nline", "SECOND")];
    let file = serde_json::json!({ "version": 1, "commands": commands }).to_string();
    let Parsed::Good(list) = CommandList::parse(&file) else {
        panic!("a repeated id is not damage");
    };
    assert!(list.0[0].id.to_string() == id && list.0[1].id.to_string() != id);
    let second = list.0[1].id;
    let mut start = start();
    start.commands = list.0;
    with(start, async |rig| {
        rig.ok("the cat");
        rig.press(None);
        rig.list(0).await;
        let from = rig.events();
        rig.send(Command::Pick(second));
        let review = rig.review(from).await;
        // The title is one line; the name in the file keeps its break.
        assert!(review.title == "Second line");
        assert!(rig.instruction(0) == "SECOND");
    })
    .await;
}
