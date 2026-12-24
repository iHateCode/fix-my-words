//! Piece 5: the saved text, what the person reads, what may be used, what should be on, and the recorder.
//! Test 17 of the parity plan is here.

use std::collections::BTreeMap;

use fix_my_words_poc::core::commands::{CommandId, FixCommand};
use fix_my_words_poc::core::preferences::Preferences;
use fix_my_words_poc::core::shortcut::{
    KeyPress, Recorded, Recorder, Slot, parse, refusal, shown, wanted,
};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};

#[allow(dead_code)]
mod commands_support;
#[allow(dead_code)]
mod saved_support;
#[allow(dead_code)]
mod shortcut_support;
use commands_support::own;
use shortcut_support::*;

const OWN_KEYS: &str = "Fix My Words needs that shortcut itself.";
const ADD_MODIFIER: &str = "Add ⌘, ⌃ or ⌥ to that key.";
const OPENS_LIST: &str = "This shortcut already opens the command list.";

fn used_by(name: &str) -> String {
    format!("This shortcut is already used by “{name}”.")
}

fn id(number: u128) -> CommandId {
    CommandId(uuid::Uuid::from_u128(number))
}

fn command(number: u128) -> Slot {
    Slot::Command(id(number))
}

fn settings(main: Option<&str>, commands: &[(u128, &str)]) -> Preferences {
    Preferences {
        main_shortcut: main.map(Into::into),
        command_shortcuts: commands
            .iter()
            .map(|(number, text)| (id(*number), text.to_string()))
            .collect(),
        ..Preferences::default()
    }
}

fn three() -> Vec<FixCommand> {
    vec![own(1, "One"), own(2, "Two"), own(3, "Three")]
}

const LETTERS: [Code; 26] = [
    Code::KeyA,
    Code::KeyB,
    Code::KeyC,
    Code::KeyD,
    Code::KeyE,
    Code::KeyF,
    Code::KeyG,
    Code::KeyH,
    Code::KeyI,
    Code::KeyJ,
    Code::KeyK,
    Code::KeyL,
    Code::KeyM,
    Code::KeyN,
    Code::KeyO,
    Code::KeyP,
    Code::KeyQ,
    Code::KeyR,
    Code::KeyS,
    Code::KeyT,
    Code::KeyU,
    Code::KeyV,
    Code::KeyW,
    Code::KeyX,
    Code::KeyY,
    Code::KeyZ,
];

const DIGITS: [Code; 10] = [
    Code::Digit0,
    Code::Digit1,
    Code::Digit2,
    Code::Digit3,
    Code::Digit4,
    Code::Digit5,
    Code::Digit6,
    Code::Digit7,
    Code::Digit8,
    Code::Digit9,
];

const FUNCTION_KEYS: [Code; 20] = [
    Code::F1,
    Code::F2,
    Code::F3,
    Code::F4,
    Code::F5,
    Code::F6,
    Code::F7,
    Code::F8,
    Code::F9,
    Code::F10,
    Code::F11,
    Code::F12,
    Code::F13,
    Code::F14,
    Code::F15,
    Code::F16,
    Code::F17,
    Code::F18,
    Code::F19,
    Code::F20,
];

#[test]
fn a_slot_gives_the_command_of_the_press() {
    assert_eq!(Slot::Main.command(), None);
    assert_eq!(command(7).command(), Some(id(7)));
    assert!(Slot::Main < command(0), "Main sorts first");
}

#[test]
fn the_saved_text_is_read_back() {
    let all = Modifiers::SHIFT | Modifiers::CONTROL | Modifiers::ALT | Modifiers::META;
    for code in LETTERS.iter().chain(&DIGITS).chain(&FUNCTION_KEYS) {
        for held in [Modifiers::META, Modifiers::CONTROL, Modifiers::ALT, all] {
            let shortcut = key(held, *code);
            assert_eq!(parse(&shortcut.to_string()), Some(shortcut));
        }
    }
    let meta_w = key(Modifiers::META | Modifiers::SHIFT, Code::KeyW);
    assert_eq!(parse("shift+meta+KeyW"), Some(meta_w));
    assert_eq!(parse("super+shift+KeyW"), Some(meta_w));
}

