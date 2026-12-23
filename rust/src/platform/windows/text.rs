//! Target capture, elevation/access checks, caret/pointer anchor, and UI Automation reads.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::{Mutex, mpsc};
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, POINT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationTextPattern, UIA_TextPatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
    SetForegroundWindow,
};

use crate::log;
use crate::types::{Access, DirectRead, Rect, Target};

const MAX_STORED_TARGETS: usize = 64;
const UIA_TIMEOUT: Duration = Duration::from_millis(800);
const UIA_MAX_UTF16_LEN: usize = 50_000;
const UIA_READ_LIMIT: i32 = (UIA_MAX_UTF16_LEN as i32) + 1;

#[derive(Clone, Copy)]
struct WinTarget {
    hwnd: isize,
    focus: isize,
    caret: Option<Rect>,
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is an owned Win32 kernel handle opened by this module.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

struct ComGuard(bool);

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the matching `CoInitializeEx` call on the same thread.
            unsafe {
                CoUninitialize();
            }
        }
    }
}

struct UiaWorker {
    tx: mpsc::Sender<mpsc::SyncSender<DirectRead>>,
}

impl UiaWorker {
    fn spawn() -> UiaWorker {
        let (tx, rx) = mpsc::channel::<mpsc::SyncSender<DirectRead>>();
        std::thread::spawn(move || uia_thread_main(rx));
        UiaWorker { tx }
    }
}

pub struct TargetStore {
    inner: Mutex<StoreInner>,
    uia: Mutex<Option<UiaWorker>>,
}

struct StoreInner {
    next_id: u64,
    entries: VecDeque<(u64, WinTarget)>,
}

impl TargetStore {
    pub fn new() -> TargetStore {
        TargetStore {
            inner: Mutex::new(StoreInner {
                next_id: 1,
                entries: VecDeque::new(),
            }),
            uia: Mutex::new(Some(UiaWorker::spawn())),
        }
    }

