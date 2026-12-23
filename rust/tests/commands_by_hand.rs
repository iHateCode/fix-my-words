//! The Commands tab worked with the pointer and the keys, not through its callbacks: what only the real
//! boxes and rows can show.

use std::rc::Rc;
use std::sync::Arc;

use fix_my_words_poc::commands_window::CommandsScreen;
use fix_my_words_poc::core::commands::{CommandList, built_in};
use fix_my_words_poc::store::{Kept, Store};
use fix_my_words_poc::ui::{SettingsTab, SettingsWindow};
use i_slint_backend_testing::{ElementHandle, mock_elapsed_time};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, SharedString};

struct Rig {
    window: SettingsWindow,
    commands: Arc<Kept<CommandList>>,
    _screen: Rc<CommandsScreen>,
}

fn open() -> Rig {
    i_slint_backend_testing::init_no_event_loop();
    let store = Arc::new(Store::open(None).unwrap());
    let memory = Arc::new(Store::open(Some(folder())).unwrap());
    let commands = Arc::new(Kept::<CommandList>::open(memory));
    let window = SettingsWindow::new().unwrap();
    let preferences = Arc::new(Kept::open(store));
    let screen = CommandsScreen::new(&window, commands.clone(), preferences, None, None);
    window.set_tab(SettingsTab::Commands);
    window.show().unwrap();
    window
        .window()
        .set_size(slint::LogicalSize::new(620., 576.));
    window
        .window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    Rig {
        window,
        commands,
        _screen: screen,
    }
}

fn folder() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("fmw-commands-{}", uuid::Uuid::new_v4()))
}

impl Rig {
    /// The middle of the element with this label.
    fn at(&self, label: &str) -> LogicalPosition {
        let element = ElementHandle::find_by_accessible_label(&self.window, label)
            .next()
            .expect(label);
        let (at, size) = (element.absolute_position(), element.size());
        LogicalPosition::new(at.x + size.width / 2., at.y + size.height / 2.)
    }

    fn pointer(&self, event: WindowEvent) {
        self.window.window().dispatch_event(event);
        mock_elapsed_time(std::time::Duration::from_millis(50));
    }

    fn press(&self, position: LogicalPosition) {
        let button = PointerEventButton::Left;
        self.pointer(WindowEvent::PointerMoved { position });
        self.pointer(WindowEvent::PointerPressed { position, button });
    }

    fn release(&self, position: LogicalPosition) {
        let button = PointerEventButton::Left;
        self.pointer(WindowEvent::PointerReleased { position, button });
    }

    fn click(&self, label: &str) {
        let at = self.at(label);
        self.press(at);
        self.release(at);
    }

    fn key(&self, text: impl Into<SharedString>) {
        let text = text.into();
        let window = self.window.window();
        window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        window.dispatch_event(WindowEvent::KeyReleased { text });
    }

    fn undo(&self) {
        let window = self.window.window();
        let text: SharedString = Key::Control.into();
        window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        self.key("z");
        window.dispatch_event(WindowEvent::KeyReleased { text });
    }

    fn names(&self) -> Vec<String> {
        self.commands.get().0.into_iter().map(|c| c.name).collect()
    }
}

#[test]
fn undo_does_not_carry_one_command_into_another() {
    let rig = open();
    rig.click("Proofread");
    rig.click("Instruction");
    rig.key("x");
    let first = rig.commands.get().0[0].instruction.clone();
    assert_eq!(
        first.matches('x').count(),
        1,
        "the typing reached the rules"
    );
    // Undo does work here, so the check below means something.
    rig.undo();
    assert_eq!(
        rig.commands.get().0[0].instruction,
        built_in()[0].instruction
    );
    rig.key("x");
    let first = rig.commands.get().0[0].instruction.clone();

    rig.click("Rewrite");
    rig.click("Instruction");
    rig.undo();
    let list = rig.commands.get().0;
    assert_eq!(list[1].instruction, built_in()[1].instruction);
    assert_eq!(list[0].instruction, first);
}

#[test]
fn a_dragged_row_lands_where_it_is_dropped() {
    let rig = open();
    let from = rig.at("Proofread");
    let to = rig.at("Friendlier");
    rig.press(from);
    for step in 1..=10 {
        // Just below the middle of the third row: the gap after it.
        let y = from.y + (to.y + 4. - from.y) * step as f32 / 10.;
        rig.pointer(WindowEvent::PointerMoved {
            position: LogicalPosition::new(from.x, y),
        });
    }
    rig.release(LogicalPosition::new(from.x, to.y + 4.));
    assert_eq!(rig.names()[..3], ["Rewrite", "Friendlier", "Proofread"]);
}
