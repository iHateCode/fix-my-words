//! Panel test: a Slint window that floats over another app and takes key presses.
//! Mac: Ctrl+Option+Cmd+P shows a non-activating NSPanel, Esc hides it.
//! Windows: Ctrl+Alt+Shift+P shows a topmost Slint window, Esc hides it.
//!
//! `panel-poc [panel|ordinary|ordinary-activating]`. The two ordinary kinds are the Mac control test.
//! Standard output gets one line per event; standard input takes `show`, `hide`, `grow`, `shrink`,
//! `state` and `quit`. Optional `PANEL_POC_LOG` mirrors events to a file and `PANEL_POC_CMD` polls a
//! command file (for headless/session-launched Windows tests).

use std::error::Error;
use std::fs::OpenOptions;
use std::io::{BufRead, Write};
use std::sync::OnceLock;

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::{WinitWindowAccessor, winit};
use slint::{ComponentHandle, LogicalSize};

#[cfg(target_os = "macos")]
use objc2::rc::Retained;
#[cfg(target_os = "macos")]
use objc2_app_kit::{NSApplication, NSView, NSWindow, NSWindowCollectionBehavior};
#[cfg(target_os = "macos")]
use slint::winit_030::winit::platform::macos::{
    ActivationPolicy, EventLoopBuilderExtMacOS, WindowAttributesExtMacOS,
};

#[cfg(target_os = "windows")]
use std::collections::HashMap;
#[cfg(target_os = "windows")]
use std::ffi::c_void;
#[cfg(target_os = "windows")]
use std::time::Instant;
#[cfg(target_os = "windows")]
use keyring_core::api::CredentialStoreApi;
#[cfg(target_os = "windows")]
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, RECT};
#[cfg(target_os = "windows")]
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
#[cfg(target_os = "windows")]
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
#[cfg(target_os = "windows")]
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcessToken,
};
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowRect, IsWindowVisible, SW_SHOW, SetForegroundWindow, ShowWindow,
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
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_micros() as u64
}

fn log_path() -> Option<&'static str> {
    static PATH: OnceLock<Option<String>> = OnceLock::new();
    PATH.get_or_init(|| std::env::var("PANEL_POC_LOG").ok().filter(|s| !s.is_empty()))
        .as_deref()
}

fn report(event: &str) {
    let line = format!("{} {event}", now_us());
    println!("{line}");
    if let Some(path) = log_path()
        && let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path)
    {
        let _ = writeln!(file, "{line}");
        let _ = file.flush();
    }
}

