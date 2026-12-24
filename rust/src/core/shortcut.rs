//! The rules of the shortcuts: their text, what may be used, the recorder, and which should be on. No
//! window and no registration with the system.

use std::collections::BTreeMap;

use global_hotkey::hotkey::{Code, HotKey, Modifiers};

use crate::core::commands::{CommandId, FixCommand, shown_name};
use crate::core::preferences::Preferences;

/// What a shortcut does. `Main` sorts first: it wins when the file gives two slots the same shortcut.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Slot {
    /// Opens the command list.
    Main,
    /// Runs this command, without the list.
    Command(CommandId),
}

impl Slot {
    /// What `controller::Command::Shortcut` takes: None for `Main`.
    pub fn command(self) -> Option<CommandId> {
        match self {
            Slot::Main => None,
            Slot::Command(id) => Some(id),
        }
    }
}

/// The saved text of a shortcut, such as "shift+meta+KeyW". It is `HotKey`'s own text form, so there is
/// no second format. None: the text is no shortcut.
pub fn parse(text: &str) -> Option<HotKey> {
    text.parse().ok()
}

/// What the person reads. Mac: ⌃⌥⇧⌘ in that order, then the key, as "⇧⌘W". Windows: "Ctrl+Alt+Shift+Win+"
/// in that order, then the key, as "Ctrl+Shift+F9". A letter or digit is that of the key's place on a US
/// keyboard. Never the internal names "KeyW", "Digit1" or "meta".
pub fn shown(shortcut: &HotKey) -> String {
    let mac = cfg!(target_os = "macos");
    let mut text = String::new();
    for (modifier, symbol, word) in [
        (Modifiers::CONTROL, "⌃", "Ctrl+"),
        (Modifiers::ALT, "⌥", "Alt+"),
        (Modifiers::SHIFT, "⇧", "Shift+"),
        (Modifiers::META, "⌘", "Win+"),
    ] {
        if shortcut.mods.contains(modifier) {
            text.push_str(if mac { symbol } else { word });
        }
    }
    text + &key_name(shortcut.key, mac)
}

fn key_name(code: Code, mac: bool) -> String {
    let either = |symbol: &str, word: &str| String::from(if mac { symbol } else { word });
    match code {
        Code::ArrowLeft => either("←", "Left"),
        Code::ArrowRight => either("→", "Right"),
        Code::ArrowUp => either("↑", "Up"),
        Code::ArrowDown => either("↓", "Down"),
        Code::Enter => either("↩", "Enter"),
        Code::Tab => either("⇥", "Tab"),
        Code::Backspace => either("⌫", "Backspace"),
        Code::Delete => either("⌦", "Delete"),
        Code::Escape => either("⎋", "Esc"),
        Code::Home => either("↖", "Home"),
        Code::End => either("↘", "End"),
        Code::PageUp => either("⇞", "PageUp"),
        Code::PageDown => either("⇟", "PageDown"),
        Code::Minus => "-".into(),
        Code::Equal => "=".into(),
        Code::Comma => ",".into(),
        Code::Period => ".".into(),
        Code::Slash => "/".into(),
        Code::Backslash => "\\".into(),
        Code::Semicolon => ";".into(),
        Code::Quote => "'".into(),
        Code::BracketLeft => "[".into(),
        Code::BracketRight => "]".into(),
        Code::Backquote => "`".into(),
        other => {
            let name = other.to_string();
            let short = name
                .strip_prefix("Key")
                .or_else(|| name.strip_prefix("Digit"));
            short.map_or(name.clone(), String::from)
        }
    }
}

/// The modifiers that count.
const HELD: Modifiers = Modifiers::META
    .union(Modifiers::CONTROL)
    .union(Modifiers::ALT)
    .union(Modifiers::SHIFT);

fn saved(settings: &Preferences, slot: Slot) -> Option<HotKey> {
    let text = match slot {
        Slot::Main => settings.main_shortcut.as_ref(),
        Slot::Command(id) => settings.command_shortcuts.get(&id),
    };
    text.and_then(|text| parse(text))
}

/// Rules 1 and 2 of `refusal`: what no slot may have.
fn never(new: &HotKey) -> Option<String> {
    let sends = if cfg!(target_os = "macos") {
        Modifiers::META
    } else {
        Modifiers::CONTROL
    };
    if new.mods == sends && matches!(new.key, Code::KeyC | Code::KeyV) {
        return Some("Fix My Words needs that shortcut itself.".into());
    }
    let function_key = new
        .key
        .to_string()
        .strip_prefix('F')
        .and_then(|number| number.parse::<u8>().ok())
        .is_some_and(|number| (1..=20).contains(&number));
    let held = new
        .mods
        .intersects(Modifiers::META | Modifiers::CONTROL | Modifiers::ALT);
    (!held && !function_key).then(|| "Add ⌘, ⌃ or ⌥ to that key.".into())
}

