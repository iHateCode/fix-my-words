//! The worker in a thread of its own, as in the app, over the fake desktop. A test sends the commands that the
//! window thread sends, and looks at the desktop and at what the worker asked of the screen.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use fix_my_words_poc::controller::{Command, Keeper, Library, Screen, Setup, run};
use fix_my_words_poc::core::commands::{CommandId, FixCommand, built_in};
use fix_my_words_poc::core::resources;
use fix_my_words_poc::platform::Desktop;
use fix_my_words_poc::types::*;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

#[path = "../support/ai.rs"]
pub mod ai;
#[path = "../support/desktop.rs"]
pub mod desktop;
#[path = "../support/key_store.rs"]
pub mod key_store;

use ai::FakeAi;
use desktop::{Contents, FakeDesktop};
use key_store::FakeKeyStore;

/// What the text box holds at the start, and what the AI makes of it.
pub const SELECTED: &str = "teh cat";
pub const RESULT: &str = "the cat";

pub enum Event {
    Show {
        state: PanelState,
        clipboard_lost: bool,
    },
    Hide,
    AcceptIfKept(u64),
    FocusPanel,
    OpenSettings,
}

pub type Events = Arc<Mutex<Vec<Event>>>;

#[derive(Clone)]
struct Recorder(Events);

