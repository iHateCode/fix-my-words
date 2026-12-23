//! Text boxes in other apps, through Accessibility. It follows the current app's `SystemTextAccess.swift`,
//! with a time limit on every message, because a hung app never answers.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ptr::NonNull;
use std::thread::sleep;
use std::time::{Duration, Instant};

use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
use objc2_application_services::{AXError, AXIsProcessTrusted, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{
    CFArray, CFDictionary, CFNumber, CFRange, CFRetained, CFString, CFType, CGRect,
};
use objc2_core_graphics::{
    CGEvent, CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowLayer, kCGWindowNumber,
    kCGWindowOwnerPID,
};

use super::on_window_thread;
use crate::types::*;

const MESSAGE_LIMIT: f32 = 0.25;
const TOTAL_LIMIT: Duration = Duration::from_millis(800);
/// Some apps start answering only after a first question.
const NUDGE: Duration = Duration::from_millis(150);
const ACTIVATE_LIMIT: Duration = Duration::from_secs(1);
/// Older boxes are forgotten, and then every question about them gets the careful answer.
const REMEMBERED: usize = 4;

/// Accessibility is not trusted for the selected text in these, nor in apps that ship these frameworks.
const CHROMIUM_APPS: &[&str] = &[
    "com.google.Chrome",
    "com.microsoft.edgemac",
    "com.microsoft.teams2",
];
const CHROMIUM_FRAMEWORKS: &[&str] = &[
    "Electron Framework.framework",
    "Chromium Embedded Framework.framework",
];

/// Sets the longest wait for one message, for every element this program asks.
pub(super) fn limit_message_time() {
    // SAFETY: plain calls on an element made here. On the system-wide element the limit covers the process.
    unsafe {
        AXUIElement::new_system_wide().set_messaging_timeout(MESSAGE_LIMIT);
    }
}

/// The text boxes the shared code knows by number.
#[derive(Default)]
pub(super) struct Boxes {
    last: Cell<u64>,
    known: RefCell<VecDeque<(Target, TextBox)>>,
    chromium: RefCell<HashMap<String, bool>>,
}

// SAFETY: the elements inside are Core Foundation objects, which any thread may use, and only the one
// thread that owns this value does.
unsafe impl Send for Boxes {}

/// The app did not answer in time. That is not the same as "there is no such thing".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct NoAnswer;

#[derive(Clone)]
struct TextBox {
    pid: i32,
    chromium: bool,
    element: Result<Option<CFRetained<AXUIElement>>, NoAnswer>,
    window: Option<i64>,
    title: Option<String>, // can hold private text: never logged
}

struct FrontApp {
    pid: i32,
    id: Option<String>,
    folder: Option<String>,
}

impl Boxes {
    pub(super) fn front(&self) -> Option<Target> {
        let app = on_window_thread(front_app)??;
        if app.pid == std::process::id() as i32 {
            return None;
        }
        let limit = Limit::start();
        let mut found = focus(&limit, app.pid);
        if !matches!(found.element, Ok(Some(_))) {
            // SAFETY: a plain call on an element made here.
            let element = unsafe { AXUIElement::new_application(app.pid) };
            let _ = limit.attribute(&element, "AXRole");
            sleep(NUDGE);
            found = focus(&limit, app.pid);
        }
        found.chromium = self.is_chromium(&app);

        let target = Target(self.last.get() + 1);
        self.last.set(target.0);
        let mut known = self.known.borrow_mut();
        known.push_back((target, found));
        if known.len() > REMEMBERED {
            known.pop_front();
        }
        Some(target)
    }

    fn get(&self, target: Target) -> Option<TextBox> {
        let known = self.known.borrow();
        let (_, found) = known.iter().find(|(name, _)| *name == target)?;
        Some(found.clone())
    }

    /// The bundle id of the box's app, for the log.
    pub(super) fn app_id(&self, target: Target) -> Option<String> {
        let pid = self.get(target)?.pid;
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?;
        Some(app.bundleIdentifier()?.to_string())
    }

    /// Asked every time, so a permission taken away is noticed.
    pub(super) fn access(&self, target: Target) -> Access {
        // SAFETY: a plain question about this process.
        if !unsafe { AXIsProcessTrusted() } {
            Access::NoPermission
        } else if self.get(target).is_none() {
            Access::Blocked
        } else {
            Access::Allowed
        }
    }

    pub(super) fn read(&self, target: Target) -> DirectRead {
        let Some(TextBox {
            chromium, element, ..
        }) = self.get(target)
        else {
            return DirectRead::Unavailable;
        };
        let element = match element {
            Ok(Some(element)) => element,
            Ok(None) => return DirectRead::Unavailable,
            Err(NoAnswer) => return DirectRead::Password, // it may be one, so it is treated as one
        };
        let limit = Limit::start();
        // Before anything else, so a password box in a Chromium app is not copied either.
        if may_be_password(limit.string(&element, "AXSubrole")) {
            return DirectRead::Password;
        }
        if chromium {
            return DirectRead::Unavailable;
        }
        match selected_text(&limit, &element) {
            Some(text) if !text.is_empty() => DirectRead::Text(text),
            _ => DirectRead::Unavailable,
        }
    }

    pub(super) fn anchor(&self, target: Target) -> Rect {
        self.get(target)
            .filter(|found| !found.chromium)
            .and_then(|found| {
                let element = found.element.ok()??;
                selection_bounds(&Limit::start(), &element)
            })
            .unwrap_or_else(pointer)
    }

    /// Waits up to 1 s for the app to arrive in front.
    pub(super) fn bring_to_front(&self, target: Target) {
        let Some(TextBox { pid, .. }) = self.get(target) else {
            return;
        };
        let in_front = move || front_app().is_some_and(|app| app.pid == pid);
        let arrived = on_window_thread(move || {
            in_front() || {
                if let Some(app) =
                    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
                {
                    app.activateWithOptions(NSApplicationActivationOptions::empty());
                }
                false
            }
        });
        let end = Instant::now() + ACTIVATE_LIMIT;
        let mut arrived = arrived == Some(true);
        while !arrived && Instant::now() < end {
            sleep(Duration::from_millis(20));
            arrived = on_window_thread(in_front) == Some(true);
        }
    }

    pub(super) fn is_focused(&self, target: Target) -> bool {
        let Some(wanted) = self.get(target) else {
            return false;
        };
        let pid = wanted.pid;
        let in_front = || {
            on_window_thread(move || front_app().is_some_and(|app| app.pid == pid)) == Some(true)
        };
        // The app names its own box even when it is no longer in front, and can take its time about it.
        // So which app is in front is asked again, last.
        in_front() && focus(&Limit::start(), pid).is_same(&wanted) && in_front()
    }

    fn is_chromium(&self, app: &FrontApp) -> bool {
        let Some(id) = &app.id else {
            return false;
        };
        if CHROMIUM_APPS.contains(&id.as_str()) {
            return true;
        }
        let mut known = self.chromium.borrow_mut();
        *known.entry(id.clone()).or_insert_with(|| {
            app.folder.as_ref().is_some_and(|folder| {
                CHROMIUM_FRAMEWORKS.iter().any(|framework| {
                    std::path::Path::new(folder)
                        .join("Contents/Frameworks")
                        .join(framework)
                        .exists()
                })
            })
        })
    }
}

impl TextBox {
    /// The same element, or else the same window and title. If neither can be checked, it is not. Window and
    /// title are for apps that have no box to name, not for one that was too slow to name it.
    fn is_same(&self, other: &TextBox) -> bool {
        if self.pid != other.pid {
            return false;
        }
        match (&self.element, &other.element) {
            (Err(NoAnswer), _) | (_, Err(NoAnswer)) => return false,
            (Ok(Some(a)), Ok(Some(b))) => return a == b,
            _ => {}
        }
        self.window.is_some()
            && self.title.is_some()
            && self.window == other.window
            && self.title == other.title
    }
}

/// Window thread: the answer changes only while its loop turns.
fn front_app() -> Option<FrontApp> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    Some(FrontApp {
        pid: app.processIdentifier(),
        id: app.bundleIdentifier().map(|id| id.to_string()),
        folder: app
            .bundleURL()
            .and_then(|url| url.path())
            .map(|path| path.to_string()),
    })
}

