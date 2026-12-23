//! The log, one line per event on standard error and, after `write_to`, in `log.txt` of the app's folder.
//! A line can hold only names written in this program, numbers, a run number and `Safe` values, so the
//! user's text, the key, a command's name or instruction, window titles and crash messages cannot get in.

use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// The log file, in the app's folder.
pub const FILE: &str = "log.txt";
/// Where `FILE` goes once it is full. It replaces the one before.
pub const OLD_FILE: &str = "log.old.txt";
/// A file over this size becomes `OLD_FILE` before the next line is written.
pub const MAX_BYTES: u64 = 1024 * 1024;
/// If the file cannot be renamed, lines are still added up to this size, and no further.
pub const HARD_MAX_BYTES: u64 = 4 * MAX_BYTES;

/// The names of the steps of the app, the same steps as the Mac app logs.
pub mod step {
    /// The app has started.
    pub const START: &str = "app.start";
    /// The app is ending in the ordinary way.
    pub const EXIT: &str = "app.exit";
    /// A shortcut was pressed. May carry `app`, the front app's `Safe::app`.
    pub const SHORTCUT: &str = "fix.shortcut";
    /// The selection has been read, or could not be.
    pub const READ: &str = "fix.read";
    /// A request goes out. Carries `model`, a `Safe::model`.
    pub const REQUEST: &str = "fix.request";
    /// The first piece of the answer arrived.
    pub const FIRST_TEXT: &str = "fix.first_text";
    /// The answer has ended.
    pub const END: &str = "fix.end";
    /// The result waits for the person's review.
    pub const REVIEW: &str = "fix.review";
    /// A paste was tried. A number says how it went.
    pub const PASTE: &str = "fix.paste";
    /// The fix failed. A number says which kind of failure, never its words.
    pub const FAILURE: &str = "fix.failure";
}

/// The number that ties the lines of one fix together. Printed as six hex digits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Run(u32);

impl Run {
    /// A new random number.
    pub fn random() -> Run {
        todo!()
    }
}

impl fmt::Display for Run {
    fn fmt(&self, _f: &mut fmt::Formatter) -> fmt::Result {
        todo!()
    }
}

/// Every line that this thread writes from now on carries `run`. None: the lines carry `------`.
pub fn set_run(run: Option<Run>) {
    todo!()
}

/// The only kind of free text that can be in a line. It has these two constructors and no other.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Safe(String);

impl Safe {
    /// A model id, by `AppLog.safeModelID`: the trimmed id itself if it is `provider/name`, at most 64
    /// characters and without `sk-` in any case of letters; `(default)` if empty; otherwise `(custom)`.
    /// `provider` is ASCII letters, digits, `.`, `_` and `-`; `name` may also hold `:`. Both start with a
    /// letter or digit.
    pub fn model(id: &str) -> Safe {
        todo!()
    }

    /// Only for the front app's bundle id, by `AppLog.safe`: its ASCII letters, digits and `-_./:+@`, at most
    /// 64 of them; `(none)` if `id` is None or empty; `(other)` if nothing is left.
    pub fn app(id: Option<&str>) -> Safe {
        todo!()
    }

    /// The text that goes into the line.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One line with its line break: milliseconds since 1970, the run or `------`, the event's name, each word
/// and then each number with its name. Writes nothing.
pub fn line(
    time: u128,
    run: Option<Run>,
    name: &'static str,
    words: &[(&'static str, Safe)],
    numbers: &[(&'static str, i64)],
) -> String {
    todo!()
}

/// `event` with `Safe` values.
pub fn event_with(
    name: &'static str,
    words: &[(&'static str, Safe)],
    numbers: &[(&'static str, i64)],
) {
    todo!()
}

/// The files of the log in one folder. Lines from several threads do not mix.
pub struct LogFile {
    folder: PathBuf,
    writing: Mutex<()>,
}

impl LogFile {
    /// Touches nothing yet.
    pub fn new(folder: &Path) -> LogFile {
        todo!()
    }

    /// Adds the line to `FILE`, readable by the owner only. First, a file over `MAX_BYTES` becomes
    /// `OLD_FILE`. Returns in every case: a log that cannot be written never stops the app.
    pub fn append(&self, line: &str) {
        todo!()
    }

    /// The last `count` lines of `FILE`, oldest first, without line breaks. Empty if it cannot be read.
    pub fn last_lines(&self, count: usize) -> Vec<String> {
        todo!()
    }
}

/// From now on, every event of this program is also added to the `LogFile` of `folder`. Call it only
/// once this copy of the app has the folder.
pub fn write_to(folder: &Path) {
    todo!()
}

/// `LogFile::last_lines` of the folder given to `write_to`. Empty before that.
pub fn last_lines(count: usize) -> Vec<String> {
    todo!()
}

/// What the line about a crash says of its place: the file from its last `src` folder on, and the line.
/// Never the crash's message, and never the folders of the machine that built the app.
pub fn crash_place(file: &str, line: u32) -> String {
    todo!()
}

/// Writes one line: milliseconds since 1970, the event's name, then each number with its name.
pub fn event(name: &'static str, numbers: &[(&'static str, i64)]) {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis());
    let mut line = format!("{time} {name}");
    for (label, number) in numbers {
        line.push_str(&format!(" {label}={number}"));
    }
    line.push('\n');
    // One write, so lines from two threads do not mix. A closed log must not stop the app.
    let _ = std::io::stderr().write_all(line.as_bytes());
}

/// Clipboard formats that may be logged by name.
const KNOWN_FORMATS: &[&str] = &[
    // Mac
    "public.utf8-plain-text",
    "public.utf16-plain-text",
    "public.utf16-external-plain-text",
    "public.rtf",
    "public.html",
    "public.png",
    "public.tiff",
    "public.jpeg",
    "public.url",
    "public.file-url",
    "com.adobe.pdf",
    "com.apple.flat-rtfd",
    "com.apple.webarchive",
    "NSFilenamesPboardType",
    "org.nspasteboard.ConcealedType",
    "org.nspasteboard.TransientType",
    // Windows
    "CF_TEXT",
    "CF_OEMTEXT",
    "CF_UNICODETEXT",
    "CF_LOCALE",
    "CF_BITMAP",
    "CF_DIB",
    "CF_DIBV5",
    "CF_PALETTE",
    "CF_TIFF",
    "CF_HDROP",
    "CF_ENHMETAFILE",
    "CF_METAFILEPICT",
    "HTML Format",
    "Rich Text Format",
    "PNG",
    "ExcludeClipboardContentFromMonitorProcessing",
    "CanIncludeInClipboardHistory",
    "CanUploadToCloudClipboard",
];

/// The name to log for a clipboard format: its own if it is well known, otherwise "other", because any
/// app can invent a format name and put text in it.
pub fn format_name(format: &str) -> &'static str {
    KNOWN_FORMATS
        .iter()
        .find(|known| **known == format)
        .copied()
        .unwrap_or("other")
}

/// Also adds `crash_place` to the log file, if there is one, without waiting for a lock.
/// Makes a panic print where it happened but not its message: Rust's own text errors quote the string
/// that caused them. Call it first in `main`.
pub fn hide_panic_messages() {
    std::panic::set_hook(Box::new(|panic| {
        let place = panic.location().map_or(String::new(), |at| {
            format!(" at {}:{}", at.file(), at.line())
        });
        let _ = std::io::stderr().write_all(format!("panic{place}\n").as_bytes());
    }));
}
