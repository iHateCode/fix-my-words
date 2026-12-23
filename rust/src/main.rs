//! Panel test: a Slint window that floats over another app and takes key presses.
//! Mac: Ctrl+Option+Cmd+P shows a non-activating NSPanel, Esc hides it.
//! Windows: Ctrl+Shift+F9 notes the front window and focused control, shows a topmost skip-taskbar
//! window, and takes focus via SetForegroundWindow (never winit focus_window). On Return it hides,
//! hands focus back, waits 80 ms, checks foreground and selection, puts one known word on the
//! clipboard, and sends Ctrl+V as one SendInput call. Esc hides and hands focus back with no paste.
//!
//! `panel-poc [panel|ordinary|ordinary-activating|no-return]`.
//! Standard output gets one line per event; standard input takes `show`, `hide`, `grow`, `shrink`,
//! `state` and `quit`. Optional `PANEL_POC_LOG` mirrors events to a file, `PANEL_POC_CMD` polls a
//! command file, and `PANEL_POC_PASTE_WORD` overrides the pasted word (default `FIXED`).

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
use std::sync::{Arc, Mutex};
#[cfg(target_os = "windows")]
use std::time::{Duration, Instant};
#[cfg(target_os = "windows")]
use keyring_core::api::CredentialStoreApi;
#[cfg(target_os = "windows")]
use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
#[cfg(target_os = "windows")]
use windows::Win32::Foundation::{CloseHandle, HANDLE, HGLOBAL, HWND, LPARAM, RECT, WPARAM};
#[cfg(target_os = "windows")]
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
#[cfg(target_os = "windows")]
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
#[cfg(target_os = "windows")]
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
#[cfg(target_os = "windows")]
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
#[cfg(target_os = "windows")]
use windows::Win32::System::Ole::CF_UNICODETEXT;
#[cfg(target_os = "windows")]
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
#[cfg(target_os = "windows")]
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcessToken,
};
#[cfg(target_os = "windows")]
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationTextPattern, UIA_TextPatternId,
};
#[cfg(target_os = "windows")]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
    VK_CONTROL, VK_V,
};
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, SW_SHOW, SendMessageW, SetForegroundWindow,
    ShowWindow, WM_GETTEXT, WM_GETTEXTLENGTH,
};

slint::slint! {
    #[edition = "1.19"]
    export component Panel inherits Window {
        in property <string> last-key: "none";
        callback key(string, bool);
        callback hide-panel();
        callback accept-panel();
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
                    root.accept-panel();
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
    NoReturn,
}

#[cfg(target_os = "windows")]
#[derive(Clone, Copy, Debug)]
struct WinTarget {
    hwnd: usize,
    focus: usize,
    pid: u32,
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
    slint::BackendSelector::new()
        .with_winit_window_attributes_hook(|attributes| attributes.with_skip_taskbar(true))
        .select()?;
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
fn capture_foreground_target() -> Option<WinTarget> {
    // SAFETY: read-only Win32 queries for the current foreground window and its focused control.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let mut gti = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let focus = if tid != 0 && GetGUIThreadInfo(tid, &mut gti).is_ok() {
            gti.hwndFocus.0 as usize
        } else {
            0
        };
        Some(WinTarget {
            hwnd: hwnd.0 as usize,
            focus,
            pid,
        })
    }
}

#[cfg(target_os = "windows")]
fn read_selection_via_uia() -> Option<String> {
    // SAFETY: initializes COM (MTA) on this worker thread and queries UIA TextPattern selection.
    unsafe {
        let init_hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uninit = init_hr.is_ok();
        let out = (|| -> Option<String> {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).ok()?;
            let elem = uia.GetFocusedElement().ok()?;
            let pat: IUIAutomationTextPattern =
                elem.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
            let ranges = pat.GetSelection().ok()?;
            if ranges.Length().ok()? <= 0 {
                return None;
            }
            let range = ranges.GetElement(0).ok()?;
            let text = range.GetText(256).ok()?.to_string();
            Some(text)
        })();
        if uninit {
            CoUninitialize();
        }
        out
    }
}

