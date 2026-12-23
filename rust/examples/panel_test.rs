//! Panel test: a Slint window that floats over another app and takes key presses. On a Mac that app stays
//! active and Ctrl+Option+Cmd+P shows the panel; on Windows the panel takes the focus and the shortcut is
//! Ctrl+Alt+Shift+P. Esc hides it.
//!
//! `panel_test [panel|ordinary|ordinary-activating]`. The two ordinary kinds are the Mac control test.
//! Standard output gets one line per event; standard input takes `grow`, `shrink`, `state` and `quit`.

use std::error::Error;
use std::io::BufRead;

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
#[cfg(target_os = "macos")]
use objc2::rc::Retained;
#[cfg(target_os = "macos")]
use objc2_app_kit::{NSApplication, NSView, NSWindow, NSWindowCollectionBehavior};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[cfg(target_os = "macos")]
use slint::winit_030::winit::platform::macos::{
    ActivationPolicy, EventLoopBuilderExtMacOS, WindowAttributesExtMacOS,
};
use slint::winit_030::{WinitWindowAccessor, winit};
use slint::{ComponentHandle, LogicalSize, SetRenderingNotifierError};
#[cfg(target_os = "windows")]
use windows::Win32::Foundation::HWND;
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, IsWindowVisible, SetForegroundWindow,
};

slint::slint! {
    #[edition = "1.19"]
    export component Panel inherits Window {
        in property <string> last-key: "none";
        callback key(string, bool);
        callback hide-panel();
        public function take-keys() { keys.focus(); }

        title: "Panel test";
        no-frame: true;
        always-on-top: true;
        background: #20242c;
        preferred-width: 440px;
        preferred-height: 160px;

        keys := FocusScope {
            // On a Mac, Slint reports the Command key as `control`.
            capture-key-pressed(event) => {
                if (event.text == Key.Control || event.text == Key.Meta || event.text == Key.Alt || event.text == Key.Shift) {
                    return reject;      // a modifier on its own
                }
                if (event.text == Key.Escape) {
                    root.key("Esc", false);
                    root.hide-panel();
                } else if (event.text == Key.Return) {
                    root.key("Return", false);
                } else {
                    root.key(event.text, event.modifiers.control);
                }
                accept
            }
            Text {
                text: "Last key: " + root.last-key;
                color: white;
                font-size: 20px;
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Panel,
    Ordinary,
    OrdinaryActivating,
}

/// The clock the Mac test driver reads too, so its times and these can be compared.
#[cfg(target_os = "macos")]
fn now_us() -> u64 {
    unsafe extern "C" {
        fn clock_gettime_nsec_np(clock: libc::clockid_t) -> u64;
    }
    // SAFETY: a libSystem function that takes a plain number and touches no memory of ours.
    unsafe { clock_gettime_nsec_np(libc::CLOCK_UPTIME_RAW) / 1000 }
}

#[cfg(target_os = "windows")]
fn now_us() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_micros() as u64
}

fn report(event: &str) {
    println!("{} {event}", now_us());
}

#[cfg(target_os = "macos")]
fn ns_window(window: &winit::window::Window) -> Option<Retained<NSWindow>> {
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: winit's handle points at the live content view, and this runs on the main thread.
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    view.window()
}

#[cfg(target_os = "windows")]
fn hwnd(window: &winit::window::Window) -> Option<HWND> {
    let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    Some(HWND(handle.hwnd.get() as *mut std::ffi::c_void))
}

fn show(panel: &Panel, kind: Kind) {
    if let Err(error) = panel.show() {
        return report(&format!("error show {error}"));
    }
    panel.invoke_take_keys();
    #[cfg(target_os = "macos")]
    panel.window().with_winit_window(|window| {
        if let Some(ns) = ns_window(window)
            && kind == Kind::Panel
        {
            ns.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary,
            );
        }
        if kind != Kind::Ordinary {
            // Slint's show() does nothing to a panel that is already open, so ask for the keyboard here.
            // The winit patch keeps this from activating the application when the window is a panel.
            window.focus_window();
        }
    });
    #[cfg(target_os = "windows")]
    if let Some(hwnd) = panel.window().with_winit_window(hwnd).flatten()
        && kind != Kind::Ordinary
    {
        // SAFETY: the handle belongs to this program's live window, and this runs on its thread.
        let _ = unsafe { SetForegroundWindow(hwnd) };
    }
    report("shown");
}

/// Slint may quietly fall back to its software renderer, which is the only one of the two built in
/// here that refuses a rendering notifier.
fn renderer_in_use(panel: &Panel) -> &'static str {
    match panel.window().set_rendering_notifier(|_, _| {}) {
        Err(SetRenderingNotifierError::Unsupported) => "software",
        _ => "femtovg",
    }
}

