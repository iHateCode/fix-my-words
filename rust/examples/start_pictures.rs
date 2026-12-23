//! Draws the permission window, the General tab and About into picture files, without a window on the
//! screen, a key store or the system's own calls: `start_pictures <folder>`. The files are BMP; `sips -s
//! format png` turns them into PNG.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use fix_my_words_poc::core::resources;
use fix_my_words_poc::settings::{Keep, Settings};
use fix_my_words_poc::settings_window::SettingsScreen;
use fix_my_words_poc::start::{LoginItem, System};
use fix_my_words_poc::start_window::SupportScreen;
use fix_my_words_poc::store::{Kept, Store};
use fix_my_words_poc::types::*;
use fix_my_words_poc::ui::{AboutWindow, PermissionWindow, SettingsTab, Support};
use i_slint_core::items::ColorScheme;
use i_slint_core::window::WindowInner;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, PhysicalSize, PlatformError, Rgb8Pixel, SharedPixelBuffer};

const SCALE: u32 = 2;

/// Each component gets a new window.
struct Memory(Rc<Cell<Option<Rc<MinimalSoftwareWindow>>>>);
impl Platform for Memory {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        self.0.set(Some(window.clone()));
        Ok(window)
    }
}

struct NoKey;
impl KeyStore for NoKey {
    fn read(&self) -> Result<Option<ApiKey>, KeyStoreError> {
        Ok(ApiKey::new("sk-or-made-up-1234"))
    }
    fn save(&self, _: &ApiKey) -> Result<(), KeyStoreError> {
        Ok(())
    }
    fn remove(&self) -> Result<(), KeyStoreError> {
        Ok(())
    }
}

/// A system that is only a value.
struct Made {
    item: Cell<LoginItem>,
    fails: bool,
}
impl System for Made {
    fn may_read_other_apps(&self) -> bool {
        false
    }
    fn ask_for_permission(&self) {}
    fn open_permission_page(&self) {}
    fn login_item(&self) -> LoginItem {
        self.item.get()
    }
    fn set_login_item(&self, _: bool) -> Result<(), String> {
        if self.fails {
            Err("Operation not permitted".into())
        } else {
            Ok(())
        }
    }
    fn os_version(&self) -> String {
        "made up".into()
    }
    fn can_share_diagnostics(&self) -> bool {
        true
    }
    fn copy_text(&self, _: &str) -> bool {
        true
    }
    fn open_folder(&self, _: &Path) -> bool {
        true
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

fn draw(
    window: &slint::Window,
    memory: &MinimalSoftwareWindow,
    (width, height): (u32, u32),
    scheme: ColorScheme,
    path: &Path,
) {
    let size = PhysicalSize::new(width * SCALE, height * SCALE);
    let scale_factor = SCALE as f32;
    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor });
    memory.set_size(size);
    window.dispatch_event(WindowEvent::WindowActiveChanged(true));
    WindowInner::from_pub(window)
        .context()
        .set_color_scheme(scheme);
    let mut picture = SharedPixelBuffer::<Rgb8Pixel>::new(size.width, size.height);
    for _ in 0..2 {
        slint::platform::update_timers_and_animations();
        memory.request_redraw();
        memory.draw_if_needed(|renderer| {
            renderer.render(picture.make_mut_slice(), size.width as usize);
        });
    }
    save(&picture, path);
}

fn main() {
    let folder = PathBuf::from(std::env::args().nth(1).expect("a folder for the pictures"));
    let made = Rc::new(Cell::new(None));
    slint::platform::set_platform(Box::new(Memory(made.clone()))).expect("the first platform");
    let memory = || made.take().expect("a window was just made");

    for (scheme, ending) in [(ColorScheme::Light, "light"), (ColorScheme::Dark, "dark")] {
        let path = |name: &str| folder.join(format!("{name}-{ending}.bmp"));

        let permission = PermissionWindow::new().unwrap();
        let surface = memory();
        permission.show().unwrap();
        let window = permission.window();
        draw(window, &surface, (440, 220), scheme, &path("permission"));

        let about = AboutWindow::new().unwrap();
        let surface = memory();
        about.set_version(env!("CARGO_PKG_VERSION").into());
        about.show().unwrap();
        draw(about.window(), &surface, (340, 300), scheme, &path("about"));

        for (name, item, fails) in [
            ("general-off", LoginItem::Off, false),
            ("general-on", LoginItem::On, false),
            ("general-approval", LoginItem::NeedsApproval, false),
            ("general-error", LoginItem::Off, true),
            ("general-no-login", LoginItem::NotAvailable, false),
            ("general-copied", LoginItem::Off, false),
            ("general-all", LoginItem::NeedsApproval, false),
            ("commands-picking", LoginItem::Off, false),
        ] {
            let keep = Keep {
                preferences: Arc::new(Kept::open(Arc::new(Store::open(None).unwrap()))),
                models: Arc::new(Mutex::new(resources::models())),
            };
            let screen =
                SettingsScreen::new(Settings::new(NoKey, false, keep), |_| {}, || {}).unwrap();
            let surface = memory();
            screen.open();
            let settings = screen.window();
            let system = Rc::new(Made {
                item: Cell::new(item),
                fails,
            });
            let _support = SupportScreen::new(
                settings,
                system,
                Some(PathBuf::from("/made-up")),
                Arc::new(AtomicBool::new(false)),
                String::new,
            );
            settings.set_tab(SettingsTab::General);
            settings.set_history_shown(true);
            settings.set_history_on(true);
            if fails {
                settings.global::<Support>().invoke_login_toggled(true);
            }
            if name == "general-copied" {
                settings.global::<Support>().invoke_copy_diagnostics();
            }
            if name == "commands-picking" {
                settings.set_tab(SettingsTab::Commands);
                settings.set_commands_has_files(true);
                settings.set_commands_picking(true);
            }
            settings.show().unwrap();
            // The window as it opens scrolls; `general-all` is tall enough to show the whole tab.
            let height = if name == "general-all" { 720 } else { 576 };
            draw(
                settings.window(),
                &surface,
                (620, height),
                scheme,
                &path(name),
            );
            settings.hide().unwrap();
        }
    }
}
