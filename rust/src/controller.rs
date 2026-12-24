//! Joins reading, fixing and pasting. It runs on the worker thread, over the three traits, and asks the
//! window thread for what it needs through `Screen`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;

use crate::core::commands::{CommandId, CommandList, FixCommand, shown_name};
use crate::core::{endpoint, failure, session};
use crate::log::{self, Safe, step};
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
    /// The person has copied a selected part of the panel.
    PartCopied,
    /// A refused panel has been open for two seconds: time to look for a late answer to our own Copy.
    LookForLateCopy {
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
    /// The "clipboard in use" flag. The window thread sets it; only this side clears it, apart from
    /// `history::copy_kept`, which sets and clears it around its own write.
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
    let mut worker = Worker {
        setup,
        open: None,
        instant_results: 0,
    };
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
            Command::Shortcut {
                had_keyboard,
                has_keyboard,
                command,
            } => {
                let job = {
                    let _free = Free(worker.setup.in_use.clone());
                    worker.shortcut(had_keyboard, has_keyboard, command)
                };
                if let Some(job) = job {
                    next = worker.fix(job, &mut commands).await;
                }
            }
            Command::Accept { had_keyboard } => {
                let _free = Free(worker.setup.in_use.clone());
                worker.accept(had_keyboard);
            }
            Command::Pick(id) => {
                if let Some(job) = worker.pick(id) {
                    next = worker.fix(job, &mut commands).await;
                }
            }
            Command::AcceptInstant {
                number,
                had_keyboard,
            } => {
                let _free = Free(worker.setup.in_use.clone());
                worker.accept_instant(number, had_keyboard);
            }
            Command::Copy { had_keyboard } => worker.copy(had_keyboard),
            Command::PartCopied => {
                worker.late_copy();
            }
            Command::LookForLateCopy { had_keyboard } => {
                let _free = Free(worker.setup.in_use.clone());
                worker.look_for_late_copy(had_keyboard);
            }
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

/// For the log.
fn why_name(why: NotPasted) -> &'static str {
    match why {
        NotPasted::TargetChanged => "target_changed",
        NotPasted::LostKeyboard => "lost_keyboard",
        NotPasted::SelectionChanged => "selection_changed",
        NotPasted::KeysHeld => "keys_held",
        NotPasted::KeysRefused => "keys_refused",
        NotPasted::ClipboardUnsafe => "clipboard_unsafe",
    }
}

/// The panel that is open, if any.
struct Open {
    target: Target,
    anchor: Rect,
    clipboard_lost: bool,
    /// The whole selection, edge spaces included. Empty if none was read.
    selection: String,
    /// The command as it was when picked, so that Retry runs the same one, even if it was edited since.
    command: Option<FixCommand>,
    shown: Shown,
}

enum Shown {
    List {
        commands: Vec<FixCommand>,
    },
    Working,
    Review {
        result: String,
    },
    /// The result of a command that applies instantly, until the window thread has said whether the panel
    /// kept the keyboard. The panel still shows "Working…".
    Instant {
        number: u64,
        result: String,
    },
    NotPasted {
        result: String,
        /// The shortcut has already given this panel the keyboard once.
        brought_forward: bool,
        /// Of the second read, if its Copy was the reason. Looked at once, two seconds after the refusal, and
        /// never when the panel closes: by then the person may have copied something. It may hold a password.
        unanswered: Option<UnansweredCopy>,
    },
    /// A failure with a button.
    Failed,
    /// Closes by itself.
    Message,
    /// "Select some text first." after a Copy that nothing answered.
    Unanswered(UnansweredCopy),
}

impl Open {
    fn title(&self) -> String {
        match &self.command {
            Some(command) => shown_name(&command.name),
            None => "Fix My Words".into(),
        }
    }

    fn keep(&self, keeper: &dyn Keeper, result: &str) {
        if let Some(command) = &self.command {
            keeper.add(&command.name, &self.selection, result);
        }
    }
}

struct Worker<A, K, S> {
    setup: Setup<A, K, S>,
    open: Option<Open>,
    /// How many there have been. The last one's number.
    instant_results: u64,
}

