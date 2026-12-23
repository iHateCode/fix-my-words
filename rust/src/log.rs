//! The log, one line per event on standard error. It can hold only names written in this program and
//! numbers, so the user's text, the key and window titles cannot get in.

use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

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