#[test]
fn text_that_is_no_shortcut_is_none() {
    let nonsense = [
        "",
        " ",
        "+",
        "banana",
        "shift+meta",
        "meta++KeyW",
        "meta+KeyW+",
        "meta+KeyW+KeyA",
        "KeyW+meta",
        "hyperdrive+KeyW",
        "⇧⌘W",
        "null",
    ];
    for text in nonsense {
        assert_eq!(parse(text), None, "{text:?}");
    }
}

#[test]
fn letters_digits_and_function_keys_are_shown_by_their_name() {
    let before = if cfg!(target_os = "macos") {
        "⌘"
    } else {
        "Ctrl+"
    };
    let names = ('A'..='Z')
        .chain('0'..='9')
        .map(String::from)
        .chain((1..=20).map(|number| format!("F{number}")));
    for (code, name) in LETTERS
        .iter()
        .chain(&DIGITS)
        .chain(&FUNCTION_KEYS)
        .zip(names)
    {
        assert_eq!(shown(&key(COMMAND, *code)), format!("{before}{name}"));
    }
}

#[test]
fn modifiers_are_shown_in_the_systems_order() {
    let all = Modifiers::SHIFT | Modifiers::CONTROL | Modifiers::ALT | Modifiers::META;
    let expected = if cfg!(target_os = "macos") {
        "⌃⌥⇧⌘K"
    } else {
        "Ctrl+Alt+Shift+Win+K"
    };
    assert_eq!(shown(&key(all, Code::KeyK)), expected);
    assert_eq!(shown(&standard()), STANDARD_SHOWN);
}

fn asked(new: HotKey, slot: Slot, settings: &Preferences) -> Option<String> {
    refusal(&new, slot, settings, &three())
}

#[test]
fn copy_and_paste_are_refused_for_every_slot() {
    let none = settings(None, &[]);
    for code in [Code::KeyC, Code::KeyV] {
        for slot in [Slot::Main, command(1)] {
            assert_eq!(
                asked(key(COMMAND, code), slot, &none).as_deref(),
                Some(OWN_KEYS)
            );
        }
        // With one more modifier it is another shortcut.
        for more in [Modifiers::SHIFT, Modifiers::ALT] {
            assert_eq!(asked(key(COMMAND | more, code), Slot::Main, &none), None);
        }
    }
    assert_eq!(asked(key(COMMAND, Code::KeyX), Slot::Main, &none), None);
}

#[test]
fn a_key_needs_cmd_ctrl_or_option() {
    let none = settings(None, &[]);
    for held in [Modifiers::empty(), Modifiers::SHIFT] {
        for code in [
            Code::KeyA,
            Code::Digit1,
            Code::Space,
            Code::Enter,
            Code::ArrowUp,
            Code::F21,
        ] {
            assert_eq!(
                asked(key(held, code), Slot::Main, &none).as_deref(),
                Some(ADD_MODIFIER),
                "{held:?} {code:?}"
            );
        }
        for code in FUNCTION_KEYS {
            assert_eq!(asked(key(held, code), Slot::Main, &none), None, "{code:?}");
        }
    }
    for held in [Modifiers::META, Modifiers::CONTROL, Modifiers::ALT] {
        assert_eq!(
            asked(key(held, Code::KeyA), command(1), &none),
            None,
            "{held:?}"
        );
    }
}

#[test]
fn a_command_cannot_take_the_main_shortcut() {
    let main = settings(Some(&standard().to_string()), &[]);
    assert_eq!(
        asked(standard(), command(1), &main).as_deref(),
        Some(OPENS_LIST)
    );
    assert_eq!(asked(standard(), Slot::Main, &main), None, "its own");
}

#[test]
fn a_shortcut_of_another_command_is_refused_with_its_name() {
    let text = spare(Code::KeyK).to_string();
    let saved = settings(None, &[(2, &text)]);
    for slot in [Slot::Main, command(1)] {
        assert_eq!(asked(spare(Code::KeyK), slot, &saved), Some(used_by("Two")));
    }
    assert_eq!(
        asked(spare(Code::KeyK), command(2), &saved),
        None,
        "its own"
    );
    assert_eq!(asked(spare(Code::KeyL), command(1), &saved), None);

    let named = |name: &str| refusal(&spare(Code::KeyK), Slot::Main, &saved, &[own(2, name)]);
    assert_eq!(named(""), Some(used_by("Untitled")));
    assert_eq!(named("Make\nshorter"), Some(used_by("Make shorter")));
}