impl<A: Ai, K: KeyStore, S: Screen> Worker<A, K, S> {
    fn show(&self, state: PanelState, take_keyboard: bool) {
        if let Some(open) = &self.open {
            let update = PanelUpdate {
                state,
                clipboard_lost: open.clipboard_lost,
                title: open.title(),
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

    /// Takes the unanswered Copy out of a refused panel, so that it is forgotten.
    fn late_copy(&mut self) -> Option<UnansweredCopy> {
        match &mut self.open.as_mut()?.shown {
            Shown::NotPasted { unanswered, .. } => unanswered.take(),
            _ => None,
        }
    }

    fn look_for_late_copy(&mut self, had_keyboard: bool) {
        let Some(copy) = self.late_copy() else { return };
        if text_flow::settle_unanswered(&*self.setup.desktop, copy, had_keyboard) {
            return;
        }
        let Some(open) = &mut self.open else { return };
        open.clipboard_lost = true;
        if let Shown::NotPasted { result, .. } = &open.shown {
            let (result, why) = (result.clone(), NotPasted::SelectionChanged);
            self.show(PanelState::NotPasted { result, why }, false);
        }
    }

    fn key(&self) -> Option<ApiKey> {
        if self.setup.test_server {
            ApiKey::new(endpoint::STUB_KEY)
        } else {
            self.setup.keys.read().ok().flatten()
        }
    }

    /// The fix for the open panel. None if it has no command yet.
    fn job(&self, key: ApiKey, quiet_retry: bool) -> Option<FixJob> {
        let open = self.open.as_ref()?;
        Some(FixJob {
            key: Some(key),
            selection: open.selection.clone(),
            instruction: open.command.as_ref()?.instruction.clone(),
            models: self
                .setup
                .models
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            quiet_retry,
            retry_pause: self.setup.retry_pause,
        })
    }

    /// "Nothing was pasted" is open, and the person is typing elsewhere. The first press of any shortcut gives
    /// that panel the keyboard, so that Copy can be reached: the result is kept nowhere else. Only the first,
    /// or the shortcut would look stuck.
    fn bring_forward(&mut self) -> bool {
        match self.open.as_mut().map(|open| &mut open.shown) {
            Some(Shown::NotPasted {
                brought_forward,
                unanswered,
                ..
            }) if !*brought_forward => {
                *brought_forward = true;
                // The panel has lost the keyboard, so a change of the clipboard may be the person's own.
                *unanswered = None;
                self.setup.screen.focus_panel();
                true
            }
            _ => false,
        }
    }

    /// Reads the selection and opens the panel. Returns the fix to run, if there is one. Without `wanted`, or
    /// if that command is gone, the list opens instead.
    fn shortcut(
        &mut self,
        had_keyboard: bool,
        has_keyboard: bool,
        wanted: Option<CommandId>,
    ) -> Option<FixJob> {
        if !had_keyboard && !has_keyboard && self.bring_forward() {
            return None;
        }
        log::set_run(Some(log::Run::random()));
        let previous = self.open.as_ref().map(|open| open.target);
        let put_back = self.settle(had_keyboard);
        // A lost clipboard is said even when this press opens no panel of its own.
        let lost = previous.filter(|_| !put_back);
        self.setup.screen.hide();
        // With no key, or a key store that cannot be read, Settings says so. Nothing is read.
        let Some(key) = self.key() else {
            log::event(step::SHORTCUT, &[("no_key", 1)]);
            if let Some(previous) = lost {
                self.show_lost(previous);
            }
            self.setup.screen.open_settings();
            return None;
        };
        self.setup.desktop.pause(Duration::from_millis(50));
        let Some(target) = self.setup.desktop.front_target() else {
            log::event(step::SHORTCUT, &[("no_target", 1)]);
            if let Some(previous) = lost {
                self.show_lost(previous);
            }
            return None;
        };
        let desktop = &*self.setup.desktop;
        let app = Safe::app(desktop.app_id(target).as_deref());
        log::event_with(step::SHORTCUT, &[("app", app)], &[]);
        let outcome = text_flow::read_selection(desktop, target);
        log::event(
            step::READ,
            &[match &outcome.result {
                ReadResult::Text(text) => ("chars", text.chars().count() as i64),
                ReadResult::NothingSelected { .. } => ("nothing_selected", 1),
                ReadResult::NoAccess(_) => ("no_access", 1),
                ReadResult::ClipboardUnsafe => ("clipboard_unsafe", 1),
            }],
        );
        let mut open = Open {
            target,
            anchor: desktop.anchor(target),
            clipboard_lost: !put_back || !outcome.clipboard_back,
            selection: String::new(),
            command: None,
            shown: Shown::Message,
        };
        let state = match outcome.result {
            ReadResult::Text(selection) => {
                open.selection = selection;
                let commands = self.setup.library.commands();
                let command = commands.iter().find(|command| Some(command.id) == wanted);
                if let Some(command) = command.cloned() {
                    self.open = Some(open);
                    return self.start(command, key);
                }
                open.shown = Shown::List {
                    commands: commands.clone(),
                };
                PanelState::List { commands }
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
                    open.shown = Shown::Failed;
                }
                PanelState::Failed(failure)
            }
            ReadResult::ClipboardUnsafe => PanelState::ClipboardUnsafe,
        };
        self.open = Some(open);
        self.show(state, true);
        None
    }

    /// The person chose a command from the list.
    fn pick(&mut self, id: CommandId) -> Option<FixJob> {
        let Shown::List { commands } = &self.open.as_ref()?.shown else {
            return None;
        };
        let command = commands.iter().find(|command| command.id == id)?.clone();
        let key = self.key_or_settings()?;
        self.start(command, key)
    }

    /// The first try of a command, in the panel that is open or about to open.
    fn start(&mut self, command: FixCommand, key: ApiKey) -> Option<FixJob> {
        let open = self.open.as_mut()?;
        open.command = Some(command);
        open.shown = Shown::Working;
        self.show(
            PanelState::Working {
                partial: String::new(),
            },
            true,
        );
        self.job(key, true)
    }

    /// With no key, closes the panel and opens Settings.
    fn key_or_settings(&mut self) -> Option<ApiKey> {
        let key = self.key();
        if key.is_none() {
            self.open = None;
            self.setup.screen.hide();
            self.setup.screen.open_settings();
        }
        key
    }

    /// Runs one fix, still listening. Returns the command that ended it early.
    async fn fix(
        &mut self,
        job: FixJob,
        commands: &mut UnboundedReceiver<Command>,
    ) -> Option<Command> {
        let open = self.open.as_ref()?;
        let (anchor, clipboard_lost, title) = (open.anchor, open.clipboard_lost, open.title());
        let instantly = open.command.as_ref()?.apply_instantly;
        let screen = &self.setup.screen;
        let mut on_partial = |partial: &str| {
            let state = PanelState::Working {
                partial: partial.to_string(),
            };
            let update = PanelUpdate {
                state,
                clipboard_lost,
                title: title.clone(),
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
                        ) => {
                            log::event(step::END, &[("cancelled", 1)]);
                            return Some(command);
                        }
                        Some(
                            Command::Accept { .. }
                            | Command::AcceptInstant { .. }
                            | Command::LookForLateCopy { .. },
                        ) => {
                            self.setup.in_use.store(false, Ordering::SeqCst);
                        }
                        Some(_) => {}
                        None => return None,
                    },
                    state = &mut answer => break state,
                }
            }
        };
        match &state {
            PanelState::Review {
                result,
                used_backup,
                ..
            } => log::event(
                step::REVIEW,
                &[
                    ("chars", result.chars().count() as i64),
                    ("backup", i64::from(*used_backup)),
                    ("instant", i64::from(instantly)),
                ],
            ),
            PanelState::NoChanges => log::event(step::END, &[("no_changes", 1)]),
            _ => {}
        }
        let shown = match &state {
            PanelState::Review { result, .. } if instantly => {
                self.instant_results += 1;
                let number = self.instant_results;
                self.open.as_mut()?.shown = Shown::Instant {
                    number,
                    result: result.clone(),
                };
                self.setup.screen.accept_if_kept(number);
                return None;
            }
            PanelState::Review { result, .. } => Shown::Review {
                result: result.clone(),
            },
            PanelState::Failed(failure) if failure.button.is_some() => Shown::Failed,
            _ => Shown::Message,
        };
        if let Some(open) = &mut self.open {
            open.shown = shown;
        }
        self.show(state, true);
        None
    }

    fn retry_job(&mut self) -> Option<FixJob> {
        let open = self.open.as_ref()?;
        // A failure to read has a button too, but no command to try again.
        if !matches!(open.shown, Shown::Failed) || open.command.is_none() {
            return None;
        }
        let key = self.key_or_settings()?;
        self.open.as_mut()?.shown = Shown::Working;
        self.job(key, false)
    }

    /// The Replace button. An instant result does not pass here, so a stray press cannot paste it unchecked.
    ///
    /// The checks in `text_flow` confirm the same text box, not the same selection. A panel that lost the
    /// keyboard may have lost it to a click in that box, and the result would land beside the old text. So
    /// then the selection is read again, and must be the same text.
    fn accept(&mut self, had_keyboard: bool) {
        let Some(open) = &self.open else { return };
        let Shown::Review { result } = &open.shown else {
            return;
        };
        let result = result.clone();
        if had_keyboard {
            return self.paste(result, true);
        }
        self.setup.screen.hide();
        let again = text_flow::read_again(&*self.setup.desktop, open.target);
        let (why, unanswered) = match again.result {
            ReadResult::Text(text) if text == open.selection => {
                return self.paste(result, again.clipboard_back);
            }
            ReadResult::NothingSelected { unanswered } => (NotPasted::SelectionChanged, unanswered),
            ReadResult::ClipboardUnsafe => (NotPasted::ClipboardUnsafe, None),
            ReadResult::Text(_) | ReadResult::NoAccess(_) => (NotPasted::SelectionChanged, None),
        };
        log::event(step::PASTE, &[(why_name(why), 1)]);
        self.not_pasted(result, why, again.clipboard_back, unanswered);
    }

    /// Shows the result again, to be copied.
    fn not_pasted(
        &mut self,
        result: String,
        why: NotPasted,
        clipboard_back: bool,
        unanswered: Option<UnansweredCopy>,
    ) {
        let Some(open) = &mut self.open else { return };
        open.clipboard_lost = !clipboard_back;
        open.shown = Shown::NotPasted {
            result: result.clone(),
            brought_forward: false,
            unanswered,
        };
        // After a changed target the person is typing elsewhere: a stray Esc must not discard. After an
        // instant result too, because the panel had already lost the keyboard.
        let take_keyboard = !matches!(why, NotPasted::TargetChanged | NotPasted::LostKeyboard);
        self.show(PanelState::NotPasted { result, why }, take_keyboard);
    }

    /// Only for the instant result with this number: a late answer must not paste a text that waits for
    /// review, or the result of a later fix.
    fn accept_instant(&mut self, number: u64, had_keyboard: bool) {
        let Some(open) = &self.open else { return };
        let result = match &open.shown {
            Shown::Instant {
                number: now,
                result,
            } if *now == number => result.clone(),
            _ => return,
        };
        // The checks in `text_flow` confirm the same text box, not the same selection. A click inside that
        // box removes the selection, and a click on the panel gives it the keyboard back: the result would
        // land beside the old text. So the panel must have kept the keyboard, not just have it now.
        if had_keyboard {
            return self.paste(result, true);
        }
        let (why, back) = (NotPasted::LostKeyboard, !open.clipboard_lost);
        log::event(step::PASTE, &[(why_name(why), 1)]);
        self.not_pasted(result, why, back, None);
    }

    /// `clipboard_back`: false if a read just before this lost the person's clipboard.
    fn paste(&mut self, result: String, clipboard_back: bool) {
        let Some(open) = &mut self.open else { return };
        self.setup.screen.hide();
        let outcome = text_flow::paste(&*self.setup.desktop, open.target, &result);
        log::event(
            step::PASTE,
            &[match outcome.result {
                PasteResult::Pasted => ("pasted", 1),
                PasteResult::Refused(why) => (why_name(why), 1),
                PasteResult::MayHavePasted => ("may_have_pasted", 1),
            }],
        );
        let clipboard_back = clipboard_back && outcome.clipboard_back;
        open.clipboard_lost = !clipboard_back;
        if outcome.result == PasteResult::Pasted {
            open.keep(&*self.setup.keeper, &result);
        }
        let state = match outcome.result {
            PasteResult::Pasted if clipboard_back => {
                self.open = None;
                return;
            }
            PasteResult::Pasted => {
                open.shown = Shown::Message;
                PanelState::Closed
            }
            PasteResult::Refused(why) => {
                return self.not_pasted(result, why, clipboard_back, None);
            }
            PasteResult::MayHavePasted => {
                open.shown = Shown::Message;
                PanelState::MayHavePasted
            }
        };
        self.show(state, false);
    }

    fn copy(&mut self, had_keyboard: bool) {
        let Some(open) = &self.open else { return };
        let (Shown::Review { result } | Shown::NotPasted { result, .. }) = &open.shown else {
            return;
        };
        // A busy clipboard leaves the panel open, so the person can press Copy again. An ordinary copy: the
        // person asked for it, and expects to find it in a clipboard manager.
        if self.setup.desktop.set_clipboard_text(result, false).is_ok() {
            log::event(step::REVIEW, &[("copied", 1)]);
            open.keep(&*self.setup.keeper, result);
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
        // Closing the list, a fix that is still working or an error is not a dismissed review.
        if matches!(
            self.open.as_ref().map(|open| &open.shown),
            Some(Shown::Review { .. } | Shown::NotPasted { .. })
        ) {
            log::event(step::REVIEW, &[("dismissed", 1)]);
        }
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
            selection: String::new(),
            command: None,
            shown: Shown::Message,
        });
        self.show(PanelState::Closed, false);
    }
}
