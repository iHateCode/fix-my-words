//! The log, one line per event on standard error and, after `write_to`, in `log.txt` of the app's folder.
//! A line can hold only names written in this program, numbers, a run number and `Safe` values, so the
//! user's text, the key, a command's name or instruction, window titles and crash messages cannot get in.

use std::cell::Cell;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, TryLockError};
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
    /// The app has started. Carries `history`, 1 when fixes are kept.
    pub const START: &str = "app.start";
    /// The key store has answered at start. Carries `key_missing`.
    pub const KEY: &str = "app.key";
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
        Run(uuid::Uuid::new_v4().as_u128() as u32 & 0xff_ffff)
    }
}

impl fmt::Display for Run {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:06x}", self.0)
    }
}

/// Every line that this thread writes from now on carries `run`. None: the lines carry `------`.
pub fn set_run(run: Option<Run>) {
    RUN.set(run);
}

thread_local! {
    static RUN: Cell<Option<Run>> = const { Cell::new(None) };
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
        let id = id.trim();
        if id.is_empty() {
            return Safe("(default)".into());
        }
        let part = |part: &str, more: &str| {
            part.starts_with(|c: char| c.is_ascii_alphanumeric())
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || more.contains(c))
        };
        let looks_right = id.chars().count() <= 64
            && !id.to_ascii_lowercase().contains("sk-")
            && id
                .split_once('/')
                .is_some_and(|(provider, name)| part(provider, "._-") && part(name, "._:-"));
        Safe(if looks_right { id } else { "(custom)" }.into())
    }

    /// Only for the front app's bundle id, by `AppLog.safe`: its ASCII letters, digits and `-_./:+@`, at most
    /// 64 of them; `(none)` if `id` is None or empty; `(other)` if nothing is left.
    pub fn app(id: Option<&str>) -> Safe {
        let Some(id) = id.filter(|id| !id.is_empty()) else {
            return Safe("(none)".into());
        };
        let clean: String = id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || "-_./:+@".contains(*c))
            .take(64)
            .collect();
        Safe(if clean.is_empty() {
            "(other)".into()
        } else {
            clean
        })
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
    let run = run.map_or("------".into(), |run| run.to_string());
    let mut line = format!("{time} {run} {name}");
    for (label, word) in words {
        line.push_str(&format!(" {label}={}", word.as_str()));
    }
    for (label, number) in numbers {
        line.push_str(&format!(" {label}={number}"));
    }
    line.push('\n');
    line
}

fn now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis())
}

