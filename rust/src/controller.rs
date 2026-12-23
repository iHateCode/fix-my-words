//! Joins reading, fixing and pasting. It runs on the worker thread, over the three traits, and asks the
//! window thread for what it needs through `Screen`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;

use crate::core::commands::{CommandId, CommandList, FixCommand};
use crate::core::{endpoint, failure, resources, session};
use crate::platform::Desktop;
use crate::store::Kept;
use crate::text_flow;
use crate::types::*;

/// What the window thread tells the worker. `had_keyboard` is whether the panel or message that this
/// command closes had the keyboard the whole time it was showing; false if there was none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    /// `command` None: the main shortcut, so show the list first.
    /// `has_keyboard`: the panel has the keyboard at the moment of the press.
    Shortcut {
        had_keyboard: bool,
        has_keyboard: bool,
        command: Option<CommandId>,
    },
    Pick(CommandId),
    /// The Replace button; only for a review on the screen.
    Accept {
        had_keyboard: bool,
    },
    /// The answer to `accept_if_kept`; only for that instant result.
    AcceptInstant {
        number: u64,
        had_keyboard: bool,
    },
    Copy {
        had_keyboard: bool,
    },
    Retry,
    Dismiss {
        had_keyboard: bool,
    },
    MessageClosed {
        had_keyboard: bool,
    },
    Quit {
        had_keyboard: bool,
    },
}

/// What the worker asks of the window thread. Calls return at once.
pub trait Screen {
    /// Also used to update a visible panel.
    fn show(&self, update: PanelUpdate, anchor: Rect, take_keyboard: bool);
    fn hide(&self);
    /// An instant result is ready. Draws nothing. The window thread answers with `AcceptInstant`.
    /// Each instant result gets a new number.
    fn accept_if_kept(&self, number: u64);
    /// Gives the keyboard to the panel that is open.
    fn focus_panel(&self);
    fn open_settings(&self);
    /// The worker's last act.
    fn quit(&self);
}

pub struct Setup<A, K, S> {
    pub desktop: Box<dyn Desktop>,
    pub ai: A,
    pub keys: K,
    pub screen: S,
    /// True: use the stub key and never open `keys`.
    pub test_server: bool,
    /// The "clipboard in use" flag. The window thread sets it; only this side clears it.
    pub in_use: Arc<AtomicBool>,
    pub retry_pause: Duration,
    /// The models chosen in Settings. Read when a fix starts.
    pub models: Arc<Mutex<Models>>,
    pub library: Box<dyn Library>,
    pub keeper: Box<dyn Keeper>,
}

/// Where the commands come from.
pub trait Library: Send {
    /// Read fresh at each press.
    fn commands(&self) -> Vec<FixCommand>;
}

impl Library for Arc<Kept<CommandList>> {
    fn commands(&self) -> Vec<FixCommand> {
        self.get().0
    }
}

/// Where the fixes go that the person used.
pub trait Keeper: Send {
    /// `original` is the whole selection, edge spaces included.
    fn add(&self, command_name: &str, original: &str, result: &str);
}

/// Until there is a history.
pub struct KeepNothing;

impl Keeper for KeepNothing {
    fn add(&self, _command_name: &str, _original: &str, _result: &str) {}
}

/// Returns after `Quit`, or when the sender is dropped.
pub async fn run<A: Ai, K: KeyStore, S: Screen>(
    setup: Setup<A, K, S>,
    mut commands: UnboundedReceiver<Command>,
) {
    let mut worker = Worker { setup, open: None };
    let mut next = None;
    loop {
        let command = match next.take() {
            Some(command) => command,
            None => match commands.recv().await {
                Some(command) => command,
                None => break,
            },
        };
        match command {
            Command::Shortcut { had_keyboard, .. } => {
                let job = {
                    let _free = Free(worker.setup.in_use.clone());
                    worker.shortcut(had_keyboard)
                };
                if let Some(job) = job {
                    next = worker.fix(job, &mut commands).await;
                }
            }
            Command::Accept { .. } => {
                let _free = Free(worker.setup.in_use.clone());
                worker.accept();
            }
            Command::Pick(_) => todo!(),
            Command::AcceptInstant { .. } => todo!(),
            Command::Copy { had_keyboard } => worker.copy(had_keyboard),
            Command::Retry => {
                if let Some(job) = worker.retry_job() {
                    next = worker.fix(job, &mut commands).await;
                }
            }
            Command::Dismiss { had_keyboard } => worker.dismiss(had_keyboard),
            Command::MessageClosed { had_keyboard } => worker.message_closed(had_keyboard),
            Command::Quit { had_keyboard } => {
                worker.settle(had_keyboard);
                worker.setup.screen.quit();
                break;
            }
        }
    }
}

