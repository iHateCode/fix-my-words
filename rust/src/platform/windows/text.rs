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
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern, UIA_TextPatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
    SetForegroundWindow,
};

use crate::log;
use crate::platform::windows_rules::{Answer, keep_if_from_target, wait_for_reading};
use crate::types::{Access, DirectRead, Rect, Target};

const MAX_STORED_TARGETS: usize = 64;
const UIA_TIMEOUT: Duration = Duration::from_millis(800);
const UIA_MAX_UTF16_LEN: usize = 50_000;
const UIA_READ_LIMIT: i32 = (UIA_MAX_UTF16_LEN as i32) + 1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum FocusBox {
    /// `GetGUIThreadInfo` succeeded and named a focused child control HWND.
    Known(isize),
    /// `GetGUIThreadInfo` succeeded, and the app reports no focused child control (e.g. browser).
    NoControl,
    /// `GetWindowThreadProcessId` or `GetGUIThreadInfo` gave no answer.
    NoAnswer,
}

impl FocusBox {
    fn from_gui_thread(info: Option<GUITHREADINFO>) -> FocusBox {
        match info {
            Some(gti) if !gti.hwndFocus.0.is_null() => FocusBox::Known(gti.hwndFocus.0 as isize),
            Some(_) => FocusBox::NoControl,
            None => FocusBox::NoAnswer,
        }
    }

    /// True only when both sides answered and name the same control (or both report no control).
    fn matches(self, current: FocusBox) -> bool {
        match (self, current) {
            (FocusBox::Known(wanted), FocusBox::Known(now)) => wanted == now,
            (FocusBox::NoControl, FocusBox::NoControl) => true,
            _ => false,
        }
    }
}

#[derive(Clone, Copy)]
struct WinTarget {
    hwnd: isize,
    focus: FocusBox,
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
    tx: mpsc::Sender<mpsc::SyncSender<Answer>>,
}

impl UiaWorker {
    fn spawn() -> UiaWorker {
        let (tx, rx) = mpsc::channel::<mpsc::SyncSender<Answer>>();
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
        let pid = window_process(hwnd);
        if pid == std::process::id() {
            return None;
        }
        let info = query_gui_thread(hwnd);
        let focus = FocusBox::from_gui_thread(info);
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
        let pid = window_process(hwnd);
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
        let Some(record) = self.get(target) else {
            return DirectRead::Unavailable;
        };
        if record.focus == FocusBox::NoAnswer {
            // We never got an answer about which box holds the keyboard; do not copy.
            return DirectRead::Password;
        }
        if !self.is_focused(target) {
            return DirectRead::Unavailable;
        }
        let target_process = window_process(HWND(record.hwnd as *mut c_void));
        let Some(answers) = self.ask_uia() else {
            return DirectRead::Password;
        };
        let reading = wait_for_reading(&answers, UIA_TIMEOUT);
        if reading.timed_out {
            log::event("win.uia.timeout", &[]);
            self.abandon_uia_worker();
        }
        // The person may have changed window meanwhile.
        let still_focused = self.is_focused(target);
        keep_if_from_target(reading.read, reading.process, target_process, still_focused)
    }

    /// Starts a read on the UI Automation thread. None when no such thread can be started.
    fn ask_uia(&self) -> Option<mpsc::Receiver<Answer>> {
        let mut slot = self.uia.lock().unwrap_or_else(|e| e.into_inner());
        for _ in 0..2 {
            // Both answers fit, so the thread never waits for us.
            let (tx, rx) = mpsc::sync_channel(2);
            if slot
                .get_or_insert_with(UiaWorker::spawn)
                .tx
                .send(tx)
                .is_ok()
            {
                return Some(rx);
            }
            // Worker exited unexpectedly; respawn once.
            *slot = None;
        }
        None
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
        if record.hwnd == 0 || record.focus == FocusBox::NoAnswer {
            return false;
        }
        // SAFETY: `GetForegroundWindow` is a read-only query returning the active top-level HWND.
        let fg = unsafe { GetForegroundWindow() };
        if fg.0 as isize != record.hwnd {
            return false;
        }
        let current = FocusBox::from_gui_thread(query_gui_thread(fg));
        if !record.focus.matches(current) {
            return false;
        }
        // Check the front window again last, so a switch during `GetGUIThreadInfo` cannot pass.
        // SAFETY: `GetForegroundWindow` is a read-only query returning the active top-level HWND.
        let fg_after = unsafe { GetForegroundWindow() };
        fg_after.0 as isize == record.hwnd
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

/// 0 when the window is gone.
fn window_process(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: `GetWindowThreadProcessId` writes the owner PID into our valid `pid` stack slot.
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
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
    let width = bottom_right.x.saturating_sub(top_left.x).max(1);
    let height = bottom_right.y.saturating_sub(top_left.y).max(1);
    let sensible = [top_left.x, top_left.y, width, height]
        .iter()
        .all(|n| n.saturating_abs() < 100_000);
    sensible.then_some(Rect {
        x: top_left.x,
        y: top_left.y,
        width,
        height,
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

fn uia_thread_main(rx: mpsc::Receiver<mpsc::SyncSender<Answer>>) {
    // SAFETY: initializes COM (MTA) on this dedicated UIA worker thread; balanced by `ComGuard`.
    let init_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _com = ComGuard(init_hr.is_ok());

    // SAFETY: COM is initialized on this thread; `CUIAutomation` is a standard Windows class.
    let uia: Option<IUIAutomation> =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).ok() };

    while let Ok(reply) = rx.recv() {
        let (read, process) = match uia.as_ref().and_then(focused_open_element) {
            Some(elem) => {
                let _ = reply.send(Answer::NotPassword);
                // SAFETY: `elem` is a valid COM interface obtained on this thread.
                let process = unsafe { elem.CurrentProcessId() };
                let process = process.ok().and_then(|id| u32::try_from(id).ok());
                (read_uia_selection(&elem), process)
            }
            None => (DirectRead::Password, None),
        };
        let _ = reply.send(Answer::Read { read, process });
    }
}

/// None for a password box, and when there is no answer about the box: the careful answer prevents Copy.
fn focused_open_element(uia: &IUIAutomation) -> Option<IUIAutomationElement> {
    // SAFETY: `uia` is a valid COM interface created on this thread.
    unsafe {
        let elem = uia.GetFocusedElement().ok()?;
        let is_password = elem.CurrentIsPassword().ok()?.as_bool();
        (!is_password).then_some(elem)
    }
}

fn read_uia_selection(elem: &IUIAutomationElement) -> DirectRead {
    // SAFETY: `elem` is a valid COM interface from this thread; all returned COM objects drop cleanly.
    unsafe {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_box_keeps_no_answer_apart_from_no_control() {
        assert!(FocusBox::Known(42).matches(FocusBox::Known(42)));
        assert!(!FocusBox::Known(42).matches(FocusBox::Known(43)));
        assert!(FocusBox::NoControl.matches(FocusBox::NoControl));
        assert!(!FocusBox::Known(42).matches(FocusBox::NoControl));
        assert!(!FocusBox::NoControl.matches(FocusBox::Known(42)));
        assert!(!FocusBox::NoAnswer.matches(FocusBox::NoAnswer));
        assert!(!FocusBox::NoAnswer.matches(FocusBox::NoControl));
        assert!(!FocusBox::NoControl.matches(FocusBox::NoAnswer));
        assert!(!FocusBox::Known(42).matches(FocusBox::NoAnswer));
    }
}
