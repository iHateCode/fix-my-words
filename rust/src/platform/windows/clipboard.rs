//! Dedicated Windows clipboard owner thread, format save/restore, and Win+V history cleanup.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use windows::ApplicationModel::DataTransfer::{
    Clipboard, ClipboardHistoryItemsResultStatus, StandardDataFormats,
};
use windows::Win32::Foundation::{
    ERROR_SUCCESS, GetLastError, GlobalFree, HANDLE, HGLOBAL, HINSTANCE, HWND, LPARAM, LRESULT,
    SetLastError, WPARAM,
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
    PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_APP, WM_CLOSE, WM_DESTROY, WNDCLASSW,
};
use windows::core::{PCWSTR, w};

use crate::types::{Busy, Saved, SetTextError, Snapshot};

const WM_CLIP_REQUEST: u32 = WM_APP + 1;
const REQUEST_TIMEOUT: Duration = Duration::from_millis(500);
const LATE_WRITE_SETTLE_TIMEOUT: Duration = Duration::from_secs(5);
const OPEN_RETRIES: usize = 10;
const OPEN_RETRY_DELAY: Duration = Duration::from_millis(30);
const MAX_FORMAT_BYTES: usize = 50 * 1024 * 1024;
const HISTORY_WAIT_LIMIT: Duration = Duration::from_millis(400);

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

const SECRET_FORMAT: &str = "ExcludeClipboardContentFromMonitorProcessing";
const PRIVACY_MARKERS: &[&str] = &[
    "ExcludeClipboardContentFromMonitorProcessing",
    "CanIncludeInClipboardHistory",
    "CanUploadToCloudClipboard",
];

enum ClipRequest {
    Count(mpsc::SyncSender<u64>),
    Save(mpsc::SyncSender<Saved>),
    ReadText(mpsc::SyncSender<Result<Option<String>, Busy>>),
    SetText(String, mpsc::SyncSender<Result<(), SetTextError>>),
    Restore(Snapshot, mpsc::SyncSender<Result<(), Busy>>),
    Clear(mpsc::SyncSender<Result<(), Busy>>),
}

type RequestQueue = Arc<Mutex<VecDeque<ClipRequest>>>;
type PendingWrite = mpsc::Receiver<Result<(), SetTextError>>;

thread_local! {
    static THREAD_QUEUE: RefCell<Option<RequestQueue>> = const { RefCell::new(None) };
}

pub struct ClipboardClient {
    hwnd: isize,
    queue: RequestQueue,
    pending_write: Mutex<Option<PendingWrite>>,
    /// Sequence number at which a timed-out `set_text` later finished with `Overtaken`.
    overtaken_seq: Mutex<Option<u64>>,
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
            pending_write: Mutex::new(None),
            overtaken_seq: Mutex::new(None),
            thread: Some(thread),
        }
    }

    pub fn count(&self) -> u64 {
        self.settle_pending_write();
        let (tx, rx) = mpsc::sync_channel(1);
        if !self.enqueue(ClipRequest::Count(tx)) {
            return read_sequence_number();
        }
        rx.recv_timeout(REQUEST_TIMEOUT)
            .unwrap_or_else(|_| read_sequence_number())
    }

    pub fn save(&self) -> Saved {
        self.settle_pending_write();
        self.clear_overtaken_seq();
        let (tx, rx) = mpsc::sync_channel(1);
        if !self.enqueue(ClipRequest::Save(tx)) {
            return Saved::Unsafe;
        }
        rx.recv_timeout(REQUEST_TIMEOUT).unwrap_or(Saved::Unsafe)
    }

    pub fn text(&self) -> Result<Option<String>, Busy> {
        self.settle_pending_write();
        let (tx, rx) = mpsc::sync_channel(1);
        if !self.enqueue(ClipRequest::ReadText(tx)) {
            return Err(Busy);
        }
        rx.recv_timeout(REQUEST_TIMEOUT).unwrap_or(Err(Busy))
    }

    pub fn set_text(&self, text: &str) -> Result<(), SetTextError> {
        self.settle_pending_write();
        self.clear_overtaken_seq();
        let (tx, rx) = mpsc::sync_channel(1);
        if !self.enqueue(ClipRequest::SetText(text.to_string(), tx)) {
            return Err(SetTextError::Busy);
        }
        match rx.recv_timeout(REQUEST_TIMEOUT) {
            Ok(result) => result,
            Err(_) => {
                // The write may still complete later on the clipboard thread; wait for its real
                // outcome before reading the count or deciding whether to restore the clipboard.
                let mut slot = self.pending_write.lock().unwrap_or_else(|e| e.into_inner());
                *slot = Some(rx);
                Err(SetTextError::Busy)
            }
        }
    }

    pub fn restore(&self, saved: &Snapshot) -> Result<(), Busy> {
        self.settle_pending_write();
        if self.consume_overtaken_if_current() {
            // A timed-out `set_text` was overtaken by another writer; leave their content alone.
            return Ok(());
        }
        let (tx, rx) = mpsc::sync_channel(1);
        if !self.enqueue(ClipRequest::Restore(saved.clone(), tx)) {
            return Err(Busy);
        }
        rx.recv_timeout(REQUEST_TIMEOUT).unwrap_or(Err(Busy))
    }

    pub fn clear(&self) -> Result<(), Busy> {
        self.settle_pending_write();
        if self.consume_overtaken_if_current() {
            return Ok(());
        }
        let (tx, rx) = mpsc::sync_channel(1);
        if !self.enqueue(ClipRequest::Clear(tx)) {
            return Err(Busy);
        }
        rx.recv_timeout(REQUEST_TIMEOUT).unwrap_or(Err(Busy))
    }

    fn settle_pending_write(&self) {
        let pending = {
            let mut slot = self.pending_write.lock().unwrap_or_else(|e| e.into_inner());
            slot.take()
        };
        if let Some(rx) = pending {
            match rx.recv_timeout(LATE_WRITE_SETTLE_TIMEOUT) {
                Ok(Err(SetTextError::Overtaken)) => {
                    let mut seq = self.overtaken_seq.lock().unwrap_or_else(|e| e.into_inner());
                    *seq = Some(read_sequence_number());
                }
                Ok(_) => {}
                Err(_) => {
                    let mut slot = self.pending_write.lock().unwrap_or_else(|e| e.into_inner());
                    *slot = Some(rx);
                }
            }
        }
    }

    fn clear_overtaken_seq(&self) {
        let mut seq = self.overtaken_seq.lock().unwrap_or_else(|e| e.into_inner());
        *seq = None;
    }

    fn consume_overtaken_if_current(&self) -> bool {
        let mut seq = self.overtaken_seq.lock().unwrap_or_else(|e| e.into_inner());
        let Some(recorded) = seq.take() else {
            return false;
        };
        read_sequence_number() == recorded
    }

    fn enqueue(&self, request: ClipRequest) -> bool {
        if self.hwnd == 0 {
            return false;
        }
        {
            let mut guard = self.queue.lock().unwrap_or_else(|e| e.into_inner());
            guard.push_back(request);
        }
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
    }
}

