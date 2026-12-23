//! Piece 6: what may stand in a line, and the two log files. Plan test 20.

use std::fs;
use std::path::Path;

use fix_my_words_poc::log::{
    FILE, HARD_MAX_BYTES, LogFile, MAX_BYTES, OLD_FILE, Run, Safe, crash_place, line, step,
};

#[allow(dead_code)]
mod start_support;
use start_support::folder;

#[test]
fn only_a_model_shaped_id_is_logged() {
    let longest = format!("a/{}", "b".repeat(62));
    for good in [
        "anthropic/claude-sonnet-4.5",
        "openai/gpt-5:free",
        "A_b.c-9/E.f_g:h-1",
        longest.as_str(),
    ] {
        assert_eq!(Safe::model(good).as_str(), good);
    }
    assert_eq!(
        Safe::model("  openai/gpt-5:free \n").as_str(),
        "openai/gpt-5:free"
    );
    for empty in ["", "   ", " \n\t"] {
        assert_eq!(Safe::model(empty).as_str(), "(default)");
    }
    let too_long = format!("a/{}", "b".repeat(63));
    for bad in [
        "sk-or-v1-0123456789abcdef0123456789abcdef",
        "sk-or/v1-abc",
        "x/sk-or-abc",
        "x/SK-or-abc",
        "x/Sk-or-abc",
        "my secret note",
        "no-slash-here",
        "a/b c",
        "a/b\nc",
        "a/b/c",
        "/b",
        "a/",
        "-a/b",
        "a/-b",
        ".a/b",
        "a:b/c",
        "a/b=c",
        "é/b",
        "a/bé",
        too_long.as_str(),
    ] {
        assert_eq!(Safe::model(bad).as_str(), "(custom)", "{bad:?}");
    }
}

fn app(id: Option<&str>) -> String {
    Safe::app(id).as_str().to_string()
}

#[test]
fn a_bundle_id_is_cut_to_safe_letters() {
    assert_eq!(app(Some("com.apple.Notes")), "com.apple.Notes");
    assert_eq!(app(Some("a-_./:+@Z9")), "a-_./:+@Z9");
    assert_eq!(app(None), "(none)");
    assert_eq!(app(Some("")), "(none)");
    assert_eq!(app(Some(" \n=()")), "(other)");
    assert_eq!(app(Some("日本語é")), "(other)");
    assert_eq!(
        app(Some("com.x y\n1 fix.paste ok=1\tz")),
        "com.xy1fix.pasteok1z"
    );
    assert_eq!(app(Some(&"a".repeat(65))), "a".repeat(64));
    // Cut to 64 after the unsafe letters are gone.
    let spaced = format!("{}{}", " ".repeat(40), "b".repeat(64));
    assert_eq!(app(Some(&spaced)), "b".repeat(64));
}

#[test]
fn a_line_is_time_run_name_words_and_numbers() {
    assert_eq!(
        line(1_700_000_000_000, None, step::END, &[], &[]),
        "1700000000000 ------ fix.end\n"
    );
    let words = [
        ("app", Safe::app(Some("com.apple.Notes"))),
        ("model", Safe::model("a secret")),
    ];
    assert_eq!(
        line(
            5,
            None,
            step::REQUEST,
            &words,
            &[("chars", 12), ("code", -3)]
        ),
        "5 ------ fix.request app=com.apple.Notes model=(custom) chars=12 code=-3\n"
    );
    let run = Run::random();
    assert_eq!(
        line(5, Some(run), step::READ, &[], &[]),
        format!("5 {run} fix.read\n")
    );
}

#[test]
fn a_run_is_six_hex_digits_and_new_each_time() {
    let mut seen = std::collections::HashSet::new();
    for _ in 0..200 {
        let run = Run::random().to_string();
        assert_eq!(run.len(), 6, "{run}");
        assert!(
            run.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
            "{run}"
        );
        seen.insert(run);
    }
    assert!(seen.len() > 190);
}

#[test]
fn lines_are_added_and_the_last_ones_are_given_back() {
    let folder = folder();
    let log = LogFile::new(&folder);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0, "new touched it");
    assert!(log.last_lines(10).is_empty());
    for text in ["one\n", "two\n", "three\n"] {
        log.append(text);
    }
    assert_eq!(
        fs::read_to_string(folder.join(FILE)).unwrap(),
        "one\ntwo\nthree\n"
    );
    assert_eq!(log.last_lines(10), ["one", "two", "three"]);
    assert_eq!(log.last_lines(2), ["two", "three"]);
    assert!(log.last_lines(0).is_empty());
    // A second start adds to the same file.
    LogFile::new(&folder).append("four\n");
    assert_eq!(log.last_lines(2), ["three", "four"]);
}

#[test]
fn lines_from_several_threads_do_not_mix() {
    let folder = folder();
    let log = LogFile::new(&folder);
    std::thread::scope(|scope| {
        for letter in ["a", "b", "c", "d"] {
            let log = &log;
            scope.spawn(move || {
                let text = format!("{}\n", letter.repeat(500));
                for _ in 0..200 {
                    log.append(&text);
                }
            });
        }
    });
    let lines = log.last_lines(1000);
    assert_eq!(lines.len(), 800);
    for text in lines {
        assert_eq!(text.len(), 500);
        assert!(text.bytes().all(|b| b == text.as_bytes()[0]));
    }
}

