//! Piece 4, two threads: the worker adds while the window reads and deletes. A named pipe in the place of
//! the file, or a settings lock that the test holds, stops one of them at a known point.
#![cfg(not(target_os = "windows"))]

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::FileTypeExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

#[allow(dead_code)]
mod history_support;
use history_support::*;

/// Long enough for a thread that is not held back to finish.
const A_MOMENT: Duration = Duration::from_millis(300);
const AT_MOST: Duration = Duration::from_secs(5);

/// Runs `work` on its own thread. The receiver gets its answer when it is done.
fn beside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (done, answer) = mpsc::channel();
    thread::spawn(move || {
        let _ = done.send(work());
    });
    answer
}

/// Puts a named pipe where the file goes and starts a read, which now stands inside the history's lock.
/// Writing the text to the pipe and dropping it lets the read go on.
fn held_read(rig: &Rig) -> (fs::File, Receiver<Vec<String>>) {
    let path = rig.folder.join(FILE);
    let made = std::process::Command::new("mkfifo").arg(&path).status();
    assert!(made.unwrap().success());
    let history = rig.history.clone();
    let read = beside(move || originals(&history.entries()));
    // Opening to write waits until the reader has opened.
    let pipe = OpenOptions::new().write(true).open(&path).unwrap();
    (pipe, read)
}

/// Holds the settings' lock until the returned sender is used.
fn held_settings(rig: &Rig) -> (mpsc::Sender<bool>, Receiver<()>) {
    let preferences = rig.preferences.clone();
    let (release, wait) = mpsc::channel::<bool>();
    let (inside, entered) = mpsc::channel();
    let done = beside(move || {
        preferences.change(|preferences| {
            inside.send(()).unwrap();
            preferences.keep_history = wait.recv().unwrap();
        });
    });
    entered.recv_timeout(AT_MOST).unwrap();
    (release, done)
}

fn add_beside(rig: &Rig, original: &'static str) -> Receiver<()> {
    use fix_my_words_poc::controller::Keeper;
    let history = rig.history.clone();
    beside(move || history.add("n", original, "r"))
}

#[test]
fn a_clear_waits_for_a_read_that_is_under_way() {
    let rig = start_empty();
    let (mut pipe, read) = held_read(&rig);
    let history = rig.history.clone();
    let cleared = beside(move || history.clear().is_ok());
    assert!(
        cleared.recv_timeout(A_MOMENT).is_err(),
        "clear did not wait"
    );
    pipe.write_all(b"[]").unwrap();
    drop(pipe);
    assert!(read.recv_timeout(AT_MOST).unwrap().is_empty());
    assert!(cleared.recv_timeout(AT_MOST).unwrap());
    assert!(history_names(&rig.folder).is_empty());
}

/// The switch is looked at once the history is free, not before: a fix that waits when the person switches
/// history off is not saved.
#[test]
fn a_fix_that_waits_while_history_is_switched_off_is_not_written() {
    let rig = start_empty();
    let (mut pipe, read) = held_read(&rig);
    let added = add_beside(&rig, "on its way");
    assert!(added.recv_timeout(A_MOMENT).is_err(), "add did not wait");
    rig.switch(false);
    pipe.write_all(b"[]").unwrap();
    drop(pipe);
    read.recv_timeout(AT_MOST).unwrap();
    added
        .recv_timeout(AT_MOST)
        .expect("add read the file, although history is off");
    let kind = fs::symlink_metadata(rig.folder.join(FILE))
        .unwrap()
        .file_type();
    assert!(kind.is_fifo(), "something was written");
    assert_eq!(history_names(&rig.folder), [FILE]);
}

/// A fix is on its way, the person deletes everything: the delete waits for the fix and takes it too.
#[test]
fn a_fix_on_its_way_does_not_come_back_after_a_clear() {
    let rig = start_with(&versioned(&[made(5, "n", "old", "r")]));
    let (release, held) = held_settings(&rig);
    let added = add_beside(&rig, "on its way");
    thread::sleep(A_MOMENT);
    let history = rig.history.clone();
    let cleared = beside(move || history.clear().is_ok());
    assert!(
        cleared.recv_timeout(A_MOMENT).is_err(),
        "clear did not wait"
    );
    release.send(true).unwrap();
    held.recv_timeout(AT_MOST).unwrap();
    added.recv_timeout(AT_MOST).unwrap();
    assert!(cleared.recv_timeout(AT_MOST).unwrap());
    assert!(
        history_names(&rig.folder).is_empty(),
        "{:?}",
        names(&rig.folder)
    );
}

