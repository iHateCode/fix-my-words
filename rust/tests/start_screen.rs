//! Piece 6: the General tab's login row and diagnostics, the permission window and About, on screens with
//! no window.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use fix_my_words_poc::start::{LoginItem, System};
use fix_my_words_poc::start_window::SupportScreen;
use fix_my_words_poc::ui::{AboutWindow, PermissionWindow, SettingsTab, SettingsWindow, Support};
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery, mock_elapsed_time};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, SharedString};

#[allow(dead_code)]
mod start_support;
use start_support::{FakeSystem, folder};

const APPROVAL: &str = "Allow Fix My Words in System Settings → General → Login Items.";
const COPIED: &str = "Diagnostics copied. They hold no key, text or history.";
const REPORT: &str = "Fix My Words 0.0.0\nmade-up report\n";

/// One testing platform for each test's thread.
fn platform() {
    thread_local!(static STARTED: std::cell::OnceCell<()> = const { std::cell::OnceCell::new() });
    STARTED.with(|started| {
        started.get_or_init(i_slint_backend_testing::init_no_event_loop);
    });
}

/// Lets the screen's `changed` handlers run.
fn settle() {
    mock_elapsed_time(Duration::from_millis(1));
}

struct Rig {
    window: SettingsWindow,
    system: Rc<FakeSystem>,
    screen: Rc<SupportScreen>,
}

fn open(system: FakeSystem, log_folder: Option<std::path::PathBuf>) -> Rig {
    platform();
    let window = SettingsWindow::new().unwrap();
    window.set_tab(SettingsTab::General);
    window.show().unwrap();
    window
        .window()
        .set_size(slint::LogicalSize::new(620., 576.));
    let system = Rc::new(system);
    let screen = SupportScreen::new(
        &window,
        system.clone() as Rc<dyn System>,
        log_folder,
        system.in_use.clone(),
        || REPORT.to_string(),
    );
    settle();
    Rig {
        window,
        system,
        screen,
    }
}

/// The parts a screen reader sees with this label.
fn all<T: ComponentHandle + 'static>(window: &T, label: &str) -> Vec<ElementHandle> {
    ElementHandle::find_by_accessible_label(window, label)
        .filter(|element| !matches!(element.accessible_role(), None | Some(AccessibleRole::None)))
        .collect()
}

fn one<T: ComponentHandle + 'static>(window: &T, label: &str) -> ElementHandle {
    all(window, label)
        .pop()
        .unwrap_or_else(|| panic!("no {label}"))
}

impl Rig {
    fn support(&self) -> Support<'_> {
        self.window.global::<Support>()
    }
    fn press(&self, label: &str) {
        one(&self.window, label).invoke_accessible_default_action();
        settle();
    }
    fn shows(&self, label: &str) -> bool {
        !all(&self.window, label).is_empty()
    }
    fn switched_on(&self) -> bool {
        one(&self.window, "Start at login")
            .accessible_checked()
            .unwrap()
    }
}

#[test]
fn the_tab_shows_the_system_at_once_and_registers_nothing() {
    for (item, on, approval) in [
        (LoginItem::On, true, false),
        (LoginItem::NeedsApproval, true, true),
        (LoginItem::Off, false, false),
    ] {
        let system = FakeSystem::default();
        system.item.set(item);
        let rig = open(system, Some(folder()));
        assert_eq!(rig.switched_on(), on, "{item:?}");
        assert_eq!(rig.shows(APPROVAL), approval, "{item:?}");
        assert!(rig.shows("Copy diagnostics") && rig.shows("Open log folder"));
        assert!(!rig.shows(COPIED));
        assert!(rig.system.turned.borrow().is_empty());
        assert!(rig.system.copied.borrow().is_empty());
    }
}

#[test]
fn without_a_login_item_there_is_no_row() {
    let system = FakeSystem::default();
    system.item.set(LoginItem::NotAvailable);
    let rig = open(system, Some(folder()));
    assert!(!rig.support().get_login_shown());
    assert!(!rig.shows("Start at login"));
}

#[test]
fn the_switch_shows_what_the_system_says_after_a_refusal() {
    let system = FakeSystem::default();
    system
        .refusal
        .replace(Some("Operation not permitted".into()));
    let rig = open(system, None);
    let said = "Couldn't change the login item: Operation not permitted";
    rig.press("Start at login");
    assert_eq!(*rig.system.turned.borrow(), [true]);
    assert!(!rig.switched_on(), "the switch moved although refused");
    assert!(!rig.support().get_login_on());
    assert!(rig.shows(said));
    // The next press asks to turn it on again, not off.
    rig.press("Start at login");
    assert_eq!(*rig.system.turned.borrow(), [true, true]);

    rig.system.refusal.replace(None);
    rig.system.becomes.set(LoginItem::NeedsApproval);
    rig.press("Start at login");
    assert!(rig.switched_on());
    assert!(rig.shows(APPROVAL) && !rig.shows(said));
}

