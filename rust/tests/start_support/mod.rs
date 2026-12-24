//! A stand-in for the system behind `start::System`, and temporary folders. Nothing here asks the real
//! system for anything.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fix_my_words_poc::start::{LoginItem, System};

/// A new empty folder in the temporary directory. It is left there.
pub fn folder() -> PathBuf {
    let folder = std::env::temp_dir().join(format!("fmw-start-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&folder).unwrap();
    folder
}

pub struct FakeSystem {
    pub item: Cell<LoginItem>,
    /// What the system says after the next call to change the login item.
    pub becomes: Cell<LoginItem>,
    /// Some: a change is refused with this text.
    pub refusal: RefCell<Option<String>>,
    pub asked: RefCell<Vec<&'static str>>,
    pub turned: RefCell<Vec<bool>>,
    pub can_share: Cell<bool>,
    pub copy_works: Cell<bool>,
    pub copied: RefCell<Vec<String>>,
    pub opened: RefCell<Vec<PathBuf>>,
    /// The "clipboard in use" flag, and what it was at each copy.
    pub in_use: Arc<AtomicBool>,
    pub held_at_copy: RefCell<Vec<bool>>,
}

impl Default for FakeSystem {
    fn default() -> FakeSystem {
        FakeSystem {
            item: Cell::new(LoginItem::Off),
            becomes: Cell::new(LoginItem::Off),
            refusal: RefCell::default(),
            asked: RefCell::default(),
            turned: RefCell::default(),
            can_share: Cell::new(true),
            copy_works: Cell::new(true),
            copied: RefCell::default(),
            opened: RefCell::default(),
            in_use: Arc::default(),
            held_at_copy: RefCell::default(),
        }
    }
}

impl System for FakeSystem {
    fn may_read_other_apps(&self) -> bool {
        false
    }
    fn ask_for_permission(&self) {
        self.asked.borrow_mut().push("ask");
    }
    fn open_permission_page(&self) {
        self.asked.borrow_mut().push("page");
    }
    fn login_item(&self) -> LoginItem {
        self.item.get()
    }
    fn set_login_item(&self, on: bool) -> Result<(), String> {
        self.turned.borrow_mut().push(on);
        self.item.set(self.becomes.get());
        self.refusal.borrow().clone().map_or(Ok(()), Err)
    }
    fn os_version(&self) -> String {
        "Version 15.5 (Build 24F74)".into()
    }
    fn can_share_diagnostics(&self) -> bool {
        self.can_share.get()
    }
    fn copy_text(&self, text: &str) -> bool {
        self.held_at_copy
            .borrow_mut()
            .push(self.in_use.load(Ordering::SeqCst));
        if self.copy_works.get() {
            self.copied.borrow_mut().push(text.into());
        }
        self.copy_works.get()
    }
    fn open_folder(&self, folder: &Path) -> bool {
        self.opened.borrow_mut().push(folder.into());
        true
    }
}
