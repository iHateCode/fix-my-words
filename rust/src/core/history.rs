//! The fixes that are kept, and the rules of `history.json`. Every text in here is the person's own: it
//! never goes into a log or an error.

use std::fmt;
use std::io::{self, Write};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

use crate::core::document::{Document, Parsed, whole};

/// False where no history is kept: today's Windows app encrypts this file, and this build cannot. There the
/// switch and the menu item are hidden, `add` writes nothing and `entries` is empty. The settings are not
/// changed by this.
pub const AVAILABLE: bool = !cfg!(target_os = "windows");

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

/// The strings are taken out of `entry`, not copied. None: it does not have the right shape.
fn read_entry(mut entry: Value) -> Option<Entry> {
    let date = entry.get("date")?.as_f64()?;
    let mut text = |name| match entry.get_mut(name)?.take() {
        Value::String(text) => Some(text),
        _ => None,
    };
    Some(Entry {
        id: text("id")?,
        date,
        command_name: text("commandName")?,
        original: text("original")?,
        result: text("result")?,
    })
}

/// The usable entries of a list, and whether that was every one. None: not a list.
type List = Option<(Vec<Entry>, bool)>;

/// Reads the list one item at a time, so that no tree of the whole file is ever made.
struct Items;

impl<'de> DeserializeSeed<'de> for Items {
    type Value = List;

    fn deserialize<D: Deserializer<'de>>(self, from: D) -> Result<List, D::Error> {
        from.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Items {
    type Value = List;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a list")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<List, A::Error> {
        let (mut entries, mut all) = (Vec::new(), true);
        while let Some(item) = items.next_element::<Value>()? {
            match read_entry(item) {
                Some(entry) => entries.push(entry),
                None => all = false,
            }
        }
        Ok(Some((entries, all)))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<List, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(None)
    }

    fn visit_bool<E>(self, _: bool) -> Result<List, E> {
        Ok(None)
    }

    fn visit_i64<E>(self, _: i64) -> Result<List, E> {
        Ok(None)
    }

    fn visit_u64<E>(self, _: u64) -> Result<List, E> {
        Ok(None)
    }

    fn visit_f64<E>(self, _: f64) -> Result<List, E> {
        Ok(None)
    }

    fn visit_str<E>(self, _: &str) -> Result<List, E> {
        Ok(None)
    }

    fn visit_unit<E>(self) -> Result<List, E> {
        Ok(None)
    }
}

/// The file: its version and its list.
struct Whole;

impl<'de> Visitor<'de> for Whole {
    type Value = (Option<f64>, List);

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a history")
    }

    /// Today's Mac app writes the bare list.
    fn visit_seq<A: SeqAccess<'de>>(self, items: A) -> Result<Self::Value, A::Error> {
        Ok((Some(1.0), Items.visit_seq(items)?))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let (mut version, mut list) = (None, None);
        while let Some(name) = map.next_key::<String>()? {
            match name.as_str() {
                "version" => version = whole(&map.next_value()?),
                "entries" => list = map.next_value_seed(Items)?,
                _ => drop(map.next_value::<Value>()?),
            }
        }
        Ok((version, list))
    }
}

/// None: the text is not JSON, or neither a list nor an object.
fn read_file(text: &str) -> Option<(Option<f64>, List)> {
    let mut from = serde_json::Deserializer::from_str(text);
    let file = (&mut from).deserialize_any(Whole).ok()?;
    from.end().ok()?;
    Some(file)
}

// The fields are in the order of the alphabet, as the file has had them from the start.
#[derive(Serialize)]
struct Written<'a> {
    entries: Vec<WrittenEntry<'a>>,
    version: u8,
}

#[derive(Serialize)]
struct WrittenEntry<'a> {
    #[serde(rename = "commandName")]
    command_name: &'a str,
    date: f64,
    id: &'a str,
    original: &'a str,
    result: &'a str,
}

fn written(entry: &Entry) -> WrittenEntry<'_> {
    WrittenEntry {
        command_name: &entry.command_name,
        date: entry.date,
        id: &entry.id,
        original: &entry.original,
        result: &entry.result,
    }
}

impl Document for Entries {
    const FILE: &'static str = "history.json";
    const WHAT: &'static str = "fixes";

    /// Reads `{"version": 1, "entries": [...]}`, with the names `id`, `date`, `commandName`, `original` and
    /// `result`, and the bare list that today's Mac app writes; both are good. Version 0 or lower counts as
    /// 1, a higher one is `Newer`. Anything else is `Damaged`, with the entries that can be used.
    fn parse(text: &str) -> Parsed<Entries> {
        let (version, list) = read_file(text).unwrap_or_default();
        let all_good = list.as_ref().is_some_and(|(_, all)| *all);
        let usable = Entries(list.map(|(entries, _)| entries).unwrap_or_default());
        match version {
            Some(version) if version > 1.0 => Parsed::Newer(usable),
            // 0 or lower counts as 1.
            Some(_) if all_good => Parsed::Good(usable),
            _ => Parsed::Damaged(usable),
        }
    }

    /// The versioned form, which `parse` reads back unchanged. Never the bare list.
    fn text(&self) -> String {
        let mut text = Vec::new();
        // Text and numbers into memory: nothing here can fail.
        let _ = self.write_to(&mut text);
        String::from_utf8(text).unwrap_or_default()
    }
}

impl Entries {
    /// Writes what `text` gives, straight from the entries: no second copy of the texts is made on the way.
    pub fn write_to(&self, to: impl Write) -> io::Result<()> {
        let file = Written {
            entries: self.0.iter().map(written).collect(),
            version: 1,
        };
        serde_json::to_writer(to, &file).map_err(io::Error::from)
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