/// Construct the TLS HTTP client (and on Windows, a keyring Entry handle) without making any
/// network request or reading/writing any stored credential. Proves those crates compile and link.
fn verify_runtime_deps() -> Result<(), Box<dyn Error>> {
    let _client = reqwest::Client::builder().build()?;
    #[cfg(target_os = "windows")]
    {
        let store = windows_native_keyring_store::Store::new()?;
        let mods = HashMap::from([("persistence", "Local")]);
        let _entry = store.build("fix-my-words-trial-probe", "probe", Some(&mods))?;
        report("deps reqwest=ok keyring=ok");
    }
    #[cfg(not(target_os = "windows"))]
    {
        report("deps reqwest=ok");
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn configure_backend(kind: Kind) -> Result<(), Box<dyn Error>> {
    let mut events = winit::event_loop::EventLoop::with_user_event();
    events
        .with_activation_policy(ActivationPolicy::Accessory)
        .with_activate_ignoring_other_apps(false);
    slint::BackendSelector::new()
        .with_winit_event_loop_builder(events)
        .with_winit_window_attributes_hook(move |attributes| {
            attributes.with_panel(kind == Kind::Panel)
        })
        .select()?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn configure_backend(_kind: Kind) -> Result<(), Box<dyn Error>> {
    slint::BackendSelector::new().select()?;
    Ok(())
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
fn win_hwnd(window: &winit::window::Window) -> Option<HWND> {
    let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    Some(HWND(handle.hwnd.get() as *mut c_void))
}

#[cfg(target_os = "windows")]
fn process_session_and_elevation() -> (u32, u32, Option<bool>) {
    // SAFETY: Win32 process/token queries on the current process with stack-owned buffers.
    unsafe {
        let pid = GetCurrentProcessId();
        let mut session_id = 0u32;
        let _ = ProcessIdToSessionId(pid, &mut session_id);
        let mut token = HANDLE::default();
        let elevated = if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_ok() {
            let mut elevation = TOKEN_ELEVATION::default();
            let mut out_len = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut out_len,
            )
            .is_ok();
            let _ = CloseHandle(token);
            if ok {
                Some(elevation.TokenIsElevated != 0)
            } else {
                None
            }
        } else {
            None
        };
        (pid, session_id, elevated)
    }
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
        if kind == Kind::OrdinaryActivating {
            window.focus_window();
        }
    });
    #[cfg(target_os = "windows")]
    {
        let _ = kind;
        panel.window().with_winit_window(|window| {
            if let Some(hwnd) = win_hwnd(window) {
                // SAFETY: hwnd belongs to this process's live winit window on the UI thread.
                unsafe {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(hwnd);
                }
            }
        });
    }
    report("shown");
}

#[cfg(target_os = "macos")]
fn report_state(panel: &Panel) {
    let found = panel.window().with_winit_window(ns_window).flatten();
    let Some(ns) = found else {
        return report("state no-window");
    };
    let app = NSApplication::sharedApplication(objc2::MainThreadMarker::from(&*ns));
    report(&format!(
        "state class={} mask={:#x} level={} key={} visible={} app-active={} size={}x{}",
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
    let (pid, session, elevated) = process_session_and_elevation();
    let found = panel.window().with_winit_window(win_hwnd).flatten();
    let Some(hwnd) = found else {
        return report(&format!(
            "state pid={pid} session={session} elevated={elevated:?} window=none"
        ));
    };
    // SAFETY: read-only Win32 window queries on our own live HWND.
    let (visible, foreground, width, height) = unsafe {
        let visible = IsWindowVisible(hwnd).as_bool();
        let foreground = GetForegroundWindow() == hwnd;
        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        (visible, foreground, rect.right - rect.left, rect.bottom - rect.top)
    };
    report(&format!(
        "state pid={pid} session={session} elevated={elevated:?} hwnd={} visible={visible} foreground={foreground} size={width}x{height}",
        hwnd.0 as usize,
    ));
}

fn command(panel: &Panel, kind: Kind, line: &str) {
    match line {
        "show" => show(panel, kind),
        "hide" => {
            let _ = panel.hide();
            report("hidden");
        }
        "grow" => panel.window().set_size(LogicalSize::new(560., 320.)),
        "shrink" => panel.window().set_size(LogicalSize::new(440., 160.)),
        "state" => report_state(panel),
        "quit" => {
            report("quit");
            let _ = slint::quit_event_loop();
        }
        "" => {}
        _ => report("error unknown command"),
    }
}

fn shortcut_modifiers() -> Modifiers {
    #[cfg(target_os = "macos")]
    {
        Modifiers::CONTROL | Modifiers::ALT | Modifiers::META
    }
    #[cfg(target_os = "windows")]
    {
        Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let kind = match std::env::args().nth(1).as_deref() {
        None | Some("panel") => Kind::Panel,
        Some("ordinary") => Kind::Ordinary,
        Some("ordinary-activating") => Kind::OrdinaryActivating,
        Some(other) => return Err(format!("unknown kind {other}").into()),
    };

    configure_backend(kind)?;
    verify_runtime_deps()?;

    let panel = Panel::new()?;
    let weak = panel.as_weak();
    panel.on_key(move |text, ctrl_or_cmd| {
        let name = if ctrl_or_cmd {
            #[cfg(target_os = "macos")]
            {
                format!("Cmd+{text}")
            }
            #[cfg(target_os = "windows")]
            {
                format!("Ctrl+{text}")
            }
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
    manager.register(HotKey::new(Some(shortcut_modifiers()), Code::KeyP))?;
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
            let _ = weak.upgrade_in_event_loop(move |panel| command(&panel, kind, line.trim()));
        }
    });

    if let Ok(cmd_path) = std::env::var("PANEL_POC_CMD")
        && !cmd_path.is_empty()
    {
        let weak = panel.as_weak();
        std::thread::spawn(move || {
            let mut processed = 0usize;
            loop {
                if let Ok(contents) = std::fs::read_to_string(&cmd_path) {
                    let lines: Vec<String> = contents.lines().map(str::to_string).collect();
                    if lines.len() > processed {
                        for line in lines[processed..].iter().cloned() {
                            let _ = weak
                                .upgrade_in_event_loop(move |panel| command(&panel, kind, line.trim()));
                        }
                        processed = lines.len();
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        });
    }

    report("ready");
    slint::run_event_loop_until_quit()?;
    drop(panel);
    report("ended");
    Ok(())
}
