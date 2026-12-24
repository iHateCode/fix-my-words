use std::fmt;
use std::future::Future;
use std::time::Duration;

use crate::core::commands::FixCommand;

/// Names a text box held by the platform code. Nothing about the system leaks out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target(pub u64);

/// Origin top left of the main screen. Points on the Mac, physical pixels on Windows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

// ---- The key ----

/// `Debug` hides the value, and there is no `Display`.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiKey(String);
impl ApiKey {
    /// Trims. None when it is empty or holds a control character, line breaks included.
    pub fn new(typed: &str) -> Option<ApiKey> {
        let key = typed.trim();
        (!key.is_empty() && !key.chars().any(char::is_control)).then(|| ApiKey(key.to_string()))
    }
    /// The only way to the text: for the request header and the key store.
    pub fn expose(&self) -> &str {
        &self.0
    }
}
impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("ApiKey(hidden)")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyStoreError {
    Locked,
    Failed,
}

pub trait KeyStore {
    fn read(&self) -> Result<Option<ApiKey>, KeyStoreError>;
    fn save(&self, key: &ApiKey) -> Result<(), KeyStoreError>;
    fn remove(&self) -> Result<(), KeyStoreError>;
}

// ---- The AI ----

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Model {
    pub id: String,
    pub effort: Option<String>,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Models {
    pub primary: Model,
    pub backup: Model,
}

/// The same kinds as `Core/AI/AIClient.swift:14-27`.
#[derive(Clone, PartialEq, Eq)]
pub enum AiError {
    NoKey,
    Unauthorized,
    OutOfCredit,
    BadRequest(String),
    Blocked(String), // OpenRouter's own words, at most 200 characters
    RateLimited,
    Server(u16),
    TimedOut,
    Network,
    EmptyAnswer,
    Incomplete,
    BadResponse,
}
/// Prints the kind only: OpenRouter's words can quote the user's text.
impl fmt::Debug for AiError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            AiError::NoKey => "NoKey",
            AiError::Unauthorized => "Unauthorized",
            AiError::OutOfCredit => "OutOfCredit",
            AiError::BadRequest(_) => "BadRequest",
            AiError::Blocked(_) => "Blocked",
            AiError::RateLimited => "RateLimited",
            AiError::Server(_) => "Server",
            AiError::TimedOut => "TimedOut",
            AiError::Network => "Network",
            AiError::EmptyAnswer => "EmptyAnswer",
            AiError::Incomplete => "Incomplete",
            AiError::BadResponse => "BadResponse",
        })
    }
}

pub struct Ask<'a> {
    pub key: Option<&'a ApiKey>, // None gives `NoKey`, and no request is made
    pub text: &'a str,
    pub instruction: &'a str,
    pub model: &'a Model,
}

pub trait Ai {
    /// Sends each piece to `on_piece`. Dropping the future cancels the request.
    fn fix(
        &self,
        ask: Ask<'_>,
        on_piece: &mut dyn FnMut(&str),
    ) -> impl Future<Output = Result<(), AiError>>;
}

// ---- One fix ----

pub struct FixJob {
    pub key: Option<ApiKey>,
    pub selection: String, // edge spaces included
    pub instruction: String,
    pub models: Models,
    pub quiet_retry: bool,     // false after the Retry button
    pub retry_pause: Duration, // 1 s in the app, zero in tests
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DiffKind {
    Same,
    Removed,
    Added,
}
#[derive(Clone, PartialEq, Eq)]
pub struct DiffSpan {
    pub kind: DiffKind,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    OpenSettings,
    OpenOpenRouter,
    OpenSystemSettings,
    Retry,
}
/// From `errors.json`. No button: the panel closes after 2 s.
#[derive(Clone, PartialEq, Eq)]
pub struct Failure {
    pub message: String,
    pub button: Option<Button>,
}

#[derive(Clone, PartialEq, Eq)]
pub enum PanelState {
    /// The commands to pick from. The text has been read.
    List {
        commands: Vec<FixCommand>,
    },
    Working {
        partial: String,
    },
    Review {
        result: String,
        diff: Vec<DiffSpan>,
        used_backup: bool,
    }, // empty diff: too long to highlight
    NoChanges,
    Failed(Failure),
    NotPasted {
        result: String,
        why: NotPasted,
    },
    MayHavePasted,
    ClipboardUnsafe, // while reading: nothing was copied
    Closed,
}
/// What the panel shows. `clipboard_lost` adds "Your clipboard couldn't be put back." under any state;
/// with `Closed`, that line is shown alone.
#[derive(Clone, PartialEq, Eq)]
pub struct PanelUpdate {
    pub state: PanelState,
    pub clipboard_lost: bool,
    /// The command's name, or the app's before one is picked.
    pub title: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotPasted {
    TargetChanged,
    /// The panel lost the keyboard while a command that applies instantly was working.
    LostKeyboard,
    /// The panel lost the keyboard during the review, and reading again did not give the same text.
    SelectionChanged,
    KeysHeld,
    KeysRefused,
    ClipboardUnsafe,
}

// ---- Reading and pasting ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    Allowed,
    NoPermission,
    Blocked,
} // Blocked: administrator or unreadable window

#[derive(Clone, PartialEq, Eq)]
pub enum DirectRead {
    Text(String), // may be blank; the shared code checks
    Password,     // never read, never copied
    Unavailable,  // no answer, or an empty one: use the guarded copy
}

/// Every clipboard item, each a list of (format name, bytes).
#[derive(Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub items: Vec<Vec<(String, Vec<u8>)>>,
    pub secret: bool,
}
#[derive(Clone, PartialEq, Eq)]
pub enum Saved {
    Empty, // read successfully: there was nothing on it
    Kept {
        snapshot: Snapshot,
        lost_formats: Vec<String>,
    }, // every main form is complete
    Unsafe, // busy, unreadable, or a main form was lost
}

/// The clipboard stayed locked after 10 tries, 30 ms apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Busy;
/// Why our text was not put on the clipboard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SetTextError {
    Busy,
    /// Someone else wrote while we were writing. Their content stays.
    Overtaken,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chord {
    Copy,
    Paste,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sent {
    All,
    None,
    Partly,
}

/// `clipboard_back` is false only when putting the clipboard back was tried and failed.
pub struct ReadOutcome {
    pub result: ReadResult,
    pub clipboard_back: bool,
}
pub enum ReadResult {
    Text(String),
    NothingSelected { unanswered: Option<UnansweredCopy> },
    NoAccess(Access),
    ClipboardUnsafe,
}
/// We sent Copy and nothing came within 1 s. Checked once, when the message closes.
pub struct UnansweredCopy {
    pub saved: Saved,
    pub count: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PasteOutcome {
    pub result: PasteResult,
    pub clipboard_back: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PasteResult {
    Pasted,
    Refused(NotPasted),
    MayHavePasted,
}
