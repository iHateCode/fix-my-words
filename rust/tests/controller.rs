//! The control rules of Step 6, over the fake desktop, AI and key store, with a screen that records what
//! the worker asks of the window thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fix_my_words_poc::controller::{Command, KeepNothing, Library, Screen, Setup, run};
use fix_my_words_poc::core::commands::{FixCommand, built_in};
use fix_my_words_poc::core::endpoint::STUB_KEY;
use fix_my_words_poc::core::resources;
use fix_my_words_poc::history::copy_kept;
use fix_my_words_poc::platform::Desktop;
use fix_my_words_poc::types::*;
use serde_json::Value;
use tokio::sync::Semaphore;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

#[allow(dead_code)] // each test file uses a different part of the fakes
mod support;
use support::ai::FakeAi;
use support::desktop::{Contents, FakeDesktop, TARGET};
use support::key_store::FakeKeyStore;

const KEY: &str = "sk-test-saved";

// ---- The recording screen ----

enum Event {
    Show {
        update: PanelUpdate,
        anchor: Rect,
        take_keyboard: bool,
    },
    Hide,
    #[allow(dead_code)] // no test here reads the number yet
    AcceptIfKept(u64),
    FocusPanel,
    OpenSettings,
    Quit,
}

/// What the desktop had done when the worker called the screen.
struct Seen {
    event: Event,
    direct_reads: usize,
    copies: usize,
    pasted: usize,
    now: Duration,
    /// How many times the window in front had been asked for.
    noted: usize,
}

/// One entry for each time the window in front was asked for: the clock, and the direct reads done.
type Noted = Arc<Mutex<Vec<(Duration, usize)>>>;

#[derive(Clone)]
struct Recorder {
    events: Arc<Mutex<Vec<Seen>>>,
    desktop: FakeDesktop,
    noted: Noted,
}

