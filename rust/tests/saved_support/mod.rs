//! Temporary folders and files for the part 1B tests. Nothing here touches the person's own folder.
//! A test file that leaves some of it unused brings it in with `#[allow(dead_code)] mod saved_support;`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// A new, empty folder that is left for the system to clear.
pub fn folder() -> PathBuf {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let count = COUNT.fetch_add(1, Ordering::SeqCst);
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let name = format!("fmw-saved-{}-{time}-{count}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    fs::create_dir(&folder).unwrap();
    folder
}

pub fn put(folder: &Path, name: &str, contents: &[u8]) {
    fs::create_dir_all(folder).unwrap();
    fs::write(folder.join(name), contents).unwrap();
}

pub fn bytes(folder: &Path, name: &str) -> Vec<u8> {
    fs::read(folder.join(name)).unwrap()
}

/// The names in a folder, sorted.
pub fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The set-aside copies of `<stem>.json`.
pub fn copies(folder: &Path, stem: &str) -> Vec<String> {
    let start = format!("{stem}.broken-");
    names(folder)
        .into_iter()
        .filter(|name| name.starts_with(&start) && name.ends_with(".json"))
        .collect()
}

/// Takes something out of the way without deleting it.
pub fn move_away(path: &Path) {
    let name = path.file_name().unwrap().to_str().unwrap();
    fs::rename(path, path.with_file_name(format!("{name}.moved"))).unwrap();
}

#[cfg(unix)]
pub fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(unix)]
pub fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}
