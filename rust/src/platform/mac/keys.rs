//! Key presses: sending Copy and Paste, and seeing which modifier keys are held.

use objc2_app_kit::{NSEvent, NSEventModifierFlags};
use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventType,
};

use crate::types::{Chord, Sent};

const COMMAND: u16 = 0x37;
const C: u16 = 0x08;
const V: u16 = 0x09;

/// Window thread.
pub(super) fn modifiers_down() -> bool {
    NSEvent::modifierFlags_class().intersects(
        NSEventModifierFlags::Command
            | NSEventModifierFlags::Shift
            | NSEventModifierFlags::Option
            | NSEventModifierFlags::Control,
    )
}

/// Presses and releases Command around the key. With only the flag set on the key itself, Command would stay
/// down for the whole system. macOS does not say whether an event arrived, so the answer is never `Partly`.
pub(super) fn send(chord: Chord) -> Sent {
    let key = match chord {
        Chord::Copy => C,
        Chord::Paste => V,
    };
    let command = CGEventFlags::MaskCommand;
    // A source of our own, so keys the person holds do not mix with these.
    let source = CGEventSource::new(CGEventSourceStateID::Private);
    let event = |code, down, flags| {
        let event = CGEvent::new_keyboard_event(source.as_deref(), code, down)?;
        if code == COMMAND {
            CGEvent::set_type(Some(&event), CGEventType::FlagsChanged);
        }
        CGEvent::set_flags(Some(&event), flags);
        Some(event)
    };
    // All four are made before the first is sent, so it is all or nothing.
    let events: Option<Vec<_>> = [
        event(COMMAND, true, command),
        event(key, true, command),
        event(key, false, command),
        event(COMMAND, false, CGEventFlags(0)),
    ]
    .into_iter()
    .collect();
    let Some(events) = events else {
        return Sent::None;
    };
    for event in &events {
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(event));
    }
    Sent::All
}