#[cfg(target_os = "macos")]
fn report_state(panel: &Panel) {
    let found = panel.window().with_winit_window(ns_window).flatten();
    let Some(ns) = found else {
        return report("state no-window");
    };
    let app = NSApplication::sharedApplication(objc2::MainThreadMarker::from(&*ns));
    report(&format!(
        "state renderer={} class={} mask={:#x} level={} key={} visible={} app-active={} size={}x{}",
        renderer_in_use(panel),
        ns.class().name().to_string_lossy(),
        ns.styleMask().0,
        ns.level(),
        ns.isKeyWindow(),
        ns.isVisible(),
        app.isActive(),
        ns.frame().size.width,
        ns.frame().size.height,
    ));
}

#[cfg(target_os = "windows")]
fn report_state(panel: &Panel) {
    let Some(hwnd) = panel.window().with_winit_window(hwnd).flatten() else {
        return report("state no-window");
    };
    let size = panel.window().size();
    // SAFETY: both calls only read the state of a window handle that is live on this thread.
    let (visible, front) = unsafe {
        (
            IsWindowVisible(hwnd).as_bool(),
            GetForegroundWindow() == hwnd,
        )
    };
    report(&format!(
        "state renderer={} key={front} visible={visible} size={}x{}",
        renderer_in_use(panel),
        size.width,
        size.height,
    ));
}

fn command(panel: &Panel, line: &str) {
    match line {
        "grow" => panel.window().set_size(LogicalSize::new(560., 320.)),
        "shrink" => panel.window().set_size(LogicalSize::new(440., 160.)),
        "state" => report_state(panel),
        "quit" => {
            report("quit");
            let _ = slint::quit_event_loop();
        }
        _ => report("error unknown command"),
    }
}

#[cfg(target_os = "macos")]
fn init_backend(kind: Kind) -> Result<(), slint::PlatformError> {
    let mut events = winit::event_loop::EventLoop::with_user_event();
    events
        .with_activation_policy(ActivationPolicy::Accessory)
        .with_activate_ignoring_other_apps(false);
    slint::BackendSelector::new()
        .with_winit_event_loop_builder(events)
        .with_winit_window_attributes_hook(move |attributes| {
            attributes.with_panel(kind == Kind::Panel)
        })
        .select()
}

#[cfg(target_os = "windows")]
fn init_backend(_kind: Kind) -> Result<(), slint::PlatformError> {
    slint::BackendSelector::new().select()
}

fn main() -> Result<(), Box<dyn Error>> {
    let kind = match std::env::args().nth(1).as_deref() {
        None | Some("panel") => Kind::Panel,
        Some("ordinary") => Kind::Ordinary,
        Some("ordinary-activating") => Kind::OrdinaryActivating,
        Some(other) => return Err(format!("unknown kind {other}").into()),
    };

    init_backend(kind)?;

    let panel = Panel::new()?;
    let weak = panel.as_weak();
    panel.on_key(move |text, command| {
        let name = if command {
            format!("Cmd+{text}")
        } else {
            text.to_string()
        };
        report(&format!("key {name}"));
        if let Some(panel) = weak.upgrade() {
            panel.set_last_key(name.into());
        }
    });
    let weak = panel.as_weak();
    panel.on_hide_panel(move || {
        if let Some(panel) = weak.upgrade() {
            let _ = panel.hide();
            report("hidden");
        }
    });

    let manager = GlobalHotKeyManager::new()?;
    let last = if cfg!(target_os = "macos") {
        Modifiers::META
    } else {
        Modifiers::SHIFT
    };
    let shortcut = Modifiers::CONTROL | Modifiers::ALT | last;
    manager.register(HotKey::new(Some(shortcut), Code::KeyP))?;
    let weak = panel.as_weak();
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.state == HotKeyState::Pressed {
            report("shortcut");
            let _ = weak.upgrade_in_event_loop(move |panel| show(&panel, kind));
        }
    }));

    let weak = panel.as_weak();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let _ = weak.upgrade_in_event_loop(move |panel| command(&panel, line.trim()));
        }
    });

    report("ready");
    slint::run_event_loop_until_quit()?;
    drop(panel);
    report("ended");
    Ok(())
}