/// Where the keys go in this app now. Asked of the app itself, never of the system-wide element.
fn focus(limit: &Limit, pid: i32) -> TextBox {
    // SAFETY: a plain call. An app that has gone gives an element that answers nothing.
    let app = unsafe { AXUIElement::new_application(pid) };
    let window = limit.element(&app, "AXFocusedWindow").ok().flatten();
    TextBox {
        pid,
        chromium: false,
        element: limit.element(&app, "AXFocusedUIElement"),
        window: front_window(pid),
        title: window.and_then(|window| limit.string(&window, "AXTitle").ok()?),
    }
}

/// The number of the app's first ordinary window. The list runs from front to back.
fn front_window(pid: i32) -> Option<i64> {
    let list = CGWindowListCopyWindowInfo(
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements,
        0,
    )?;
    // SAFETY: the function is documented to give an array of dictionaries with string keys.
    let list: &CFArray<CFDictionary<CFString, CFType>> = unsafe { list.cast_unchecked() };
    // SAFETY: constants that Core Graphics sets before any of our code runs.
    let (owner, layer, number) = unsafe { (kCGWindowOwnerPID, kCGWindowLayer, kCGWindowNumber) };
    let value = |window: &CFDictionary<CFString, CFType>, key: &CFString| {
        window.get(key)?.downcast_ref::<CFNumber>()?.as_i64()
    };
    list.iter()
        .find(|window| value(window, owner) == Some(pid.into()) && value(window, layer) == Some(0))
        .and_then(|window| value(&window, number))
}