#[test]
fn a_saved_text_in_another_form_still_clashes() {
    let saved = settings(Some("Alt+Cmd+J"), &[(2, "Meta+Option+K")]);
    let typed = |code| key(Modifiers::META | Modifiers::ALT, code);
    assert_eq!(
        asked(typed(Code::KeyJ), command(1), &saved).as_deref(),
        Some(OPENS_LIST)
    );
    assert_eq!(
        asked(typed(Code::KeyK), command(1), &saved),
        Some(used_by("Two"))
    );
}

#[test]
fn a_shortcut_of_a_command_that_is_gone_does_not_count() {
    let text = spare(Code::KeyK).to_string();
    let saved = settings(None, &[(9, &text)]);
    assert_eq!(asked(spare(Code::KeyK), command(1), &saved), None);
}

#[test]
fn the_first_rule_that_fits_wins() {
    let copy = key(COMMAND, Code::KeyC).to_string();
    let both = settings(Some(&copy), &[(2, &copy)]);
    assert_eq!(
        asked(key(COMMAND, Code::KeyC), command(1), &both).as_deref(),
        Some(OWN_KEYS)
    );
    let bare = key(Modifiers::empty(), Code::KeyA).to_string();
    let both = settings(Some(&bare), &[(2, &bare)]);
    let pressed = key(Modifiers::empty(), Code::KeyA);
    assert_eq!(
        asked(pressed, command(1), &both).as_deref(),
        Some(ADD_MODIFIER)
    );
    let text = spare(Code::KeyK).to_string();
    let both = settings(Some(&text), &[(2, &text)]);
    assert_eq!(
        asked(spare(Code::KeyK), command(1), &both).as_deref(),
        Some(OPENS_LIST)
    );
}

#[test]
fn a_new_install_wants_only_the_main_shortcut() {
    let wanted = wanted(&Preferences::default(), &three());
    assert_eq!(wanted.keys, BTreeMap::from([(Slot::Main, standard())]));
    assert!(wanted.unusable.is_empty());
}

#[test]
fn cleared_nonsense_and_orphan_entries_are_left_out_without_a_word() {
    let k = spare(Code::KeyK).to_string();
    for main in [None, Some(""), Some("banana")] {
        let saved = settings(main, &[(1, "nonsense"), (2, &k), (9, "also+nonsense")]);
        let wanted = wanted(&saved, &three());
        assert_eq!(
            wanted.keys,
            BTreeMap::from([(command(2), spare(Code::KeyK))]),
            "{main:?}"
        );
        assert!(wanted.unusable.is_empty(), "{main:?}");
    }
    // An orphan does not take the shortcut from a command that is there.
    let saved = settings(None, &[(9, &k), (2, &k)]);
    let wanted = wanted(&saved, &three());
    assert_eq!(
        wanted.keys,
        BTreeMap::from([(command(2), spare(Code::KeyK))])
    );
    assert!(wanted.unusable.is_empty());
}

#[test]
fn copy_paste_and_bare_keys_from_a_hand_edited_file_are_unusable() {
    let copy = key(COMMAND, Code::KeyC).to_string();
    let paste = key(COMMAND, Code::KeyV).to_string();
    for (main, sentence) in [(copy.as_str(), OWN_KEYS), ("KeyA", ADD_MODIFIER)] {
        let saved = settings(Some(main), &[(1, &paste), (2, "shift+KeyB")]);
        let wanted = wanted(&saved, &three());
        assert!(wanted.keys.is_empty(), "{main}");
        let expected = BTreeMap::from([
            (Slot::Main, sentence.to_string()),
            (command(1), OWN_KEYS.to_string()),
            (command(2), ADD_MODIFIER.to_string()),
        ]);
        assert_eq!(wanted.unusable, expected, "{main}");
    }
    // Two slots with a bare key: neither is used.
    let saved = settings(Some("KeyA"), &[(1, "KeyA")]);
    assert!(wanted(&saved, &three()).keys.is_empty());
}

