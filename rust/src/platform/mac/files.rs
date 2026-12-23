//! The Mac's open and save dialogs. Window thread.

use std::cell::Cell;
use std::path::PathBuf;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{
    NSApplication, NSMenu, NSMenuItem, NSModalResponse, NSModalResponseOK, NSOpenPanel, NSSavePanel,
};
use objc2_foundation::{NSArray, NSString, ns_string};

use crate::commands_tab::FileDialogs;

/// `NSOpenPanel` and `NSSavePanel`, opened without blocking.
pub fn file_dialogs() -> Option<Box<dyn FileDialogs>> {
    Some(Box::new(MacDialogs))
}

struct MacDialogs;

type Then = Box<dyn FnOnce(Option<PathBuf>)>;

impl FileDialogs for MacDialogs {
    fn pick_json_to_open(&self, message: &str, then: Then) {
        let Some(main) = MainThreadMarker::new() else {
            return then(None);
        };
        let panel = NSOpenPanel::openPanel(main);
        panel.setMessage(Some(&NSString::from_str(message)));
        show(main, Retained::into_super(panel), then);
    }

    fn pick_json_to_save(&self, name: &str, then: Then) {
        let Some(main) = MainThreadMarker::new() else {
            return then(None);
        };
        let panel = NSSavePanel::savePanel(main);
        panel.setNameFieldStringValue(&NSString::from_str(name));
        show(main, panel, then);
    }
}

fn show(main: MainThreadMarker, panel: Retained<NSSavePanel>, then: Then) {
    // The replacement, `allowedContentTypes`, needs one more library for the same filter.
    #[allow(deprecated)]
    panel.setAllowedFileTypes(Some(&NSArray::from_slice(&[ns_string!("json")])));
    let app = NSApplication::sharedApplication(main);
    // The Edit menu, only while the dialog is open. To do without it, take out these two lines, the line
    // that puts `before` back, and `edit_menu`.
    let before = app.mainMenu();
    app.setMainMenu(Some(&edit_menu(main)));
    let then = Cell::new(Some(then));
    let answered = panel.clone();
    let block = RcBlock::new(move |response: NSModalResponse| {
        app.setMainMenu(before.as_deref());
        let path = (response == NSModalResponseOK)
            .then(|| answered.URL()?.path())
            .flatten()
            .map(|path| PathBuf::from(path.to_string()));
        if let Some(then) = then.take() {
            then(path);
        }
    });
    panel.beginWithCompletionHandler(&block);
}

/// An Edit menu that nobody sees, because an app without a Dock icon shows no menu bar. AppKit still looks
/// in it for the meaning of Cmd+V in the dialog's name field.
fn edit_menu(main: MainThreadMarker) -> Retained<NSMenu> {
    let edit = NSMenu::new(main);
    for (title, action, key) in [
        (ns_string!("Cut"), sel!(cut:), ns_string!("x")),
        (ns_string!("Copy"), sel!(copy:), ns_string!("c")),
        (ns_string!("Paste"), sel!(paste:), ns_string!("v")),
        (ns_string!("Select All"), sel!(selectAll:), ns_string!("a")),
    ] {
        // SAFETY: these are the standard text actions, which take the sender.
        unsafe { edit.addItemWithTitle_action_keyEquivalent(title, Some(action), key) };
    }
    let item = NSMenuItem::new(main);
    item.setSubmenu(Some(&edit));
    let bar = NSMenu::new(main);
    bar.addItem(&item);
    bar
}
