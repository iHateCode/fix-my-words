//! Rule 3, the part that the worker's own interface shows: after a crash of the worker's thread the person's
//! clipboard is back where that is possible.

use std::sync::atomic::Ordering;
use std::time::Duration;

use fix_my_words_poc::controller::Command;
use fix_my_words_poc::types::*;

#[allow(dead_code)] // each test file uses a different part of the rig
mod safety_support;
use safety_support::desktop::{Contents, FakeDesktop};
use safety_support::*;

fn by_copy(rig: &Rig) {
    let mut state = rig.desktop.state();
    state.direct = DirectRead::Unavailable;
    state.after_copy = vec![(Duration::from_millis(30), Contents::text(SELECTED))];
}

/// An image, so that "put back" means all of it and not only a text.
fn theirs(rig: &Rig) -> Contents {
    let image = Contents::of("image", b"png");
    rig.desktop.state().write(image.clone());
    image
}

fn assert_back(rig: &mut Rig, image: &Contents, case: &str) {
    rig.end();
    assert!(
        rig.desktop.state().clipboard == *image,
        "{case}: the clipboard holds {:?}",
        rig.desktop.state().text()
    );
    assert!(!rig.in_use.load(Ordering::SeqCst), "{case}: flag left set");
}

/// The press whose work crashes.
fn press(rig: &Rig) {
    rig.ai.reply(&[RESULT], Some(Ok(())));
    rig.press(Some(0), false);
}

fn wait_idle(rig: &Rig) {
    for _ in 0..5000 {
        if !rig.in_use.load(Ordering::SeqCst) {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_crash_during_the_first_read_puts_the_clipboard_back() {
    // Before the app has copied, and after it has.
    for at in [At::Keys(Chord::Copy), At::ClipboardText] {
        let mut rig = Rig::new();
        by_copy(&rig);
        let image = theirs(&rig);
        rig.crash_at(at);
        press(&rig);
        wait_idle(&rig);
        assert_back(&mut rig, &image, &format!("{at:?}"));
    }
}

#[test]
fn a_crash_during_the_request_leaves_the_clipboard() {
    let mut rig = Rig::new();
    by_copy(&rig);
    let image = theirs(&rig);
    rig.crash_request.store(true, Ordering::SeqCst);
    press(&rig);
    wait_idle(&rig);
    assert_back(&mut rig, &image, "request");
}

#[test]
fn a_crash_during_the_paste_puts_the_clipboard_back() {
    for at in [At::Keys(Chord::Paste), At::AfterPaste] {
        let mut rig = Rig::new();
        let image = theirs(&rig);
        rig.review();
        rig.crash_at(at);
        rig.exclusive(Command::Accept { had_keyboard: true });
        wait_idle(&rig);
        assert_back(&mut rig, &image, &format!("{at:?}"));
    }
}

#[test]
fn a_crash_during_the_second_read_puts_the_clipboard_back_and_pastes_nothing() {
    for at in [At::Keys(Chord::Copy), At::ClipboardText] {
        let mut rig = Rig::new();
        by_copy(&rig);
        let image = theirs(&rig);
        rig.review();
        rig.crash_at(at);
        rig.exclusive(Command::Accept {
            had_keyboard: false,
        });
        wait_idle(&rig);
        assert_back(&mut rig, &image, &format!("{at:?}"));
        assert!(rig.pasted().is_empty(), "{at:?}");
    }
}

/// What someone else wrote is newer than what the worker held, and stays.
#[test]
fn a_crash_does_not_overwrite_a_newer_clipboard() {
    let mut rig = Rig::new();
    rig.review();
    rig.at(At::Keys(Chord::Paste), |desktop: &FakeDesktop| {
        desktop.state().write(Contents::text("newer"));
        panic!("made to crash");
    });
    rig.exclusive(Command::Accept { had_keyboard: true });
    wait_idle(&rig);
    rig.end();
    assert_eq!(rig.clipboard().as_deref(), Some("newer"));
}

/// A slow app could still paste what is on the clipboard, so a password never goes back after Paste.
#[test]
fn a_crash_after_paste_does_not_put_a_password_back() {
    let mut rig = Rig::new();
    let mut password = Contents::text("hunter2");
    password.secret = true;
    rig.desktop.state().write(password);
    rig.review();
    rig.crash_at(At::AfterPaste);
    rig.exclusive(Command::Accept { had_keyboard: true });
    wait_idle(&rig);
    rig.end();
    assert_eq!(rig.clipboard().as_deref(), Some(RESULT));
}
