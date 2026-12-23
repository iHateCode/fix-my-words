//! Piece 4: no saved text reaches a log line or an error. The work runs in a second copy of this test
//! program, so that everything it writes can be read.
#![cfg(not(target_os = "windows"))]

use std::fs;
use std::sync::atomic::AtomicBool;

use fix_my_words_poc::history::{HistoryList, HistorySwitch, Side, copy_kept};
use serde_json::json;

#[allow(dead_code)]
mod history_support;
use history_support::*;
#[allow(dead_code)]
mod support;
use support::desktop::{FakeDesktop, SetText};

const CHILD: &str = "FMW_HISTORY_PRIVATE_CHILD";
const MARK: &str = "zqx-private";
const BEFORE: &str = "<<a fix that cannot be saved>>";
const AFTER: &str = "<<done>>";

fn secret(which: &str) -> String {
    format!("{MARK}-{which}")
}

/// Does everything that could say something, with marked texts.
fn work() {
    let fix = |rig: &Rig| rig.add(&secret("name"), &secret("original"), &secret("result"));
    let say = |rig: &Rig| {
        println!("{:?} {:?}", rig.history.problem(), rig.history.sentence());
    };

    let rig = start_empty();
    fix(&rig);
    let history = rig.history.entries();
    assert_eq!(history.0.len(), 1);
    let mut list = HistoryList::new(rig.history.clone());
    list.set_search(MARK);
    let desktop = FakeDesktop::new();
    let in_use = AtomicBool::new(false);
    for set_text in [SetText::Works, SetText::Fails] {
        desktop.state().set_text = set_text;
        copy_kept(&desktop, &in_use, list.text(0, Side::Original).unwrap());
    }

    // A write that fails.
    fs::create_dir(rig.folder.join("history.new")).unwrap();
    eprintln!("{BEFORE}");
    fix(&rig);
    eprintln!("{AFTER}");
    let failed = rig.history.clear();
    println!("{failed:?}");
    if let Err(error) = failed {
        println!("{error}");
    }

    // Settings that cannot be saved.
    fs::create_dir(rig.folder.join("settings.new")).unwrap();
    let mut switch = HistorySwitch::new(rig.history.clone(), rig.preferences.clone());
    switch.turn(false);
    println!("{:?}", switch.alert());
    switch.ask_clear();
    switch.confirm();
    println!("{:?}", switch.alert());

    // Files that cannot be used.
    let entry = json!({"id": "A", "date": swift_now(), "commandName": secret("name"),
        "original": secret("original"), "result": secret("result")});
    let texts = [
        secret("not json"),
        versioned(&[entry.clone(), json!(secret("bad entry"))]),
        json!({"version": 2, "entries": [entry.clone()]}).to_string(),
        json!({"version": secret("version"), "entries": [entry.clone()]}).to_string(),
    ];
    for text in &texts {
        let rig = start_with(text);
        say(&rig);
        fix(&rig);
        say(&rig);
    }
    let not_kept = folder();
    put(&not_kept, FILE, secret("not json").as_bytes());
    fs::create_dir(not_kept.join("history.new")).unwrap();
    let rig = start_on(&not_kept);
    say(&rig);
    fix(&rig);
    let closed = folder();
    put(&closed, FILE, versioned(&[entry]).as_bytes());
    set_mode(&closed.join(FILE), 0o000);
    let rig = start_on(&closed);
    say(&rig);
    fix(&rig);
}

#[test]
fn child() {
    if std::env::var_os(CHILD).is_some() {
        work();
    }
}

#[test]
fn no_saved_text_is_written_to_the_log_or_an_error() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child", "--nocapture"])
        .env(CHILD, "1")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&output.stdout);
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{out}{log}");
    assert!(!out.contains(MARK), "{out}");
    assert!(!log.contains(MARK), "{log}");

    // A fix that could not be saved is logged, by a name.
    let failed = log
        .split(BEFORE)
        .nth(1)
        .unwrap()
        .split(AFTER)
        .next()
        .unwrap();
    let logged = failed.lines().any(|line| {
        line.split_once(' ')
            .is_some_and(|(time, _)| time.parse::<u64>().is_ok())
    });
    assert!(logged, "{failed:?}");
}
