//! Draws the panel into picture files, without a window on the screen: `panel_pictures <folder>`. The files
//! are BMP; `sips -s format png` turns them into PNG. `panel_pictures time` prints how long long texts hold
//! the window up instead; build it with `--release` for that.

use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use fix_my_words_poc::changes::PanelText;
use fix_my_words_poc::core::commands::built_in;
use fix_my_words_poc::core::diff;
use fix_my_words_poc::list::ListScreen;
use fix_my_words_poc::types::*;
use fix_my_words_poc::ui::{PanelKind, PanelWindow};
use fix_my_words_poc::view::go_to_line;
use i_slint_core::items::ColorScheme;
use i_slint_core::window::WindowInner;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{
    ComponentHandle, LogicalPosition, Model, PhysicalSize, PlatformError, Rgb8Pixel,
    SharedPixelBuffer,
};

const SCALE: f32 = 2.;

struct Memory(Rc<MinimalSoftwareWindow>);
impl Platform for Memory {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
    fn duration_since_start(&self) -> Duration {
        thread_local!(static START: Instant = Instant::now());
        START.with(Instant::elapsed)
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

struct Rig {
    memory: Rc<MinimalSoftwareWindow>,
    panel: PanelWindow,
    text: Rc<PanelText>,
    list: Rc<ListScreen>,
}

impl Rig {
    fn new(memory: &Rc<MinimalSoftwareWindow>, scheme: ColorScheme) -> Rig {
        let panel = PanelWindow::new().unwrap();
        let text = PanelText::new(&panel, |_| {});
        let list = ListScreen::new(&panel, |_| {});
        panel.show().unwrap();
        let window = panel.window();
        window.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: SCALE,
        });
        WindowInner::from_pub(window)
            .context()
            .set_color_scheme(scheme);
        window.dispatch_event(WindowEvent::WindowActiveChanged(true));
        panel.set_heading("Proofread".into());
        Rig {
            memory: memory.clone(),
            panel,
            text,
            list,
        }
    }

    fn working(&self, partial: &str) {
        self.panel.set_kind(PanelKind::Working);
        self.panel.set_wanted_width(440.);
        self.text.show(None, Some(partial));
    }

    fn review(&self, old: &str, new: &str) {
        self.panel.set_kind(PanelKind::Review);
        self.panel.set_wanted_width(840.);
        self.text.show(Some(&diff::spans(old, new)), Some(new));
    }

    /// One turn of the event loop, sized as the app sizes the panel, and one drawing.
    fn draw(&self) -> SharedPixelBuffer<Rgb8Pixel> {
        slint::platform::update_timers_and_animations();
        let height = self
            .panel
            .get_wanted_height()
            .min(self.panel.get_largest_height());
        let size = PhysicalSize::new(
            (self.panel.get_wanted_width() * SCALE) as u32,
            (height * SCALE) as u32,
        );
        if self.panel.window().size() != size {
            self.memory.set_size(size);
        }
        let mut picture = SharedPixelBuffer::new(size.width, size.height);
        self.memory.request_redraw();
        self.memory.draw_if_needed(|renderer| {
            renderer.render(picture.make_mut_slice(), size.width as usize);
        });
        picture
    }
}

const OLD: &str = "Hi Sam,\n\nThanks for sending the report yesterday. I has a few questions about the budget section and I definately want to go over them before we send it. Their expecting the final version on friday, so could we meet tomorrow morning?\n\nBest,\nAlex";
const NEW: &str = "Hi Sam,\n\nThanks for sending the report yesterday. I have a few questions about the budget section and I'd really like to go over all of them together, line by line, before we send it. They're expecting the final version on Friday, so could we meet tomorrow morning?\n\nBest,\nAlex";

