//! The tray icon: the frame of the C# app's `.ico` that fits the notification area at the system's scale.

use slint::Image;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};

const ICO: &[u8] = include_bytes!("../../../assets/FixMyWords.ico");

pub fn tray_picture() -> Result<Image, slint::LoadImageError> {
    // SAFETY: reads one system setting; no pointers.
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) };
    let frame = super::super::windows_rules::icon_frame(ICO, size.max(0) as u32);
    Image::load_from_data(frame.unwrap_or_default(), Some("png"))
}

/// Windows needs nothing after the tray is up.
pub fn tray_shown() {}
