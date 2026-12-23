//! Piece 6: when the permission window opens and closes, and what "Start at login" shows. Plan test 21.

use fix_my_words_poc::start::{
    CHECK_EVERY, LoginItem, LoginRow, LoginSwitch, PermissionGate, Step, open_system_settings,
};

#[allow(dead_code)]
mod start_support;
use start_support::FakeSystem;

#[test]
fn the_window_opens_only_without_the_permission() {
    for key_missing in [false, true] {
        let mut gate = PermissionGate::default();
        assert_eq!(gate.start(true, key_missing), Step::Nothing);
        assert_eq!(gate.tick(true), Step::Nothing);
        assert_eq!(gate.tick(false), Step::Nothing);
        let mut gate = PermissionGate::default();
        assert_eq!(gate.start(false, key_missing), Step::ShowPermission);
    }
}

#[test]
fn the_window_opens_once_in_a_run() {
    let mut gate = PermissionGate::default();
    assert_eq!(gate.start(false, false), Step::ShowPermission);
    assert_eq!(gate.start(false, false), Step::Nothing);
    assert_eq!(gate.closed(), Step::Nothing);
    assert_eq!(gate.start(false, false), Step::Nothing);
}

#[test]
fn a_grant_closes_the_window_once() {
    let mut gate = PermissionGate::default();
    gate.start(false, false);
    assert_eq!(gate.tick(false), Step::Nothing);
    assert_eq!(gate.tick(false), Step::Nothing);
    assert_eq!(gate.tick(true), Step::ClosePermission);
    assert_eq!(gate.tick(true), Step::Nothing);
    assert_eq!(gate.closed(), Step::Nothing);
    assert_eq!(gate.tick(true), Step::Nothing);
}

#[test]
fn settings_opens_once_after_the_window_if_the_key_was_missing() {
    // Closed by the app, after a grant.
    let mut gate = PermissionGate::default();
    assert_eq!(gate.start(false, true), Step::ShowPermission);
    assert_eq!(gate.tick(true), Step::ClosePermission);
    assert_eq!(gate.closed(), Step::OpenSettings);
    assert_eq!(gate.closed(), Step::Nothing);
    // Closed by the person, with no grant.
    let mut gate = PermissionGate::default();
    gate.start(false, true);
    assert_eq!(gate.closed(), Step::OpenSettings);
    assert_eq!(gate.tick(true), Step::Nothing);
    assert_eq!(gate.closed(), Step::Nothing);
}

#[test]
fn the_window_looks_once_a_second() {
    assert_eq!(CHECK_EVERY.as_millis(), 1000);
}

#[test]
fn the_button_asks_for_the_permission_and_then_opens_the_page() {
    let system = FakeSystem::default();
    open_system_settings(&system);
    assert_eq!(*system.asked.borrow(), ["ask", "page"]);
}

fn row(shown: bool, on: bool, needs_approval: bool, error: &str) -> LoginRow {
    LoginRow {
        shown,
        on,
        needs_approval,
        error: error.into(),
    }
}

#[test]
fn the_row_shows_what_the_system_says_and_opening_changes_nothing() {
    for (item, expected) in [
        (LoginItem::On, row(true, true, false, "")),
        (LoginItem::NeedsApproval, row(true, true, true, "")),
        (LoginItem::Off, row(true, false, false, "")),
        (LoginItem::NotAvailable, row(false, false, false, "")),
    ] {
        let system = FakeSystem::default();
        system.item.set(item);
        assert_eq!(LoginSwitch::default().open(&system), expected, "{item:?}");
        assert!(system.turned.borrow().is_empty(), "registered by itself");
    }
}

#[test]
fn after_a_change_the_row_shows_what_the_system_says_then() {
    let system = FakeSystem::default();
    let mut switch = LoginSwitch::default();
    switch.open(&system);
    system.becomes.set(LoginItem::NeedsApproval);
    assert_eq!(switch.set(&system, true), row(true, true, true, ""));
    system.becomes.set(LoginItem::Off);
    assert_eq!(switch.set(&system, false), row(true, false, false, ""));
    // Accepted, but the system still says off.
    assert_eq!(switch.set(&system, true), row(true, false, false, ""));
    assert_eq!(*system.turned.borrow(), [true, false, true]);
}

#[test]
fn a_refusal_is_said_and_the_switch_stays_as_the_system_has_it() {
    let system = FakeSystem::default();
    let mut switch = LoginSwitch::default();
    switch.open(&system);
    system
        .refusal
        .replace(Some("Operation not permitted".into()));
    let said = "Couldn't change the login item: Operation not permitted";
    assert_eq!(switch.set(&system, true), row(true, false, false, said));

    system.item.set(LoginItem::On);
    system.becomes.set(LoginItem::On);
    assert_eq!(switch.set(&system, false), row(true, true, false, said));

    // A later success takes the error away.
    system.refusal.replace(None);
    system.becomes.set(LoginItem::Off);
    assert_eq!(switch.set(&system, false), row(true, false, false, ""));
}

#[test]
fn opening_again_has_no_old_error() {
    let system = FakeSystem::default();
    let mut switch = LoginSwitch::default();
    system.refusal.replace(Some("no".into()));
    assert!(!switch.set(&system, true).error.is_empty());
    system.item.set(LoginItem::On);
    assert_eq!(switch.open(&system), row(true, true, false, ""));
}
