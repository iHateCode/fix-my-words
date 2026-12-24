//! Piece 5: the table that compares what is registered with what is wanted.

use std::collections::BTreeMap;

use fix_my_words_poc::core::commands::CommandId;
use fix_my_words_poc::core::shortcut::Slot;
use fix_my_words_poc::shortcuts::Table;
use global_hotkey::hotkey::{Code, HotKey};

#[allow(dead_code)]
mod shortcut_support;
use shortcut_support::*;

const ONE: Slot = Slot::Command(CommandId(uuid::Uuid::from_u128(1)));
const TWO: Slot = Slot::Command(CommandId(uuid::Uuid::from_u128(2)));

fn x() -> HotKey {
    spare(Code::KeyX)
}
fn y() -> HotKey {
    spare(Code::KeyY)
}
fn z() -> HotKey {
    spare(Code::KeyZ)
}

fn map(slots: &[(Slot, HotKey)]) -> BTreeMap<Slot, HotKey> {
    slots.iter().copied().collect()
}

fn new() -> (System, Table<System>) {
    let system = System::default();
    (system.clone(), Table::new(system))
}

/// The system, the table and its presses all say the same.
fn holds(system: &System, table: &Table<System>, slots: &[(Slot, HotKey)]) {
    assert_eq!(table.registered(), &map(slots));
    assert_eq!(system.held(), sorted_ids(slots.iter().map(|(_, key)| *key)));
    for (slot, key) in slots {
        assert_eq!(table.slot(key.id()), Some(*slot));
    }
}

#[test]
fn it_starts_empty_and_on() {
    let (system, mut table) = new();
    holds(&system, &table, &[]);
    assert_eq!(table.slot(x().id()), None);
    assert!(!table.refused(Slot::Main));
    table.set(map(&[(Slot::Main, x()), (ONE, y())]));
    holds(&system, &table, &[(Slot::Main, x()), (ONE, y())]);
}

#[test]
fn only_what_differs_is_changed() {
    let (system, mut table) = new();
    table.set(map(&[(Slot::Main, x()), (ONE, y())]));
    let before = system.calls();
    table.set(map(&[(Slot::Main, x()), (ONE, y())]));
    assert_eq!(system.calls(), before, "nothing differs");
    table.set(map(&[(Slot::Main, x()), (ONE, z())]));
    assert_eq!(system.calls(), before + 2, "one given back, one registered");
    holds(&system, &table, &[(Slot::Main, x()), (ONE, z())]);
    assert_eq!(table.slot(y().id()), None);
    table.set(map(&[(ONE, z())]));
    holds(&system, &table, &[(ONE, z())]);
    assert_eq!(table.slot(x().id()), None);
}

#[test]
fn two_slots_can_swap() {
    let (system, mut table) = new();
    table.set(map(&[(Slot::Main, x()), (ONE, y()), (TWO, z())]));
    table.set(map(&[(Slot::Main, y()), (ONE, x()), (TWO, z())]));
    holds(
        &system,
        &table,
        &[(Slot::Main, y()), (ONE, x()), (TWO, z())],
    );
    table.set(map(&[(Slot::Main, z()), (ONE, y()), (TWO, x())]));
    holds(
        &system,
        &table,
        &[(Slot::Main, z()), (ONE, y()), (TWO, x())],
    );
    for slot in [Slot::Main, ONE, TWO] {
        assert!(!table.refused(slot));
    }
}

#[test]
fn a_refused_new_shortcut_leaves_the_old_one_on() {
    let (system, mut table) = new();
    table.set(map(&[(Slot::Main, x()), (ONE, y())]));
    system.another_program_takes(z());
    table.set(map(&[(Slot::Main, z()), (ONE, y())]));
    holds(&system, &table, &[(Slot::Main, x()), (ONE, y())]);
    assert!(table.refused(Slot::Main));
    assert!(!table.refused(ONE));
    assert_eq!(table.slot(z().id()), None);
    // The same again changes nothing.
    table.set(map(&[(Slot::Main, z()), (ONE, y())]));
    holds(&system, &table, &[(Slot::Main, x()), (ONE, y())]);
    assert!(table.refused(Slot::Main));
    // Back to the old one.
    table.set(map(&[(Slot::Main, x()), (ONE, y())]));
    holds(&system, &table, &[(Slot::Main, x()), (ONE, y())]);
    assert!(!table.refused(Slot::Main));
}

#[test]
fn a_refused_shortcut_with_no_old_one_leaves_the_others_on() {
    let (system, mut table) = new();
    system.another_program_takes(x());
    table.set(map(&[(Slot::Main, x()), (ONE, y())]));
    holds(&system, &table, &[(ONE, y())]);
    assert!(table.refused(Slot::Main));
    table.set(map(&[(ONE, y())]));
    assert!(!table.refused(Slot::Main), "it wants nothing now");
}

#[test]
fn a_later_shortcut_that_is_free_ends_the_refusal() {
    let (system, mut table) = new();
    system.another_program_takes(z());
    table.set(map(&[(Slot::Main, z())]));
    table.set(map(&[(Slot::Main, x())]));
    holds(&system, &table, &[(Slot::Main, x())]);
    assert!(!table.refused(Slot::Main));
}

#[test]
fn a_refused_slot_does_not_keep_what_another_slot_now_has() {
    // Both ways round, as the slots have an order.
    for (loses, takes) in [(Slot::Main, ONE), (ONE, Slot::Main)] {
        let (system, mut table) = new();
        table.set(map(&[(loses, x())]));
        system.another_program_takes(z());
        table.set(map(&[(loses, z()), (takes, x())]));
        holds(&system, &table, &[(takes, x())]);
        assert!(table.refused(loses));
        assert!(!table.refused(takes));
    }
}

#[test]
fn off_gives_everything_back_and_on_registers_what_was_last_wanted() {
    let (system, mut table) = new();
    table.set(map(&[(Slot::Main, x())]));
    table.set_on(false);
    holds(&system, &table, &[]);
    assert_eq!(table.slot(x().id()), None);
    let off = system.calls();
    table.set(map(&[(Slot::Main, y()), (ONE, z())]));
    table.set_on(false);
    assert_eq!(system.calls(), off, "nothing is registered while off");
    holds(&system, &table, &[]);
    table.set_on(true);
    holds(&system, &table, &[(Slot::Main, y()), (ONE, z())]);
    let on = system.calls();
    table.set_on(true);
    assert_eq!(system.calls(), on, "the same value again does nothing");
}

#[test]
fn a_refusal_shows_when_it_comes_back_on() {
    let (system, mut table) = new();
    table.set(map(&[(Slot::Main, x()), (ONE, y())]));
    table.set_on(false);
    system.another_program_takes(x());
    table.set_on(true);
    holds(&system, &table, &[(ONE, y())]);
    assert!(table.refused(Slot::Main));
    system.another_program_quits();
    table.set_on(false);
    table.set_on(true);
    holds(&system, &table, &[(Slot::Main, x()), (ONE, y())]);
    assert!(!table.refused(Slot::Main));
}
