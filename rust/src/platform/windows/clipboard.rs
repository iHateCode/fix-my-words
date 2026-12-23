//! Dedicated Windows clipboard owner thread, format save/restore, and Win+V history cleanup.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use windows::ApplicationModel::DataTransfer::{
    Clipboard, ClipboardHistoryItemsResultStatus, StandardDataFormats,
};
use windows::Win32::Foundation::{
    ERROR_SUCCESS, GetLastError, GlobalFree, HANDLE, HGLOBAL, HINSTANCE, HWND, LPARAM, LRESULT,
    SetLastError, WAIT_FAILED, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, GetDC, GetDIBits, GetObjectW,
    HBITMAP, HDC, HGDIOBJ, ReleaseDC,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardFormatNameW, GetClipboardOwner, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
    MsgWaitForMultipleObjects, PM_NOREMOVE, PM_QS_SENDMESSAGE, PeekMessageW, PostMessageW,
    PostQuitMessage, QS_SENDMESSAGE, RegisterClassW, TranslateMessage, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_APP, WM_CLOSE, WM_DESTROY, WNDCLASSW,
};
use windows::core::{PCWSTR, w};

use crate::platform::windows_rules::{
    LateWrite, MARK_BYTES, PRIVACY_MARKS, SECRET_MARK, add_announced, count_to_report,
    forms_to_put_back, has_file_list, holds_unsavable_files, is_main_form,
    may_put_back_after_failed_write, someone_else_wrote, wait_until,
};
use crate::types::{Busy, Saved, SetTextError, Snapshot};

const WM_CLIP_REQUEST: u32 = WM_APP + 1;
const REQUEST_TIMEOUT: Duration = Duration::from_millis(500);
const LATE_WRITE_SETTLE_TIMEOUT: Duration = Duration::from_secs(5);
const OPEN_RETRIES: usize = 10;
const OPEN_RETRY_DELAY: Duration = Duration::from_millis(30);
const MAX_FORMAT_BYTES: usize = 50 * 1024 * 1024;
/// For the whole clean-up, however many items the history holds.
const HISTORY_LIMIT: Duration = Duration::from_millis(800);
const HISTORY_STEP: Duration = Duration::from_millis(10);
/// `AsyncStatus::Started`: the crate does not export the type.
const ASYNC_STARTED: i32 = 0;

// Standard Win32 clipboard format IDs.
const CF_TEXT: u32 = 1;
const CF_BITMAP: u32 = 2;
const CF_METAFILEPICT: u32 = 3;
const CF_TIFF: u32 = 6;
const CF_OEMTEXT: u32 = 7;
const CF_DIB: u32 = 8;
const CF_PALETTE: u32 = 9;
const CF_UNICODETEXT: u32 = 13;
const CF_ENHMETAFILE: u32 = 14;
const CF_HDROP: u32 = 15;
const CF_LOCALE: u32 = 16;
const CF_DIBV5: u32 = 17;
const CF_OWNERDISPLAY: u32 = 0x0080;
const CF_DSPTEXT: u32 = 0x0081;
const CF_DSPBITMAP: u32 = 0x0082;
const CF_DSPMETAFILEPICT: u32 = 0x0083;
const CF_DSPENHMETAFILE: u32 = 0x008E;
const CF_PRIVATEFIRST: u32 = 0x0200;
const CF_PRIVATELAST: u32 = 0x02FF;
const CF_GDIOBJFIRST: u32 = 0x0300;
const CF_GDIOBJLAST: u32 = 0x03FF;

enum ClipRequest {
    Count(mpsc::SyncSender<u32>),
    Save(mpsc::SyncSender<Saved>),
    ReadText(mpsc::SyncSender<Result<Option<String>, Busy>>),
    /// The flag is `private`.
    SetText(String, bool, mpsc::SyncSender<Result<(), SetTextError>>),
    PutBack(PutBack, mpsc::SyncSender<Result<(), Busy>>),
}

struct PutBack {
    /// None puts back an empty clipboard.
    saved: Option<Snapshot>,
    /// Our last write failed or ran out of time, so nobody has checked yet who wrote last.
    after_failed_write: bool,
}

type RequestQueue = Arc<Mutex<VecDeque<ClipRequest>>>;

thread_local! {
    static THREAD_QUEUE: RefCell<Option<RequestQueue>> = const { RefCell::new(None) };
    /// Someone else wrote during our last write.
    static OVERTAKEN: Cell<bool> = const { Cell::new(false) };
}

