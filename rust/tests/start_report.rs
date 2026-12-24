//! The diagnostics report is built before the clipboard flag is taken: building it asks the key store, and
//! a question from macOS must not hold up the shortcut.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fix_my_words_poc::start_window::SupportScreen;
use fix_my_words_poc::ui::{SettingsWindow, Support};
use slint::ComponentHandle;

#[allow(dead_code)]
mod start_support;
use start_support::FakeSystem;

#[test]
fn the_report_is_built_while_the_clipboard_is_free() {
    i_slint_backend_testing::init_no_event_loop();
    let system = Rc::new(FakeSystem::default());
    let in_use = system.in_use.clone();
    let held = Arc::new(AtomicBool::new(true));
    let window = SettingsWindow::new().unwrap();
    let (flag, seen) = (in_use.clone(), held.clone());
    let _support = SupportScreen::new(&window, system.clone(), None, in_use, move || {
        seen.store(flag.load(Ordering::SeqCst), Ordering::SeqCst);
        "report".into()
    });
    window.global::<Support>().invoke_copy_diagnostics();
    assert!(!held.load(Ordering::SeqCst));
    assert_eq!(system.copied.borrow().len(), 1);
}
