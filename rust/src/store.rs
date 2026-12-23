//! The app's own folder. Nothing else reads or writes there, apart from the log.

use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::core::document::{Document, Parsed};

/// Names another folder, for tests. Release builds ignore it.
pub const FOLDER_VARIABLE: &str = "FMW_POC_FOLDER";

pub enum Found {
    Missing,
    Text(String),
    NotText,
    Unreadable,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problem {
    DamagedKept,
    /// The set-aside copy or the write over the damaged file failed.
    DamagedNotKept,
    Unreadable,
    Newer,
    NoLock,
}

impl Problem {
    pub fn stops_saving(self) -> bool {
        self != Problem::DamagedKept
    }
}

/// Another copy of the app has the folder.
#[derive(Debug)]
pub struct InUse;

#[derive(Debug)]
pub struct NotSaved;

/// `variable` counts only when `override_allowed` (`endpoint::OVERRIDE_ALLOWED`), and must be a full path:
/// otherwise there is no folder, and nothing is saved.
pub fn folder(variable: Option<&str>, override_allowed: bool) -> Option<PathBuf> {
    let folder = match variable.filter(|_| override_allowed) {
        Some(folder) => PathBuf::from(folder),
        None if cfg!(target_os = "windows") => {
            PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("FixMyWordsPOC")
        }
        None => std::env::home_dir()?.join("Library/Application Support/FixMyWordsPOC"),
    };
    folder.is_absolute().then_some(folder)
}

/// The sentence for the person. It names the file's place when saving has stopped and there is a folder.
pub fn message<T: Document>(problem: Problem, folder: Option<&Path>) -> String {
    let what = T::WHAT;
    let place = folder.map_or(String::new(), |folder| {
        format!(" The file is {}.", folder.join(T::FILE).display())
    });
    match problem {
        Problem::DamagedKept => {
            format!("Your saved {what} couldn't be read. A copy was kept.")
        }
        Problem::DamagedNotKept => format!(
            "Your saved {what} couldn't be read, and Fix My Words couldn't repair the file. \
             Changes won't be saved.{place}"
        ),
        Problem::Unreadable => {
            format!("Your saved {what} couldn't be opened. Changes won't be saved.{place}")
        }
        Problem::Newer => format!(
            "Your saved {what} are from a newer version of Fix My Words. Changes won't be saved."
        ),
        Problem::NoLock => format!(
            "Fix My Words couldn't lock its folder, so changes to your saved {what} won't be saved.{place}"
        ),
    }
}

/// Opens a file that only the user can read, and makes it if it is missing.
fn open_private(path: &Path, empty_it: bool) -> io::Result<File> {
    let mut open = OpenOptions::new();
    open.write(true).create(true).truncate(empty_it);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    open.open(path)
}

pub struct Store {
    folder: Option<PathBuf>,
    /// Held until the store is dropped. None: nothing may be written.
    lock: Option<File>,
}

impl Store {
    /// Makes the folder and takes its lock. Without a folder or a lock, everything can still be read.
    pub fn open(folder: Option<PathBuf>) -> Result<Store, InUse> {
        let lock = match folder.as_deref().map(Store::lock) {
            Some(Err(TryLockError::WouldBlock)) => return Err(InUse),
            Some(Ok(lock)) => Some(lock),
            Some(Err(TryLockError::Error(_))) | None => None,
        };
        Ok(Store { folder, lock })
    }

    /// `open`, tried again for as long as `patience`: a copy that is quitting may still have the folder.
    pub fn open_within(folder: Option<PathBuf>, patience: Duration) -> Result<Store, InUse> {
        let start = Instant::now();
        loop {
            match Store::open(folder.clone()) {
                Err(InUse) if start.elapsed() < patience => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                done => return done,
            }
        }
    }

    fn lock(folder: &Path) -> Result<File, TryLockError> {
        let mut create = DirBuilder::new();
        create.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut create, 0o700);
        create.create(folder).map_err(TryLockError::Error)?;
        let lock = open_private(&folder.join("lock"), false).map_err(TryLockError::Error)?;
        lock.try_lock()?;
        Ok(lock)
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// Where the file is, if it may be written.
    fn writable(&self, name: &str) -> io::Result<PathBuf> {
        match (&self.folder, &self.lock) {
            (Some(folder), Some(_)) => Ok(folder.join(name)),
            _ => Err(ErrorKind::PermissionDenied.into()),
        }
    }

