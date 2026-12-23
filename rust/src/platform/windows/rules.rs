//! The decisions of the Windows side. Nothing here calls Windows, so the tests also run on the Mac.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use crate::types::{DirectRead, SetTextError, Snapshot};

// ---- Which form is main ----

const FILE_LIST: &str = "CF_HDROP";
/// Names of files whose contents are in `FileContents`: one stream for each file, which cannot be saved.
const FILE_DESCRIPTORS: &[&str] = &["FileGroupDescriptorW", "FileGroupDescriptor"];
const SHELL_ITEMS: &str = "Shell IDList Array";
const MAIN_FORMS: &[&str] = &[
    "CF_TEXT",
    "CF_OEMTEXT",
    "CF_UNICODETEXT",
    "CF_BITMAP",
    "CF_DIB",
    "CF_DIBV5",
    "CF_TIFF",
    FILE_LIST,
    "HTML Format",
    "Rich Text Format",
    "Rich Text Format Without Objects",
    "PNG",
    "GIF",
    "JFIF",
    "JPEG",
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/bmp",
    "image/tiff",
    "image/svg+xml",
];

fn is_one_of(name: &str, known: &[&str]) -> bool {
    known.iter().any(|known| known.eq_ignore_ascii_case(name))
}

pub fn has_file_list<'a>(mut names: impl Iterator<Item = &'a str>) -> bool {
    names.any(|name| name == FILE_LIST)
}

/// Files that are not ordinary files on disk, such as a mail attachment or a file inside a zip.
pub fn holds_unsavable_files(names: &[String]) -> bool {
    !has_file_list(names.iter().map(String::as_str))
        && names.iter().any(|name| is_one_of(name, FILE_DESCRIPTORS))
}

/// The file list is main itself, so beside it the other forms that name the files are only extras.
pub fn is_main_form(name: &str, beside_file_list: bool) -> bool {
    is_one_of(name, MAIN_FORMS) || (!beside_file_list && is_one_of(name, &[SHELL_ITEMS]))
}

// ---- Putting forms back ----

pub const SECRET_MARK: &str = "ExcludeClipboardContentFromMonitorProcessing";
pub const PRIVACY_MARKS: &[&str] = &[
    SECRET_MARK,
    "CanIncludeInClipboardHistory",
    "CanUploadToCloudClipboard",
];
/// Zero means no for the last two marks. The first counts with any data.
pub const MARK_BYTES: &[u8] = &[0; 4];

#[derive(PartialEq, Eq, Debug)]
pub struct FormToWrite<'a> {
    pub name: &'a str,
    pub bytes: &'a [u8],
    /// Without this form, the clipboard does not count as put back.
    pub main: bool,
}

/// A secret gets all three marks, and gets them first: if a mark fails, the secret itself is not written.
pub fn forms_to_put_back(saved: &Snapshot) -> Vec<FormToWrite<'_>> {
    let forms = || saved.items.iter().flatten();
    let beside_file_list = has_file_list(forms().map(|(name, _)| name.as_str()));
    let marks: &[&str] = if saved.secret { PRIVACY_MARKS } else { &[] };
    let marks_first = marks.iter().map(|name| FormToWrite {
        name,
        bytes: MARK_BYTES,
        main: true,
    });
    let rest = forms()
        .filter(|(name, _)| !is_one_of(name, marks))
        .map(|(name, bytes)| FormToWrite {
            name,
            bytes,
            main: is_main_form(name, beside_file_list),
        });
    marks_first.chain(rest).collect()
}

/// Has someone else written since we started to put the clipboard back? Our own emptying moves the number,
/// and closing the clipboard may move it again, so after that only the owner tells.
pub fn someone_else_wrote(emptied_by_us: bool, ours_now: bool, number_moved: bool) -> bool {
    if emptied_by_us {
        !ours_now
    } else {
        number_moved
    }
}

/// May the old clipboard go back after a write of ours that failed or ran out of time? Only over what that
/// write left. Once someone else was first, theirs stays, however often the number moves afterwards.
pub fn may_put_back_after_failed_write(overtaken: bool, ours_now: bool) -> bool {
    !overtaken && ours_now
}

// ---- A write that ran out of time ----

/// Windows counts with 32 bits, so no real number equals this one.
const COUNT_UNKNOWN: u64 = u64::MAX;