impl Recorder {
    fn record(&self, event: Event) {
        let state = self.desktop.state();
        let seen = Seen {
            event,
            direct_reads: state.direct_reads,
            copies: state.sent.iter().filter(|c| **c == Chord::Copy).count(),
            pasted: state.pasted.len(),
            now: state.now,
            noted: self.noted.lock().unwrap().len(),
        };
        drop(state);
        self.events.lock().unwrap().push(seen);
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
    fn accept_if_kept(&self, number: u64) {
        self.record(Event::AcceptIfKept(number));
    }
    fn focus_panel(&self) {
        self.record(Event::FocusPanel);
    }
    fn open_settings(&self) {
        self.record(Event::OpenSettings);
    }
    fn quit(&self) {
        self.record(Event::Quit);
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

// ---- A desktop that lets a test act in the middle of a read or a paste ----

type OnSend = Box<dyn Fn(Chord) + Send>;

struct Watched {
    fake: FakeDesktop,
    on_send: OnSend,
    noted: Noted,
}

/// The fake AI behind a gate, so that a test can make an answer arrive late.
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

impl Desktop for Watched {
    fn front_target(&self) -> Option<Target> {
        let state = self.fake.state();
        let seen = (state.now, state.direct_reads);
        drop(state);
        self.noted.lock().unwrap().push(seen);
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

// ---- The rig ----

struct Rig {
    desktop: FakeDesktop,
    ai: FakeAi,
    keys: FakeKeyStore,
    screen: Recorder,
    in_use: Arc<AtomicBool>,
    commands: UnboundedSender<Command>,
    /// Holds answers back once its permits are taken away.
    gate: Arc<Semaphore>,
}

impl Rig {
    fn send(&self, command: Command) {
        assert!(self.commands.send(command).is_ok(), "the worker has ended");
    }

    /// Proofread's own shortcut, which skips the list. As the window thread does it: the flag first, then
    /// the command.
    fn press(&self, had_keyboard: bool) {
        self.in_use.store(true, Ordering::SeqCst);
        self.send(Command::Shortcut {
            had_keyboard,
            has_keyboard: had_keyboard,
            command: Some(proofread().id),
        });
    }

    fn accept(&self) {
        self.in_use.store(true, Ordering::SeqCst);
        self.send(Command::Accept { had_keyboard: true });
    }

    /// Replace, in a panel that lost the keyboard since it opened.
    fn accept_after_losing_the_keyboard(&self) {
        self.in_use.store(true, Ordering::SeqCst);
        self.send(Command::Accept {
            had_keyboard: false,
        });
    }

    fn events(&self) -> usize {
        self.screen.events.lock().unwrap().len()
    }

    async fn until(&self, what: &str, done: impl Fn(&[Seen]) -> bool) {
        for _ in 0..2000 {
            if done(&self.screen.events.lock().unwrap()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        panic!("timed out waiting for {what}");
    }

    /// Waits for a panel state among the events from number `from` on.
    async fn shows(&self, from: usize, what: &str, wanted: impl Fn(&PanelState) -> bool) {
        self.until(what, |events| {
            events[from..].iter().any(
                |seen| matches!(&seen.event, Event::Show { update, .. } if wanted(&update.state)),
            )
        })
        .await;
    }

    async fn review(&self, from: usize) {
        self.shows(from, "a review", |state| {
            matches!(state, PanelState::Review { .. })
        })
        .await;
    }

    async fn message(&self, from: usize, text: &str) {
        self.shows(
            from,
            text,
            |state| matches!(state, PanelState::Failed(failure) if failure.message == text),
        )
        .await;
    }

    async fn closed(&self, from: usize) {
        self.until("the panel to close", |events| {
            events[from..].iter().any(|seen| closes(&seen.event))
        })
        .await;
    }

    /// The worker clears the flag when it has handled a press or an accept. Commands are handled in
    /// order, so after an `accept` this also means that all earlier commands are done.
    async fn flag_is_cleared(&self) {
        for _ in 0..2000 {
            if !self.in_use.load(Ordering::SeqCst) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        panic!("the clipboard-in-use flag stayed set");
    }

    fn requests(&self) -> usize {
        self.ai.state().requests.len()
    }

    fn clipboard(&self) -> Option<String> {
        self.desktop.state().text()
    }

    fn ok(&self, answer: &str) {
        self.ai.reply(&[answer], Some(Ok(())));
    }

    fn fail(&self, error: AiError) {
        self.ai.reply(&[""; 0], Some(Err(error)));
    }

    /// An answer that sends one piece and never ends.
    fn hang(&self) {
        self.ai.reply(&["the "], None);
    }
}

/// What a test does in the middle of a send, as the window thread could.
type Hook = Box<dyn Fn(Chord, &AtomicBool, &UnboundedSender<Command>) + Send>;

struct Start {
    desktop: FakeDesktop,
    keys: FakeKeyStore,
    test_server: bool,
    on_send: Hook,
    models: Arc<Mutex<Models>>,
}

struct BuiltIns;
impl Library for BuiltIns {
    fn commands(&self) -> Vec<FixCommand> {
        built_in()
    }
}

fn proofread() -> FixCommand {
    built_in().swap_remove(0)
}

fn start() -> Start {
    let keys = FakeKeyStore::default();
    keys.state().key = ApiKey::new(KEY);
    Start {
        desktop: FakeDesktop::new(),
        keys,
        test_server: false,
        on_send: Box::new(|_, _, _| {}),
        models: Arc::new(Mutex::new(resources::models())),
    }
}

/// Runs the controller beside `script`, then quits and checks that Quit was the last call, made once.
async fn with(start: Start, script: impl AsyncFnOnce(&Rig)) {
    let (commands, receiver) = unbounded_channel();
    let in_use = Arc::new(AtomicBool::new(false));
    let ai = FakeAi::default();
    let noted = Noted::default();
    let gate = Arc::new(Semaphore::new(Semaphore::MAX_PERMITS));
    let screen = Recorder {
        events: Arc::default(),
        desktop: start.desktop.clone(),
        noted: noted.clone(),
    };
    let on_send = {
        let (in_use, commands, hook) = (in_use.clone(), commands.clone(), start.on_send);
        Box::new(move |chord| hook(chord, &in_use, &commands))
    };
    let setup = Setup {
        desktop: Box::new(Watched {
            fake: start.desktop.clone(),
            on_send,
            noted,
        }),
        ai: Gated {
            fake: ai.clone(),
            gate: gate.clone(),
        },
        keys: start.keys.clone(),
        screen: screen.clone(),
        test_server: start.test_server,
        in_use: in_use.clone(),
        retry_pause: Duration::ZERO,
        models: start.models.clone(),
        library: Box::new(BuiltIns),
        keeper: Box::new(KeepNothing),
    };
    let rig = Rig {
        desktop: start.desktop,
        ai,
        keys: start.keys,
        screen,
        in_use,
        commands,
        gate,
    };
    let driver = async {
        script(&rig).await;
        // The script may have quit already.
        let _ = rig.commands.send(Command::Quit {
            had_keyboard: false,
        });
    };
    let both = async { tokio::join!(run(setup, receiver), driver) };
    tokio::time::timeout(Duration::from_secs(10), both)
        .await
        .expect("the worker did not end after Quit");

    let events = rig.screen.events.lock().unwrap();
    let quits = events.iter().filter(|s| matches!(s.event, Event::Quit));
    assert!(quits.count() == 1);
    assert!(matches!(events.last().unwrap().event, Event::Quit));
}

fn copy_only(start: &Start, arrives: u64) {
    let mut desktop = start.desktop.state();
    desktop.direct = DirectRead::Unavailable;
    desktop.after_copy = vec![(Duration::from_millis(arrives), Contents::text("teh cat"))];
}

// ---- The shortcut ----

#[tokio::test(flavor = "current_thread")]
async fn a_press_reads_the_selection_and_then_opens_the_panel_with_a_review() {
    let start = start();
    let anchor = start.desktop.state().anchor;
    with(start, async |rig| {
        rig.ok("the cat");
        rig.press(false);
        rig.review(0).await;
        rig.flag_is_cleared().await;

        {
            let events = rig.screen.events.lock().unwrap();
            let first = events
                .iter()
                .find(|s| matches!(s.event, Event::Show { .. }))
                .unwrap();
            assert!(first.direct_reads == 1, "the panel opened before the read");
            let Event::Show {
                update,
                anchor: at,
                take_keyboard,
            } = &first.event
            else {
                unreachable!()
            };
            assert!(matches!(update.state, PanelState::Working { .. }));
            assert!(*at == anchor && *take_keyboard && !update.clipboard_lost);
            assert!(events.iter().any(|s| matches!(
                &s.event,
                Event::Show { update, .. } if matches!(&update.state,
                    PanelState::Review { result, used_backup: false, .. } if result == "the cat")
            )));
        }
        // The 50 ms pause before the target is noted.
        assert!(rig.desktop.state().now >= Duration::from_millis(50));
        let state = rig.ai.state();
        let request = &state.requests[0];
        assert!(request.key.expose() == KEY);
        assert!(request.text == "teh cat");
        assert!(request.instruction == proofread().instruction);
        assert!(request.model == resources::models().primary);
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn our_copy_is_sent_before_the_panel_opens() {
    let start = start();
    copy_only(&start, 40);
    with(start, async |rig| {
        rig.ok("the cat");
        rig.press(false);
        rig.review(0).await;
        let events = rig.screen.events.lock().unwrap();
        assert!(
            events
                .iter()
                .filter(|s| matches!(s.event, Event::Show { .. }))
                .all(|s| s.copies == 1)
        );
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_second_press_hides_the_panel_before_it_reads_again() {
    with(start(), async |rig| {
        rig.ok("the cat");
        rig.press(false);
        rig.review(0).await;
        let from = rig.events();
        rig.ok("the cat");
        rig.press(true);
        rig.review(from).await;
        let events = rig.screen.events.lock().unwrap();
        assert!(
            events[from..]
                .iter()
                .any(|s| closes(&s.event) && s.direct_reads == 1)
        );
        assert!(
            events[from..]
                .iter()
                .filter(|s| !closes(&s.event))
                .all(|s| s.direct_reads == 2)
        );
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_press_cancels_the_running_fix() {
    with(start(), async |rig| {
        rig.hang();
        rig.press(false);
        rig.shows(
            0,
            "the first piece",
            |state| matches!(state, PanelState::Working { partial } if partial == "the "),
        )
        .await;
        // The flag guards the clipboard, not the request, or this press would be dropped.
        rig.flag_is_cleared().await;
        let from = rig.events();
        rig.ok("the cat");
        rig.press(true);
        rig.review(from).await;
        assert!(rig.requests() == 2);
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn with_no_key_settings_opens_and_nothing_is_read_until_one_is_saved() {
    let start = start();
    start.keys.state().key = None;
    with(start, async |rig| {
        rig.press(false);
        rig.until("Settings", |events| {
            events
                .iter()
                .any(|s| matches!(s.event, Event::OpenSettings))
        })
        .await;
        rig.flag_is_cleared().await;
        assert!(rig.desktop.state().direct_reads == 0);
        assert!(rig.desktop.state().sent.is_empty());
        assert!(rig.requests() == 0);

        assert!(rig.keys.save(&ApiKey::new(KEY).unwrap()).is_ok());
        rig.ok("the cat");
        rig.press(false);
        rig.review(0).await;
        assert!(rig.desktop.state().direct_reads == 1);
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_test_server_gets_the_stub_key_and_the_key_store_is_never_opened() {
    for saved in [None, ApiKey::new(KEY)] {
        let mut start = start();
        start.test_server = true;
        start.keys.state().key = saved;
        with(start, async |rig| {
            rig.ok("the cat");
            rig.press(false);
            rig.review(0).await;
            assert!(rig.keys.state().reads == 0);
            assert!(rig.ai.state().requests[0].key.expose() == STUB_KEY);
        })
        .await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_locked_key_store_is_treated_like_no_saved_key() {
    let start = start();
    start.keys.state().error = Some(KeyStoreError::Locked);
    with(start, async |rig| {
        rig.press(false);
        rig.until("Settings", |events| {
            events
                .iter()
                .any(|s| matches!(s.event, Event::OpenSettings))
        })
        .await;
        rig.flag_is_cleared().await;
        assert!(rig.desktop.state().direct_reads == 0);
        assert!(rig.desktop.state().sent.is_empty());
        assert!(rig.requests() == 0);
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn the_flag_is_cleared_when_nothing_is_in_front() {
    let start = start();
    start.desktop.state().front = None;
    with(start, async |rig| {
        rig.press(false);
        rig.flag_is_cleared().await;
        assert!(rig.requests() == 0);
        assert!(rig.desktop.state().sent.is_empty());
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_read_that_fails_shows_why_and_asks_no_model() {
    let blank = start();
    blank.desktop.state().direct = DirectRead::Password;
    let denied = start();
    denied.desktop.state().access = Access::NoPermission;
    let no_access = if cfg!(target_os = "windows") {
        "Fix My Words can't reach the text in this window. If the app is running as administrator, close it and try again."
    } else {
        "Fix My Words needs Accessibility permission."
    };
    for (start, message) in [(blank, "Select some text first."), (denied, no_access)] {
        with(start, async |rig| {
            rig.press(false);
            rig.message(0, message).await;
            rig.flag_is_cleared().await;
            assert!(rig.requests() == 0);
        })
        .await;
    }

    let unsafe_clipboard = start();
    copy_only(&unsafe_clipboard, 40);
    unsafe_clipboard.desktop.state().cannot_save = true;
    with(unsafe_clipboard, async |rig| {
        rig.press(false);
        rig.shows(0, "clipboard unsafe", |state| {
            *state == PanelState::ClipboardUnsafe
        })
        .await;
        rig.flag_is_cleared().await;
        assert!(rig.requests() == 0);
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_clipboard_lost_while_reading_is_said_on_the_panel() {
    let start = start();
    copy_only(&start, 40);
    start.desktop.state().cannot_put_back = true;
    with(start, async |rig| {
        rig.ok("the cat");
        rig.press(false);
        rig.review(0).await;
        let events = rig.screen.events.lock().unwrap();
        assert!(events.iter().any(|s| matches!(
            &s.event,
            Event::Show { update, .. }
                if update.clipboard_lost && matches!(update.state, PanelState::Review { .. })
        )));
    })
    .await;
}

// ---- Accept ----

#[tokio::test(flavor = "current_thread")]
async fn accept_hides_the_panel_and_then_pastes() {
    with(start(), async |rig| {
        rig.ok("the cat");
        rig.press(false);
        rig.review(0).await;
        rig.flag_is_cleared().await;
        let from = rig.events();
        rig.accept();
        rig.closed(from).await;
        rig.flag_is_cleared().await;
        assert!(rig.desktop.state().pasted == [Some("the cat".to_string())]);
        assert!(rig.desktop.state().brought_to_front.contains(&TARGET));
        assert!(rig.clipboard() == Some("old".into()));
        let events = rig.screen.events.lock().unwrap();
        assert!(
            events[from..]
                .iter()
                .any(|s| closes(&s.event) && s.pasted == 0)
        );
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn accept_outside_a_review_sends_nothing_and_clears_the_flag() {
    with(start(), async |rig| {
        rig.accept();
        rig.flag_is_cleared().await;
        rig.hang();
        rig.press(false);
        rig.shows(0, "working", |state| {
            matches!(state, PanelState::Working { .. })
        })
        .await;
        rig.flag_is_cleared().await;
        rig.accept();
        rig.flag_is_cleared().await;
        assert!(rig.desktop.state().sent.is_empty());
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_refused_paste_brings_the_panel_back_with_the_result() {
    // A changed target must not give the panel the keyboard: the person is typing elsewhere.
    for (why, take) in [
        (NotPasted::TargetChanged, false),
        (NotPasted::KeysHeld, true),
    ] {
        with(start(), async |rig| {
            rig.ok("the cat");
            rig.press(false);
            rig.review(0).await;
            rig.flag_is_cleared().await;
            {
                let mut desktop = rig.desktop.state();
                if why == NotPasted::TargetChanged {
                    desktop.focus_lost_at_check = Some(desktop.focus_checks + 1);
                } else {
                    desktop.keys_held_until = desktop.now + Duration::from_secs(5);
                }
            }
            let from = rig.events();
            rig.accept();
            let not_pasted = |state: &PanelState| {
                matches!(state, PanelState::NotPasted { result, why: got }
                    if result == "the cat" && *got == why)
            };
            rig.shows(from, "not pasted", not_pasted).await;
            rig.flag_is_cleared().await;
            assert!(rig.desktop.state().sent.is_empty());
            {
                let events = rig.screen.events.lock().unwrap();
                assert!(events[from..].iter().any(|s| matches!(
                    &s.event,
                    Event::Show { update, take_keyboard, .. }
                        if not_pasted(&update.state) && *take_keyboard == take
                )));
            }

            // Copy works from here too.
            let from = rig.events();
            rig.send(Command::Copy { had_keyboard: true });
            rig.closed(from).await;
            assert!(rig.clipboard() == Some("the cat".into()));
        })
        .await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_doubtful_or_lossy_paste_is_said() {
    let partly = start();
    partly.desktop.state().paste_keys = Sent::Partly;
    let lossy = start();
    lossy.desktop.state().cannot_put_back = true;
    for (start, lost) in [(partly, false), (lossy, true)] {
        with(start, async |rig| {
            rig.ok("the cat");
            rig.press(false);
            rig.review(0).await;
            let from = rig.events();
            rig.accept();
            let wanted = if lost {
                PanelState::Closed
            } else {
                PanelState::MayHavePasted
            };
            rig.until("the paste report", |events| {
                events[from..].iter().any(|s| {
                    matches!(
                        &s.event,
                        Event::Show { update, .. }
                            if update.state == wanted && update.clipboard_lost == lost
                    )
                })
            })
            .await;
            rig.flag_is_cleared().await;
        })
        .await;
    }
}

/// The paste blocks the worker, so the press arrives from inside it, as from the window thread.
#[tokio::test(flavor = "current_thread")]
async fn a_press_during_a_paste_is_dropped_and_one_during_a_read_too() {
    let mut start = start();
    copy_only(&start, 40);
    start.on_send = Box::new(|_, in_use, commands| {
        // The window thread drops a press while the flag is set.
        if !in_use.swap(true, Ordering::SeqCst) {
            let _ = commands.send(Command::Shortcut {
                had_keyboard: false,
                has_keyboard: false,
                command: Some(proofread().id),
            });
        }
    });
    with(start, async |rig| {
        rig.ok("the cat");
        rig.press(false);
        rig.review(0).await;
        rig.flag_is_cleared().await;
        let from = rig.events();
        rig.accept();
        rig.closed(from).await;
        rig.flag_is_cleared().await;
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(rig.desktop.state().sent == [Chord::Copy, Chord::Paste]);
        assert!(rig.requests() == 1);
    })
    .await;
}

// ---- Copy, Retry, Dismiss, Quit ----

#[tokio::test(flavor = "current_thread")]
async fn copy_puts_the_result_on_the_clipboard_closes_and_gives_the_focus_back() {
    with(start(), async |rig| {
        rig.send(Command::Copy {
            had_keyboard: false,
        });
        rig.ok("the cat");
        rig.press(false);
        rig.review(0).await;
        assert!(rig.clipboard() == Some("old".into()), "Copy with no result");
        rig.flag_is_cleared().await;
        let from = rig.events();
        rig.send(Command::Copy { had_keyboard: true });
        rig.closed(from).await;
        assert!(rig.clipboard() == Some("the cat".into()));
        assert!(rig.desktop.state().sent.is_empty());
        assert!(rig.desktop.state().brought_to_front.contains(&TARGET));
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn retry_tries_the_main_model_once_and_then_the_backup() {
    with(start(), async |rig| {
        for _ in 0..3 {
            rig.fail(AiError::RateLimited);
        }
        rig.press(false);
        rig.message(0, "OpenRouter didn't answer.").await;
        assert!(rig.requests() == 3);

        rig.fail(AiError::RateLimited);
        rig.ok("the cat");
        let from = rig.events();
        rig.send(Command::Retry);
        rig.review(from).await;
        let models = resources::models();
        let state = rig.ai.state();
        assert!(state.requests.len() == 5);
        assert!(state.requests[3].model == models.primary);
        assert!(state.requests[4].model == models.backup);
    })
    .await;
}

/// Chosen after the app started, so each fix must look again.
#[tokio::test(flavor = "current_thread")]
async fn the_next_fix_uses_the_models_chosen_in_settings() {
    let start = start();
    let models = start.models.clone();
    with(start, async |rig| {
        let chosen = |id: &str, effort: Option<&str>| Model {
            id: id.into(),
            effort: effort.map(Into::into),
        };
        *models.lock().unwrap() = Models {
            primary: chosen("a/main", Some("high")),
            backup: chosen("b/backup", None),
        };
        for _ in 0..2 {
            rig.fail(AiError::RateLimited);
        }
        rig.ok("the cat");
        rig.press(false);
        rig.review(0).await;
        let state = rig.ai.state();
        assert!(state.requests[0].model == chosen("a/main", Some("high")));
        assert!(state.requests.last().unwrap().model == chosen("b/backup", None));
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn dismiss_cancels_the_request_closes_and_gives_the_focus_back() {
    with(start(), async |rig| {
        rig.hang();
        rig.press(false);
        rig.shows(0, "working", |state| {
            matches!(state, PanelState::Working { .. })
        })
        .await;
        let from = rig.events();
        rig.send(Command::Dismiss { had_keyboard: true });
        rig.closed(from).await;
        assert!(rig.desktop.state().brought_to_front.contains(&TARGET));
        // The worker is free again, and the old request shows nothing more.
        rig.accept();
        rig.flag_is_cleared().await;
        let events = rig.screen.events.lock().unwrap();
        assert!(events[from..].iter().all(|s| closes(&s.event)));
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn quit_cancels_a_running_request() {
    with(start(), async |rig| {
        rig.hang();
        rig.press(false);
        rig.shows(0, "working", |state| {
            matches!(state, PanelState::Working { .. })
        })
        .await;
        // `with` quits and fails the test unless the worker ends.
    })
    .await;
}

// ---- A Copy that nothing answered ----

/// Presses, waits for "Select some text first.", then lets the late copy arrive.
async fn late_copy(rig: &Rig) {
    rig.press(false);
    rig.message(0, "Select some text first.").await;
    rig.flag_is_cleared().await;
    rig.desktop.pause(Duration::from_secs(1));
    assert!(rig.clipboard() == Some("teh cat".into()));
}

#[tokio::test(flavor = "current_thread")]
async fn closing_the_message_puts_a_late_copy_back_only_if_the_panel_kept_the_keyboard() {
    for had_keyboard in [true, false] {
        for command in [
            Command::MessageClosed { had_keyboard },
            Command::Dismiss { had_keyboard },
            Command::Quit { had_keyboard },
        ] {
            let start = start();
            copy_only(&start, 1500);
            let desktop = start.desktop.clone();
            with(start, async |rig| {
                late_copy(rig).await;
                rig.send(command);
            })
            .await;
            let expected = if had_keyboard { "old" } else { "teh cat" };
            assert!(desktop.state().text() == Some(expected.into()));
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_new_press_while_the_message_shows_puts_the_late_copy_back_first() {
    let start = start();
    copy_only(&start, 1500);
    with(start, async |rig| {
        late_copy(rig).await;
        rig.desktop.state().direct = DirectRead::Text("teh dog".into());
        rig.ok("the dog");
        rig.press(true);
        rig.review(0).await;
        assert!(rig.clipboard() == Some("old".into()));
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_late_copy_is_settled_only_once() {
    let start = start();
    copy_only(&start, 1500);
    with(start, async |rig| {
        late_copy(rig).await;
        rig.send(Command::MessageClosed { had_keyboard: true });
        rig.accept();
        rig.flag_is_cleared().await;
        assert!(rig.clipboard() == Some("old".into()));

        rig.desktop.state().write(Contents::text("mine"));
        rig.send(Command::MessageClosed { had_keyboard: true });
        rig.accept();
        rig.flag_is_cleared().await;
        assert!(rig.clipboard() == Some("mine".into()));
    })
    .await;
}

// ---- The two shared session cases that paste ----

fn kind(span: &DiffSpan) -> &'static str {
    match span.kind {
        DiffKind::Same => "same",
        DiffKind::Removed => "removed",
        DiffKind::Added => "added",
    }
}

#[tokio::test(flavor = "current_thread")]
async fn the_shared_session_cases_that_paste() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../shared/tests/session.json");
    let suite: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut ran = 0;
    for case in suite["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        if id != "accept-review" && id != "accept-review-paste-refused" {
            continue;
        }
        ran += 1;
        let input = &case["input"];
        let expected = &case["expected"];
        let after = &expected["after_accept"];
        let start = start();
        start.desktop.state().direct =
            DirectRead::Text(input["selection"].as_str().unwrap().into());
        with(start, async |rig| {
            for attempt in input["attempts"].as_array().unwrap() {
                let chunks: Vec<&str> = attempt["chunks"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| c.as_str().unwrap())
                    .collect();
                rig.ai.reply(&chunks, Some(Ok(())));
            }
            rig.press(false);
            rig.review(0).await;
            rig.flag_is_cleared().await;
            assert!(
                rig.requests() == expected["models_called"].as_array().unwrap().len(),
                "{id}"
            );
            {
                let events = rig.screen.events.lock().unwrap();
                let shown = events.iter().any(|s| match &s.event {
                    Event::Show { update, .. } => match &update.state {
                        PanelState::Review {
                            result,
                            diff,
                            used_backup,
                        } => {
                            let want = expected["diff"].as_array().unwrap();
                            result == expected["result"].as_str().unwrap()
                                && Some(*used_backup) == expected["used_backup"].as_bool()
                                && diff.len() == want.len()
                                && diff.iter().zip(want).all(|(span, want)| {
                                    kind(span) == want["kind"] && span.text == want["text"]
                                })
                        }
                        _ => false,
                    },
                    _ => false,
                });
                assert!(shown, "{id}");
            }
            if input["paste"] == "refuse" {
                let mut desktop = rig.desktop.state();
                desktop.focus_lost_at_check = Some(desktop.focus_checks + 1);
            }
            let from = rig.events();
            rig.accept();
            if after["state"] == "pasteRefused" {
                let result = after["result"].as_str().unwrap();
                rig.shows(from, id, |state| {
                    matches!(state, PanelState::NotPasted { result: got, .. } if got == result)
                })
                .await;
            } else {
                assert!(after["state"] == "done", "{id}");
                rig.closed(from).await;
            }
            rig.flag_is_cleared().await;
            let pasted: Vec<&str> = after["pasted"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p.as_str().unwrap())
                .collect();
            let got = rig.desktop.state().pasted.clone();
            assert!(got.iter().map(|p| p.as_deref().unwrap()).eq(pasted), "{id}");
        })
        .await;
    }
    assert!(ran == 2);
}

// ---- The right window ----

/// Another window is in front by the time of the second command.
#[tokio::test(flavor = "current_thread")]
async fn accept_and_dismiss_go_to_the_window_that_was_read() {
    for accept in [true, false] {
        with(start(), async |rig| {
            rig.ok("the cat");
            rig.press(false);
            rig.review(0).await;
            rig.flag_is_cleared().await;
            rig.desktop.state().front = Some(Target(2));
            let from = rig.events();
            if accept {
                rig.accept();
            } else {
                rig.send(Command::Dismiss { had_keyboard: true });
            }
            rig.closed(from).await;
            rig.accept();
            rig.flag_is_cleared().await;
            let brought = rig.desktop.state().brought_to_front.clone();
            assert!(!brought.is_empty() && brought.iter().all(|t| *t == TARGET));
        })
        .await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn accept_after_a_refused_paste_sends_nothing() {
    with(start(), async |rig| {
        rig.ok("the cat");
        rig.press(false);
        rig.review(0).await;
        rig.flag_is_cleared().await;
        {
            let mut desktop = rig.desktop.state();
            desktop.focus_lost_at_check = Some(desktop.focus_checks + 1);
        }
        rig.accept();
        rig.flag_is_cleared().await;
        rig.desktop.state().focus_lost_at_check = None;
        rig.accept();
        rig.flag_is_cleared().await;
        assert!(rig.desktop.state().sent.is_empty());
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_second_press_hides_then_pauses_then_notes_the_window_then_reads() {
    with(start(), async |rig| {
        rig.ok("the cat");
        rig.press(false);
        rig.review(0).await;
        rig.flag_is_cleared().await;
        let from = rig.events();
        let before = rig.screen.noted.lock().unwrap().len();
        rig.ok("the cat");
        rig.press(true);
        rig.review(from).await;

        let events = rig.screen.events.lock().unwrap();
        let hidden = events[from..].iter().find(|s| closes(&s.event)).unwrap();
        assert!(hidden.noted == before, "noted before the panel was hidden");
        let (at, direct_reads) = rig.screen.noted.lock().unwrap()[before];
        assert!(at >= hidden.now + Duration::from_millis(50), "no pause");
        assert!(direct_reads == 1, "read before the window was noted");
    })
    .await;
}

// ---- The test server, after Retry ----

#[tokio::test(flavor = "current_thread")]
async fn retry_on_a_test_server_still_uses_the_stub_key() {
    let mut start = start();
    start.test_server = true;
    with(start, async |rig| {
        for _ in 0..3 {
            rig.fail(AiError::RateLimited);
        }
        rig.press(false);
        rig.message(0, "OpenRouter didn't answer.").await;
        rig.ok("the cat");
        rig.send(Command::Retry);
        rig.review(0).await;
        assert!(rig.keys.state().reads == 0);
        let state = rig.ai.state();
        assert!(state.requests.len() == 4);
        assert!(state.requests.iter().all(|r| r.key.expose() == STUB_KEY));
    })
    .await;
}

// ---- Late answers and late copies ----

#[tokio::test(flavor = "current_thread")]
async fn an_answer_that_arrives_after_dismiss_is_ignored() {
    with(start(), async |rig| {
        let permits = rig.gate.forget_permits(Semaphore::MAX_PERMITS);
        rig.ok("the cat");
        rig.press(false);
        rig.shows(0, "working", |state| {
            matches!(state, PanelState::Working { .. })
        })
        .await;
        let from = rig.events();
        rig.send(Command::Dismiss { had_keyboard: true });
        rig.closed(from).await;
        rig.gate.add_permits(permits);
        tokio::time::sleep(Duration::from_millis(50)).await;
        let events = rig.screen.events.lock().unwrap();
        assert!(events[from..].iter().all(|s| closes(&s.event)));
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_new_press_leaves_a_change_made_without_our_keyboard() {
    let start = start();
    copy_only(&start, 1500);
    with(start, async |rig| {
        late_copy(rig).await;
        rig.desktop.state().direct = DirectRead::Text("teh dog".into());
        rig.ok("the dog");
        rig.press(false);
        rig.review(0).await;
        assert!(rig.clipboard() == Some("teh cat".into()));
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_late_copy_that_cannot_be_put_back_is_said() {
    for command in [
        Command::MessageClosed { had_keyboard: true },
        Command::Dismiss { had_keyboard: true },
    ] {
        let start = start();
        copy_only(&start, 1500);
        with(start, async |rig| {
            late_copy(rig).await;
            rig.desktop.state().cannot_put_back = true;
            let from = rig.events();
            rig.send(command);
            rig.until("the lost clipboard", |events| {
                events[from..].iter().any(|s| {
                    matches!(&s.event, Event::Show { update, .. }
                        if update.clipboard_lost && update.state == PanelState::Closed)
                })
            })
            .await;
        })
        .await;
    }
}

// ---- A panel that lost the keyboard ----

fn brought(rig: &Rig) -> usize {
    rig.desktop.state().brought_to_front.len()
}

/// An `accept` outside a review does nothing, so once it is handled every earlier command is done.
async fn all_handled(rig: &Rig) {
    rig.accept();
    rig.flag_is_cleared().await;
}

#[tokio::test(flavor = "current_thread")]
async fn dismiss_without_the_keyboard_brings_no_window_forward() {
    with(start(), async |rig| {
        rig.ok("the cat");
        rig.press(false);
        rig.review(0).await;
        rig.flag_is_cleared().await;
        rig.desktop.state().front = Some(Target(2));
        let before = brought(rig);
        let from = rig.events();
        rig.send(Command::Dismiss {
            had_keyboard: false,
        });
        rig.closed(from).await;
        all_handled(rig).await;
        assert!(brought(rig) == before);
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn copy_without_the_keyboard_brings_no_window_forward() {
    with(start(), async |rig| {
        rig.ok("the cat");
        rig.press(false);
        rig.review(0).await;
        rig.flag_is_cleared().await;
        rig.desktop.state().front = Some(Target(2));
        let before = brought(rig);
        let from = rig.events();
        rig.send(Command::Copy {
            had_keyboard: false,
        });
        rig.closed(from).await;
        all_handled(rig).await;
        assert!(rig.clipboard() == Some("the cat".into()));
        assert!(brought(rig) == before);
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn copy_without_the_keyboard_after_a_refused_paste_brings_no_window_forward() {
    with(start(), async |rig| {
        rig.ok("the cat");
        rig.press(false);
        rig.review(0).await;
        rig.flag_is_cleared().await;
        {
            let mut desktop = rig.desktop.state();
            desktop.focus_lost_at_check = Some(desktop.focus_checks + 1);
        }
        let from = rig.events();
        rig.accept();
        rig.shows(from, "not pasted", |state| {
            matches!(state, PanelState::NotPasted { .. })
        })
        .await;
        rig.flag_is_cleared().await;
        // The paste itself brought the window forward, so count from here.
        let before = brought(rig);
        let from = rig.events();
        rig.send(Command::Copy {
            had_keyboard: false,
        });
        rig.closed(from).await;
        all_handled(rig).await;
        assert!(rig.clipboard() == Some("the cat".into()));
        assert!(brought(rig) == before);
    })
    .await;
}

// ---- Retry without a key ----

#[tokio::test(flavor = "current_thread")]
async fn retry_without_a_key_hides_the_panel_and_opens_settings() {
    for error in [None, Some(KeyStoreError::Locked)] {
        with(start(), async |rig| {
            for _ in 0..3 {
                rig.fail(AiError::RateLimited);
            }
            rig.press(false);
            rig.message(0, "OpenRouter didn't answer.").await;
            rig.flag_is_cleared().await;
            {
                let mut keys = rig.keys.state();
                keys.error = error;
                if error.is_none() {
                    keys.key = None;
                }
            }
            let from = rig.events();
            rig.send(Command::Retry);
            rig.until("Settings", |events| {
                events[from..]
                    .iter()
                    .any(|s| matches!(s.event, Event::OpenSettings))
            })
            .await;
            all_handled(rig).await;
            assert!(rig.requests() == 3, "{error:?}");
            let events = rig.screen.events.lock().unwrap();
            assert!(events[from..].iter().any(|s| closes(&s.event)), "{error:?}");
            assert!(
                events[from..]
                    .iter()
                    .all(|s| closes(&s.event) || matches!(s.event, Event::OpenSettings)),
                "{error:?}"
            );
        })
        .await;
    }
}

// ---- A lost clipboard when the new press goes no further ----

#[tokio::test(flavor = "current_thread")]
async fn a_late_copy_lost_on_a_press_that_reads_nothing_is_still_said() {
    for no_key in [false, true] {
        let start = start();
        copy_only(&start, 1500);
        with(start, async |rig| {
            late_copy(rig).await;
            rig.desktop.state().cannot_put_back = true;
            if no_key {
                rig.keys.state().key = None;
            } else {
                rig.desktop.state().front = None;
            }
            let from = rig.events();
            rig.press(true);
            rig.flag_is_cleared().await;
            all_handled(rig).await;
            // The last word on the panel: a later hide would take the line away again.
            let events = rig.screen.events.lock().unwrap();
            let last = events[from..]
                .iter()
                .rev()
                .find(|s| matches!(s.event, Event::Show { .. } | Event::Hide));
            assert!(
                matches!(
                    last.map(|s| &s.event),
                    Some(Event::Show { update, .. }) if update.clipboard_lost
                ),
                "no key: {no_key}"
            );
        })
        .await;
    }
}

// ---- Replace after the panel lost the keyboard ----

fn refused_after_reading_again(state: &PanelState) -> bool {
    matches!(state, PanelState::NotPasted { result, why }
        if result == "the cat" && *why == NotPasted::SelectionChanged)
}

/// "teh cat" is under review, read by the copy that `copy_only` sets up or directly.
async fn reviewed(rig: &Rig) {
    rig.ok("the cat");
    rig.press(false);
    rig.review(0).await;
    rig.flag_is_cleared().await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_panel_that_lost_the_keyboard_pastes_only_over_the_same_text() {
    for (now, pasted) in [
        (DirectRead::Text("teh cat".into()), true),
        (DirectRead::Text("teh cat ".into()), false),
        (DirectRead::Text("another".into()), false),
        (DirectRead::Text(" ".into()), false),
        (DirectRead::Password, false),
        // Then a copy, which nothing answers.
        (DirectRead::Unavailable, false),
    ] {
        with(start(), async |rig| {
            reviewed(rig).await;
            rig.desktop.state().direct = now;
            let from = rig.events();
            rig.accept_after_losing_the_keyboard();
            rig.flag_is_cleared().await;
            {
                let state = rig.desktop.state();
                assert_eq!(state.direct_reads, 2);
                assert_eq!(state.brought_to_front.first(), Some(&TARGET));
                assert_eq!(state.text().as_deref(), Some("old"));
                assert_eq!(state.pasted.len(), usize::from(pasted));
            }
            if !pasted {
                rig.shows(from, "refused", refused_after_reading_again)
                    .await;
            }
        })
        .await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_panel_that_kept_the_keyboard_pastes_without_reading_again() {
    with(start(), async |rig| {
        reviewed(rig).await;
        rig.desktop.state().direct = DirectRead::Text("another".into());
        rig.accept();
        rig.flag_is_cleared().await;
        let state = rig.desktop.state();
        assert_eq!((state.direct_reads, state.pasted.len()), (1, 1));
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn reading_again_by_a_copy_keeps_the_clipboard() {
    for (now, pasted) in [("teh cat", true), ("another", false)] {
        let start = start();
        copy_only(&start, 20);
        with(start, async |rig| {
            reviewed(rig).await;
            rig.desktop.state().after_copy = vec![(Duration::from_millis(20), Contents::text(now))];
            rig.accept_after_losing_the_keyboard();
            rig.flag_is_cleared().await;
            let state = rig.desktop.state();
            let copies = state.sent.iter().filter(|c| **c == Chord::Copy).count();
            assert_eq!((copies, state.pasted.len()), (2, usize::from(pasted)));
            assert_eq!(state.text().as_deref(), Some("old"));
        })
        .await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_box_that_cannot_be_read_again_gets_no_paste() {
    type Change = fn(&mut support::desktop::DesktopState);
    let changes: [(Change, NotPasted); 4] = [
        (
            |d| d.access = Access::NoPermission,
            NotPasted::SelectionChanged,
        ),
        (|d| d.cannot_save = true, NotPasted::ClipboardUnsafe),
        (
            |d| d.keys_held_until = Duration::from_secs(100),
            NotPasted::SelectionChanged,
        ),
        (
            |d| d.focus_lost_at_check = Some(d.focus_checks + 1),
            NotPasted::SelectionChanged,
        ),
    ];
    for (change, wanted) in changes {
        let start = start();
        copy_only(&start, 20);
        with(start, async |rig| {
            reviewed(rig).await;
            change(&mut rig.desktop.state());
            let from = rig.events();
            rig.accept_after_losing_the_keyboard();
            rig.shows(
                from,
                "refused",
                |s| matches!(s, PanelState::NotPasted { why, .. } if *why == wanted),
            )
            .await;
            assert!(rig.desktop.state().pasted.is_empty());
        })
        .await;
    }
}

/// What the window thread does two seconds after the refusal.
async fn two_seconds_later(rig: &Rig, had_keyboard: bool) {
    rig.in_use.store(true, Ordering::SeqCst);
    rig.send(Command::LookForLateCopy { had_keyboard });
    rig.flag_is_cleared().await;
}

/// The copy of the second read is answered only while the refused panel is open.
#[tokio::test(flavor = "current_thread")]
async fn a_late_answer_to_the_second_copy_is_put_back_but_what_the_person_copied_stays() {
    for (copied, had_keyboard, wanted) in [
        (None, true, "old"),
        // Then it may be the person's own copy, made elsewhere.
        (None, false, "late"),
        (Some(Command::Copy { had_keyboard: true }), true, "the cat"),
        (Some(Command::PartCopied), true, "the"),
    ] {
        let start = start();
        copy_only(&start, 20);
        with(start, async |rig| {
            refused_unanswered(rig).await;
            rig.desktop.state().write(Contents::text("late"));
            if let Some(command) = copied {
                if command == Command::PartCopied {
                    assert!(copy_kept(&rig.desktop, &rig.in_use, "the"));
                }
                rig.send(command);
            }
            two_seconds_later(rig, had_keyboard).await;
            assert_eq!(rig.clipboard().as_deref(), Some(wanted));
        })
        .await;
    }
}

/// It is looked for once, and by then never again: not later, not at Esc, not at the next press.
#[tokio::test(flavor = "current_thread")]
async fn after_the_look_or_the_end_of_the_refused_panel_the_clipboard_is_left_alone() {
    let esc = Command::Dismiss { had_keyboard: true };
    for (looked, end) in [
        (true, None),
        (true, Some(esc)),
        (false, Some(esc)),
        (false, None),
    ] {
        let start = start();
        copy_only(&start, 20);
        with(start, async |rig| {
            refused_unanswered(rig).await;
            if looked {
                two_seconds_later(rig, true).await;
            }
            rig.desktop.state().write(Contents::text("new"));
            if let Some(command) = end {
                let from = rig.events();
                rig.send(command);
                rig.closed(from).await;
            } else if !looked {
                // A new press, with nothing selected, which reads by a Copy again.
                let from = rig.events();
                rig.press(true);
                rig.shows(from, "nothing selected", |state| {
                    matches!(state, PanelState::Failed(_))
                })
                .await;
                rig.flag_is_cleared().await;
            }
            two_seconds_later(rig, true).await;
            assert_eq!(rig.clipboard().as_deref(), Some("new"), "{looked} {end:?}");
        })
        .await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_clipboard_that_the_late_answer_took_for_good_is_said_beside_the_result() {
    let start = start();
    copy_only(&start, 20);
    with(start, async |rig| {
        refused_unanswered(rig).await;
        {
            let mut desktop = rig.desktop.state();
            desktop.cannot_put_back = true;
            desktop.write(Contents::text("late"));
        }
        let from = rig.events();
        two_seconds_later(rig, true).await;
        rig.until("the lost clipboard", |events| {
            events[from..].iter().any(|s| {
                matches!(&s.event, Event::Show { update, .. }
                    if update.clipboard_lost && refused_after_reading_again(&update.state))
            })
        })
        .await;
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_clipboard_lost_by_the_second_read_is_said() {
    let start = start();
    copy_only(&start, 20);
    with(start, async |rig| {
        reviewed(rig).await;
        {
            let mut desktop = rig.desktop.state();
            desktop.cannot_put_back = true;
            desktop.after_copy = vec![(Duration::from_millis(20), Contents::text("another"))];
        }
        let from = rig.events();
        rig.accept_after_losing_the_keyboard();
        rig.until("the lost clipboard", |events| {
            events[from..]
                .iter()
                .any(|s| matches!(&s.event, Event::Show { update, .. } if update.clipboard_lost))
        })
        .await;
    })
    .await;
}

/// Refused after a second Copy that nothing answered, in a copy-only app.
async fn refused_unanswered(rig: &Rig) {
    reviewed(rig).await;
    rig.desktop.state().after_copy.clear();
    let from = rig.events();
    rig.accept_after_losing_the_keyboard();
    rig.shows(from, "refused", refused_after_reading_again)
        .await;
    rig.flag_is_cleared().await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_part_copied_from_the_refused_panel_stays() {
    let start = start();
    copy_only(&start, 20);
    with(start, async |rig| {
        refused_unanswered(rig).await;
        // Cmd+C on selected words, exactly as app/panel.rs `text` does it.
        assert!(copy_kept(&rig.desktop, &rig.in_use, "the"));
        let from = rig.events();
        rig.send(Command::Dismiss { had_keyboard: true });
        rig.closed(from).await;
        all_handled(rig).await;
        assert_eq!(rig.clipboard().as_deref(), Some("the"));
    })
    .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_cleared_password_does_not_come_back() {
    let start = start();
    copy_only(&start, 20);
    start.desktop.state().clipboard.secret = true;
    with(start, async |rig| {
        refused_unanswered(rig).await;
        // The password manager clears the clipboard, as it does after a minute or so.
        rig.desktop.state().write(Contents::default());
        let from = rig.events();
        rig.send(Command::Dismiss { had_keyboard: true });
        rig.closed(from).await;
        all_handled(rig).await;
        assert_eq!(rig.clipboard(), None);
    })
    .await;
}

// ---- A crash of the worker ----

/// Runs a fix with the worker in a thread of its own, as in the app. `on_send` crashes it.
fn crash(start: &Start, on_send: impl Fn(&FakeDesktop, Chord) + Send + 'static) {
    let ai = FakeAi::default();
    ai.reply(&["the cat"], Some(Ok(())));
    let (commands, receiver) = unbounded_channel();
    let in_use = Arc::new(AtomicBool::new(true));
    let fake = start.desktop.clone();
    let setup = Setup {
        desktop: Box::new(Watched {
            fake: fake.clone(),
            on_send: Box::new(move |chord| on_send(&fake, chord)),
            noted: Noted::default(),
        }),
        ai,
        keys: start.keys.clone(),
        screen: Recorder {
            events: Arc::default(),
            desktop: start.desktop.clone(),
            noted: Noted::default(),
        },
        test_server: false,
        in_use: in_use.clone(),
        retry_pause: Duration::ZERO,
        models: start.models.clone(),
        library: Box::new(BuiltIns),
        keeper: Box::new(KeepNothing),
    };
    let worker = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(run(setup, receiver));
    });
    let _ = commands.send(Command::Shortcut {
        had_keyboard: false,
        has_keyboard: false,
        command: Some(proofread().id),
    });
    // The first ones may come before the review is there.
    for _ in 0..500 {
        if worker.is_finished() {
            break;
        }
        let _ = commands.send(Command::Accept { had_keyboard: true });
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(worker.join().is_err(), "the worker did not crash");
    assert!(!in_use.load(Ordering::SeqCst));
}

#[test]
fn a_crash_in_a_paste_puts_the_clipboard_back() {
    let start = start();
    crash(&start, |_, chord| assert!(chord != Chord::Paste));
    let state = start.desktop.state();
    assert_eq!(state.text().as_deref(), Some("old"));
    // The keys may have gone out, and the app reads the clipboard some time after them.
    assert!(state.now >= Duration::from_millis(600));
}

#[test]
fn a_crash_in_a_read_puts_the_clipboard_back() {
    let start = start();
    copy_only(&start, 20);
    crash(&start, |fake, _| {
        fake.state().write(Contents::text("teh cat"));
        panic!("a test crashes here");
    });
    assert_eq!(start.desktop.state().text().as_deref(), Some("old"));
}

#[test]
fn after_a_crash_nothing_newer_is_replaced_and_no_password_goes_back() {
    let newer = start();
    crash(&newer, |fake, chord| {
        if chord == Chord::Paste {
            fake.state().write(Contents::text("newer"));
            panic!("a test crashes here");
        }
    });
    assert_eq!(newer.desktop.state().text().as_deref(), Some("newer"));

    let secret = start();
    secret.desktop.state().clipboard.secret = true;
    crash(&secret, |_, chord| assert!(chord != Chord::Paste));
    assert_eq!(secret.desktop.state().text().as_deref(), Some("the cat"));
}