impl Recorder {
    fn record(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

impl Screen for Recorder {
    fn show(&self, update: PanelUpdate, _anchor: Rect, _take_keyboard: bool) {
        self.record(Event::Show {
            state: update.state,
            clipboard_lost: update.clipboard_lost,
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
    fn quit(&self) {}
}

/// Where the worker can be made to do something, or to crash.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum At {
    ReadDirect,
    /// Before the system takes the keys.
    Keys(Chord),
    /// The first look at the clipboard's text, which in a read comes after the app has copied.
    ClipboardText,
    /// The wait after Paste, so the keys have arrived.
    AfterPaste,
}

type Act = Box<dyn FnOnce(&FakeDesktop) + Send>;

/// The fake desktop, with one thing to do at one place, once.
struct Probe {
    fake: FakeDesktop,
    fault: Arc<Mutex<Option<(At, Act)>>>,
    events: Events,
    /// For each key press: the chord, how often the target had been brought to the front, and whether the
    /// last thing asked of the screen about the panel left it hidden.
    keys: Arc<Mutex<Vec<(Chord, usize, bool)>>>,
}

impl Probe {
    fn here(&self, at: At) {
        let act = {
            let mut fault = self.fault.lock().unwrap();
            match &*fault {
                Some((wanted, _)) if *wanted == at => fault.take(),
                _ => None,
            }
        };
        if let Some((_, act)) = act {
            act(&self.fake);
        }
    }
}

impl Desktop for Probe {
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
        self.here(At::ReadDirect);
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
        let hidden = self
            .events
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find_map(|event| match event {
                Event::Hide => Some(true),
                Event::Show { .. } => Some(false),
                _ => None,
            });
        let brought = self.fake.state().brought_to_front.len();
        self.keys
            .lock()
            .unwrap()
            .push((chord, brought, hidden == Some(true)));
        self.here(At::Keys(chord));
        self.fake.send(chord)
    }
    fn clipboard_count(&self) -> u64 {
        self.fake.clipboard_count()
    }
    fn save_clipboard(&self) -> Saved {
        self.fake.save_clipboard()
    }
    fn clipboard_text(&self) -> Result<Option<String>, Busy> {
        self.here(At::ClipboardText);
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
        // The only long single pause is the one after Paste.
        if time >= Duration::from_millis(500) {
            self.here(At::AfterPaste);
        }
        self.fake.pause(time)
    }
}

/// The AI fake, which can crash in place of an answer.
struct Crashing {
    fake: FakeAi,
    crash: Arc<AtomicBool>,
}

impl Ai for Crashing {
    async fn fix(&self, ask: Ask<'_>, on_piece: &mut dyn FnMut(&str)) -> Result<(), AiError> {
        assert!(!self.crash.load(Ordering::SeqCst), "made to crash");
        self.fake.fix(ask, on_piece).await
    }
}

struct BuiltIns;
impl Library for BuiltIns {
    fn commands(&self) -> Vec<FixCommand> {
        let mut commands = built_in();
        commands[INSTANT].apply_instantly = true;
        commands
    }
}

/// (original, result) of each fix given to the history.
pub type Kept = Arc<Mutex<Vec<(String, String)>>>;

struct Keep(Kept);
impl Keeper for Keep {
    fn add(&self, _command_name: &str, original: &str, result: &str) {
        self.0
            .lock()
            .unwrap()
            .push((original.into(), result.into()));
    }
}

/// The one command here that applies instantly.
pub const INSTANT: usize = 2;

/// Proofread and one other command.
pub fn command(number: usize) -> CommandId {
    built_in()[number].id
}

pub struct Rig {
    pub desktop: FakeDesktop,
    pub ai: FakeAi,
    pub keys: FakeKeyStore,
    pub events: Events,
    pub kept: Kept,
    pub in_use: Arc<AtomicBool>,
    pub crash_request: Arc<AtomicBool>,
    pub chords: Arc<Mutex<Vec<(Chord, usize, bool)>>>,
    fault: Arc<Mutex<Option<(At, Act)>>>,
    commands: Option<UnboundedSender<Command>>,
    worker: Option<JoinHandle<()>>,
}

impl Rig {
    pub fn new() -> Rig {
        let desktop = FakeDesktop::new();
        desktop.state().clipboard = Contents::text("old");
        let keys = FakeKeyStore::default();
        keys.state().key = ApiKey::new("sk-test-saved");
        let ai = FakeAi::default();
        let events = Events::default();
        let kept = Kept::default();
        let in_use = Arc::new(AtomicBool::new(false));
        let crash_request = Arc::new(AtomicBool::new(false));
        let chords = Arc::new(Mutex::default());
        let fault = Arc::new(Mutex::new(None));
        let (commands, receiver) = unbounded_channel();
        let setup = Setup {
            desktop: Box::new(Probe {
                fake: desktop.clone(),
                fault: fault.clone(),
                events: events.clone(),
                keys: Arc::clone(&chords),
            }),
            ai: Crashing {
                fake: ai.clone(),
                crash: crash_request.clone(),
            },
            keys: keys.clone(),
            screen: Recorder(events.clone()),
            test_server: false,
            in_use: in_use.clone(),
            retry_pause: Duration::ZERO,
            models: Arc::new(Mutex::new(resources::models())),
            library: Box::new(BuiltIns),
            keeper: Box::new(Keep(kept.clone())),
        };
        let worker = std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(run(setup, receiver));
        });
        Rig {
            desktop,
            ai,
            keys,
            events,
            kept,
            in_use,
            crash_request,
            chords,
            fault,
            commands: Some(commands),
            worker: Some(worker),
        }
    }

    pub fn at(&self, at: At, act: impl FnOnce(&FakeDesktop) + Send + 'static) {
        *self.fault.lock().unwrap() = Some((at, Box::new(act)));
    }

    pub fn crash_at(&self, at: At) {
        self.at(at, |_| panic!("made to crash"));
    }

    /// False once the worker has gone.
    pub fn send(&self, command: Command) -> bool {
        self.commands.as_ref().unwrap().send(command).is_ok()
    }

    fn wait(&self, what: &str, done: impl Fn() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "timed out waiting for {what}"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    pub fn len(&self) -> usize {
        self.events.lock().unwrap().len()
    }

    /// Waits until the worker has handled everything sent so far. An answer about no instant result does
    /// nothing but clear the flag.
    pub fn settled(&self) {
        self.in_use.store(true, Ordering::SeqCst);
        assert!(self.send(Command::AcceptInstant {
            number: 0,
            had_keyboard: true,
        }));
        self.wait("the flag", || !self.in_use.load(Ordering::SeqCst));
    }

    /// As the window thread does it: the flag first, then the command.
    pub fn exclusive(&self, command: Command) {
        self.in_use.store(true, Ordering::SeqCst);
        assert!(self.send(command), "the worker has ended");
    }

    /// A shortcut. `number` None: the main one. `has`: the panel has the keyboard now and has had it.
    pub fn press(&self, number: Option<usize>, has: bool) {
        self.exclusive(Command::Shortcut {
            had_keyboard: false,
            has_keyboard: has,
            command: number.map(command),
        });
    }

    pub fn shows(&self, from: usize, what: &str, wanted: impl Fn(&PanelState) -> bool) {
        self.wait(what, || {
            self.events.lock().unwrap()[from..]
                .iter()
                .any(|event| matches!(event, Event::Show { state, .. } if wanted(state)))
        });
    }

    /// Proofread on the selection, up to its review.
    pub fn review(&self) {
        let from = self.len();
        self.ai.reply(&[RESULT], Some(Ok(())));
        self.press(Some(0), false);
        self.shows(from, "a review", |state| {
            matches!(state, PanelState::Review { .. })
        });
        self.settled();
    }

    /// Replace, and everything it leads to.
    pub fn replace(&self, had_keyboard: bool) {
        self.exclusive(Command::Accept { had_keyboard });
        self.settled();
    }

    /// A review, then a Replace that is refused because the text box changed. The box is good again after it.
    pub fn refused(&self) {
        self.review();
        let next = self.desktop.state().focus_checks + 1;
        self.desktop.state().focus_lost_at_check = Some(next);
        self.replace(true);
        self.desktop.state().focus_lost_at_check = None;
        assert_eq!(self.refusals(0), 1, "no refused panel");
    }

    /// How many refused panels that hold the result were shown from event `from` on.
    pub fn refusals(&self, from: usize) -> usize {
        self.count(from, |event| {
            matches!(event, Event::Show { state: PanelState::NotPasted { result, .. }, .. }
                if result == RESULT)
        })
    }

    pub fn count(&self, from: usize, wanted: impl Fn(&Event) -> bool) -> usize {
        self.events.lock().unwrap()[from..]
            .iter()
            .filter(|event| wanted(event))
            .count()
    }

    pub fn requests(&self) -> usize {
        self.ai.state().requests.len()
    }

    pub fn pasted(&self) -> Vec<Option<String>> {
        self.desktop.state().pasted.clone()
    }

    pub fn clipboard(&self) -> Option<String> {
        self.desktop.state().text()
    }

    /// Ends the worker's thread, however it is, so that nothing is still running when the test looks.
    pub fn end(&mut self) {
        self.commands.take();
        if let Some(worker) = self.worker.take() {
            self.wait("the worker's end", || worker.is_finished());
            let _ = worker.join();
        }
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.end();
        }
    }
}