impl Drop for ClipboardClient {
    fn drop(&mut self) {
        self.settle_pending_write();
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
            ClipRequest::SetText(text, tx) => {
                let _ = tx.send(set_text_on_thread(owner, &text));
            }
            ClipRequest::Restore(snapshot, tx) => {
                let _ = tx.send(restore_on_thread(owner, &snapshot));
            }
            ClipRequest::Clear(tx) => {
                let _ = tx.send(clear_on_thread(owner));
            }
        }
    }
}

fn read_sequence_number() -> u64 {
    // SAFETY: `GetClipboardSequenceNumber` is a read-only Win32 query with no pointer arguments.
    u64::from(unsafe { GetClipboardSequenceNumber() })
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
                std::thread::sleep(OPEN_RETRY_DELAY);
            }
        }
        Err(Busy)
    }

    /// Opens the clipboard, retrying only while the sequence number stays equal to `expected`.
    /// If another program writes while we wait, stops immediately with `SetTextError::Overtaken`.
    fn open_unless_changed(owner: HWND, expected: u64) -> Result<ClipboardGuard, SetTextError> {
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
                std::thread::sleep(OPEN_RETRY_DELAY);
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

    let has_unicode = formats.contains(&CF_UNICODETEXT);
    let has_dib = formats.contains(&CF_DIB);
    let has_dibv5 = formats.contains(&CF_DIBV5);

    let mut saved_items: Vec<(String, Vec<u8>)> = Vec::new();
    let mut lost_formats: Vec<String> = Vec::new();
    let mut secret = false;
    let mut dib_saved = false;

    for &fmt in &formats {
        let name = format_id_to_name(fmt);
        if name.eq_ignore_ascii_case(SECRET_FORMAT) {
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
                if is_main_format(fmt, &name) {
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

fn set_text_on_thread(owner: HWND, text: &str) -> Result<(), SetTextError> {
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

    let zero_dword = [0u8; 4];
    for &marker in PRIVACY_MARKERS {
        if let Some(fmt) = register_format(marker)
            && set_clipboard_bytes(fmt, &zero_dword).is_err()
            && !clipboard_belongs_to(owner)
        {
            return Err(SetTextError::Overtaken);
        }
    }
    Ok(())
}

fn restore_on_thread(owner: HWND, saved: &Snapshot) -> Result<(), Busy> {
    let mut expected = read_sequence_number();
    for attempt in 0..OPEN_RETRIES {
        if attempt > 0 {
            std::thread::sleep(OPEN_RETRY_DELAY);
        }
        if read_sequence_number() != expected {
            // Someone else has written newer content; leave it alone.
            return Ok(());
        }
        // SAFETY: `owner` is our thread's hidden window; matched by `CloseClipboard` in `Drop`.
        if unsafe { OpenClipboard(Some(owner)) }.is_err() {
            if read_sequence_number() != expected {
                return Ok(());
            }
            continue;
        }
        let _guard = ClipboardGuard;
        if read_sequence_number() != expected {
            return Ok(());
        }
        // SAFETY: clears the open clipboard before writing the saved formats back.
        if unsafe { EmptyClipboard() }.is_err() {
            if read_sequence_number() != expected {
                return Ok(());
            }
            continue;
        }

        let mut failed_main = false;
        let mut overtaken = false;
        for (name, bytes) in saved.items.iter().flatten() {
            let Some(fmt) = format_name_to_id(name) else {
                if is_main_format_name(name) {
                    failed_main = true;
                    break;
                }
                continue;
            };
            if set_clipboard_bytes(fmt, bytes).is_err() {
                if !clipboard_belongs_to(owner) {
                    overtaken = true;
                    break;
                }
                if is_main_format(fmt, name) {
                    failed_main = true;
                    break;
                }
            }
        }
        if overtaken || !failed_main {
            return Ok(());
        }
        // Our own write failed after `EmptyClipboard`; retry only while nobody else writes.
        expected = read_sequence_number();
    }
    if read_sequence_number() != expected {
        Ok(())
    } else {
        Err(Busy)
    }
}

fn clear_on_thread(owner: HWND) -> Result<(), Busy> {
    let expected = read_sequence_number();
    for attempt in 0..OPEN_RETRIES {
        if attempt > 0 {
            std::thread::sleep(OPEN_RETRY_DELAY);
        }
        if read_sequence_number() != expected {
            return Ok(());
        }
        // SAFETY: `owner` is our thread's hidden window; matched by `CloseClipboard` in `Drop`.
        if unsafe { OpenClipboard(Some(owner)) }.is_err() {
            if read_sequence_number() != expected {
                return Ok(());
            }
            continue;
        }
        let _guard = ClipboardGuard;
        if read_sequence_number() != expected {
            return Ok(());
        }
        // SAFETY: clears the open clipboard to restore a previously empty clipboard.
        if unsafe { EmptyClipboard() }.is_ok() {
            return Ok(());
        }
        if read_sequence_number() != expected {
            return Ok(());
        }
    }
    if read_sequence_number() != expected {
        Ok(())
    } else {
        Err(Busy)
    }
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

fn is_main_format(fmt: u32, name: &str) -> bool {
    matches!(
        fmt,
        CF_TEXT | CF_OEMTEXT | CF_UNICODETEXT | CF_BITMAP | CF_DIB | CF_DIBV5 | CF_TIFF | CF_HDROP
    ) || is_main_format_name(name)
}

fn is_main_format_name(name: &str) -> bool {
    const MAIN_NAMES: &[&str] = &[
        "CF_TEXT",
        "CF_OEMTEXT",
        "CF_UNICODETEXT",
        "CF_BITMAP",
        "CF_DIB",
        "CF_DIBV5",
        "CF_TIFF",
        "CF_HDROP",
        "HTML Format",
        "Rich Text Format",
        "Rich Text Format Without Objects",
        "PNG",
        "GIF",
        "JFIF",
        "JPEG",
        "image/png",
        "image/jpeg",
        "image/gif",
        "image/webp",
        "image/bmp",
        "image/tiff",
        "image/svg+xml",
        "FileGroupDescriptorW",
        "FileGroupDescriptor",
        "Shell IDList Array",
    ];
    MAIN_NAMES
        .iter()
        .any(|known| known.eq_ignore_ascii_case(name))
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
    // SAFETY: initializes COM (MTA) on this thread if not yet initialized; balanced by `ComGuard`.
    let init_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _com = ComGuard(init_hr.is_ok());

    if !Clipboard::IsHistoryEnabled()? {
        return Ok(());
    }
    let op = Clipboard::GetHistoryItemsAsync()?;
    let deadline = Instant::now() + HISTORY_WAIT_LIMIT;
    while op.Status()?.0 == 0 {
        if Instant::now() >= deadline {
            let _ = op.Cancel();
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(10));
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
        let item_deadline = Instant::now() + HISTORY_WAIT_LIMIT;
        while read_op.Status()?.0 == 0 {
            if Instant::now() >= item_deadline {
                let _ = read_op.Cancel();
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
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
        for sample in ["", "plain", "line1\nline2\n", "line1\r\nline2\r\n", "a\nb\r\nc😀"] {
            let encoded = encode_utf16le_nul(sample);
            assert_eq!(decode_utf16le_nul(&encoded), sample);
        }
    }

    #[test]
    fn main_format_names_include_images_and_files_case_insensitively() {
        for name in [
            "CF_UNICODETEXT",
            "PNG",
            "png",
            "GIF",
            "JFIF",
            "image/webp",
            "FileGroupDescriptorW",
            "Shell IDList Array",
        ] {
            assert!(is_main_format_name(name), "{name}");
        }
        assert!(!is_main_format_name("CustomExtraFormat"));
    }
}