/// `event` with `Safe` values.
pub fn event_with(
    name: &'static str,
    words: &[(&'static str, Safe)],
    numbers: &[(&'static str, i64)],
) {
    let line = line(now(), RUN.get(), name, words, numbers);
    // One write, so lines from two threads do not mix. A closed log must not stop the app.
    let _ = std::io::stderr().write_all(line.as_bytes());
    if let Some(file) = file() {
        file.append(&line);
    }
}

/// The files of the log in one folder. Lines from several threads do not mix.
pub struct LogFile {
    folder: PathBuf,
    writing: Mutex<()>,
}

impl LogFile {
    /// Touches nothing yet.
    pub fn new(folder: &Path) -> LogFile {
        LogFile {
            folder: folder.to_path_buf(),
            writing: Mutex::new(()),
        }
    }

    /// Adds the line to `FILE`, readable by the owner only. First, a file over `MAX_BYTES` becomes
    /// `OLD_FILE`. Returns in every case: a log that cannot be written never stops the app.
    pub fn append(&self, line: &str) {
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        self.add(line);
    }

    /// For the panic hook, which may run while this thread is writing.
    fn append_without_waiting(&self, line: &str) {
        let _writing = match self.writing.try_lock() {
            Ok(writing) => writing,
            Err(TryLockError::Poisoned(writing)) => writing.into_inner(),
            Err(TryLockError::WouldBlock) => return,
        };
        self.add(line);
    }

    fn add(&self, line: &str) {
        let path = self.folder.join(FILE);
        // Of a link itself, not of its target: a link is never written to.
        let size = fs::symlink_metadata(&path).map_or(0, |file| file.len());
        if size > MAX_BYTES
            && fs::rename(&path, self.folder.join(OLD_FILE)).is_err()
            && size + line.len() as u64 > HARD_MAX_BYTES
        {
            return;
        }
        let mut open = OpenOptions::new();
        open.append(true).create(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
        if let Ok(mut file) = open_ordinary(&path, open) {
            // A file that was there before may be open to others.
            #[cfg(unix)]
            let _ = file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600));
            let _ = file.write_all(line.as_bytes());
        }
    }

    /// The last `count` lines of `FILE`, oldest first, without line breaks. Empty if it cannot be read.
    pub fn last_lines(&self, count: usize) -> Vec<String> {
        let mut bytes = Vec::new();
        let mut open = OpenOptions::new();
        open.read(true);
        if let Ok(mut file) = open_ordinary(&self.folder.join(FILE), open) {
            let _ = file.read_to_end(&mut bytes);
        }
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<&str> = text.lines().collect();
        let from = lines.len().saturating_sub(count);
        lines[from..].iter().map(|line| line.to_string()).collect()
    }
}

/// Opens without waiting, as a pipe would make it, and without following a link. Anything but an ordinary
/// file is refused.
fn open_ordinary(path: &Path, mut open: OpenOptions) -> io::Result<File> {
    #[cfg(target_os = "macos")]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut open, libc::O_NONBLOCK | libc::O_NOFOLLOW);
    // FILE_FLAG_OPEN_REPARSE_POINT: the link itself is opened, which is not an ordinary file.
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::custom_flags(&mut open, 0x0020_0000);
    let file = open.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

static TO_FILE: Mutex<Option<Arc<LogFile>>> = Mutex::new(None);

fn file() -> Option<Arc<LogFile>> {
    TO_FILE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// From now on, every event of this program is also added to the `LogFile` of `folder`. Call it only
/// once this copy of the app has the folder.
pub fn write_to(folder: &Path) {
    *TO_FILE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(LogFile::new(folder)));
}

/// `LogFile::last_lines` of the folder given to `write_to`. Empty before that.
pub fn last_lines(count: usize) -> Vec<String> {
    file().map_or(Vec::new(), |file| file.last_lines(count))
}

/// What the line about a crash says of its place: the file from its last `src` folder on, and the line.
/// Never the crash's message, and never the folders of the machine that built the app.
pub fn crash_place(file: &str, line: u32) -> String {
    let parts: Vec<&str> = file.split(['/', '\\']).collect();
    let from = parts
        .iter()
        .rposition(|part| *part == "src")
        .unwrap_or(parts.len() - 1);
    format!("{}:{line}", parts[from..].join("/"))
}

/// Writes one line: milliseconds since 1970, the event's name, then each number with its name.
pub fn event(name: &'static str, numbers: &[(&'static str, i64)]) {
    event_with(name, &[], numbers);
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
        let file = TO_FILE.try_lock().ok().and_then(|file| file.clone());
        if let (Some(file), Some(at)) = (file, panic.location()) {
            let place = crash_place(at.file(), at.line());
            let time = now();
            file.append_without_waiting(&format!("{time} ------ panic at {place}\n"));
        }
    }));
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::time::{Duration, Instant};

    use super::*;

    const CHILD: &str = "FMW_POC_CRASH_WHILE_LOCKED";

    /// Crashes while this thread holds each lock of the log. A handler that waits never comes back.
    fn crash_while_locked(folder: &Path) {
        write_to(folder);
        hide_panic_messages();
        let log = file().unwrap();
        {
            let _writing = log.writing.lock().unwrap();
            let _ = std::panic::catch_unwind(|| panic!());
        }
        {
            let _to_file = TO_FILE.lock().unwrap();
            let _ = std::panic::catch_unwind(|| panic!());
        }
        fs::write(folder.join("done"), "").unwrap();
    }

    /// In a process of its own, because the handler and `write_to` belong to the process.
    #[test]
    fn the_crash_handler_does_not_wait_for_a_lock() {
        if let Some(folder) = std::env::var_os(CHILD) {
            return crash_while_locked(folder.as_ref());
        }
        let folder = std::env::temp_dir().join(format!("fmw-crash-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&folder).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "log::tests::the_crash_handler_does_not_wait_for_a_lock",
                "--exact",
            ])
            .env(CHILD, &folder)
            .spawn()
            .unwrap();
        let start = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if start.elapsed() > Duration::from_secs(10) {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("the crash handler waited for a lock");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(folder.join("done").exists(), "the child did not get there");
    }
}