/// The selected text, or else the whole text cut to the selected range.
fn selected_text(limit: &Limit, element: &AXUIElement) -> Option<String> {
    if let Ok(Some(text)) = limit.string(element, "AXSelectedText")
        && !text.is_empty()
    {
        return Some(text);
    }
    let range = selected_range(limit, element)?;
    cut(&limit.string(element, "AXValue").ok()??, range)
}

fn may_be_password(subrole: Result<Option<String>, NoAnswer>) -> bool {
    match subrole {
        Ok(subrole) => subrole.as_deref() == Some("AXSecureTextField"),
        Err(NoAnswer) => true,
    }
}

/// Accessibility counts in UTF-16 units. None if the range does not fit the text.
fn cut(text: &str, range: CFRange) -> Option<String> {
    let start = usize::try_from(range.location).ok()?;
    let end = start.checked_add(usize::try_from(range.length).ok()?)?;
    let units: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16(units.get(start..end)?).ok()
}

fn selected_range(limit: &Limit, element: &AXUIElement) -> Option<CFRange> {
    let value = limit.attribute(element, "AXSelectedTextRange").ok()??;
    let mut range = CFRange {
        location: 0,
        length: 0,
    };
    let place = NonNull::from(&mut range).cast();
    // SAFETY: `place` points at a CFRange, the type that is asked for; any other type gives false.
    unsafe {
        value
            .downcast_ref::<AXValue>()?
            .value(AXValueType::CFRange, place)
    }
    .then_some(range)
}

/// The selection on the screen, or the caret when nothing is selected.
fn selection_bounds(limit: &Limit, element: &AXUIElement) -> Option<Rect> {
    let mut range = selected_range(limit, element)?;
    // SAFETY: the pointer is to a CFRange, as the type says, and it is copied during the call.
    let range = unsafe { AXValue::new(AXValueType::CFRange, NonNull::from(&mut range).cast()) }?;
    let value = limit
        .ask(|answer| {
            // SAFETY: `answer` is valid for one pointer, and the attribute takes a range.
            unsafe {
                element.copy_parameterized_attribute_value(
                    &CFString::from_static_str("AXBoundsForRange"),
                    &range,
                    answer,
                )
            }
        })
        .ok()??;
    let mut bounds = CGRect::ZERO;
    let place = NonNull::from(&mut bounds).cast();
    // SAFETY: `place` points at a CGRect, the type that is asked for; any other type gives false.
    let found = unsafe {
        value
            .downcast_ref::<AXValue>()?
            .value(AXValueType::CGRect, place)
    };
    if found { on_a_screen(bounds) } else { None }
}

/// None for an empty rectangle, and for one that no screen could hold: some apps give endless ones.
fn on_a_screen(bounds: CGRect) -> Option<Rect> {
    let (x, y) = (bounds.origin.x, bounds.origin.y);
    let (width, height) = (bounds.size.width, bounds.size.height);
    let sensible = [x, y, width, height]
        .iter()
        .all(|number| number.abs() < 100_000.); // false for "not a number" too
    (sensible && width >= 0. && height >= 0. && width + height > 0.).then(|| Rect {
        x: x.round() as i32,
        y: y.round() as i32,
        width: width.round() as i32,
        height: height.round() as i32,
    })
}

fn pointer() -> Rect {
    let at = CGEvent::location(CGEvent::new(None).as_deref());
    Rect {
        x: at.x.round() as i32,
        y: at.y.round() as i32,
        width: 1,
        height: 1,
    }
}

/// 800 ms for one call of `Desktop`, checked before each message.
struct Limit(Instant);

impl Limit {
    fn start() -> Limit {
        Limit(Instant::now() + TOTAL_LIMIT)
    }