/// Clears the "clipboard in use" flag when dropped, so that no path can leave it set.
struct Free(Arc<AtomicBool>);
impl Drop for Free {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// The panel that is open, if any.
struct Open {
    target: Target,
    anchor: Rect,
    clipboard_lost: bool,
    shown: Shown,
}

enum Shown {
    Working,
    Review {
        result: String,
    },
    NotPasted {
        result: String,
    },
    /// A failure with a button. `selection` is there for Retry.
    Failed {
        selection: String,
    },
    /// Closes by itself.
    Message,
    /// "Select some text first." after a Copy that nothing answered.
    Unanswered(UnansweredCopy),
}

struct Worker<A, K, S> {
    setup: Setup<A, K, S>,
    open: Option<Open>,
}

impl<A: Ai, K: KeyStore, S: Screen> Worker<A, K, S> {
    fn show(&self, state: PanelState, take_keyboard: bool) {
        if let Some(open) = &self.open {
            let update = PanelUpdate {
                state,
                clipboard_lost: open.clipboard_lost,
                title: "Proofread".into(),
            };
            self.setup.screen.show(update, open.anchor, take_keyboard);
        }
    }

    /// Forgets the open panel. If it holds an unanswered Copy, this checks it, once. False only when
    /// putting the clipboard back failed.
    fn settle(&mut self, had_keyboard: bool) -> bool {
        match self.open.take().map(|open| open.shown) {
            Some(Shown::Unanswered(copy)) => {
                text_flow::settle_unanswered(&*self.setup.desktop, copy, had_keyboard)
            }
            _ => true,
        }
    }

    fn key(&self) -> Option<ApiKey> {
        if self.setup.test_server {
            ApiKey::new(endpoint::STUB_KEY)
        } else {
            self.setup.keys.read().ok().flatten()
        }
    }

    fn job(&self, key: ApiKey, selection: String, quiet_retry: bool) -> FixJob {
        FixJob {
            key: Some(key),
            selection,
            instruction: resources::proofread_instruction(),
            models: self
                .setup
                .models
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            quiet_retry,
            retry_pause: self.setup.retry_pause,
        }
    }

    /// Reads the selection and opens the panel. Returns the fix to run, if there is one.
    fn shortcut(&mut self, had_keyboard: bool) -> Option<FixJob> {
        let previous = self.open.as_ref().map(|open| open.target);
        let put_back = self.settle(had_keyboard);
        // A lost clipboard is said even when this press opens no panel of its own.
        let lost = previous.filter(|_| !put_back);
        self.setup.screen.hide();
        // With no key, or a key store that cannot be read, Settings says so. Nothing is read.
        let Some(key) = self.key() else {
            if let Some(previous) = lost {
                self.show_lost(previous);
            }
            self.setup.screen.open_settings();
            return None;
        };
        self.setup.desktop.pause(Duration::from_millis(50));
        let Some(target) = self.setup.desktop.front_target() else {
            if let Some(previous) = lost {
                self.show_lost(previous);
            }
            return None;
        };
        let desktop = &*self.setup.desktop;
        let outcome = text_flow::read_selection(desktop, target);
        let mut open = Open {
            target,
            anchor: desktop.anchor(target),
            clipboard_lost: !put_back || !outcome.clipboard_back,
            shown: Shown::Message,
        };
        let state = match outcome.result {
            ReadResult::Text(selection) => {
                open.shown = Shown::Working;
                self.open = Some(open);
                self.show(
                    PanelState::Working {
                        partial: String::new(),
                    },
                    true,
                );
                return Some(self.job(key, selection, true));
            }
            ReadResult::NothingSelected { unanswered } => {
                if let Some(copy) = unanswered {
                    open.shown = Shown::Unanswered(copy);
                }
                PanelState::Failed(failure::nothing_selected())
            }
            ReadResult::NoAccess(_) => {
                let failure = failure::no_access();
                if failure.button.is_some() {
                    open.shown = Shown::Failed {
                        selection: String::new(),
                    };
                }
                PanelState::Failed(failure)
            }
            ReadResult::ClipboardUnsafe => PanelState::ClipboardUnsafe,
        };
        self.open = Some(open);
        self.show(state, true);
        None
    }

