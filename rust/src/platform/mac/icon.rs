//! The menu bar icon: the Swift app's two pictures, as a template image, so that macOS colours it for a
//! light or a dark menu bar.
//!
//! Slint 1.19.1 cannot mark a tray picture as a template, so the button of its status item is found
//! among this app's own windows and given the picture again. Only public AppKit calls are used. After a
//! Slint update, look at the icon on a dark menu bar, or for `tray.template_failed` in the log.

use std::time::Duration;

use objc2::rc::Retained;
use objc2::{AllocAnyThread, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSBitmapImageRep, NSImage, NSStatusBarButton, NSView};
use objc2_foundation::{NSData, NSSize};
use slint::Image;

use crate::log;

const ONCE: &[u8] = include_bytes!("../../../assets/menubar-icon.png");
const TWICE: &[u8] = include_bytes!("../../../assets/menubar-icon@2x.png");

/// What Slint's tray starts with. `tray_shown` then replaces it.
pub fn tray_picture() -> Result<Image, slint::LoadImageError> {
    Image::load_from_data(TWICE, Some("png"))
}

/// Call on the window thread once the tray has its picture. Slint makes the status item only when the
/// event loop runs, so this waits for it.
pub fn tray_shown() {
    mark_template(50);
}

fn mark_template(tries: u32) {
    slint::Timer::single_shot(Duration::from_millis(100), move || {
        let button = MainThreadMarker::new().and_then(|mtm| {
            let windows = NSApplication::sharedApplication(mtm).windows();
            windows
                .iter()
                .find_map(|window| button_in(window.contentView()?))
        });
        match (button, menu_bar_image()) {
            (Some(button), Some(image)) => {
                button.setImage(Some(&image));
                log::event("tray.template", &[]);
            }
            (None, _) if tries > 1 => mark_template(tries - 1),
            _ => log::event("tray.template_failed", &[]),
        }
    });
}

fn button_in(view: Retained<NSView>) -> Option<Retained<NSStatusBarButton>> {
    match view.downcast::<NSStatusBarButton>() {
        Ok(button) => Some(button),
        Err(view) => view.subviews().iter().find_map(button_in),
    }
}

/// 18 points, with one picture for each screen scale, as the asset catalog of the Swift app gives.
fn menu_bar_image() -> Option<Retained<NSImage>> {
    let size = NSSize::new(18., 18.);
    let image = NSImage::initWithSize(NSImage::alloc(), size);
    for data in [ONCE, TWICE] {
        let picture = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(data))?;
        picture.setSize(size);
        image.addRepresentation(&picture);
    }
    image.setTemplate(true);
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_bar_image_is_a_template_with_both_pictures() {
        let image = menu_bar_image().unwrap();
        assert!(image.isTemplate());
        assert_eq!(image.size(), NSSize::new(18., 18.));
        let mut wide: Vec<_> = image
            .representations()
            .iter()
            .map(|picture| picture.pixelsWide())
            .collect();
        wide.sort();
        assert_eq!(wide, [18, 36]);
    }
}
