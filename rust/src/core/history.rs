//! The fixes that are kept, and the rules of `history.json`. Every text in here is the person's own: it
//! never goes into a log or an error.

use std::time::Duration;

use crate::core::document::{Document, Parsed};

/// The "30 days" that General settings promise.
pub const RETENTION: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// 2001-01-01 UTC, where Swift counts dates from, in seconds since 1970.
pub const SWIFT_EPOCH: u64 = 978_307_200;

/// The time now, in seconds since 2001-01-01 UTC, the scale of `Entry::date`.
pub fn now() -> f64 {
    todo!()
}

/// One fix that the person used.
// No Debug: it holds the person's text.
#[derive(Clone, PartialEq)]
pub struct Entry {
    /// Its own for each fix: a new one is a UUID in capitals, as Swift writes it.
    pub id: String,
    /// Seconds since 2001-01-01 UTC, as Swift writes it.
    pub date: f64,
    /// The command's name when the fix was made.
    pub command_name: String,
    /// The whole selection, edge spaces included.
    pub original: String,
    pub result: String,
}

/// What `history.json` holds: the fixes, newest first.
#[derive(Clone, PartialEq, Default)]
pub struct Entries(pub Vec<Entry>);

impl Document for Entries {
    const FILE: &'static str = "history.json";
    const WHAT: &'static str = "fixes";

    /// Reads `{"version": 1, "entries": [...]}`, with the names `id`, `date`, `commandName`, `original` and
    /// `result`, and the bare list that today's Mac app writes; both are good. Version 0 or lower counts as
    /// 1, a higher one is `Newer`. Anything else is `Damaged`, with the entries that can be used.
    fn parse(_text: &str) -> Parsed<Entries> {
        todo!()
    }

    /// The versioned form, which `parse` reads back unchanged. Never the bare list.
    fn text(&self) -> String {
        todo!()
    }
}

/// The entries that are not more than 30 days older than `now`, in the same order.
pub fn recent(_entries: Entries, _now: f64) -> Entries {
    todo!()
}

/// The entries whose original or result holds `text`, ignoring capitals, in the same order. The command's
/// name is not searched. An empty text gives all.
pub fn search<'a>(_entries: &'a [Entry], _text: &str) -> Vec<&'a Entry> {
    todo!()
}