#[test]
fn of_two_slots_with_one_shortcut_main_wins() {
    let k = spare(Code::KeyK).to_string();
    let wanted = wanted(&settings(Some(&k), &[(1, &k)]), &three());
    assert_eq!(
        wanted.keys,
        BTreeMap::from([(Slot::Main, spare(Code::KeyK))])
    );
    assert_eq!(
        wanted.unusable,
        BTreeMap::from([(command(1), OPENS_LIST.to_string())])
    );
}

#[test]
fn of_two_commands_with_one_shortcut_the_higher_in_the_list_wins() {
    let saved = settings(None, &[(1, "meta+alt+KeyK"), (2, "alt+meta+KeyK")]);
    let shortcut = key(Modifiers::META | Modifiers::ALT, Code::KeyK);
    // The list's order decides, not the ids'.
    for (list, winner, loser, name) in [
        ([own(1, "One"), own(2, "Two")], 1, 2, "One"),
        ([own(2, "Two"), own(1, "One")], 2, 1, "Two"),
    ] {
        let wanted = wanted(&saved, &list);
        assert_eq!(wanted.keys, BTreeMap::from([(command(winner), shortcut)]));
        assert_eq!(
            wanted.unusable,
            BTreeMap::from([(command(loser), used_by(name))])
        );
    }
}

fn press(held: Modifiers, code: Code) -> KeyPress {
    KeyPress { code, held }
}

fn recording(slot: Slot) -> Recorder {
    let mut recorder = Recorder::default();
    recorder.start(slot);
    recorder
}

#[test]
fn one_box_records_at_a_time() {
    let mut recorder = Recorder::default();
    assert_eq!(recorder.recording(), None);
    assert_eq!(recorder.press(press(COMMAND, Code::KeyK)), None);
    recorder.start(Slot::Main);
    recorder.start(command(1));
    assert_eq!(recorder.recording(), Some(command(1)));
    recorder.stop();
    assert_eq!(recorder.recording(), None);
    assert_eq!(recorder.press(press(COMMAND, Code::KeyK)), None);
}

#[test]
fn a_full_press_ends_the_recording_with_its_shortcut() {
    for held in [
        COMMAND | Modifiers::SHIFT,
        Modifiers::ALT,
        Modifiers::empty(),
    ] {
        let mut recorder = recording(command(1));
        let expected = Recorded::Shortcut(key(held, Code::KeyE));
        assert_eq!(
            recorder.press(press(held, Code::KeyE)),
            Some((command(1), expected))
        );
        assert_eq!(recorder.recording(), None);
        assert_eq!(
            recorder.press(press(held, Code::KeyE)),
            None,
            "it has ended"
        );
    }
}

#[test]
fn bare_escape_cancels_and_bare_delete_clears() {
    for (code, result) in [
        (Code::Escape, Recorded::Cancel),
        (Code::Delete, Recorded::Clear),
        (Code::Backspace, Recorded::Clear),
    ] {
        let mut recorder = recording(Slot::Main);
        let pressed = recorder.press(press(Modifiers::empty(), code));
        assert_eq!(pressed, Some((Slot::Main, result)), "{code:?}");
        assert_eq!(recorder.recording(), None);
        for held in [COMMAND, Modifiers::SHIFT] {
            let mut recorder = recording(Slot::Main);
            let shortcut = Recorded::Shortcut(key(held, code));
            assert_eq!(
                recorder.press(press(held, code)),
                Some((Slot::Main, shortcut))
            );
        }
    }
}

#[test]
fn a_modifier_fn_or_caps_lock_alone_keeps_recording() {
    let alone = [
        (Code::ShiftLeft, Modifiers::SHIFT),
        (Code::ShiftRight, Modifiers::SHIFT),
        (Code::ControlLeft, Modifiers::CONTROL),
        (Code::ControlRight, Modifiers::CONTROL),
        (Code::AltLeft, Modifiers::ALT),
        (Code::AltRight, Modifiers::ALT),
        (Code::MetaLeft, Modifiers::META),
        (Code::MetaRight, Modifiers::META),
        (Code::Fn, Modifiers::empty()),
        (Code::CapsLock, Modifiers::empty()),
    ];
    let mut recorder = recording(Slot::Main);
    for (code, held) in alone {
        for held in [held, Modifiers::empty(), held | Modifiers::SHIFT] {
            assert_eq!(recorder.press(press(held, code)), None, "{code:?}");
            assert_eq!(recorder.recording(), Some(Slot::Main), "{code:?}");
        }
    }
}