    /// Runs one fix, still listening. Returns the command that ended it early.
    async fn fix(
        &mut self,
        job: FixJob,
        commands: &mut UnboundedReceiver<Command>,
    ) -> Option<Command> {
        let open = self.open.as_ref()?;
        let (anchor, clipboard_lost) = (open.anchor, open.clipboard_lost);
        let screen = &self.setup.screen;
        let mut on_partial = |partial: &str| {
            let state = PanelState::Working {
                partial: partial.to_string(),
            };
            let update = PanelUpdate {
                state,
                clipboard_lost,
                title: "Proofread".into(),
            };
            screen.show(update, anchor, true);
        };
        let state = {
            let answer = session::run(&self.setup.ai, &job, &mut on_partial);
            tokio::pin!(answer);
            loop {
                tokio::select! {
                    // A waiting command wins over an answer that is ready, so a late answer is ignored.
                    biased;
                    command = commands.recv() => match command {
                        Some(
                            command @ (Command::Shortcut { .. }
                            | Command::Dismiss { .. }
                            | Command::Quit { .. }),
                        ) => return Some(command),
                        Some(Command::Accept { .. }) => {
                            self.setup.in_use.store(false, Ordering::SeqCst);
                        }
                        Some(_) => {}
                        None => return None,
                    },
                    state = &mut answer => break state,
                }
            }
        };
        let selection = job.selection;
        let shown = match &state {
            PanelState::Review { result, .. } => Shown::Review {
                result: result.clone(),
            },
            PanelState::Failed(failure) if failure.button.is_some() => Shown::Failed { selection },
            _ => Shown::Message,
        };
        if let Some(open) = &mut self.open {
            open.shown = shown;
        }
        self.show(state, true);
        None
    }

    fn retry_job(&mut self) -> Option<FixJob> {
        let selection = match &self.open.as_ref()?.shown {
            Shown::Failed { selection } if !selection.is_empty() => selection.clone(),
            _ => return None,
        };
        let Some(key) = self.key() else {
            self.open = None;
            self.setup.screen.hide();
            self.setup.screen.open_settings();
            return None;
        };
        self.open.as_mut()?.shown = Shown::Working;
        Some(self.job(key, selection, false))
    }

    fn accept(&mut self) {
        let Some(open) = &mut self.open else { return };
        let Shown::Review { result, .. } = &open.shown else {
            return;
        };
        let result = result.clone();
        self.setup.screen.hide();
        let outcome = text_flow::paste(&*self.setup.desktop, open.target, &result);
        open.clipboard_lost = !outcome.clipboard_back;
        let (state, take_keyboard) = match outcome.result {
            PasteResult::Pasted if outcome.clipboard_back => {
                self.open = None;
                return;
            }
            PasteResult::Pasted => {
                open.shown = Shown::Message;
                (PanelState::Closed, false)
            }
            PasteResult::Refused(why) => {
                open.shown = Shown::NotPasted {
                    result: result.clone(),
                };
                // After a changed target the person is typing elsewhere: a stray Esc must not discard.
                (
                    PanelState::NotPasted { result, why },
                    why != NotPasted::TargetChanged,
                )
            }
            PasteResult::MayHavePasted => {
                open.shown = Shown::Message;
                (PanelState::MayHavePasted, false)
            }
        };
        self.show(state, take_keyboard);
    }

    fn copy(&mut self, had_keyboard: bool) {
        let Some(open) = &self.open else { return };
        let (Shown::Review { result, .. } | Shown::NotPasted { result }) = &open.shown else {
            return;
        };
        // A busy clipboard leaves the panel open, so the person can press Copy again.
        if self.setup.desktop.set_clipboard_text(result, false).is_ok() {
            let target = open.target;
            self.open = None;
            self.setup.screen.hide();
            self.give_back(target, had_keyboard);
        }
    }

    /// Only a panel that kept the keyboard has it to give back. Otherwise the person has moved on, and
    /// bringing the old window forward would put their typing over the old selection.
    fn give_back(&self, target: Target, had_keyboard: bool) {
        if had_keyboard {
            self.setup.desktop.bring_to_front(target);
        }
    }

    fn dismiss(&mut self, had_keyboard: bool) {
        let Some(target) = self.open.as_ref().map(|open| open.target) else {
            return;
        };
        let put_back = self.settle(had_keyboard);
        self.setup.screen.hide();
        self.give_back(target, had_keyboard);
        if !put_back {
            self.show_lost(target);
        }
    }

    /// A message closed by itself. A late one must not close a panel that waits for the person.
    fn message_closed(&mut self, had_keyboard: bool) {
        let Some(open) = &self.open else { return };
        if !matches!(open.shown, Shown::Message | Shown::Unanswered(_)) {
            return;
        }
        let target = open.target;
        let put_back = self.settle(had_keyboard);
        self.setup.screen.hide();
        self.give_back(target, had_keyboard);
        if !put_back {
            self.show_lost(target);
        }
    }

    /// "Your clipboard couldn't be put back.", alone.
    fn show_lost(&mut self, target: Target) {
        self.open = Some(Open {
            target,
            anchor: self.setup.desktop.anchor(target),
            clipboard_lost: true,
            shown: Shown::Message,
        });
        self.show(PanelState::Closed, false);
    }
}
