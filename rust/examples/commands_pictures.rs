//! Draws the Commands tab into picture files, without a window on the screen or a file dialog:
//! `commands_pictures <folder>`. The files are BMP; `sips -s format png` turns them into PNG.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use fix_my_words_poc::commands_tab::FileDialogs;
use fix_my_words_poc::commands_window::CommandsScreen;
use fix_my_words_poc::core::commands::CommandList;
use fix_my_words_poc::core::resources;
use fix_my_words_poc::settings::{Keep, Settings};
use fix_my_words_poc::settings_window::SettingsScreen;
use fix_my_words_poc::store::{Kept, Store};
use fix_my_words_poc::types::*;
use fix_my_words_poc::ui::SettingsTab;
use i_slint_core::items::ColorScheme;
use i_slint_core::window::WindowInner;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, PhysicalSize, PlatformError, Rgb8Pixel, SharedPixelBuffer};

const WIDTH: u32 = 620;
const HEIGHT: u32 = 576;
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

/// Dialogs that never answer.
struct NoDialogs;
impl FileDialogs for NoDialogs {
    fn pick_json_to_open(&self, _: &str, _: Box<dyn FnOnce(Option<PathBuf>)>) {}
    fn pick_json_to_save(&self, _: &str, _: Box<dyn FnOnce(Option<PathBuf>)>) {}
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

fn main() {
    let folder = std::env::args().nth(1).expect("a folder for the pictures");
    let memory = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Memory(memory.clone()))).expect("the first platform");

    for scheme in [ColorScheme::Light, ColorScheme::Dark] {
        for name in [
            "built-in",
            "own",
            "nothing",
            "import",
            "stopped",
            "scrolled",
            "reset-all",
            "alert",
        ] {
            // No folder: saving has stopped. Else a new, empty one.
            let data = (name != "stopped").then(|| {
                std::env::temp_dir().join(format!("fmw-pictures-{}", uuid::Uuid::new_v4()))
            });
            let store = Arc::new(Store::open(data.clone()).unwrap());
            let commands = Arc::new(Kept::<CommandList>::open(store.clone()));
            let preferences = Arc::new(Kept::open(store));
            let keep = Keep {
                preferences: preferences.clone(),
                models: Arc::new(Mutex::new(resources::models())),
            };
            let settings =
                SettingsScreen::new(Settings::new(NoKey, false, keep), |_| {}, || {}).unwrap();
            let window = settings.window();
            let screen = CommandsScreen::new(
                window,
                commands,
                preferences,
                data,
                Some(Box::new(NoDialogs)),
            );
            window.show().unwrap();
            let size = PhysicalSize::new(WIDTH * SCALE, HEIGHT * SCALE);
            let scale_factor = SCALE as f32;
            window
                .window()
                .dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor });
            memory.set_size(size);
            window
                .window()
                .dispatch_event(WindowEvent::WindowActiveChanged(true));
            WindowInner::from_pub(window.window())
                .context()
                .set_color_scheme(scheme);
            window.set_tab(SettingsTab::Commands);
            let mut picture = SharedPixelBuffer::<Rgb8Pixel>::new(size.width, size.height);
            let mut draw = || {
                slint::platform::update_timers_and_animations();
                memory.request_redraw();
                memory.draw_if_needed(|renderer| {
                    renderer.render(picture.make_mut_slice(), size.width as usize);
                });
            };
            draw();
            match name {
                "built-in" | "stopped" => window.invoke_command_picked(0),
                "own" => {
                    window.invoke_command_add();
                    window.invoke_command_name_edited("To British English".into());
                    window.invoke_command_instruction_edited(
                        "Rewrite in British English. Keep the meaning, the tone and the line breaks."
                            .into(),
                    );
                    window.invoke_command_instantly_toggled(true);
                }
                "import" => window.invoke_commands_import(),
                "reset-all" => window.invoke_commands_reset_all(),
                "scrolled" => {
                    for number in 6..=30 {
                        window.invoke_command_add();
                        window.invoke_command_name_edited(format!("Command {number}").into());
                        draw();
                    }
                }
                "alert" => {
                    window.set_commands_alert(
                        "This isn't a Fix My Words commands file, so nothing was imported.".into(),
                    );
                }
                _ => {}
            }
            draw();
            draw();
            let scheme = if scheme == ColorScheme::Dark {
                "dark"
            } else {
                "light"
            };
            save(
                &picture,
                &Path::new(&folder).join(format!("{name}-{scheme}.bmp")),
            );
            window.hide().unwrap();
            drop(screen);
        }
    }
}
