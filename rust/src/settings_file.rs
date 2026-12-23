//! The settings file on disk, in a folder of this app's own.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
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

pub fn read(path: &Path) -> Choices {
    catalogue::read_choices(fs::read_to_string(path).ok().as_deref())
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