#[cfg(target_os = "windows")]
fn read_selection_via_scintilla(focus_hwnd: usize) -> Option<String> {
    if focus_hwnd == 0 {
        return None;
    }
    const SCI_GETSELECTIONSTART: u32 = 2143;
    const SCI_GETSELECTIONEND: u32 = 2145;
    // SAFETY: read-only class check and standard/Scintilla messages on the focused control HWND.
    unsafe {
        let hwnd = HWND(focus_hwnd as *mut c_void);
        let mut class_buf = [0u16; 64];
        let class_len = GetClassNameW(hwnd, &mut class_buf) as usize;
        let class_name = String::from_utf16_lossy(&class_buf[..class_len]);
        if class_name != "Scintilla" {
            return None;
        }
        let start = SendMessageW(hwnd, SCI_GETSELECTIONSTART, Some(WPARAM(0)), Some(LPARAM(0))).0;
        let end = SendMessageW(hwnd, SCI_GETSELECTIONEND, Some(WPARAM(0)), Some(LPARAM(0))).0;
        if start < 0 || end < start {
            return None;
        }
        let len = SendMessageW(hwnd, WM_GETTEXTLENGTH, Some(WPARAM(0)), Some(LPARAM(0))).0;
        if len <= 0 {
            return Some(String::new());
        }
        let mut buf = vec![0u16; len as usize + 1];
        let copied = SendMessageW(
            hwnd,
            WM_GETTEXT,
            Some(WPARAM(buf.len())),
            Some(LPARAM(buf.as_mut_ptr() as isize)),
        )
        .0 as usize;
        let full = String::from_utf16_lossy(&buf[..copied.min(buf.len())]);
        let (s, e) = (start as usize, end as usize);
        full.get(s..e).map(str::to_string)
    }
}

#[cfg(target_os = "windows")]
fn read_focused_selection(focus_hwnd: usize) -> (&'static str, Option<String>) {
    if let Some(sel) = read_selection_via_uia() {
        return ("uia", Some(sel));
    }
    if let Some(sel) = read_selection_via_scintilla(focus_hwnd) {
        return ("scintilla", Some(sel));
    }
    ("none", None)
}

#[cfg(target_os = "windows")]
fn set_clipboard_unicode_text(text: &str) -> Result<(), String> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide.len() * std::mem::size_of::<u16>();
    // SAFETY: standard Win32 clipboard ownership with GMEM_MOVEABLE UTF-16 buffer.
    unsafe {
        let mut opened = false;
        for _ in 0..10 {
            if OpenClipboard(None).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        if !opened {
            return Err("OpenClipboard failed".into());
        }
        let result = (|| -> Result<(), String> {
            EmptyClipboard().map_err(|e| format!("EmptyClipboard: {e}"))?;
            let hmem: HGLOBAL =
                GlobalAlloc(GMEM_MOVEABLE, byte_len).map_err(|e| format!("GlobalAlloc: {e}"))?;
            let ptr = GlobalLock(hmem);
            if ptr.is_null() {
                return Err("GlobalLock returned null".into());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr.cast::<u16>(), wide.len());
            let _ = GlobalUnlock(hmem);
            SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(hmem.0)))
                .map_err(|e| format!("SetClipboardData: {e}"))?;
            Ok(())
        })();
        let _ = CloseClipboard();
        result
    }
}