    fn ask(
        &self,
        question: impl FnOnce(NonNull<*const CFType>) -> AXError,
    ) -> Result<Option<CFRetained<CFType>>, NoAnswer> {
        if Instant::now() >= self.0 {
            return Err(NoAnswer);
        }
        let mut answer: *const CFType = std::ptr::null();
        match question(NonNull::from(&mut answer)) {
            AXError::Success => {}
            AXError::CannotComplete => return Err(NoAnswer), // also what a time-out gives
            _ => return Ok(None),
        }
        // SAFETY: on success the answer is an object that the caller must release.
        Ok(NonNull::new(answer.cast_mut()).map(|answer| unsafe { CFRetained::from_raw(answer) }))
    }

    fn attribute(
        &self,
        element: &AXUIElement,
        name: &'static str,
    ) -> Result<Option<CFRetained<CFType>>, NoAnswer> {
        // SAFETY: `answer` is valid for one pointer.
        self.ask(|answer| unsafe {
            element.copy_attribute_value(&CFString::from_static_str(name), answer)
        })
    }

    fn string(
        &self,
        element: &AXUIElement,
        name: &'static str,
    ) -> Result<Option<String>, NoAnswer> {
        let value = self.attribute(element, name)?;
        Ok(value.and_then(|value| Some(value.downcast_ref::<CFString>()?.to_string())))
    }

    fn element(
        &self,
        element: &AXUIElement,
        name: &'static str,
    ) -> Result<Option<CFRetained<AXUIElement>>, NoAnswer> {
        let value = self.attribute(element, name)?;
        Ok(value.and_then(|value| value.downcast().ok()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_is_cut_in_utf16_units_or_not_at_all() {
        let part = |location, length| cut("a😀b", CFRange { location, length });
        assert_eq!(part(1, 2).as_deref(), Some("😀"));
        assert_eq!(part(3, 1).as_deref(), Some("b"));
        for (location, length) in [(1, 1), (3, 2), (-1, 1), (0, -1)] {
            assert_eq!(part(location, length), None, "{location} {length}");
        }
    }

    #[test]
    fn a_box_is_the_same_only_when_that_can_be_checked() {
        let make = |pid, element: Option<i32>, window, title: Option<&str>| TextBox {
            pid,
            chromium: false,
            // SAFETY: a plain call. Two elements for one process are equal, without asking it anything.
            element: Ok(element.map(|of| unsafe { AXUIElement::new_application(of) })),
            window,
            title: title.map(String::from),
        };
        let known = make(1, Some(1), Some(5), Some("a"));
        assert!(known.is_same(&make(1, Some(1), None, None)));
        assert!(!known.is_same(&make(1, Some(2), Some(5), Some("a"))));
        assert!(!known.is_same(&make(2, Some(1), Some(5), Some("a"))));
        assert!(known.is_same(&make(1, None, Some(5), Some("a"))));
        assert!(!known.is_same(&make(1, None, Some(6), Some("a"))));
        assert!(!known.is_same(&make(1, None, Some(5), Some("b"))));
        let unknown = make(1, None, None, None);
        assert!(!unknown.is_same(&unknown.clone()));

        // Too slow to name the box, while the window and title match.
        let slow = TextBox {
            element: Err(NoAnswer),
            ..make(1, None, Some(5), Some("a"))
        };
        assert!(!known.is_same(&slow) && !slow.is_same(&known) && !slow.is_same(&slow));
    }

    #[test]
    fn a_question_after_the_limit_or_without_an_answer_is_not_a_no() {
        let limit = Limit::start();
        assert!(limit.ask(|_| AXError::CannotComplete) == Err(NoAnswer));
        assert!(limit.ask(|_| AXError::NoValue) == Ok(None));
        let over = Limit(Instant::now());
        assert!(over.ask(|_| AXError::NoValue) == Err(NoAnswer));
    }

    #[test]
    fn a_box_that_does_not_say_what_it_is_may_be_a_password_box() {
        assert!(may_be_password(Err(NoAnswer)));
        assert!(may_be_password(Ok(Some("AXSecureTextField".into()))));
        assert!(!may_be_password(Ok(None)) && !may_be_password(Ok(Some("AXSearchField".into()))));
    }

    #[test]
    fn a_rectangle_that_no_screen_could_hold_is_refused() {
        let rect = |x, y, width, height| {
            let mut rect = CGRect::ZERO;
            (rect.origin.x, rect.origin.y) = (x, y);
            (rect.size.width, rect.size.height) = (width, height);
            on_a_screen(rect).is_some()
        };
        assert!(rect(-1500., 20., 0., 14.)); // a caret on a screen to the left
        assert!(!rect(1., 1., 0., 0.) && !rect(1., 1., -5., 9.));
        assert!(!rect(f64::INFINITY, 1., 5., 5.) && !rect(1., f64::NAN, 5., 5.));
        assert!(!rect(1., 1., f64::MAX, 5.));
    }
}
