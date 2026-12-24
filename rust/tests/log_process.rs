//! Piece 6: the log of the whole program, and the line about a crash. `write_to`, the run and the panic
//! hook belong to the process, so the test runs itself again as a child and reads what that one wrote.

use std::fs;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use fix_my_words_poc::log::{
    self, FILE, Run, Safe, crash_place, event, event_with, last_lines, set_run, step, write_to,
};

#[allow(dead_code)]
mod start_support;
use start_support::folder;

const FOLDER: &str = "FMW_TEST_LOG_FOLDER";
/// Looks like a key and like the person's own words.
const SECRET: &str = "sk-or-v1-9f8e7d6c5b4a zebra quarterly salary";

fn child(folder: &std::path::Path) {
    event("before.log", &[]);
    assert!(last_lines(10).is_empty(), "lines before write_to");
    write_to(folder);
    event(step::START, &[]);
    let run = Run::random();
    set_run(Some(run));
    event_with(
        step::REQUEST,
        &[("model", Safe::model("openai/gpt-5"))],
        &[("chars", 5)],
    );
    event(step::END, &[("ms", 7)]);
    std::thread::spawn(|| event("other.thread", &[]))
        .join()
        .unwrap();
    set_run(None);
    event(step::EXIT, &[]);

    log::hide_panic_messages();
    let at = line!() + 1;
    let crashed = std::thread::spawn(|| panic!("could not parse {SECRET:?}")).join();
    assert!(crashed.is_err());

    let lines = last_lines(100);
    let without_time: Vec<&str> = lines.iter().map(|l| l.split_once(' ').unwrap().1).collect();
    assert_eq!(
        without_time[..5],
        [
            "------ app.start".to_string(),
            format!("{run} fix.request model=openai/gpt-5 chars=5"),
            format!("{run} fix.end ms=7"),
            "------ other.thread".to_string(),
            "------ app.exit".to_string(),
        ]
    );
    assert_eq!(lines.len(), 6, "{lines:?}");
    assert_eq!(
        lines[5].split_once(' ').unwrap().1,
        format!("------ panic at {}", crash_place(file!(), at))
    );
    assert_eq!(last_lines(2), lines[4..]);
}

#[test]
fn events_and_crashes_reach_the_file_without_the_crash_message() {
    if let Some(folder) = std::env::var_os(FOLDER) {
        return child(folder.as_ref());
    }
    let folder = folder();
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "events_and_crashes_reach_the_file_without_the_crash_message",
            "--exact",
            "--nocapture",
        ])
        .env(FOLDER, &folder)
        .env_remove("RUST_BACKTRACE")
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "the child failed: {errors}");

    let text = fs::read_to_string(folder.join(FILE)).unwrap();
    for part in ["sk-or", "9f8e7d", "zebra", "salary", "could not parse"] {
        assert!(!text.contains(part), "{part} in the log: {text}");
        assert!(!errors.contains(part), "{part} on standard error: {errors}");
    }
    assert!(!text.contains("before.log"));
    assert!(errors.contains("before.log") && errors.contains("fix.request"));
    let time: u128 = text.split(' ').next().unwrap().parse().unwrap();
    assert!(time >= before && time < before + 60_000);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(folder.join(FILE))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "mode {mode:o}");
    }
}
