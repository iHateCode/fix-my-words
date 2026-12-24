//! Text for a bug report, by `Diagnostics.swift`. It holds no key, no selected text, no result, no command and
//! no history.

use crate::core::catalogue::ALL_EFFORTS;
use crate::log::Safe;
use crate::types::{Model, Models};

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
    let system = if cfg!(target_os = "windows") {
        "Windows"
    } else {
        "macOS"
    };
    let processor = match facts.processor {
        "aarch64" => "arm64",
        other => other,
    };
    let server = if facts.test_server {
        "test server (debug build)"
    } else {
        "OpenRouter"
    };
    let mut lines = vec![
        format!("Fix My Words {}", facts.version),
        format!("{system}: {}", facts.os),
        format!("Architecture: {processor}"),
        format!("Main model: {}", model(&facts.models.primary)),
        format!("Backup model: {}", model(&facts.models.backup)),
        format!("Server: {server}"),
        format!(
            "Key stored: {}",
            if facts.key_stored { "yes" } else { "no" }
        ),
        String::new(),
        "Last log lines (steps, notes and errors; no text, key or results):".into(),
    ];
    lines.extend_from_slice(facts.lines);
    lines.join("\n") + "\n"
}

fn model(model: &Model) -> String {
    let id = if model.id.trim().is_empty() {
        "(built-in default)".into()
    } else {
        Safe::model(&model.id).as_str().to_string()
    };
    match model.effort.as_deref().filter(|level| !level.is_empty()) {
        None => id,
        Some(level) if ALL_EFFORTS.contains(&level) => format!("{id} (thinking {level})"),
        Some(_) => format!("{id} (thinking (custom))"),
    }
}
