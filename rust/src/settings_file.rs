//! The settings file on disk, in a folder of this app's own.

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::core::catalogue::{self, Choices};

/// `~/Library/Application Support/FixMyWordsPOC/settings.json`, or the same under `%LOCALAPPDATA%`.
pub fn path() -> Option<PathBuf> {
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::home_dir().map(|home| home.join("Library/Application Support"))
    };
    let base = base.filter(|base| base.is_absolute())?;
    Some(base.join("FixMyWordsPOC").join("settings.json"))
}

/// What is on disk.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stored {
    /// What the file says, or the defaults when there is no file.
    Good(Choices),
    /// Not UTF-8 or not JSON: the defaults, and a copy is kept before the first write.
    Broken,
    /// There is a file but it cannot be read: the defaults, and it is never written.
    Unreadable,
}

pub fn read(path: &Path) -> Stored {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        // NotADirectory: a part of the path is a file, so there is no settings file.
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Stored::Good(Choices::default());
        }
        Err(_) => return Stored::Unreadable,
    };
    match std::str::from_utf8(&bytes) {
        Ok(text) if serde_json::from_str::<serde_json::Value>(text).is_ok() => {
            Stored::Good(catalogue::read_choices(Some(text)))
        }
        _ => Stored::Broken,
    }
}

/// Gives the file a second, free name beside it, so that its text is kept when a new file is written
/// over it. The file itself stays where it is all along.
pub fn keep_copy(path: &Path) -> io::Result<()> {
    for number in 1..=100 {
        match fs::hard_link(path, path.with_extension(format!("broken-{number}"))) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            done => return done,
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// Writes a second file and then renames it over the first, so a crash leaves the old file or the new one.
pub fn write(path: &Path, choices: &Choices) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut create = fs::DirBuilder::new();
    create.recursive(true);
    let mut open = OpenOptions::new();
    open.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        create.mode(0o700);
        open.mode(0o600);
    }
    create.create(folder)?;
    let new = path.with_extension("new");
    let mut file = open.open(&new)?;
    file.write_all(catalogue::write_choices(choices).as_bytes())?;
    file.sync_all()?;
    drop(file); // Windows does not rename an open file
    fs::rename(&new, path)
}
