//! The fixes that are kept, and the rules of `history.json`. Every text in here is the person's own: it
//! never goes into a log or an error.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::core::document::{Document, Parsed, whole};

/// The "30 days" that General settings promise.
pub const RETENTION: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// 2001-01-01 UTC, where Swift counts dates from, in seconds since 1970.
pub const SWIFT_EPOCH: u64 = 978_307_200;

/// The time now, in seconds since 2001-01-01 UTC, the scale of `Entry::date`.
pub fn now() -> f64 {
    let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH);
    since_1970.map_or(0.0, |time| time.as_secs_f64()) - SWIFT_EPOCH as f64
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

/// None: it does not have the right shape.
fn read_entry(entry: &Value) -> Option<Entry> {
    let text = |name| entry.get(name)?.as_str().map(String::from);
    Some(Entry {
        id: text("id")?,
        date: entry.get("date")?.as_f64()?,
        command_name: text("commandName")?,
        original: text("original")?,
        result: text("result")?,
    })
}

impl Document for Entries {
    const FILE: &'static str = "history.json";
    const WHAT: &'static str = "fixes";

    /// Reads `{"version": 1, "entries": [...]}`, with the names `id`, `date`, `commandName`, `original` and
    /// `result`, and the bare list that today's Mac app writes; both are good. Version 0 or lower counts as
    /// 1, a higher one is `Newer`. Anything else is `Damaged`, with the entries that can be used.
    fn parse(text: &str) -> Parsed<Entries> {
        let file: Value = serde_json::from_str(text).unwrap_or_default();
        // Today's Mac app writes the bare list.
        let (version, list) = match &file {
            Value::Array(list) => (Some(1.0), Some(list)),
            file => (
                file.get("version").and_then(whole),
                file.get("entries").and_then(Value::as_array),
            ),
        };
        let list = list.map(Vec::as_slice).unwrap_or_default();
        let usable: Vec<Entry> = list.iter().filter_map(read_entry).collect();
        let all_good = usable.len() == list.len()
            && (file.is_array() || file.get("entries").is_some_and(Value::is_array));
        match version {
            Some(version) if version > 1.0 => Parsed::Newer(Entries(usable)),
            // 0 or lower counts as 1.
            Some(_) if all_good => Parsed::Good(Entries(usable)),
            _ => Parsed::Damaged(Entries(usable)),
        }
    }

    /// The versioned form, which `parse` reads back unchanged. Never the bare list.
    fn text(&self) -> String {
        let entry = |entry: &Entry| {
            json!({
                "id": entry.id,
                "date": entry.date,
                "commandName": entry.command_name,
                "original": entry.original,
                "result": entry.result,
            })
        };
        let entries: Vec<Value> = self.0.iter().map(entry).collect();
        json!({ "version": 1, "entries": entries }).to_string()
    }
}

/// The entries that are not more than 30 days older than `now`, in the same order.
pub fn recent(entries: Entries, now: f64) -> Entries {
    let mut entries = entries;
    let oldest = now - RETENTION.as_secs_f64();
    entries.0.retain(|entry| entry.date >= oldest);
    entries
}

/// The entries whose original or result holds `text`, ignoring capitals, in the same order. The command's
/// name is not searched. An empty text gives all.
pub fn search<'a>(entries: &'a [Entry], text: &str) -> Vec<&'a Entry> {
    let text = text.to_lowercase();
    let holds = |part: &str| part.to_lowercase().contains(&text);
    entries
        .iter()
        .filter(|entry| holds(&entry.original) || holds(&entry.result))
        .collect()
}