/// Why `new` cannot be used for `slot`, in the words the person sees. None: it can. The first that fits:
/// 1. Cmd+C or Cmd+V with no other modifier (Ctrl+C, Ctrl+V on Windows):
///    "Fix My Words needs that shortcut itself."
/// 2. No Cmd, Ctrl or Option, and not F1 to F20 (Shift alone does not count): "Add ⌘, ⌃ or ⌥ to that key."
/// 3. `slot` is not `Main` and the main shortcut is `new`: "This shortcut already opens the command list."
/// 4. Another command in `commands` has it: "This shortcut is already used by “X”.", with `X` its
///    `shown_name`, or "Untitled" if that is empty.
///
/// A slot never clashes with itself. A saved shortcut of a command that is gone does not count.
pub fn refusal(
    new: &HotKey,
    slot: Slot,
    settings: &Preferences,
    commands: &[FixCommand],
) -> Option<String> {
    if let Some(why) = never(new) {
        return Some(why);
    }
    if slot != Slot::Main && saved(settings, Slot::Main) == Some(*new) {
        return Some("This shortcut already opens the command list.".into());
    }
    let other = commands.iter().find(|command| {
        let theirs = Slot::Command(command.id);
        theirs != slot && saved(settings, theirs) == Some(*new)
    })?;
    let name = match shown_name(&other.name) {
        name if name.is_empty() => "Untitled".into(),
        name => name,
    };
    Some(format!("This shortcut is already used by “{name}”."))
}

/// What the settings and commands ask for.
#[derive(Default, PartialEq, Debug)]
pub struct Wanted {
    /// The shortcuts to register. No two are the same.
    pub keys: BTreeMap<Slot, HotKey>,
    /// Saved shortcuts that are not used, each with the sentence of `refusal`.
    pub unusable: BTreeMap<Slot, String>,
}

/// Leaves out: a cleared main shortcut, a text that `parse` does not read, and a command that is gone.
/// Rules 1 and 2 of `refusal` put a shortcut in `unusable`. Of two slots with one shortcut, `Main` keeps
/// it, else the command higher in the list; the other is `unusable`.
pub fn wanted(settings: &Preferences, commands: &[FixCommand]) -> Wanted {
    let mut wanted = Wanted::default();
    let slots = commands.iter().map(|command| Slot::Command(command.id));
    for slot in std::iter::once(Slot::Main).chain(slots) {
        let Some(key) = saved(settings, slot) else {
            continue;
        };
        let taken = wanted.keys.values().any(|other| *other == key);
        let why = never(&key).or_else(|| {
            taken
                .then(|| refusal(&key, slot, settings, commands))
                .flatten()
        });
        match why {
            Some(why) => wanted.unusable.insert(slot, why),
            None => {
                wanted.keys.insert(slot, key);
                None
            }
        };
    }
    wanted
}

/// The keys held down with one press.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeyPress {
    /// The physical key, not the letter that it types.
    pub code: Code,
    pub held: Modifiers,
}

/// What a `KeySource` reports.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Heard {
    /// A key went down. Repeats of a held key are not reported.
    Key(KeyPress),
    /// The window lost the keyboard, is closing, or was clicked somewhere that did not start a recording:
    /// the recording ends.
    WindowLeft,
}

/// Where the recorder's keys come from: winit now, macOS's local event monitor if some keys never arrive.
pub trait KeySource {
    /// Reports to `heard` until `stop`. While listening, a key press reaches nothing else in the window,
    /// so that Cmd+W closes nothing. A second call replaces the first.
    fn listen(&self, heard: Box<dyn Fn(Heard)>);
    fn stop(&self);
}

/// What a press means to the recorder.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Recorded {
    /// Esc with no modifier: nothing changes.
    Cancel,
    /// Delete or Backspace (the Mac's ⌫) with no modifier: the slot has no shortcut.
    Clear,
    /// Any other full press. `refusal` has not been asked yet.
    Shortcut(HotKey),
}

/// Which box is recording, if any.
#[derive(Default, Debug)]
pub struct Recorder {
    slot: Option<Slot>,
}

impl Recorder {
    /// Records for `slot`; any other box stops.
    pub fn start(&mut self, slot: Slot) {
        self.slot = Some(slot);
    }

    pub fn recording(&self) -> Option<Slot> {
        self.slot
    }

    /// Stops with no change.
    pub fn stop(&mut self) {
        self.slot = None;
    }

    /// Ends the recording with its result. None, and recording goes on: a modifier, Fn or Caps Lock on its
    /// own. None also when nothing is recording.
    pub fn press(&mut self, press: KeyPress) -> Option<(Slot, Recorded)> {
        let slot = self.slot?;
        if matches!(
            press.code,
            Code::MetaLeft
                | Code::MetaRight
                | Code::ShiftLeft
                | Code::ShiftRight
                | Code::AltLeft
                | Code::AltRight
                | Code::ControlLeft
                | Code::ControlRight
                | Code::Fn
                | Code::FnLock
                | Code::CapsLock
        ) {
            return None;
        }
        self.slot = None;
        let held = press.held & HELD;
        let recorded = match press.code {
            Code::Escape if held.is_empty() => Recorded::Cancel,
            Code::Delete | Code::Backspace if held.is_empty() => Recorded::Clear,
            code => Recorded::Shortcut(HotKey::new(Some(held), code)),
        };
        Some((slot, recorded))
    }
}