fn pictures(folder: &Path, memory: &Rc<MinimalSoftwareWindow>) {
    for (scheme, ending) in [(ColorScheme::Light, "light"), (ColorScheme::Dark, "dark")] {
        for name in [
            "working-empty",
            "working",
            "review",
            "tooltip",
            "selection-changes",
            "selection-new-version",
            "arabic-emoji",
            "long",
            "refused",
            "error",
            "list",
        ] {
            let rig = Rig::new(memory, scheme);
            let panel = &rig.panel;
            match name {
                "working-empty" => {
                    panel.set_kind(PanelKind::Working);
                    rig.text.show(None, None);
                }
                "working" => rig.working(&NEW[..120]),
                "review" | "tooltip" | "selection-changes" | "selection-new-version" => rig.review(OLD, NEW),
                "arabic-emoji" => rig.review(
                    "ذهبت الى المدرسه اليوم مع صديقي\nGreat work 👍 teh team 👩‍👩‍👧 rocks 🇮🇪\nTwo  spaces and\ta tab",
                    "ذهبت إلى المدرسة اليوم مع صديقي\nGreat work 🎉 the team 👩‍👩‍👧 rocks 🇮🇪!\nTwo spaces and\ta tab.",
                ),
                "long" => rig.review(&[OLD; 4].join("\n\n"), &[NEW; 4].join("\n\n")),
                "refused" => {
                    panel.set_message("Nothing was pasted, because your text box changed or couldn't be confirmed.".into());
                    panel.set_has_copy(true);
                    let state = PanelState::NotPasted {
                        result: NEW.into(),
                        why: NotPasted::TargetChanged,
                    };
                    let line = go_to_line(&state, false, Some("⌘⇧W"));
                    panel.set_go_to(line.unwrap().into());
                    panel.set_kind(PanelKind::Message);
                    rig.text.show(None, Some(NEW));
                }
                "error" => {
                    panel.set_kind(PanelKind::Message);
                    panel.set_message("OpenRouter says your account is out of credit. Add credit there, and then try again.".into());
                    panel.set_action("Open OpenRouter".into());
                }
                _ => {
                    panel.set_wanted_width(280.);
                    rig.list.open(built_in());
                }
            }
            for _ in 0..3 {
                rig.draw();
            }
            match name {
                "tooltip" => {
                    let position = LogicalPosition::new(818., 22.);
                    let window = panel.window();
                    window.dispatch_event(WindowEvent::PointerMoved { position });
                    rig.draw();
                    std::thread::sleep(Duration::from_millis(1500));
                }
                "selection-changes" => panel.invoke_select_changes(55, 80),
                "selection-new-version" => panel.invoke_select_body(55, 80),
                _ => {}
            }
            rig.draw();
            save(&rig.draw(), &folder.join(format!("{name}-{ending}.bmp")));
            panel.hide().unwrap();
        }
    }
}

/// Every third word is another one, so a third of the words are changes.
fn many_changes(letters: usize) -> (String, String) {
    let words = |other: &str| {
        let mut text = String::new();
        let mut number = 0;
        while text.len() < letters {
            text += [["alpha ", "beta ", other], ["gamma ", "delta ", other]][number / 3 % 2]
                [number % 3];
            number += 1;
        }
        text
    };
    (words("teh "), words("the "))
}

fn times(memory: &Rc<MinimalSoftwareWindow>) {
    // The best of five, after a first one that loads the fonts.
    let report = |what: &str, act: &dyn Fn() -> f64| {
        act();
        let mut runs: Vec<f64> = (0..5).map(|_| act()).collect();
        runs.sort_by(f64::total_cmp);
        println!("{what}: {:.1} ms, worst of five {:.1} ms", runs[0], runs[4]);
    };
    let ms = |start: Instant| start.elapsed().as_secs_f64() * 1000.;
    for letters in [2_000, 20_000] {
        let (old, new) = many_changes(letters);
        report(&format!("{letters}: diff"), &|| {
            let start = Instant::now();
            diff::spans(&old, &new);
            ms(start)
        });
        report(&format!("{letters}: fill and place the marks"), &|| {
            let rig = Rig::new(memory, ColorScheme::Light);
            rig.working("One");
            rig.draw();
            let spans = diff::spans(&old, &new);
            let start = Instant::now();
            rig.panel.set_kind(PanelKind::Review);
            rig.panel.set_wanted_width(840.);
            rig.text.show(Some(&spans), Some(&new));
            ms(start)
        });
        report(&format!("{letters}: first drawing after it"), &|| {
            let rig = Rig::new(memory, ColorScheme::Light);
            rig.working("One");
            rig.draw();
            rig.review(&old, &new);
            let start = Instant::now();
            rig.draw();
            ms(start)
        });
        report(&format!("{letters}: each later drawing"), &|| {
            let rig = Rig::new(memory, ColorScheme::Light);
            rig.review(&old, &new);
            rig.draw();
            let start = Instant::now();
            rig.draw();
            ms(start)
        });
        report(&format!("{letters}: one new piece, set and drawn"), &|| {
            let rig = Rig::new(memory, ColorScheme::Light);
            rig.working(&new);
            rig.draw();
            let start = Instant::now();
            rig.working(&format!("{new} and"));
            rig.draw();
            ms(start)
        });
        report(&format!("{letters}: a drawing while working"), &|| {
            let rig = Rig::new(memory, ColorScheme::Light);
            rig.working(&new);
            rig.draw();
            let start = Instant::now();
            rig.draw();
            ms(start)
        });
        let rig = Rig::new(memory, ColorScheme::Light);
        rig.review(&old, &new);
        println!("{letters}: {} marks", rig.panel.get_marks().row_count());
    }
}

fn main() {
    let what = std::env::args().nth(1).expect("a folder, or `time`");
    let memory = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Memory(memory.clone()))).expect("the first platform");
    if what == "time" {
        times(&memory);
    } else {
        pictures(Path::new(&what), &memory);
    }
}