#[test]
fn a_read_and_the_question_about_stored_fixes_wait_for_a_fix_that_is_being_saved() {
    let rig = start_empty();
    let (release, held) = held_settings(&rig);
    let added = add_beside(&rig, "on its way");
    thread::sleep(A_MOMENT);
    let history = rig.history.clone();
    let read = beside(move || originals(&history.entries()));
    let history = rig.history.clone();
    let holds = beside(move || history.holds_fixes());
    assert!(read.recv_timeout(A_MOMENT).is_err(), "entries did not wait");
    assert!(
        holds.recv_timeout(A_MOMENT).is_err(),
        "holds_fixes did not wait"
    );
    release.send(true).unwrap();
    held.recv_timeout(AT_MOST).unwrap();
    added.recv_timeout(AT_MOST).unwrap();
    assert_eq!(read.recv_timeout(AT_MOST).unwrap(), ["on its way"]);
    assert!(holds.recv_timeout(AT_MOST).unwrap());
}

#[test]
fn many_fixes_from_many_threads_are_all_kept() {
    use fix_my_words_poc::controller::Keeper;
    let rig = start_empty();
    thread::scope(|scope| {
        for thread in 0..6 {
            let history = &rig.history;
            scope.spawn(move || {
                for number in 0..20 {
                    history.add("n", &format!("{thread}-{number}"), "r");
                }
            });
        }
    });
    let mut kept = rig.originals();
    kept.sort();
    kept.dedup();
    assert_eq!(kept.len(), 120);
}

/// Adds on another thread, numbered, until `stop`. `added` counts those that have returned.
fn adding(rig: &Rig, stop: &Arc<AtomicBool>, added: &Arc<AtomicUsize>) -> Receiver<()> {
    use fix_my_words_poc::controller::Keeper;
    let (history, stop, added) = (rig.history.clone(), stop.clone(), added.clone());
    beside(move || {
        while !stop.load(Ordering::SeqCst) {
            let number = added.load(Ordering::SeqCst);
            history.add("n", &number.to_string(), "r");
            added.store(number + 1, Ordering::SeqCst);
        }
    })
}

fn wait_for(added: &AtomicUsize, count: usize) {
    for _ in 0..20_000 {
        if added.load(Ordering::SeqCst) >= count {
            return;
        }
        thread::sleep(Duration::from_millis(1));
    }
    panic!("the adds stopped");
}

/// Test 35: history switched off and then `clear`, while many fixes arrive.
#[test]
fn after_off_and_clear_no_fix_comes_back_and_none_is_written() {
    for _ in 0..4 {
        let rig = start_empty();
        let stop = Arc::new(AtomicBool::new(false));
        let added = Arc::new(AtomicUsize::new(0));
        let done = adding(&rig, &stop, &added);
        wait_for(&added, 3);
        rig.switch(false);
        rig.history.clear().unwrap();
        let so_far = added.load(Ordering::SeqCst);
        wait_for(&added, so_far + 8);
        stop.store(true, Ordering::SeqCst);
        done.recv_timeout(AT_MOST).unwrap();
        assert!(
            history_names(&rig.folder).is_empty(),
            "{:?}",
            names(&rig.folder)
        );
    }
}

#[test]
fn no_fix_that_was_saved_before_a_clear_is_there_after_it() {
    for _ in 0..8 {
        let rig = start_empty();
        let stop = Arc::new(AtomicBool::new(false));
        let added = Arc::new(AtomicUsize::new(0));
        let done = adding(&rig, &stop, &added);
        wait_for(&added, 5);
        let before = added.load(Ordering::SeqCst);
        rig.history.clear().unwrap();
        wait_for(&added, before + 3);
        stop.store(true, Ordering::SeqCst);
        done.recv_timeout(AT_MOST).unwrap();
        for original in rig.originals() {
            assert!(
                original.parse::<usize>().unwrap() >= before,
                "{original} came back"
            );
        }
    }
}