/// While a write of ours may still land, no number may look like "nothing has changed".
pub fn count_to_report(write_ended: bool, number: u32) -> u64 {
    if write_ended {
        u64::from(number)
    } else {
        COUNT_UNKNOWN
    }
}

pub struct LateWrite {
    end: Receiver<Result<(), SetTextError>>,
    wait_until: Instant,
}

impl LateWrite {
    /// `patience` is for all later questions together, so the person waits for it once.
    pub fn new(end: Receiver<Result<(), SetTextError>>, patience: Duration) -> LateWrite {
        LateWrite {
            end,
            wait_until: Instant::now() + patience,
        }
    }

    /// Waits while there is patience left. No answer, for whatever reason, means the write may still land.
    pub fn has_ended(&self) -> bool {
        let left = self.wait_until.saturating_duration_since(Instant::now());
        self.end.recv_timeout(left).is_ok()
    }
}

/// Adds a request and announces it. One that could not be announced is taken out again, so that it cannot
/// run later. The queue stays locked meanwhile, so nobody can have taken it.
pub fn add_announced<T>(
    queue: &Mutex<VecDeque<T>>,
    request: T,
    announce: impl FnOnce() -> bool,
) -> bool {
    let mut queue = queue.lock().unwrap_or_else(|e| e.into_inner());
    queue.push_back(request);
    let announced = announce();
    if !announced {
        queue.pop_back();
    }
    announced
}

/// Looks at least once, then until the deadline.
pub fn wait_until(deadline: Instant, step: Duration, mut done: impl FnMut() -> bool) -> bool {
    while !done() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(step);
    }
    true
}

// ---- Reading the selection ----

/// The reading thread answers twice, unless the first answer already settles it.
pub enum Answer {
    NotPassword,
    Read {
        read: DirectRead,
        /// Of the element that was read. None when it was not asked, or did not say.
        process: Option<u32>,
    },
}

pub struct Reading {
    pub read: DirectRead,
    pub process: Option<u32>,
    pub timed_out: bool,
}

/// One limit for both answers. Without the first, the box may be a password box. After it, only the text
/// is missing, and the guarded copy may try.
pub fn wait_for_reading(answers: &Receiver<Answer>, limit: Duration) -> Reading {
    let deadline = Instant::now() + limit;
    let mut read = DirectRead::Password;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match answers.recv_timeout(left) {
            Ok(Answer::NotPassword) => read = DirectRead::Unavailable,
            Ok(Answer::Read { read, process }) => {
                return Reading {
                    read,
                    process,
                    timed_out: false,
                };
            }
            Err(error) => {
                return Reading {
                    read,
                    process: None,
                    timed_out: error == RecvTimeoutError::Timeout,
                };
            }
        }
    }
}

/// Windows gives the text of whatever has the keyboard at that moment. Text of another window is thrown
/// away: the box must be in the target's process, and the target must still have the keyboard.
pub fn keep_if_from_target(
    read: DirectRead,
    process: Option<u32>,
    target_process: u32,
    still_focused: bool,
) -> DirectRead {
    let from_target = still_focused && process == Some(target_process);
    match read {
        DirectRead::Text(_) if !from_target => DirectRead::Unavailable,
        read => read,
    }
}