#[test]
fn refresh_reads_the_system_again_and_takes_copied_and_the_error_away() {
    let system = FakeSystem::default();
    system.refusal.replace(Some("no".into()));
    let rig = open(system, Some(folder()));
    rig.press("Start at login");
    rig.press("Copy diagnostics");
    assert!(rig.shows(COPIED));
    rig.system.item.set(LoginItem::On);
    rig.screen.refresh();
    settle();
    assert!(rig.switched_on());
    assert!(rig.support().get_login_error().is_empty());
    assert!(!rig.support().get_diagnostics_copied() && !rig.shows(COPIED));
    assert_eq!(rig.system.turned.borrow().len(), 1);
}

#[test]
fn copy_diagnostics_takes_the_clipboard_flag_and_gives_it_back() {
    let rig = open(FakeSystem::default(), None);
    rig.press("Copy diagnostics");
    assert_eq!(*rig.system.copied.borrow(), [REPORT]);
    assert_eq!(*rig.system.held_at_copy.borrow(), [true]);
    assert!(!rig.system.in_use.load(Ordering::SeqCst));
    assert!(rig.shows(COPIED));
}

#[test]
fn nothing_is_copied_while_a_read_or_a_paste_holds_the_clipboard() {
    let rig = open(FakeSystem::default(), None);
    rig.system.in_use.store(true, Ordering::SeqCst);
    rig.press("Copy diagnostics");
    assert!(rig.system.held_at_copy.borrow().is_empty(), "copied");
    assert!(!rig.shows(COPIED));
    assert!(
        rig.system.in_use.load(Ordering::SeqCst),
        "gave back a flag it did not take"
    );
}

#[test]
fn a_copy_that_fails_says_nothing_and_gives_the_flag_back() {
    let system = FakeSystem::default();
    system.copy_works.set(false);
    let rig = open(system, None);
    rig.press("Copy diagnostics");
    assert_eq!(rig.system.held_at_copy.borrow().len(), 1);
    assert!(!rig.shows(COPIED));
    assert!(!rig.system.in_use.load(Ordering::SeqCst));
}

#[test]
fn open_log_folder_opens_the_folder_and_is_hidden_without_one() {
    let log = folder();
    let rig = open(FakeSystem::default(), Some(log.clone()));
    rig.press("Open log folder");
    assert_eq!(*rig.system.opened.borrow(), [log]);

    let rig = open(FakeSystem::default(), None);
    assert!(!rig.support().get_log_folder_shown());
    assert!(!rig.shows("Open log folder"));
    rig.support().invoke_open_log_folder();
    assert!(rig.system.opened.borrow().is_empty());
}

#[test]
fn a_system_that_cannot_share_has_no_diagnostics_part() {
    let system = FakeSystem::default();
    system.can_share.set(false);
    let rig = open(system, Some(folder()));
    assert!(!rig.support().get_diagnostics_shown());
    assert!(!rig.shows("Copy diagnostics") && !rig.shows("Open log folder"));
}

#[test]
fn the_callbacks_do_not_keep_the_screen_alive() {
    let rig = open(FakeSystem::default(), None);
    let weak = Rc::downgrade(&rig.screen);
    drop(rig.screen);
    assert!(weak.upgrade().is_none());
}

#[test]
fn the_permission_window_says_why_and_has_its_button_and_keys() {
    platform();
    let window = PermissionWindow::new().unwrap();
    let pressed: Rc<Cell<u32>> = Rc::default();
    let dismissed: Rc<Cell<u32>> = Rc::default();
    let count = pressed.clone();
    window.on_open_system_settings(move || count.set(count.get() + 1));
    let count = dismissed.clone();
    window.on_dismissed(move || count.set(count.get() + 1));
    window.show().unwrap();
    window
        .window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));

    for text in [
        "Fix My Words needs Accessibility permission",
        "It uses Accessibility to read the text you select, to check that you are still in the same text box, and to paste the fixed text back. Nothing is read until you press the shortcut.",
        "Turn on Fix My Words in System Settings → Privacy & Security → Accessibility. This window closes by itself once it's on.",
    ] {
        assert!(!all(&window, text).is_empty(), "no text: {text}");
    }
    let key = |text: SharedString| {
        let window = window.window();
        window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        window.dispatch_event(WindowEvent::KeyReleased { text });
    };
    one(&window, "Open System Settings").invoke_accessible_default_action();
    assert_eq!((pressed.get(), dismissed.get()), (1, 0));
    key(Key::Return.into());
    assert_eq!((pressed.get(), dismissed.get()), (2, 0));
    key(Key::Escape.into());
    assert_eq!((pressed.get(), dismissed.get()), (2, 1));
    // Slint names the Mac's Cmd key "Control".
    let cmd: SharedString = Key::Control.into();
    window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: cmd.clone() });
    key("w".into());
    window
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text: cmd });
    assert_eq!((pressed.get(), dismissed.get()), (2, 2));
}

#[test]
fn about_shows_the_version_and_the_licence() {
    platform();
    let window = AboutWindow::new().unwrap();
    window.set_version("9.8.7".into());
    window.show().unwrap();
    let texts: Vec<String> = ElementQuery::from_root(&window)
        .match_predicate(|element| element.accessible_label().is_some())
        .find_all()
        .iter()
        .filter_map(|element| element.accessible_label())
        .map(String::from)
        .collect();
    assert!(texts.iter().any(|text| text.contains("9.8.7")), "{texts:?}");
    assert!(texts.iter().any(|text| text.contains("MIT")), "{texts:?}");
}
