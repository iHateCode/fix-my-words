//! Part 1A, test 4: whether the open panel has had the keyboard, without a break, since it opened.
//! The call from the system's "lost the keyboard" event to `lost` is proven by hand only.

use fix_my_words_poc::app::keyboard::KeptKeyboard;

fn opened(with_keyboard: bool) -> KeptKeyboard {
    let keyboard = KeptKeyboard::default();
    keyboard.opened(with_keyboard);
    keyboard
}

#[test]
fn a_panel_that_kept_the_keyboard_has_it() {
    let keyboard = opened(true);
    assert!(keyboard.kept(true));
    // Asking changes nothing.
    assert!(keyboard.kept(true));
}

/// Both must be true: the record, and what the system says at this moment.
#[test]
fn the_system_must_also_say_that_the_panel_has_it_now() {
    assert!(!opened(true).kept(false));
}

#[test]
fn a_panel_that_opened_without_the_keyboard_never_kept_it() {
    assert!(!opened(false).kept(true));
}

#[test]
fn a_lost_keyboard_stays_lost_when_the_panel_has_it_again() {
    let keyboard = opened(true);
    keyboard.lost();
    assert!(!keyboard.kept(false));
    // Regained: the system says the panel has it now.
    assert!(!keyboard.kept(true));
}

#[test]
fn a_closed_panel_has_not_kept_it() {
    assert!(!KeptKeyboard::default().kept(true));
    let keyboard = opened(true);
    keyboard.closed();
    assert!(!keyboard.kept(true));
}

#[test]
fn opening_again_starts_afresh() {
    let keyboard = opened(true);
    keyboard.lost();
    keyboard.closed();
    keyboard.opened(true);
    assert!(keyboard.kept(true));

    keyboard.closed();
    keyboard.opened(false);
    assert!(!keyboard.kept(true));
}