    pub fn front_target(&self) -> Option<Target> {
        // SAFETY: `GetForegroundWindow` is a read-only Win32 query returning the active HWND.
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return None;
        }
        let info = query_gui_thread(hwnd);
        let focus = info.map_or(0, |gti| gti.hwndFocus.0 as isize);
        let caret = info.and_then(caret_rect);
        let record = WinTarget {
            hwnd: hwnd.0 as isize,
            focus,
            caret,
        };

        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let id = guard.next_id;
        guard.next_id = guard.next_id.wrapping_add(1).max(1);
        if guard.entries.len() >= MAX_STORED_TARGETS {
            guard.entries.pop_front();
        }
        guard.entries.push_back((id, record));
        Some(Target(id))
    }

    pub fn access(&self, target: Target) -> Access {
        let Some(record) = self.get(target) else {
            return Access::Blocked;
        };
        if record.hwnd == 0 {
            return Access::Blocked;
        }
        if current_process_elevated() {
            return Access::Allowed;
        }

        let hwnd = HWND(record.hwnd as *mut c_void);
        let mut pid = 0u32;
        // SAFETY: `GetWindowThreadProcessId` writes the owner PID into our valid `pid` stack slot.
        unsafe {
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 {
            return Access::Blocked;
        }

        // SAFETY: opens the target process solely for limited query access; closed by `OwnedHandle`.
        let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
        else {
            log::event("win.access.process_unreadable", &[]);
            return Access::Blocked;
        };
        let process = OwnedHandle(process);

        let mut token_raw = HANDLE::default();
        // SAFETY: `process.0` is a live process handle and `token_raw` receives the owned token.
        if unsafe { OpenProcessToken(process.0, TOKEN_QUERY, &mut token_raw) }.is_err() {
            log::event("win.access.token_unreadable", &[]);
            return Access::Blocked;
        }
        let token = OwnedHandle(token_raw);

        match token_is_elevated(token.0) {
            Some(false) => Access::Allowed,
            Some(true) => {
                log::event("win.access.elevated", &[]);
                Access::Blocked
            }
            None => {
                log::event("win.access.elevation_unreadable", &[]);
                Access::Blocked
            }
        }
    }

    pub fn anchor(&self, target: Target) -> Rect {
        if let Some(caret) = self.get(target).and_then(|record| record.caret) {
            return caret;
        }
        let mut pt = POINT::default();
        // SAFETY: `pt` is a valid stack `POINT` written by `GetCursorPos`.
        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
            return Rect {
                x: pt.x,
                y: pt.y,
                width: 1,
                height: 1,
            };
        }
        Rect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        }
    }

    pub fn read_direct(&self, target: Target) -> DirectRead {
        if !self.is_focused(target) {
            return DirectRead::Unavailable;
        }
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        {
            let mut slot = self.uia.lock().unwrap_or_else(|e| e.into_inner());
            let worker = slot.get_or_insert_with(UiaWorker::spawn);
            if worker.tx.send(reply_tx).is_err() {
                // Worker exited unexpectedly; respawn once and retry send.
                let fresh = UiaWorker::spawn();
                let (retry_tx, retry_rx) = mpsc::sync_channel(1);
                if fresh.tx.send(retry_tx).is_err() {
                    return DirectRead::Unavailable;
                }
                *slot = Some(fresh);
                drop(slot);
                return match retry_rx.recv_timeout(UIA_TIMEOUT) {
                    Ok(read) => read,
                    Err(_) => {
                        self.abandon_uia_worker();
                        DirectRead::Unavailable
                    }
                };
            }
        }

        match reply_rx.recv_timeout(UIA_TIMEOUT) {
            Ok(read) => read,
            Err(_) => {
                log::event("win.uia.timeout", &[]);
                self.abandon_uia_worker();
                DirectRead::Unavailable
            }
        }
    }

    pub fn bring_to_front(&self, target: Target) {
        let Some(record) = self.get(target) else {
            return;
        };
        if record.hwnd == 0 {
            return;
        }
        // SAFETY: `record.hwnd` was captured from `GetForegroundWindow`; Win32 validates HWNDs.
        unsafe {
            let _ = SetForegroundWindow(HWND(record.hwnd as *mut c_void));
        }
    }

    pub fn is_focused(&self, target: Target) -> bool {
        let Some(record) = self.get(target) else {
            return false;
        };
        if record.hwnd == 0 {
            return false;
        }
        // SAFETY: `GetForegroundWindow` is a read-only query returning the active top-level HWND.
        let fg = unsafe { GetForegroundWindow() };
        if fg.0 as isize != record.hwnd {
            return false;
        }
        if record.focus == 0 {
            // If the app reports no focused control, compare the window only.
            return true;
        }
        query_gui_thread(fg).is_some_and(|gti| gti.hwndFocus.0 as isize == record.focus)
    }

    fn get(&self, target: Target) -> Option<WinTarget> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .entries
            .iter()
            .rev()
            .find(|(id, _)| *id == target.0)
            .map(|(_, record)| *record)
    }

    fn abandon_uia_worker(&self) {
        // Detach a hung UIA thread so the next read spawns a fresh thread rather than blocking.
        let mut slot = self.uia.lock().unwrap_or_else(|e| e.into_inner());
        *slot = None;
    }
}

fn query_gui_thread(hwnd: HWND) -> Option<GUITHREADINFO> {
    if hwnd.0.is_null() {
        return None;
    }
    // SAFETY: `GetWindowThreadProcessId` is a read-only query taking a window handle.
    let tid = unsafe { GetWindowThreadProcessId(hwnd, None) };
    if tid == 0 {
        return None;
    }
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a stack struct with `cbSize` initialized for `GetGUIThreadInfo`.
    unsafe { GetGUIThreadInfo(tid, &mut info).ok()? };
    Some(info)
}