    pub fn read(&self, name: &str) -> Found {
        let Some(folder) = &self.folder else {
            return Found::Missing;
        };
        let path = folder.join(name);
        match fs::read(&path) {
            Ok(bytes) => String::from_utf8(bytes).map_or(Found::NotText, Found::Text),
            // NotADirectory: a part of the path is a file, so there is no saved file. But if the name itself
            // is there, it is a link to a place that is missing now, perhaps a disk that is not connected.
            Err(error)
                if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
                    && fs::symlink_metadata(&path).is_err() =>
            {
                Found::Missing
            }
            Err(_) => Found::Unreadable,
        }
    }

    /// Writes a second file and then renames it over the first, so a crash leaves the old file or the new one.
    pub fn write(&self, name: &str, text: &str) -> io::Result<()> {
        self.write_with(name, |file| file.write_all(text.as_bytes()))
    }

    /// `write`, for a text that `fill` writes piece by piece, so that it is never whole in memory.
    pub fn write_with(
        &self,
        name: &str,
        fill: impl FnOnce(&mut File) -> io::Result<()>,
    ) -> io::Result<()> {
        let path = self.writable(name)?;
        let new = path.with_extension("new");
        let mut file = open_private(&new, true)?;
        fill(&mut file)?;
        file.sync_all()?;
        drop(file); // Windows does not rename an open file
        fs::rename(&new, path)
    }

    /// Gives the file a second, free name beside it, so that its text is kept when a new file is written
    /// over it. The file itself stays where it is all along.
    pub fn set_aside(&self, name: &str) -> io::Result<()> {
        let path = self.writable(name)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |now| now.as_secs());
        let end = path.extension().unwrap_or_default().display();
        for number in 1..=100 {
            let number = match number {
                1 => String::new(),
                _ => format!("-{number}"),
            };
            // A hard link refuses a name that is taken, so no copy can replace another.
            match fs::hard_link(
                &path,
                path.with_extension(format!("broken-{now}{number}.{end}")),
            ) {
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
                Ok(()) => {
                    // The second name must be on the disk before the first one gets a new file.
                    #[cfg(unix)]
                    File::open(path.parent().ok_or(ErrorKind::InvalidInput)?)?.sync_all()?;
                    return Ok(());
                }
            }
        }
        Err(ErrorKind::AlreadyExists.into())
    }