#[cfg(unix)]
fn owner_only(file: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(file).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "{file:?} has mode {mode:o}");
    assert_eq!(mode & 0o600, 0o600);
}

fn filled(folder: &Path, size: u64) {
    fs::write(folder.join(FILE), vec![b'x'; size as usize]).unwrap();
}

fn size(folder: &Path, name: &str) -> u64 {
    fs::metadata(folder.join(name)).unwrap().len()
}

#[cfg(unix)]
#[test]
fn the_files_are_for_the_owner_only_also_after_a_roll_over() {
    let folder = folder();
    let log = LogFile::new(&folder);
    log.append("first\n");
    owner_only(&folder.join(FILE));
    let big = format!("{}\n", "x".repeat(MAX_BYTES as usize));
    log.append(&big);
    log.append("second\n");
    owner_only(&folder.join(FILE));
    owner_only(&folder.join(OLD_FILE));
}

#[test]
fn only_a_file_over_the_limit_rolls_over() {
    assert_eq!(MAX_BYTES, 1024 * 1024);
    assert_eq!(HARD_MAX_BYTES, 4 * 1024 * 1024);
    let folder = folder();
    let log = LogFile::new(&folder);
    filled(&folder, MAX_BYTES);
    log.append("at\n");
    assert!(!folder.join(OLD_FILE).exists());
    assert_eq!(size(&folder, FILE), MAX_BYTES + 3);

    log.append("over\n");
    assert_eq!(size(&folder, OLD_FILE), MAX_BYTES + 3);
    assert_eq!(fs::read_to_string(folder.join(FILE)).unwrap(), "over\n");
    assert_eq!(log.last_lines(10), ["over"]);

    // The next time, the old file is replaced.
    filled(&folder, MAX_BYTES + 7);
    log.append("again\n");
    assert_eq!(size(&folder, OLD_FILE), MAX_BYTES + 7);
    assert_eq!(fs::read_to_string(folder.join(FILE)).unwrap(), "again\n");
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
}

/// A folder with something in it stands where the old file goes, so the rename fails.
fn cannot_roll() -> std::path::PathBuf {
    let folder = folder();
    fs::create_dir(folder.join(OLD_FILE)).unwrap();
    fs::write(folder.join(OLD_FILE).join("kept"), "kept").unwrap();
    folder
}

#[test]
fn when_it_cannot_roll_over_lines_are_added_up_to_the_hard_limit() {
    let folder = cannot_roll();
    let log = LogFile::new(&folder);
    filled(&folder, MAX_BYTES + 1);
    log.append("still\n");
    assert_eq!(size(&folder, FILE), MAX_BYTES + 7);
    assert!(log.last_lines(1)[0].ends_with("still"));

    filled(&folder, HARD_MAX_BYTES + 1);
    for _ in 0..3 {
        log.append("no-more\n");
    }
    let text = fs::read_to_string(folder.join(FILE)).unwrap();
    assert!(!text.contains("no-more"));
    assert!(text.len() as u64 <= HARD_MAX_BYTES + 200);
    assert!(folder.join(OLD_FILE).join("kept").exists());
}

#[cfg(unix)]
#[test]
fn a_log_that_cannot_be_written_never_stops_the_app() {
    use std::os::unix::fs::PermissionsExt;
    // The folder is a file.
    let file = folder().join("file");
    fs::write(&file, "as it was").unwrap();
    // A folder stands where the log goes.
    let taken = folder();
    fs::create_dir(taken.join(FILE)).unwrap();
    // The folder does not allow writing.
    let closed = folder();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o500)).unwrap();
    for place in [&file, &taken, &closed] {
        let log = LogFile::new(place);
        log.append("a\n");
        log.append("b\n");
        assert!(log.last_lines(10).is_empty(), "{place:?}");
    }
    assert_eq!(fs::read_to_string(&file).unwrap(), "as it was");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!closed.join(FILE).exists());
}

#[test]
fn a_crash_place_has_no_folder_of_the_machine_that_built_the_app() {
    for (file, start) in [
        ("src/log.rs", "src/log.rs"),
        ("/Users/jane/code/fix/rust/src/app/mod.rs", "src/app/mod.rs"),
        (
            "/Users/jane/.cargo/registry/src/index.crates.io-1949/winit-0.30.13/src/window.rs",
            "src/window.rs",
        ),
        ("/Users/jane/src/fix/rust/src/start.rs", "src/start.rs"),
    ] {
        let place = crash_place(file, 4321);
        assert!(place.starts_with(start), "{place}");
        assert!(place.contains("4321"), "{place}");
        assert!(
            !place.contains("jane") && !place.contains("registry"),
            "{place}"
        );
    }
    let place = crash_place("/Users/jane/build/main.rs", 7);
    assert!(
        !place.contains("jane") && !place.contains("Users"),
        "{place}"
    );
    assert!(place.contains('7'));
}
