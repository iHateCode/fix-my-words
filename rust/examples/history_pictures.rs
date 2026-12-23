//! Draws the History window and the history part of Settings into picture files, without a window on the
//! screen, a key store or a network: `history_pictures <folder>`. The fixes are made up and go into new
//! folders under the temporary one. The files are BMP; `sips -s format png` turns them into PNG.

use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use fix_my_words_poc::controller::Keeper;
use fix_my_words_poc::core::resources;
use fix_my_words_poc::history::{History, HistorySwitch};
use fix_my_words_poc::history_window::{HistoryScreen, SwitchScreen};
use fix_my_words_poc::settings::{Keep, Settings};
use fix_my_words_poc::settings_window::SettingsScreen;
use fix_my_words_poc::store::{Kept, Store};
use fix_my_words_poc::types::*;
use fix_my_words_poc::ui::{HistoryWindow, SettingsTab};
use i_slint_core::items::ColorScheme;
use i_slint_core::window::WindowInner;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{
    ComponentHandle, LogicalPosition, PhysicalSize, PlatformError, Rgb8Pixel, SharedPixelBuffer,
};

const SCALE: u32 = 2;

struct Memory(Rc<MinimalSoftwareWindow>);
impl Platform for Memory {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

struct NoKey;
impl KeyStore for NoKey {
    fn read(&self) -> Result<Option<ApiKey>, KeyStoreError> {
        Ok(None)
    }
    fn save(&self, _: &ApiKey) -> Result<(), KeyStoreError> {
        Ok(())
    }
    fn remove(&self) -> Result<(), KeyStoreError> {
        Ok(())
    }
}

fn save(picture: &SharedPixelBuffer<Rgb8Pixel>, path: &Path) {
    let (width, height) = (picture.width(), picture.height());
    let row = (width * 3).next_multiple_of(4);
    let mut file = b"BM".to_vec();
    for number in [54 + row * height, 0, 54, 40, width, height, 24 << 16 | 1, 0] {
        file.extend(number.to_le_bytes());
    }
    file.extend([0; 20]);
    for line in picture.as_slice().chunks(width as usize).rev() {
        let start = file.len();
        file.extend(line.iter().flat_map(|pixel| [pixel.b, pixel.g, pixel.r]));
        file.resize(start + row as usize, 0);
    }
    std::fs::write(path, file).expect("the picture is written");
}

/// A history in a new folder, with these fixes, the last one newest.
fn history(name: &str, fixes: &[(&str, &str, &str)]) -> (Arc<History>, Arc<Kept<Preferences>>) {
    let folder = std::env::temp_dir().join(format!("fmw-pictures-{}-{name}", std::process::id()));
    let store = Arc::new(Store::open(Some(folder)).unwrap());
    let preferences = Arc::new(Kept::open(store.clone()));
    let history = Arc::new(History::open(store, preferences.clone()));
    for (command, original, result) in fixes {
        history.add(command, original, result);
    }
    (history, preferences)
}

use fix_my_words_poc::core::preferences::Preferences;

fn draw(
    memory: &Rc<MinimalSoftwareWindow>,
    window: &slint::Window,
    (width, height): (u32, u32),
    scheme: ColorScheme,
    scroll: f32,
    path: &Path,
) {
    window.show().unwrap();
    let size = PhysicalSize::new(width * SCALE, height * SCALE);
    let scale_factor = SCALE as f32;
    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor });
    memory.set_size(size);
    window.dispatch_event(WindowEvent::WindowActiveChanged(true));
    WindowInner::from_pub(window)
        .context()
        .set_color_scheme(scheme);
    let mut picture = SharedPixelBuffer::<Rgb8Pixel>::new(size.width, size.height);
    for pass in 0..3 {
        slint::platform::update_timers_and_animations();
        if pass == 1 && scroll != 0. {
            window.dispatch_event(WindowEvent::PointerScrolled {
                position: LogicalPosition::new(260., 250.),
                delta_x: 0.,
                delta_y: -scroll,
            });
        }
        memory.request_redraw();
        memory.draw_if_needed(|renderer| {
            renderer.render(picture.make_mut_slice(), size.width as usize);
        });
    }
    save(&picture, path);
    window.hide().unwrap();
}

fn main() {
    let folder = std::env::args().nth(1).expect("a folder for the pictures");
    let memory = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Memory(memory.clone()))).expect("the first platform");

    let few = [
        (
            "Shorter",
            "I am writing to you in order to let you know that the meeting has been moved.",
            "The meeting has been moved.",
        ),
        (
            "Friendlier",
            "Send me the file.",
            "Could you send me the file, please? **Not bold** <b>nor this</b>",
        ),
        (
            "Proofread",
            "teh cat sat on teh mat.\n\nIt were happy.\nA third line.\nA fourth line.\nA fifth line.",
            "The cat sat on the mat.\n\nIt was happy.\nA third line.\nA fourth line.\nA fifth line.",
        ),
    ];
    let long =
        "This made-up sentence is long enough to fill several lines of the window. ".repeat(12);
    let many: Vec<(&str, &str, &str)> = vec![("Proofread", &long, &long); 200];

    for scheme in [ColorScheme::Light, ColorScheme::Dark] {
        let shade = if scheme == ColorScheme::Dark {
            "dark"
        } else {
            "light"
        };
        let file = |name: &str| Path::new(&folder).join(format!("{name}-{shade}.bmp"));
        for (name, fixes, search, scroll) in [
            ("history", &few[..], "", 0.),
            ("history-search", &few[..], "cat", 0.),
            ("history-no-match", &few[..], "zebra", 0.),
            ("history-empty", &[][..], "", 0.),
            ("history-long", &many[..], "", 4000.),
        ] {
            let (history, _) = history(&format!("{name}-{shade}"), fixes);
            let window = HistoryWindow::new().unwrap();
            let _screen = HistoryScreen::new(&window, history, |_| {});
            window.set_search(search.into());
            window.invoke_search_edited(search.into());
            window.invoke_take_keys();
            draw(
                &memory,
                window.window(),
                (520, 380),
                scheme,
                scroll,
                &file(name),
            );
        }
        for name in [
            "general-history",
            "general-clear",
            "general-delete",
            "general-not-deleted",
        ] {
            let (history, preferences) = history(&format!("{name}-{shade}"), &few);
            let keep = Keep {
                preferences: preferences.clone(),
                models: Arc::new(Mutex::new(resources::models())),
            };
            let screen =
                SettingsScreen::new(Settings::new(NoKey, false, keep), |_| {}, || {}).unwrap();
            let window = screen.window();
            let _switch = SwitchScreen::new(window, HistorySwitch::new(history, preferences));
            window.set_shortcut("⇧⌘W".into());
            window.set_tab(SettingsTab::General);
            match name {
                "general-clear" => window.invoke_history_clear(),
                "general-delete" => window.invoke_history_toggled(false),
                "general-not-deleted" => {
                    window.set_history_alert(fix_my_words_poc::history::NOT_DELETED.into())
                }
                _ => {}
            }
            draw(
                &memory,
                window.window(),
                (620, 576),
                scheme,
                0.,
                &file(name),
            );
        }
    }
}
