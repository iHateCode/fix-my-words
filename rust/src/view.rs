//! The parts of the panel that need no screen to test: where it goes, and its line about the shortcut.

use crate::types::*;

/// The space between the selection and the panel.
const GAP: i32 = 8;

/// Below the anchor, else above it, always moved inside the visible area. The side and the left edge are
/// chosen for the largest size the panel reaches, so it does not jump while it grows.
/// `before`: where the open panel is now, which then only grows or shrinks in place. None when it opens.
pub fn place(
    anchor: Rect,
    size: (i32, i32),
    largest: (i32, i32),
    visible: Rect,
    before: Option<Rect>,
) -> Rect {
    let right = visible.x + visible.width;
    let bottom = visible.y + visible.height;
    let under = anchor.y + anchor.height + GAP;
    let y = if under + largest.1 <= bottom {
        under
    } else {
        anchor.y - GAP - size.1
    };
    let x = anchor.x.min(right - largest.0).max(visible.x);
    // An open panel keeps its left edge, and the edge that faces the anchor.
    let (x, y) = match before {
        Some(at) if at.y >= anchor.y + anchor.height => (at.x, at.y),
        // From the anchor, not from where the panel is: the edge of the screen may have pushed it.
        Some(at) => (at.x, anchor.y - GAP - size.1),
        None => (x, y),
    };
    inside(
        Rect {
            x,
            y,
            width: size.0,
            height: size.1,
        },
        visible,
    )
}

/// `rect` moved only as far as it needs to be inside `visible`. One that is larger keeps its top left corner
/// visible.
pub fn inside(rect: Rect, visible: Rect) -> Rect {
    Rect {
        // `max` last, for the larger one.
        x: rect
            .x
            .min(visible.x + visible.width - rect.width)
            .max(visible.x),
        y: rect
            .y
            .min(visible.y + visible.height - rect.height)
            .max(visible.y),
        ..rect
    }
}

/// Which of `screens` holds `rect`: the one with its centre, else the one it overlaps most, else the first.
/// None only when there are no screens. So a panel that was dragged half off a screen still belongs to it.
pub fn screen_of(rect: Rect, screens: &[Rect]) -> Option<usize> {
    let end = |start: i32, length: i32| start.saturating_add(length);
    let centre = (end(rect.x, rect.width / 2), end(rect.y, rect.height / 2));
    let holds = |screen: &Rect| {
        (screen.x..end(screen.x, screen.width)).contains(&centre.0)
            && (screen.y..end(screen.y, screen.height)).contains(&centre.1)
    };
    let overlap = |screen: &Rect| {
        let across = |a: i32, a_length: i32, b: i32, b_length: i32| {
            i64::from(end(a, a_length).min(end(b, b_length))) - i64::from(a.max(b))
        };
        across(rect.x, rect.width, screen.x, screen.width).max(0)
            * across(rect.y, rect.height, screen.y, screen.height).max(0)
    };
    screens.iter().position(holds).or_else(|| {
        // The first of equals.
        (0..screens.len()).min_by_key(|number| std::cmp::Reverse(overlap(&screens[*number])))
    })
}

/// "Press ⌘⇧W to go to this panel.", with the shortcut as `shortcut` writes it. Only for a refused paste
/// (`NotPasted`) in a panel that does not have the keyboard as it is shown, and only if there is a shortcut:
/// None or an empty text gives no line.
pub fn go_to_line(
    state: &PanelState,
    has_keyboard: bool,
    shortcut: Option<&str>,
) -> Option<String> {
    let shortcut = shortcut.filter(|shortcut| !shortcut.is_empty())?;
    (matches!(state, PanelState::NotPasted { .. }) && !has_keyboard)
        .then(|| format!("Press {shortcut} to go to this panel."))
}
