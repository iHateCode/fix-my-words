//! What stands in the place of `log.txt`: a pipe, a link, or a file that others may read.
#![cfg(target_os = "macos")]

use std::ffi::CString;
use std::fs;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt, symlink};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use fix_my_words_poc::log::{FILE, LogFile};

#[allow(dead_code)]
mod start_support;
use start_support::folder;

fn pipe(path: &Path) {
    let path = CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: a path that ends in a zero byte.
    assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
}

/// Writes and reads the log on a thread of its own, so that a wait is a failure and not a hang.
fn used(folder: &Path) -> Vec<String> {
    let folder = folder.to_path_buf();
    let (done, lines) = mpsc::channel();
    std::thread::spawn(move || {
        let log = LogFile::new(&folder);
        log.append("a line\n");
        let _ = done.send(log.last_lines(10));
    });
    lines
        .recv_timeout(Duration::from_secs(3))
        .expect("the log waited")
}

#[test]
fn a_pipe_is_neither_waited_for_nor_written_to() {
    let folder = folder();
    pipe(&folder.join(FILE));
    assert!(used(&folder).is_empty());

    // With a reader, the open succeeds, and only the kind of file refuses it.
    let mut reader = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(folder.join(FILE))
        .unwrap();
    LogFile::new(&folder).append("a line\n");
    let mut written = Vec::new();
    let _ = reader.read_to_end(&mut written);
    assert!(written.is_empty(), "written to the pipe");
}

#[test]
fn a_link_is_not_followed() {
    let folder = folder();
    let target = folder.join("target");
    fs::write(&target, "theirs\n").unwrap();
    symlink(&target, folder.join(FILE)).unwrap();
    assert!(used(&folder).is_empty());
    assert_eq!(fs::read_to_string(&target).unwrap(), "theirs\n");
}

#[test]
fn a_file_that_others_may_read_is_made_the_owners_alone() {
    let folder = folder();
    let path = folder.join(FILE);
    fs::write(&path, "").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(used(&folder), ["a line"]);
    let mode = fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600, "mode {mode:o}");
}
