//! Draws the command list into picture files, without a window on the screen: `list_pictures <folder>`.
//! The files are BMP; `sips -s format png` turns them into PNG.

use std::path::Path;
use std::rc::Rc;

use fix_my_words_poc::core::commands::{FixCommand, built_in};
use fix_my_words_poc::list::ListScreen;
use fix_my_words_poc::ui::PanelWindow;
use i_slint_core::items::ColorScheme;
use i_slint_core::window::WindowInner;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Key, Platform, WindowAdapter, WindowEvent};
use slint::{
    ComponentHandle, PhysicalSize, PlatformError, Rgb8Pixel, SharedPixelBuffer, SharedString,
};

const SCALE: f32 = 2.;

struct Memory(Rc<MinimalSoftwareWindow>);
impl Platform for Memory {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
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

fn press(panel: &PanelWindow, text: impl Into<SharedString>) {
    let text = text.into();
    let window = panel.window();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
}

fn main() {
    let folder = std::env::args().nth(1).expect("a folder for the pictures");
    let memory = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Memory(memory.clone()))).expect("the first platform");

    for (scheme, ending) in [(ColorScheme::Light, "light"), (ColorScheme::Dark, "dark")] {
        for name in ["all", "search", "no-match", "chosen", "many"] {
            let panel = PanelWindow::new().unwrap();
            let list = ListScreen::new(&panel, |_| {});
            panel.set_wanted_width(280.);
            let mut commands = built_in();
            if name == "many" {
                let more = (1..=25).map(|number| FixCommand {
                    name: format!("Command {number} with a name that is too long for one row"),
                    ..commands[0].clone()
                });
                commands.extend(more.collect::<Vec<_>>());
            }
            panel.show().unwrap();
            let window = panel.window();
            window.dispatch_event(WindowEvent::ScaleFactorChanged {
                scale_factor: SCALE,
            });
            WindowInner::from_pub(window)
                .context()
                .set_color_scheme(scheme);
            list.open(commands);
            window.dispatch_event(WindowEvent::WindowActiveChanged(true));
            let typed = match name {
                "search" => "re",
                "no-match" => "zzz",
                _ => "",
            };
            for letter in typed.chars() {
                press(&panel, letter);
            }
            let mut size = PhysicalSize::default();
            let mut picture = SharedPixelBuffer::<Rgb8Pixel>::new(0, 0);
            for pass in 0..3 {
                slint::platform::update_timers_and_animations();
                if pass == 1 {
                    let downs = match name {
                        "chosen" => 2,
                        "many" => 20,
                        _ => 0,
                    };
                    for _ in 0..downs {
                        press(&panel, Key::DownArrow);
                    }
                }
                // As the app sizes it.
                let height = panel.get_wanted_height().min(panel.get_largest_height());
                let now = PhysicalSize::new((280. * SCALE) as u32, (height * SCALE) as u32);
                if now != size {
                    size = now;
                    memory.set_size(size);
                    picture = SharedPixelBuffer::new(size.width, size.height);
                }
                memory.request_redraw();
                memory.draw_if_needed(|renderer| {
                    renderer.render(picture.make_mut_slice(), size.width as usize);
                });
            }
            save(
                &picture,
                &Path::new(&folder).join(format!("{name}-{ending}.bmp")),
            );
            panel.hide().unwrap();
        }
    }
}
