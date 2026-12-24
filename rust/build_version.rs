//! The version that the app shows: the crate's, and the commit it was built from. `build.rs` reads it;
//! `tests/version.rs` includes this file too.

use std::path::Path;
use std::process::Command;

/// None: there is no git, `dir` is in no repository, or the command failed.
pub fn git(dir: &Path, arguments: &[&str]) -> Option<String> {
    // No optional locks: `status` would write the index, and the next build would think it had changed.
    let output = Command::new("git")
        .arg("--no-optional-locks")
        .arg("-C")
        .arg(dir)
        .args(arguments)
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().to_string())
}

/// The text for the person, such as "0.1.0+33e1f1c" or "0.1.0+33e1f1c.changed", and the number of commits,
/// for Apple's build number. Without git: `base` and 1. Only changes to `sources` count: Cargo looks at the
/// same ones to know when to read this again, so the mark cannot go out of date.
pub fn read(dir: &Path, base: &str, sources: &[&str]) -> (String, String) {
    let Some(commit) = git(dir, &["rev-parse", "--short", "HEAD"]) else {
        return (base.into(), "1".into());
    };
    let status = [&["status", "--porcelain", "--"], sources].concat();
    let changed = git(dir, &status).is_some_and(|files| !files.is_empty());
    let mark = if changed { ".changed" } else { "" };
    let count = git(dir, &["rev-list", "--count", "HEAD"]).unwrap_or_else(|| "1".into());
    (format!("{base}+{commit}{mark}"), count)
}
