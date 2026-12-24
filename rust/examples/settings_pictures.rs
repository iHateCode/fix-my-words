//! Draws the Settings window into picture files, without a window on the screen, a key store or a network:
//! `settings_pictures <folder>`. The files are BMP; `sips -s format png` turns them into PNG.

use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use fix_my_words_poc::core::commands::built_in;
use fix_my_words_poc::core::{catalogue, resources};
use fix_my_words_poc::settings::{Answer, Keep, Settings};
use fix_my_words_poc::settings_window::SettingsScreen;
use fix_my_words_poc::shortcuts::HELP;
use fix_my_words_poc::store::{Kept, Store};
use fix_my_words_poc::types::*;
use fix_my_words_poc::ui::SettingsTab;
use i_slint_core::items::ColorScheme;
use i_slint_core::window::WindowInner;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{
    ComponentHandle, ModelRc, PhysicalSize, PlatformError, Rgb8Pixel, SharedPixelBuffer, VecModel,
};

#[allow(dead_code)]
#[path = "stub_openrouter.rs"]
mod stub;

const WIDTH: u32 = 620;
const HEIGHT: u32 = 576;
const SCALE: u32 = 2;

/// The states of a shortcut box: the shortcut, whether it records, and the sentence under it.
const BOXES: [(&str, &str, bool, &str); 10] = [
    ("empty", "", false, ""),
    ("set", "⇧⌘W", false, ""),
    ("recording", "", true, ""),
    ("recording-set", "⇧⌘W", true, ""),
    (
        "clash-main",
        "",
        false,
        "This shortcut already opens the command list.",
    ),
    (
        "clash-command",
        "⇧⌘W",
        false,
        "This shortcut is already used by “More professional”.",
    ),
    ("modifier", "⇧⌘W", false, "Add ⌘, ⌃ or ⌥ to that key."),
    (
        "reserved",
        "",
        false,
        "Fix My Words needs that shortcut itself.",
    ),
    (
        "taken",
        "⌃⌥⇧⌘F12",
        false,
        "The shortcut is already taken by another program.",
    ),
    ("not-saved", "⇧⌘W", false, "Couldn't save your settings."),
];

struct Memory(Rc<MinimalSoftwareWindow>);
impl Platform for Memory {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

/// A key store that is only a value.
struct OneKey(Result<Option<ApiKey>, KeyStoreError>);
impl KeyStore for OneKey {
    fn read(&self) -> Result<Option<ApiKey>, KeyStoreError> {
        self.0.clone()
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

fn main() {
    let folder = std::env::args().nth(1).expect("a folder for the pictures");
    let memory = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Memory(memory.clone()))).expect("the first platform");

    let key = |text: &str| Ok(ApiKey::new(text));
    let list = || Answer::ModelsLoaded(Ok(catalogue::parse_models(stub::MODELS_JSON).unwrap()));
    let boxes = ["general", "commands"]
        .iter()
        .flat_map(|page| BOXES.map(|state| format!("keys-{page}-{}", state.0)))
        .collect::<Vec<_>>();
    for scheme in [ColorScheme::Light, ColorScheme::Dark] {
        for name in [
            "ai-no-key",
            "ai-saved",
            "ai-error",
            "ai-testing",
            "ai-unreadable",
            "ai-remove",
            "ai-list",
            "ai-focused-button",
            "ai-focused-list",
            "general",
            "general-taken",
        ]
        .into_iter()
        .chain(boxes.iter().map(String::as_str))
        {
            let store = OneKey(match name {
                "ai-no-key" | "general" | "general-taken" => key(""),
                "ai-unreadable" => Err(KeyStoreError::Locked),
                _ => key("sk-or-made-up-1234"),
            });
            let keep = Keep {
                preferences: Arc::new(Kept::open(Arc::new(Store::open(None).unwrap()))),
                models: Arc::new(Mutex::new(resources::models())),
            };
            let screen =
                SettingsScreen::new(Settings::new(store, false, keep), |_| {}, || {}).unwrap();
            screen.open();
            let window = screen.window();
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
            match name {
                "ai-saved" | "ai-remove" | "ai-testing" | "ai-list" | "ai-focused-button"
                | "ai-focused-list" => {
                    window.set_tab(SettingsTab::Ai);
                    screen.answer(list());
                    window.invoke_test_saved();
                    if name != "ai-testing" {
                        screen.answer(Answer::KeyChecked(Ok(())));
                    }
                    window.set_asking(name == "ai-remove");
                }
                "ai-error" => {
                    window.set_tab(SettingsTab::Ai);
                    screen.answer(Answer::ModelsLoaded(Err(AiError::Network)));
                    window.set_typed("sk-or-mistyped".into());
                    window.invoke_key_edited("sk-or-mistyped".into());
                    window.invoke_test_draft();
                    screen.answer(Answer::KeyChecked(Err(AiError::Unauthorized)));
                }
                "general" => window.set_tab(SettingsTab::General),
                "general-taken" => {
                    window.set_tab(SettingsTab::General);
                    let problem = "The shortcut is already taken by another program.";
                    window.set_shortcut_problem(problem.into());
                }
                _ => {}
            }
            if let Some((page, state)) = name
                .strip_prefix("keys-")
                .and_then(|name| name.split_once('-'))
            {
                let (_, shortcut, recording, problem) =
                    BOXES.into_iter().find(|one| one.0 == state).unwrap();
                window.set_shortcut_help(HELP.into());
                if page == "general" {
                    window.set_tab(SettingsTab::General);
                    window.set_shortcut(shortcut.into());
                    window.set_shortcut_recording(recording);
                    window.set_shortcut_problem(problem.into());
                } else {
                    window.set_tab(SettingsTab::Commands);
                    let names = built_in().into_iter().map(|one| one.name.into());
                    window.set_command_names(ModelRc::new(VecModel::from_iter(names)));
                    let first = built_in().remove(0);
                    window.set_command_selected(0);
                    window.set_command_name(first.name.into());
                    window.set_command_count("83 / 4,000".into());
                    window.set_command_instruction(first.instruction.into());
                    window.set_command_built_in(true);
                    window.set_commands_has_files(true);
                    window.set_command_shortcut(shortcut.into());
                    window.set_command_shortcut_recording(recording);
                    window.set_command_shortcut_problem(problem.into());
                }
            }
            let mut picture = SharedPixelBuffer::<Rgb8Pixel>::new(size.width, size.height);
            for pass in 0..2 {
                slint::platform::update_timers_and_animations();
                let tabs = match name {
                    "ai-focused-button" => 3,
                    "ai-focused-list" => 7,
                    _ => 0,
                };
                for _ in 0..if pass == 1 { tabs } else { 0 } {
                    let text: slint::SharedString = slint::platform::Key::Tab.into();
                    let window = window.window();
                    window.dispatch_event(WindowEvent::KeyPressed { text });
                }
                if pass == 1 && name == "ai-list" {
                    // A click on the first Model row opens its list.
                    let position = slint::LogicalPosition::new(560., 383.);
                    let button = slint::platform::PointerEventButton::Left;
                    let window = window.window();
                    window.dispatch_event(WindowEvent::PointerPressed { position, button });
                    window.dispatch_event(WindowEvent::PointerReleased { position, button });
                    slint::platform::update_timers_and_animations();
                }
                memory.request_redraw();
                memory.draw_if_needed(|renderer| {
                    renderer.render(picture.make_mut_slice(), size.width as usize);
                });
            }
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
        }
    }
}
