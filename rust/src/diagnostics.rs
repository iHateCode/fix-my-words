//! Text for a bug report, by `Diagnostics.swift`. It holds no key, no selected text, no result, no command and
//! no history.

use crate::types::Models;

/// How many of the log's last lines go in.
pub const LOG_LINES: usize = 100;

/// What the report is made of. None of it can hold the key or the person's text.
pub struct Facts<'a> {
    /// The app's version.
    pub version: &'a str,
    /// `System::os_version`.
    pub os: &'a str,
    /// As `std::env::consts::ARCH` gives it.
    pub processor: &'a str,
    /// The models in use. An id appears only as `log::Safe::model` gives it.
    pub models: &'a Models,
    /// True: a debug build that talks to a stub. The address is not named.
    pub test_server: bool,
    /// Whether a key is saved. The key itself is never given.
    pub key_stored: bool,
    /// From `log::last_lines(LOG_LINES)` only.
    pub lines: &'a [String],
}

/// The lines of the Mac app's report, in its order, each ending in a line break: "Fix My Words <version>",
/// "macOS: <os>" ("Windows: <os>" on Windows), "Architecture: <arm64 | x86_64 | the processor as given>",
/// "Main model: <id>", "Backup model: <id>", "Server: OpenRouter" or "Server: test server (debug build)",
/// "Key stored: yes|no", an empty line, "Last log lines (steps, notes and errors; no text, key or results):",
/// then `lines`. An empty model id is "(built-in default)". After an id comes " (thinking <level>)" if it has
/// one; a level that is not in `catalogue::ALL_EFFORTS` is "(custom)".
pub fn text(facts: &Facts) -> String {
    todo!()
}