    /// The set-aside copies of a file, each with the time in its name, in seconds since 1970.
    fn copies(&self, name: &str) -> io::Result<Vec<(PathBuf, u64)>> {
        let Some(folder) = &self.folder else {
            return Ok(vec![]);
        };
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error)
                if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) =>
            {
                return Ok(vec![]);
            }
            Err(error) => return Err(error),
        };
        let (stem, end) = name.rsplit_once('.').unwrap_or((name, ""));
        let (start, end) = (format!("{stem}.broken-"), format!(".{end}"));
        let time = |name: &str| {
            let middle = name.strip_prefix(&start)?.strip_suffix(&end)?;
            let (time, number) = middle.split_once('-').unwrap_or((middle, "2"));
            number.parse::<u32>().ok()?;
            time.parse().ok()
        };
        let mut copies = vec![];
        for entry in entries {
            let entry = entry?;
            if let Some(time) = entry.file_name().to_str().and_then(time) {
                copies.push((entry.path(), time));
            }
        }
        Ok(copies)
    }

    /// Deletes the `.new` file that a write which failed or was cut off left behind. Only with the lock:
    /// without it, another copy of the app may be writing it.
    pub fn delete_half_written(&self, name: &str) -> io::Result<()> {
        let path = self.writable(name)?.with_extension("new");
        match fs::remove_file(path) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// Deletes the file, its half-written `.new` file and every set-aside copy, with or without the lock.
    /// Goes on after a failure and gives it. Nothing there is not a failure.
    pub fn delete_all(&self, name: &str) -> io::Result<()> {
        let Some(folder) = &self.folder else {
            return Ok(());
        };
        let path = folder.join(name);
        let mut paths = vec![path.with_extension("new"), path];
        let copies = self.copies(name);
        let mut failed = None;
        match copies {
            Ok(copies) => paths.extend(copies.into_iter().map(|(path, _)| path)),
            Err(error) => failed = Some(error),
        }
        for path in paths {
            match fs::remove_file(path) {
                Err(error)
                    if !matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) =>
                {
                    failed.get_or_insert(error);
                }
                _ => {}
            }
        }
        failed.map_or(Ok(()), Err)
    }

    /// Deletes the set-aside copies whose name says that they were set aside more than `older_than` ago.
    /// The file itself and other names stay.
    pub fn delete_old_copies(&self, name: &str, older_than: Duration) -> io::Result<()> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |now| now.as_secs());
        let mut failed = None;
        for (path, set_aside) in self.copies(name)? {
            if now.saturating_sub(set_aside) > older_than.as_secs()
                && let Err(error) = fs::remove_file(path)
            {
                failed.get_or_insert(error);
            }
        }
        failed.map_or(Ok(()), Err)
    }

    /// A half-written `.new` file or a set-aside copy of this file is there.
    pub fn has_copies(&self, name: &str) -> bool {
        let Some(folder) = &self.folder else {
            return false;
        };
        let new = folder.join(name).with_extension("new");
        // A folder that cannot be listed may hold one.
        fs::symlink_metadata(new).is_ok()
            || self.copies(name).map_or(true, |copies| !copies.is_empty())
    }

    /// A damaged file is repaired: the copy first, then the write over it. A stop between the two leaves
    /// the damaged file in place, and the next start does both again.
    pub fn load<T: Document>(&self) -> (T, Option<Problem>) {
        let (value, problem) = match self.read(T::FILE) {
            Found::Missing => (T::default(), None),
            Found::Unreadable => (T::unread(), Some(Problem::Unreadable)),
            Found::NotText => self.repair(T::unread()),
            Found::Text(text) => match T::parse(&text) {
                Parsed::Good(value) => (value, None),
                Parsed::Newer(value) => (value, Some(Problem::Newer)),
                Parsed::Damaged(value) => self.repair(value),
            },
        };
        let problem = match self.lock {
            Some(_) => problem,
            None => Some(Problem::NoLock),
        };
        (value, problem)
    }

    fn repair<T: Document>(&self, value: T) -> (T, Option<Problem>) {
        let repaired = self
            .set_aside(T::FILE)
            .and_then(|()| self.write(T::FILE, &value.text()));
        let problem = match repaired {
            Ok(()) => Problem::DamagedKept,
            Err(_) => Problem::DamagedNotKept,
        };
        (value, Some(problem))
    }
}

/// The one owner of a file that stays in memory.
pub struct Kept<T> {
    store: Arc<Store>,
    problem: Option<Problem>,
    live: Mutex<Live<T>>,
}

struct Live<T> {
    value: T,
    /// Something changed since the last save.
    unsaved: bool,
}

impl<T: Document> Kept<T> {
    pub fn open(store: Arc<Store>) -> Kept<T> {
        let (value, problem) = store.load();
        Kept {
            store,
            problem,
            live: Mutex::new(Live {
                value,
                unsaved: false,
            }),
        }
    }

    fn live(&self) -> MutexGuard<'_, Live<T>> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// As found at start.
    pub fn problem(&self) -> Option<Problem> {
        self.problem
    }

    pub fn get(&self) -> T {
        self.live().value.clone()
    }

    /// In memory only.
    pub fn change(&self, change: impl FnOnce(&mut T)) {
        self.live().change(change);
    }

    /// Writes if something changed since the last save. After a failure the change stays in use, and the
    /// next save tries again.
    pub fn save(&self) -> Result<(), NotSaved> {
        self.save_live(&mut self.live())
    }

    /// `change` and `save` under one lock.
    pub fn update(&self, change: impl FnOnce(&mut T)) -> Result<(), NotSaved> {
        let mut live = self.live();
        live.change(change);
        self.save_live(&mut live)
    }

    fn save_live(&self, live: &mut Live<T>) -> Result<(), NotSaved> {
        if !live.unsaved {
            return Ok(());
        }
        if self.problem.is_some_and(Problem::stops_saving) {
            return Err(NotSaved);
        }
        let written = self.store.write(T::FILE, &live.value.text());
        live.unsaved = written.is_err();
        written.map_err(|_| NotSaved)
    }
}

impl<T> Live<T> {
    fn change(&mut self, change: impl FnOnce(&mut T)) {
        self.unsaved = true;
        change(&mut self.value);
    }
}