#[cfg(target_os = "windows")]
fn send_ctrl_v_atomic() -> u32 {
    fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if up {
                        KEYEVENTF_KEYUP
                    } else {
                        Default::default()
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }
    let inputs = [
        key(VK_CONTROL, false),
        key(VK_V, false),
        key(VK_V, true),
        key(VK_CONTROL, true),
    ];
    // SAFETY: valid slice of 4 INPUT structs with exact cbSize.
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent > 0 && sent < inputs.len() as u32 {
        let mut release = Vec::new();
        if sent == 2 {
            release.push(key(VK_V, true));
        }
        release.push(key(VK_CONTROL, true));
        let _ = unsafe { SendInput(&release, std::mem::size_of::<INPUT>() as i32) };
    }
    sent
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
                // Never call winit::Window::focus_window() on Windows because it injects Alt.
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
        (
            visible,
            foreground,
            rect.right - rect.left,
            rect.bottom - rect.top,
        )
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

fn shortcut_spec() -> (Modifiers, Code) {
    #[cfg(target_os = "macos")]
    {
        (Modifiers::CONTROL | Modifiers::ALT | Modifiers::META, Code::KeyP)
    }
    #[cfg(target_os = "windows")]
    {
        (Modifiers::CONTROL | Modifiers::SHIFT, Code::F9)
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let kind = match std::env::args().nth(1).as_deref() {
        None | Some("panel") => Kind::Panel,
        Some("ordinary") => Kind::Ordinary,
        Some("ordinary-activating") => Kind::OrdinaryActivating,
        Some("no-return") => Kind::NoReturn,
        Some(other) => return Err(format!("unknown kind {other}").into()),
    };

    configure_backend(kind)?;
    verify_runtime_deps()?;

    let panel = Panel::new()?;
    #[cfg(target_os = "windows")]
    let target_slot: Arc<Mutex<Option<WinTarget>>> = Arc::new(Mutex::new(None));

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

    {
        let weak = panel.as_weak();
        #[cfg(target_os = "windows")]
        let target_for_hide = target_slot.clone();
        panel.on_hide_panel(move || {
            if let Some(panel) = weak.upgrade() {
                #[cfg(target_os = "windows")]
                {
                    let target = target_for_hide.lock().ok().and_then(|g| *g);
                    if kind != Kind::NoReturn
                        && let Some(t) = target
                    {
                        // SAFETY: hands focus back to the saved foreground window before hiding.
                        unsafe {
                            let _ = SetForegroundWindow(HWND(t.hwnd as *mut c_void));
                        }
                        report(&format!("returned-focus target_hwnd={}", t.hwnd));
                    }
                }
                let _ = panel.hide();
                report("hidden");
            }
        });
    }

    {
        #[cfg(target_os = "windows")]
        let weak = panel.as_weak();
        #[cfg(target_os = "windows")]
        let target_for_accept = target_slot.clone();
        panel.on_accept_panel(move || {
            #[cfg(target_os = "windows")]
            {
                let target = target_for_accept.lock().ok().and_then(|g| *g);
                let Some(t) = target else {
                    report("paste-refused reason=no-target");
                    return;
                };
                let paste_word = std::env::var("PANEL_POC_PASTE_WORD")
                    .ok()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "FIXED".to_string());
                if kind == Kind::NoReturn {
                    // Control run: keep panel visible, skip handing focus back and skip the
                    // foreground check, but still put FIXED on the clipboard and send Ctrl+V.
                    let weak_hide = weak.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(80));
                        let fg = unsafe { GetForegroundWindow().0 as usize };
                        let (method, sel) = read_focused_selection(t.focus);
                        let sel_clean = sel
                            .as_deref()
                            .unwrap_or("")
                            .replace(['\r', '\n'], "\\n");
                        report(&format!(
                            "pre-paste fg={} target_hwnd={} fg_hwnd={} method={method} sel={sel_clean}",
                            fg == t.hwnd,
                            t.hwnd,
                            fg
                        ));
                        if let Err(err) = set_clipboard_unicode_text(&paste_word) {
                            report(&format!("paste-refused reason=clipboard-error err={err}"));
                        } else {
                            let sent = send_ctrl_v_atomic();
                            report(&format!("pasted sent={sent} word={paste_word}"));
                        }
                        std::thread::sleep(Duration::from_millis(80));
                        let _ = weak_hide.upgrade_in_event_loop(|p| {
                            let _ = p.hide();
                            report("hidden");
                        });
                    });
                    return;
                }
                if let Some(panel) = weak.upgrade() {
                    // Hand focus back while our UI thread holds foreground, then hide the panel.
                    // SAFETY: t.hwnd was captured from GetForegroundWindow when the shortcut fired.
                    unsafe {
                        let _ = SetForegroundWindow(HWND(t.hwnd as *mut c_void));
                    }
                    let _ = panel.hide();
                    report("hidden");
                }
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(80));
                    let fg = unsafe { GetForegroundWindow().0 as usize };
                    if fg != t.hwnd {
                        report(&format!(
                            "pre-paste fg=false target_hwnd={} fg_hwnd={}",
                            t.hwnd, fg
                        ));
                        report("paste-refused reason=not-foreground");
                        return;
                    }
                    let (method, sel) = read_focused_selection(t.focus);
                    let sel_clean = sel
                        .as_deref()
                        .unwrap_or("")
                        .replace(['\r', '\n'], "\\n");
                    report(&format!(
                        "pre-paste fg=true target_hwnd={} method={method} sel={sel_clean}",
                        t.hwnd
                    ));
                    if let Err(err) = set_clipboard_unicode_text(&paste_word) {
                        report(&format!("paste-refused reason=clipboard-error err={err}"));
                        return;
                    }
                    let sent = send_ctrl_v_atomic();
                    report(&format!("pasted sent={sent} word={paste_word}"));
                });
            }
        });
    }

    let manager = GlobalHotKeyManager::new()?;
    let (mods, code) = shortcut_spec();
    manager.register(HotKey::new(Some(mods), code))?;
    let weak = panel.as_weak();
    #[cfg(target_os = "windows")]
    let target_for_hotkey = target_slot.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.state == HotKeyState::Pressed {
            #[cfg(target_os = "windows")]
            {
                let captured = capture_foreground_target();
                if let Ok(mut guard) = target_for_hotkey.lock() {
                    *guard = captured;
                }
                if let Some(t) = captured {
                    report(&format!(
                        "shortcut target_hwnd={} target_focus={} target_pid={}",
                        t.hwnd, t.focus, t.pid
                    ));
                } else {
                    report("shortcut target=none");
                }
            }
            #[cfg(not(target_os = "windows"))]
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
                            let _ = weak.upgrade_in_event_loop(move |panel| {
                                command(&panel, kind, line.trim())
                            });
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