pub struct ClipboardClient {
    hwnd: isize,
    queue: RequestQueue,
    /// Our last write, while its end is not known.
    late_write: RefCell<Option<LateWrite>>,
    write_failed: Cell<bool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ClipboardClient {
    pub fn new() -> ClipboardClient {
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        let (ready_tx, ready_rx) = mpsc::sync_channel::<isize>(1);
        let bg_queue = Arc::clone(&queue);

        let thread = std::thread::spawn(move || clipboard_thread_main(bg_queue, ready_tx));
        let hwnd = ready_rx.recv().unwrap_or(0);

        ClipboardClient {
            hwnd,
            queue,
            late_write: RefCell::new(None),
            write_failed: Cell::new(false),
            thread: Some(thread),
        }
    }

    pub fn count(&self) -> u64 {
        if !self.write_ended() {
            return count_to_report(false, read_sequence_number());
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let number = if self.enqueue(ClipRequest::Count(tx)) {
            rx.recv_timeout(REQUEST_TIMEOUT).ok()
        } else {
            None
        };
        count_to_report(true, number.unwrap_or_else(read_sequence_number))
    }

    pub fn save(&self) -> Saved {
        self.write_ended();
        self.write_failed.set(false);
        let (tx, rx) = mpsc::sync_channel(1);
        if !self.enqueue(ClipRequest::Save(tx)) {
            return Saved::Unsafe;
        }
        rx.recv_timeout(REQUEST_TIMEOUT).unwrap_or(Saved::Unsafe)
    }

    pub fn text(&self) -> Result<Option<String>, Busy> {
        self.write_ended();
        let (tx, rx) = mpsc::sync_channel(1);
        if !self.enqueue(ClipRequest::ReadText(tx)) {
            return Err(Busy);
        }
        rx.recv_timeout(REQUEST_TIMEOUT).unwrap_or(Err(Busy))
    }

    pub fn set_text(&self, text: &str, private: bool) -> Result<(), SetTextError> {
        if !self.write_ended() {
            return Err(SetTextError::Busy);
        }
        let result = self.write_text(text, private);
        self.write_failed.set(result.is_err());
        result
    }

    fn write_text(&self, text: &str, private: bool) -> Result<(), SetTextError> {
        let (tx, rx) = mpsc::sync_channel(1);
        if !self.enqueue(ClipRequest::SetText(text.to_string(), private, tx)) {
            return Err(SetTextError::Busy);
        }
        rx.recv_timeout(REQUEST_TIMEOUT).unwrap_or_else(|_| {
            // It may still land. Everything after this waits for its real end first.
            *self.late_write.borrow_mut() = Some(LateWrite::new(rx, LATE_WRITE_SETTLE_TIMEOUT));
            Err(SetTextError::Busy)
        })
    }

    pub fn restore(&self, saved: &Snapshot) -> Result<(), Busy> {
        self.put_back(Some(saved.clone()))
    }

    pub fn clear(&self) -> Result<(), Busy> {
        self.put_back(None)
    }

    /// Requests run in order. So behind a write that is still unresolved, this one still runs when that
    /// write ends, but answers too late: then it counts as not put back.
    fn put_back(&self, saved: Option<Snapshot>) -> Result<(), Busy> {
        self.write_ended();
        let work = PutBack {
            saved,
            after_failed_write: self.write_failed.get(),
        };
        let (tx, rx) = mpsc::sync_channel(1);
        if !self.enqueue(ClipRequest::PutBack(work, tx)) {
            return Err(Busy);
        }
        rx.recv_timeout(REQUEST_TIMEOUT).unwrap_or(Err(Busy))
    }

    /// False while a write of ours may still land.
    fn write_ended(&self) -> bool {
        let mut late = self.late_write.borrow_mut();
        let ended = late.as_ref().is_none_or(LateWrite::has_ended);
        if ended {
            *late = None;
        }
        ended
    }

    fn enqueue(&self, request: ClipRequest) -> bool {
        self.hwnd != 0
            && add_announced(&self.queue, request, || {
                // SAFETY: `self.hwnd` is our own live message-only clipboard window handle.
                unsafe {
                    PostMessageW(
                        Some(HWND(self.hwnd as *mut c_void)),
                        WM_CLIP_REQUEST,
                        WPARAM(0),
                        LPARAM(0),
                    )
                    .is_ok()
                }
            })
    }
}

impl Drop for ClipboardClient {
    fn drop(&mut self) {
        self.write_ended();
        if self.hwnd != 0 {
            // SAFETY: asks our own hidden message-only window to close and exit its message loop.
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(self.hwnd as *mut c_void)),
                    WM_CLOSE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

fn clipboard_thread_main(queue: RequestQueue, ready: mpsc::SyncSender<isize>) {
    THREAD_QUEUE.with(|slot| *slot.borrow_mut() = Some(queue));

    // SAFETY: registers a minimal window class for this process and creates an `HWND_MESSAGE` window.
    let hwnd = unsafe {
        let hmodule = GetModuleHandleW(None).unwrap_or_default();
        let hinstance = HINSTANCE(hmodule.0);
        let class_name = w!("FixMyWordsPocClipboardOwner");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(clipboard_wnd_proc),
            hInstance: hinstance,
            lpszClassName: class_name,
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class_name,
            PCWSTR::null(),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinstance),
            None,
        )
        .unwrap_or_default()
    };

    let _ = ready.send(hwnd.0 as isize);
    if hwnd.0.is_null() {
        return;
    }

    let mut msg = MSG::default();
    // SAFETY: standard Win32 message loop for this thread's hidden clipboard owner window.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    THREAD_QUEUE.with(|slot| *slot.borrow_mut() = None);
}

// SAFETY: Win32 window procedure invoked by `DispatchMessageW` on the clipboard owner thread.
unsafe extern "system" fn clipboard_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLIP_REQUEST => {
            process_queued_requests(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: exits this thread's `GetMessageW` loop when the hidden window is destroyed.
            unsafe {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => {
            // SAFETY: forwards all standard messages (including `WM_DESTROYCLIPBOARD`) to Win32.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn process_queued_requests(owner: HWND) {
    let queue = THREAD_QUEUE.with(|slot| slot.borrow().clone());
    let Some(queue) = queue else {
        return;
    };

    loop {
        let next = {
            let mut guard = queue.lock().unwrap_or_else(|e| e.into_inner());
            guard.pop_front()
        };
        let Some(request) = next else {
            break;
        };
        match request {
            ClipRequest::Count(tx) => {
                let _ = tx.send(read_sequence_number());
            }
            ClipRequest::Save(tx) => {
                let _ = tx.send(save_clipboard_on_thread(owner));
            }
            ClipRequest::ReadText(tx) => {
                let _ = tx.send(read_text_on_thread(owner));
            }
            ClipRequest::SetText(text, private, tx) => {
                let result = set_text_on_thread(owner, &text, private);
                OVERTAKEN.set(result == Err(SetTextError::Overtaken));
                let _ = tx.send(result);
            }
            ClipRequest::PutBack(work, tx) => {
                let _ = tx.send(put_back_on_thread(owner, &work));
            }
        }
    }
}

/// Pauses between two tries. When another program copies, Windows sends a message to the last owner and that
/// program waits for the answer, so sent messages are handled meanwhile. Posted ones, which are our own
/// requests and the closing of the window, stay in the queue: they must not run in the middle of this one.
fn pause_answering_messages(time: Duration) {
    let deadline = Instant::now() + time;
    let mut msg = MSG::default();
    loop {
        // SAFETY: `msg` is a valid stack `MSG`; with this filter the call only delivers sent messages.
        unsafe {
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        let millis = left.as_millis().max(1) as u32;
        // SAFETY: waits on no handles, only for a sent message or the time limit.
        let woken = unsafe { MsgWaitForMultipleObjects(None, false, millis, QS_SENDMESSAGE) };
        if woken == WAIT_FAILED {
            return std::thread::sleep(left);
        }
    }
}

fn read_sequence_number() -> u32 {
    // SAFETY: `GetClipboardSequenceNumber` is a read-only Win32 query with no pointer arguments.
    unsafe { GetClipboardSequenceNumber() }
}

fn clipboard_belongs_to(owner: HWND) -> bool {
    // SAFETY: `GetClipboardOwner` is a read-only Win32 query returning the current owner HWND.
    unsafe { GetClipboardOwner() }.is_ok_and(|current| current == owner)
}

// ---- RAII Win32 clipboard / memory / GDI guards ----

struct ClipboardGuard;

impl ClipboardGuard {
    fn open(owner: HWND) -> Result<ClipboardGuard, Busy> {
        for attempt in 0..OPEN_RETRIES {
            // SAFETY: `owner` is our thread's hidden window; matched by `CloseClipboard` in `Drop`.
            if unsafe { OpenClipboard(Some(owner)) }.is_ok() {
                return Ok(ClipboardGuard);
            }
            if attempt + 1 < OPEN_RETRIES {
                pause_answering_messages(OPEN_RETRY_DELAY);
            }
        }
        Err(Busy)
    }

    /// Opens the clipboard, retrying only while the sequence number stays equal to `expected`.
    /// If another program writes while we wait, stops immediately with `SetTextError::Overtaken`.
    fn open_unless_changed(owner: HWND, expected: u32) -> Result<ClipboardGuard, SetTextError> {
        for attempt in 0..OPEN_RETRIES {
            if read_sequence_number() != expected {
                return Err(SetTextError::Overtaken);
            }
            // SAFETY: `owner` is our thread's hidden window; matched by `CloseClipboard` in `Drop`.
            if unsafe { OpenClipboard(Some(owner)) }.is_ok() {
                let guard = ClipboardGuard;
                if read_sequence_number() != expected {
                    return Err(SetTextError::Overtaken);
                }
                return Ok(guard);
            }
            if read_sequence_number() != expected {
                return Err(SetTextError::Overtaken);
            }
            if attempt + 1 < OPEN_RETRIES {
                pause_answering_messages(OPEN_RETRY_DELAY);
            }
        }
        if read_sequence_number() != expected {
            Err(SetTextError::Overtaken)
        } else {
            Err(SetTextError::Busy)
        }
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: balances the successful `OpenClipboard` call made when constructing this guard.
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

struct LockedHGlobal {
    handle: HGLOBAL,
    ptr: *mut c_void,
}

impl LockedHGlobal {
    fn lock(handle: HGLOBAL) -> Option<LockedHGlobal> {
        if handle.0.is_null() {
            return None;
        }
        // SAFETY: `handle` is a valid global memory block from `GetClipboardData` or `GlobalAlloc`.
        let ptr = unsafe { GlobalLock(handle) };
        if ptr.is_null() {
            return None;
        }
        Some(LockedHGlobal { handle, ptr })
    }
}

impl Drop for LockedHGlobal {
    fn drop(&mut self) {
        // SAFETY: balances the successful `GlobalLock` call on `self.handle`.
        unsafe {
            let _ = GlobalUnlock(self.handle);
        }
    }
}

struct OwnedHGlobal(Option<HGLOBAL>);

impl OwnedHGlobal {
    fn alloc_copy(bytes: &[u8]) -> Option<OwnedHGlobal> {
        // Allocate at least 1 byte so `GlobalLock` succeeds even for zero-byte marker formats.
        let alloc_len = bytes.len().max(1);
        // SAFETY: allocates a moveable Win32 global memory block owned until transferred or dropped.
        let handle = unsafe { GlobalAlloc(GMEM_MOVEABLE, alloc_len) }.ok()?;
        let owned = OwnedHGlobal(Some(handle));
        {
            let locked = LockedHGlobal::lock(handle)?;
            // SAFETY: `locked.ptr` points to `alloc_len >= bytes.len()` writable bytes.
            unsafe {
                if bytes.is_empty() {
                    std::ptr::write_bytes(locked.ptr.cast::<u8>(), 0, 1);
                } else {
                    std::ptr::copy_nonoverlapping(
                        bytes.as_ptr(),
                        locked.ptr.cast::<u8>(),
                        bytes.len(),
                    );
                }
            }
        }
        Some(owned)
    }

    fn handle(&self) -> HGLOBAL {
        self.0.unwrap_or_default()
    }

    fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for OwnedHGlobal {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() {
            // SAFETY: frees an `HGLOBAL` that was not transferred to Windows via `SetClipboardData`.
            unsafe {
                let _ = GlobalFree(Some(handle));
            }
        }
    }
}

struct ScreenDc(HDC);

impl ScreenDc {
    fn acquire() -> Option<ScreenDc> {
        // SAFETY: `GetDC(None)` acquires the screen DC; released by `ReleaseDC` in `Drop`.
        let hdc = unsafe { GetDC(None) };
        if hdc.0.is_null() {
            None
        } else {
            Some(ScreenDc(hdc))
        }
    }
}

impl Drop for ScreenDc {
    fn drop(&mut self) {
        // SAFETY: releases the screen DC acquired by `GetDC(None)`.
        unsafe {
            let _ = ReleaseDC(None, self.0);
        }
    }
}

// ---- Clipboard operations executed on the hidden clipboard thread ----

fn save_clipboard_on_thread(owner: HWND) -> Saved {
    let Ok(_guard) = ClipboardGuard::open(owner) else {
        return Saved::Unsafe;
    };

    let mut formats = Vec::new();
    let mut current = 0u32;
    loop {
        // SAFETY: `SetLastError` and `EnumClipboardFormats` run while the clipboard is open.
        let next = unsafe {
            SetLastError(ERROR_SUCCESS);
            EnumClipboardFormats(current)
        };
        if next == 0 {
            // SAFETY: reads the thread-local error code from the preceding `EnumClipboardFormats`.
            let err = unsafe { GetLastError() };
            if err != ERROR_SUCCESS {
                return Saved::Unsafe;
            }
            break;
        }
        formats.push(next);
        current = next;
    }

    if formats.is_empty() {
        return Saved::Empty;
    }

    let names: Vec<String> = formats.iter().map(|&fmt| format_id_to_name(fmt)).collect();
    if holds_unsavable_files(&names) {
        return Saved::Unsafe;
    }
    let beside_file_list = has_file_list(names.iter().map(String::as_str));
    let has_unicode = formats.contains(&CF_UNICODETEXT);
    let has_dib = formats.contains(&CF_DIB);
    let has_dibv5 = formats.contains(&CF_DIBV5);

    let mut saved_items: Vec<(String, Vec<u8>)> = Vec::new();
    let mut lost_formats: Vec<String> = Vec::new();
    let mut secret = false;
    let mut dib_saved = false;

    for (fmt, name) in formats.into_iter().zip(names) {
        if name.eq_ignore_ascii_case(SECRET_MARK) {
            secret = true;
        }

        // Skip formats Windows synthesizes from another format present on the clipboard.
        if has_unicode && matches!(fmt, CF_TEXT | CF_OEMTEXT) {
            continue;
        }
        if (has_dib || has_dibv5) && matches!(fmt, CF_BITMAP | CF_PALETTE) {
            continue;
        }

        // Convert standalone bitmap handles into a device-independent bitmap (`CF_DIB`).
        if fmt == CF_BITMAP {
            match read_bitmap_as_dib() {
                Some(bytes) => {
                    saved_items.push(("CF_DIB".to_string(), bytes));
                    dib_saved = true;
                }
                None => return Saved::Unsafe,
            }
            continue;
        }

        if is_handle_only_format(fmt) {
            lost_formats.push(name);
            continue;
        }

        match read_hglobal_bytes(fmt) {
            Some(bytes) => {
                if matches!(fmt, CF_DIB | CF_DIBV5) {
                    dib_saved = true;
                }
                saved_items.push((name, bytes));
            }
            None => {
                // If `CF_DIB` failed because it is synthesized from `CF_DIBV5` (or vice versa),
                // and the other DIB format was already saved, do not treat it as a loss.
                if (fmt == CF_DIB && has_dibv5) || (fmt == CF_DIBV5 && has_dib) {
                    continue;
                }
                if is_main_form(&name, beside_file_list) {
                    return Saved::Unsafe;
                }
                lost_formats.push(name);
            }
        }
    }

    // If a DIB format was present but neither `CF_DIB` nor `CF_DIBV5` could be saved, refuse.
    if (has_dib || has_dibv5) && !dib_saved {
        return Saved::Unsafe;
    }

    // Formats were present on the clipboard, yet nothing could be saved to put back.
    if saved_items.is_empty() {
        return Saved::Unsafe;
    }

    Saved::Kept {
        snapshot: Snapshot {
            items: vec![saved_items],
            secret,
        },
        lost_formats,
    }
}

fn read_text_on_thread(owner: HWND) -> Result<Option<String>, Busy> {
    let _guard = ClipboardGuard::open(owner)?;
    // SAFETY: checks format availability while the clipboard is open.
    if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) }.is_err() {
        return Ok(None);
    }
    // SAFETY: reads `CF_UNICODETEXT` handle while the clipboard is open; owned by Windows.
    let Ok(handle) = (unsafe { GetClipboardData(CF_UNICODETEXT) }) else {
        return Ok(None);
    };
    let hglobal = HGLOBAL(handle.0);
    // SAFETY: queries the byte size of the clipboard `HGLOBAL` while the clipboard is open.
    let byte_len = unsafe { GlobalSize(hglobal) };
    if byte_len < 2 {
        return Ok(None);
    }
    let Some(locked) = LockedHGlobal::lock(hglobal) else {
        return Ok(None);
    };
    let unit_count = byte_len / std::mem::size_of::<u16>();
    // SAFETY: `locked.ptr` is valid for `byte_len` bytes while `locked` and `_guard` are alive.
    let raw_bytes = unsafe { std::slice::from_raw_parts(locked.ptr.cast::<u8>(), unit_count * 2) };
    Ok(Some(decode_utf16le_nul(raw_bytes)))
}

fn set_text_on_thread(owner: HWND, text: &str, private: bool) -> Result<(), SetTextError> {
    // Prepare the memory block before touching the clipboard, so an allocation failure leaves it intact.
    let utf16_bytes = encode_utf16le_nul(text);
    let mut text_mem = OwnedHGlobal::alloc_copy(&utf16_bytes).ok_or(SetTextError::Busy)?;

    let before = read_sequence_number();
    let _guard = ClipboardGuard::open_unless_changed(owner, before)?;

    // SAFETY: empties the open clipboard so our hidden window becomes clipboard owner.
    if unsafe { EmptyClipboard() }.is_err() {
        return if read_sequence_number() != before {
            Err(SetTextError::Overtaken)
        } else {
            Err(SetTextError::Busy)
        };
    }

    // SAFETY: `text_mem.handle()` is a moveable `HGLOBAL` allocated for `SetClipboardData`.
    let set_res = unsafe { SetClipboardData(CF_UNICODETEXT, Some(HANDLE(text_mem.handle().0))) };
    if set_res.is_ok() {
        text_mem.disarm();
    } else if !clipboard_belongs_to(owner) {
        return Err(SetTextError::Overtaken);
    } else {
        return Err(SetTextError::Busy);
    }

    for &marker in PRIVACY_MARKS.iter().filter(|_| private) {
        if let Some(fmt) = register_format(marker)
            && set_clipboard_bytes(fmt, MARK_BYTES).is_err()
            && !clipboard_belongs_to(owner)
        {
            return Err(SetTextError::Overtaken);
        }
    }
    Ok(())
}

fn put_back_on_thread(owner: HWND, work: &PutBack) -> Result<(), Busy> {
    let expected = read_sequence_number();
    if work.after_failed_write
        && !may_put_back_after_failed_write(OVERTAKEN.get(), clipboard_belongs_to(owner))
    {
        // The write left nothing of ours there: the clipboard is untouched, or holds newer content.
        return Ok(());
    }
    let mut emptied = false;
    let overtaken = |emptied| {
        let moved = read_sequence_number() != expected;
        someone_else_wrote(emptied, clipboard_belongs_to(owner), moved)
    };
    for attempt in 0..OPEN_RETRIES {
        if attempt > 0 {
            pause_answering_messages(OPEN_RETRY_DELAY);
        }
        if overtaken(emptied) {
            return Ok(());
        }
        // SAFETY: `owner` is our thread's hidden window; matched by `CloseClipboard` in `Drop`.
        if unsafe { OpenClipboard(Some(owner)) }.is_err() {
            continue;
        }
        let _guard = ClipboardGuard;
        if overtaken(emptied) {
            return Ok(());
        }
        // SAFETY: clears the open clipboard before writing the saved formats back.
        if unsafe { EmptyClipboard() }.is_err() {
            continue;
        }
        emptied = true;
        if work.saved.as_ref().is_none_or(write_saved_forms) {
            return Ok(());
        }
    }
    if overtaken(emptied) {
        Ok(())
    } else {
        Err(Busy)
    }
}

/// Into the open, emptied clipboard. False when a main form could not be written; extras may fail.
fn write_saved_forms(saved: &Snapshot) -> bool {
    forms_to_put_back(saved).iter().all(|form| {
        let written = format_name_to_id(form.name)
            .is_some_and(|fmt| set_clipboard_bytes(fmt, form.bytes).is_ok());
        written || !form.main
    })
}

/// Encodes UTF-8 text as NUL-terminated UTF-16LE bytes without altering `\n` or `\r\n`.
fn encode_utf16le_nul(text: &str) -> Vec<u8> {
    let mut utf16_bytes = Vec::with_capacity((text.len() + 1) * 2);
    for unit in text.encode_utf16().chain(std::iter::once(0)) {
        utf16_bytes.extend_from_slice(&unit.to_le_bytes());
    }
    utf16_bytes
}

/// Decodes NUL-terminated UTF-16LE bytes without altering `\n` or `\r\n`.
fn decode_utf16le_nul(raw_bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(raw_bytes.len() / 2);
    for &pair in raw_bytes.as_chunks::<2>().0 {
        let code_unit = u16::from_le_bytes(pair);
        if code_unit == 0 {
            break;
        }
        units.push(code_unit);
    }
    String::from_utf16_lossy(&units)
}

fn set_clipboard_bytes(fmt: u32, bytes: &[u8]) -> Result<(), Busy> {
    let mut mem = OwnedHGlobal::alloc_copy(bytes).ok_or(Busy)?;
    // SAFETY: `mem.handle()` is a moveable `HGLOBAL` allocated for `SetClipboardData`.
    let res = unsafe { SetClipboardData(fmt, Some(HANDLE(mem.handle().0))) };
    if res.is_ok() {
        // Windows now owns the memory block; do not free it on drop.
        mem.disarm();
        Ok(())
    } else {
        Err(Busy)
    }
}

fn read_hglobal_bytes(fmt: u32) -> Option<Vec<u8>> {
    // SAFETY: obtains the clipboard format handle while the clipboard is open.
    let handle = unsafe { GetClipboardData(fmt) }.ok()?;
    let hglobal = HGLOBAL(handle.0);
    // SAFETY: queries the byte size of the `HGLOBAL` handle while the clipboard is open.
    let size = unsafe { GlobalSize(hglobal) };
    if size > MAX_FORMAT_BYTES {
        return None;
    }
    if size == 0 {
        return None;
    }
    let locked = LockedHGlobal::lock(hglobal)?;
    // SAFETY: `locked.ptr` points to `size` readable bytes for the lifetime of `locked`.
    let slice = unsafe { std::slice::from_raw_parts(locked.ptr.cast::<u8>(), size) };
    Some(slice.to_vec())
}

fn read_bitmap_as_dib() -> Option<Vec<u8>> {
    // SAFETY: fetches the `CF_BITMAP` handle while the clipboard is open.
    let handle = unsafe { GetClipboardData(CF_BITMAP) }.ok()?;
    let hbitmap = HBITMAP(handle.0);
    let mut bmp = BITMAP::default();
    let bmp_size = std::mem::size_of::<BITMAP>() as i32;
    // SAFETY: `bmp` is a valid stack `BITMAP` buffer sized by `bmp_size`.
    let got = unsafe {
        GetObjectW(
            HGDIOBJ(hbitmap.0),
            bmp_size,
            Some((&mut bmp as *mut BITMAP).cast()),
        )
    };
    if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
        return None;
    }

    let width = usize::try_from(bmp.bmWidth).ok()?;
    let height = usize::try_from(bmp.bmHeight).ok()?;
    let pixel_bytes = width.checked_mul(height)?.checked_mul(4)?;
    let header_size = std::mem::size_of::<BITMAPINFOHEADER>();
    let total_size = header_size.checked_add(pixel_bytes)?;
    if total_size > MAX_FORMAT_BYTES {
        return None;
    }

    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: header_size as u32,
            biWidth: bmp.bmWidth,
            biHeight: bmp.bmHeight,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: u32::try_from(pixel_bytes).ok()?,
            ..Default::default()
        },
        ..Default::default()
    };

    let dc = ScreenDc::acquire()?;
    let mut out = vec![0u8; total_size];
    // SAFETY: `out[header_size..]` holds `pixel_bytes` writable bytes matching `bi.bmiHeader`.
    let lines = unsafe {
        GetDIBits(
            dc.0,
            hbitmap,
            0,
            height as u32,
            Some(out[header_size..].as_mut_ptr().cast()),
            &mut bi,
            DIB_RGB_COLORS,
        )
    };
    if lines == 0 {
        return None;
    }

    // SAFETY: `bi.bmiHeader` is a POD struct of `header_size` initialized bytes.
    let header_bytes = unsafe {
        std::slice::from_raw_parts(
            (&bi.bmiHeader as *const BITMAPINFOHEADER).cast::<u8>(),
            header_size,
        )
    };
    out[..header_size].copy_from_slice(header_bytes);
    Some(out)
}

fn is_handle_only_format(fmt: u32) -> bool {
    matches!(
        fmt,
        CF_BITMAP
            | CF_METAFILEPICT
            | CF_PALETTE
            | CF_ENHMETAFILE
            | CF_OWNERDISPLAY
            | CF_DSPTEXT
            | CF_DSPBITMAP
            | CF_DSPMETAFILEPICT
            | CF_DSPENHMETAFILE
            | CF_PRIVATEFIRST..=CF_PRIVATELAST
            | CF_GDIOBJFIRST..=CF_GDIOBJLAST
    )
}

fn format_id_to_name(fmt: u32) -> String {
    match fmt {
        CF_TEXT => "CF_TEXT".to_string(),
        CF_BITMAP => "CF_BITMAP".to_string(),
        CF_METAFILEPICT => "CF_METAFILEPICT".to_string(),
        CF_TIFF => "CF_TIFF".to_string(),
        CF_OEMTEXT => "CF_OEMTEXT".to_string(),
        CF_DIB => "CF_DIB".to_string(),
        CF_PALETTE => "CF_PALETTE".to_string(),
        CF_UNICODETEXT => "CF_UNICODETEXT".to_string(),
        CF_ENHMETAFILE => "CF_ENHMETAFILE".to_string(),
        CF_HDROP => "CF_HDROP".to_string(),
        CF_LOCALE => "CF_LOCALE".to_string(),
        CF_DIBV5 => "CF_DIBV5".to_string(),
        other => {
            let mut buf = [0u16; 256];
            // SAFETY: `buf` is a valid writable UTF-16 buffer for `GetClipboardFormatNameW`.
            let len = unsafe { GetClipboardFormatNameW(other, &mut buf) } as usize;
            if len > 0 && len <= buf.len() {
                String::from_utf16_lossy(&buf[..len])
            } else {
                format!("CF_{other}")
            }
        }
    }
}

fn format_name_to_id(name: &str) -> Option<u32> {
    match name {
        "CF_TEXT" => Some(CF_TEXT),
        "CF_BITMAP" => Some(CF_BITMAP),
        "CF_METAFILEPICT" => Some(CF_METAFILEPICT),
        "CF_TIFF" => Some(CF_TIFF),
        "CF_OEMTEXT" => Some(CF_OEMTEXT),
        "CF_DIB" => Some(CF_DIB),
        "CF_PALETTE" => Some(CF_PALETTE),
        "CF_UNICODETEXT" => Some(CF_UNICODETEXT),
        "CF_ENHMETAFILE" => Some(CF_ENHMETAFILE),
        "CF_HDROP" => Some(CF_HDROP),
        "CF_LOCALE" => Some(CF_LOCALE),
        "CF_DIBV5" => Some(CF_DIBV5),
        other => {
            if let Some(num) = other.strip_prefix("CF_")
                && let Ok(id) = num.parse::<u32>()
            {
                return Some(id);
            }
            register_format(other)
        }
    }
}

fn register_format(name: &str) -> Option<u32> {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is NUL-terminated UTF-16 valid for the duration of `RegisterClipboardFormatW`.
    let id = unsafe { RegisterClipboardFormatW(PCWSTR(wide.as_ptr())) };
    (id != 0).then_some(id)
}

// ---- Win+V clipboard history cleanup (best effort) ----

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

/// Best-effort deletion of a copied selection from Windows clipboard history (Win+V).
pub fn forget_copy(text: &str) {
    let _ = remove_from_history(text);
}

fn remove_from_history(text: &str) -> windows::core::Result<()> {
    let deadline = Instant::now() + HISTORY_LIMIT;
    // SAFETY: initializes COM (MTA) on this thread if not yet initialized; balanced by `ComGuard`.
    let init_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _com = ComGuard(init_hr.is_ok());

    if !Clipboard::IsHistoryEnabled()? {
        return Ok(());
    }
    let op = Clipboard::GetHistoryItemsAsync()?;
    // An error ends the wait too; `GetResults` then reports it.
    if !wait_until(deadline, HISTORY_STEP, || {
        op.Status().map_or(true, |status| status.0 != ASYNC_STARTED)
    }) {
        let _ = op.Cancel();
        return Ok(());
    }
    let history = op.GetResults()?;
    if history.Status()? != ClipboardHistoryItemsResultStatus::Success {
        return Ok(());
    }

    let text_format = StandardDataFormats::Text()?;
    let items = history.Items()?;
    let count = items.Size()?;
    for index in 0..count {
        let item = items.GetAt(index)?;
        let content = item.Content()?;
        if !content.Contains(&text_format)? {
            continue;
        }
        let read_op = content.GetTextAsync()?;
        if !wait_until(deadline, HISTORY_STEP, || {
            read_op
                .Status()
                .map_or(true, |status| status.0 != ASYNC_STARTED)
        }) {
            let _ = read_op.Cancel();
            return Ok(());
        }
        let Ok(item_text) = read_op.GetResults() else {
            continue;
        };
        if item_text.to_string_lossy() == text {
            let _ = Clipboard::DeleteItemFromHistory(&item);
            return Ok(());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_endings_round_trip_verbatim() {
        for sample in [
            "",
            "plain",
            "line1\nline2\n",
            "line1\r\nline2\r\n",
            "a\nb\r\nc😀",
        ] {
            let encoded = encode_utf16le_nul(sample);
            assert_eq!(decode_utf16le_nul(&encoded), sample);
        }
    }
}