/// The PNG frame of an `.ico` file to show `size` pixels wide: the smallest that is at least that wide,
/// or else the widest. None if the file is cut short.
pub fn icon_frame(ico: &[u8], size: u32) -> Option<&[u8]> {
    let count = u16::from_le_bytes(ico.get(4..6)?.try_into().ok()?);
    let entries = ico.get(6..6 + usize::from(count) * 16)?;
    let entry = entries.as_chunks::<16>().0.iter().min_by_key(|entry| {
        // A width of 0 stands for 256.
        let width = if entry[0] == 0 {
            256
        } else {
            u32::from(entry[0])
        };
        (width < size, width.abs_diff(size))
    })?;
    let number = |at: usize| Some(u32::from_le_bytes(entry[at..at + 4].try_into().ok()?) as usize);
    let (length, start) = (number(8)?, number(12)?);
    ico.get(start..start.checked_add(length)?)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    const SHORT: Duration = Duration::from_millis(20);

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn text_images_and_files_are_main_forms() {
        for name in [
            "CF_UNICODETEXT",
            "PNG",
            "png",
            "GIF",
            "JFIF",
            "image/webp",
            "CF_HDROP",
        ] {
            assert!(is_main_form(name, false), "{name}");
            assert!(is_main_form(name, true), "{name}");
        }
        assert!(!is_main_form("CustomExtraFormat", false));
    }

    #[test]
    fn shell_items_are_an_extra_only_beside_the_file_list() {
        assert!(is_main_form("Shell IDList Array", false));
        assert!(!is_main_form("Shell IDList Array", true));
        assert!(!is_main_form("FileGroupDescriptorW", true));
    }

    #[test]
    fn descriptors_without_a_file_list_cannot_be_saved() {
        for descriptor in ["FileGroupDescriptorW", "filegroupdescriptor"] {
            assert!(holds_unsavable_files(&names(&[descriptor, "FileContents"])));
            assert!(!holds_unsavable_files(&names(&[descriptor, "CF_HDROP"])));
        }
        assert!(!holds_unsavable_files(&names(&["CF_UNICODETEXT"])));
    }

    fn snapshot(forms: &[(&str, &[u8])], secret: bool) -> Snapshot {
        let item = forms
            .iter()
            .map(|(name, bytes)| (name.to_string(), bytes.to_vec()))
            .collect();
        Snapshot {
            items: vec![item],
            secret,
        }
    }

    #[test]
    fn a_secret_goes_back_behind_all_three_marks() {
        let saved = snapshot(
            &[
                ("CF_UNICODETEXT", b"p\0"),
                ("CanUploadToCloudClipboard", &[1, 0, 0, 0]),
            ],
            true,
        );
        let forms = forms_to_put_back(&saved);
        let written: Vec<&str> = forms.iter().map(|form| form.name).collect();
        assert_eq!(
            written,
            [
                "ExcludeClipboardContentFromMonitorProcessing",
                "CanIncludeInClipboardHistory",
                "CanUploadToCloudClipboard",
                "CF_UNICODETEXT",
            ]
        );
        assert!(forms.iter().all(|form| form.main));
        assert!(forms[..3].iter().all(|form| form.bytes == [0; 4]));
    }

    #[test]
    fn other_contents_go_back_as_they_were() {
        let saved = snapshot(
            &[
                ("CF_HDROP", b"files"),
                ("Shell IDList Array", b"items"),
                ("CanIncludeInClipboardHistory", &[1, 0, 0, 0]),
            ],
            false,
        );
        let forms = forms_to_put_back(&saved);
        let written: Vec<_> = forms
            .iter()
            .map(|form| (form.name, form.bytes, form.main))
            .collect();
        assert_eq!(
            written,
            [
                ("CF_HDROP", &b"files"[..], true),
                ("Shell IDList Array", &b"items"[..], false),
                ("CanIncludeInClipboardHistory", &[1, 0, 0, 0][..], false),
            ]
        );
    }

    #[test]
    fn after_our_own_emptying_only_the_owner_tells() {
        assert!(!someone_else_wrote(true, true, true));
        assert!(someone_else_wrote(true, false, false));
        // Before it, the number tells, whoever owned the clipboard.
        assert!(someone_else_wrote(false, true, true));
        assert!(!someone_else_wrote(false, false, false));
    }

    #[test]
    fn after_a_failed_write_only_our_own_leftovers_are_replaced() {
        assert!(may_put_back_after_failed_write(false, true));
        assert!(!may_put_back_after_failed_write(false, false));
        assert!(!may_put_back_after_failed_write(true, true));
        assert!(!may_put_back_after_failed_write(true, false));
    }

    #[test]
    fn an_unresolved_write_never_looks_like_an_unchanged_clipboard() {
        for number in [0, 7, u32::MAX] {
            assert_eq!(count_to_report(true, number), u64::from(number));
            assert_ne!(count_to_report(false, number), u64::from(number));
        }
    }

    #[test]
    fn a_late_write_has_ended_only_once_it_answers() {
        let (tx, rx) = mpsc::sync_channel(1);
        let late = LateWrite::new(rx, SHORT);
        assert!(!late.has_ended());
        // Even with no patience left, an answer that is there counts.
        tx.send(Ok(())).unwrap();
        assert!(late.has_ended());
    }

    #[test]
    fn a_late_write_whose_thread_is_gone_stays_unresolved() {
        let (tx, rx) = mpsc::sync_channel(1);
        drop(tx);
        assert!(!LateWrite::new(rx, SHORT).has_ended());
    }

    #[test]
    fn the_patience_for_a_late_write_is_spent_once() {
        let (_tx, rx) = mpsc::sync_channel(1);
        let patience = Duration::from_millis(200);
        let late = LateWrite::new(rx, patience);
        let start = Instant::now();
        assert!(!late.has_ended());
        assert!(start.elapsed() >= patience);
        let again = Instant::now();
        assert!(!late.has_ended());
        assert!(again.elapsed() < patience / 2);
    }

    #[test]
    fn a_request_that_could_not_be_announced_is_taken_out_again() {
        let queue = Mutex::new(VecDeque::from(["earlier"]));
        assert!(!add_announced(&queue, "refused", || false));
        assert_eq!(*queue.lock().unwrap(), ["earlier"]);
        assert!(add_announced(&queue, "taken", || true));
        assert_eq!(*queue.lock().unwrap(), ["earlier", "taken"]);
    }

    #[test]
    fn waits_with_one_deadline_share_it() {
        let deadline = Instant::now() + SHORT;
        let step = Duration::from_millis(1);
        assert!(!wait_until(deadline, step, || false));
        let mut looks = 0;
        assert!(!wait_until(deadline, step, || {
            looks += 1;
            false
        }));
        assert_eq!(looks, 1);
        assert!(wait_until(deadline, step, || true));
    }

    fn text(text: &str) -> DirectRead {
        DirectRead::Text(text.to_string())
    }

    #[test]
    fn no_first_answer_in_time_counts_as_a_password_box() {
        let (_tx, rx) = mpsc::sync_channel(2);
        let reading = wait_for_reading(&rx, SHORT);
        assert!(reading.read == DirectRead::Password);
        assert!(reading.timed_out);
    }

    #[test]
    fn a_slow_text_after_the_first_answer_leaves_the_copy_to_try() {
        let (tx, rx) = mpsc::sync_channel(2);
        tx.send(Answer::NotPassword).unwrap();
        let reading = wait_for_reading(&rx, SHORT);
        assert!(reading.read == DirectRead::Unavailable);
        assert!(reading.timed_out);
    }

    #[test]
    fn both_answers_share_one_limit() {
        let (tx, rx) = mpsc::sync_channel(2);
        let slow = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            let _ = tx.send(Answer::NotPassword);
            std::thread::sleep(Duration::from_millis(200));
            let _ = tx.send(Answer::Read {
                read: text("late"),
                process: Some(1),
            });
        });
        let reading = wait_for_reading(&rx, Duration::from_millis(300));
        assert!(reading.read == DirectRead::Unavailable);
        assert!(reading.timed_out);
        slow.join().unwrap();
    }

    #[test]
    fn answers_in_time_are_passed_on() {
        let (tx, rx) = mpsc::sync_channel(2);
        tx.send(Answer::NotPassword).unwrap();
        tx.send(Answer::Read {
            read: text("chosen"),
            process: Some(5),
        })
        .unwrap();
        let reading = wait_for_reading(&rx, SHORT);
        assert!(reading.read == text("chosen"));
        assert_eq!(reading.process, Some(5));
        assert!(!reading.timed_out);
    }

    #[test]
    fn text_from_anywhere_but_the_target_is_thrown_away() {
        let read = |process, focused| keep_if_from_target(text("chosen"), process, 5, focused);
        assert!(read(Some(5), true) == text("chosen"));
        assert!(read(Some(5), false) == DirectRead::Unavailable);
        assert!(read(Some(6), true) == DirectRead::Unavailable);
        assert!(read(None, true) == DirectRead::Unavailable);
        let password = keep_if_from_target(DirectRead::Password, None, 5, false);
        assert!(password == DirectRead::Password);
    }

    #[test]
    fn the_icon_frame_fits_the_size_asked_for() {
        let ico = include_bytes!("../../../assets/FixMyWords.ico");
        // A PNG holds its width in bytes 16 to 19.
        let width = |size| {
            let frame = icon_frame(ico, size).unwrap();
            u32::from_be_bytes(frame[16..20].try_into().unwrap())
        };
        assert_eq!(width(16), 16);
        assert_eq!(width(20), 24);
        assert_eq!(width(32), 32);
        assert_eq!(width(200), 256);
        assert_eq!(width(999), 256);
        assert!(icon_frame(&ico[..100], 16).is_none());
    }
}