fn caret_rect(info: GUITHREADINFO) -> Option<Rect> {
    if info.hwndCaret.0.is_null() {
        return None;
    }
    let mut top_left = POINT {
        x: info.rcCaret.left,
        y: info.rcCaret.top,
    };
    let mut bottom_right = POINT {
        x: info.rcCaret.right,
        y: info.rcCaret.bottom,
    };
    // SAFETY: `top_left` and `bottom_right` are valid stack `POINT`s converted for `hwndCaret`.
    let ok = unsafe {
        ClientToScreen(info.hwndCaret, &mut top_left).as_bool()
            && ClientToScreen(info.hwndCaret, &mut bottom_right).as_bool()
    };
    if !ok {
        return None;
    }
    Some(Rect {
        x: top_left.x,
        y: top_left.y,
        width: (bottom_right.x - top_left.x).max(1),
        height: (bottom_right.y - top_left.y).max(1),
    })
}

fn current_process_elevated() -> bool {
    let mut token_raw = HANDLE::default();
    // SAFETY: `GetCurrentProcess` returns a pseudo-handle; `token_raw` is closed by `OwnedHandle`.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token_raw) }.is_err() {
        return false;
    }
    let token = OwnedHandle(token_raw);
    token_is_elevated(token.0).unwrap_or(false)
}

fn token_is_elevated(token: HANDLE) -> Option<bool> {
    let mut elevation = TOKEN_ELEVATION::default();
    let mut returned = 0u32;
    let size = std::mem::size_of::<TOKEN_ELEVATION>() as u32;
    // SAFETY: `elevation` and `returned` are valid stack buffers sized by `size`.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            size,
            &mut returned,
        )
        .is_ok()
    };
    ok.then_some(elevation.TokenIsElevated != 0)
}

fn uia_thread_main(rx: mpsc::Receiver<mpsc::SyncSender<DirectRead>>) {
    // SAFETY: initializes COM (MTA) on this dedicated UIA worker thread; balanced by `ComGuard`.
    let init_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _com = ComGuard(init_hr.is_ok());

    // SAFETY: COM is initialized on this thread; `CUIAutomation` is a standard Windows class.
    let uia: Option<IUIAutomation> = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).ok() };

    while let Ok(reply) = rx.recv() {
        let result = match uia.as_ref() {
            Some(automation) => read_uia_selection(automation),
            None => DirectRead::Unavailable,
        };
        let _ = reply.send(result);
    }
}

fn read_uia_selection(uia: &IUIAutomation) -> DirectRead {
    // SAFETY: `uia` is a valid COM interface created on this thread; all returned COM objects drop cleanly.
    unsafe {
        let Ok(elem) = uia.GetFocusedElement() else {
            return DirectRead::Unavailable;
        };
        if elem.CurrentIsPassword().is_ok_and(|is_pw| is_pw.as_bool()) {
            return DirectRead::Password;
        }
        let Ok(pattern) = elem.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
        else {
            return DirectRead::Unavailable;
        };
        let Ok(ranges) = pattern.GetSelection() else {
            return DirectRead::Unavailable;
        };
        let Ok(count) = ranges.Length() else {
            return DirectRead::Unavailable;
        };
        if count <= 0 {
            return DirectRead::Unavailable;
        }

        let mut total_utf16 = 0usize;
        let mut combined = String::new();
        for index in 0..count {
            let Ok(range) = ranges.GetElement(index) else {
                return DirectRead::Unavailable;
            };
            let Ok(bstr) = range.GetText(UIA_READ_LIMIT) else {
                return DirectRead::Unavailable;
            };
            let units: &[u16] = &bstr;
            total_utf16 = total_utf16.saturating_add(units.len());
            if total_utf16 > UIA_MAX_UTF16_LEN {
                // Cut-off read would replace the entire selection with truncated text; fall back to Ctrl+C.
                return DirectRead::Unavailable;
            }
            combined.push_str(&String::from_utf16_lossy(units));
        }

        if total_utf16 == 0 {
            // Empty UIA read falls back to guarded Ctrl+C (Chromium/Edge may answer empty first).
            DirectRead::Unavailable
        } else {
            DirectRead::Text(combined)
        }
    }
}
