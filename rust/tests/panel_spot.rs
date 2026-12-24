//! Piece 2, test 11: `Spot`. The person drags the panel, more text arrives, and the shortcut is pressed
//! again. No window: the rig does what the app does with it.

use std::cell::RefCell;

use fix_my_words_poc::spot::Spot;
use fix_my_words_poc::types::Rect;
use fix_my_words_poc::view::place;

const fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

const MAIN: Rect = rect(0, 25, 1440, 875);
/// Left of the main screen and higher.
const LEFT: Rect = rect(-1920, -200, 1920, 1055);
const LARGEST: (i32, i32) = (840, 500);
const SMALL: (i32, i32) = (440, 120);
const BIG: (i32, i32) = (840, 430);
const ANCHOR: Rect = rect(100, 100, 80, 20);
/// Low on the screen, so the panel opens above it.
const LOW: Rect = rect(100, 800, 80, 20);

/// The screen with the centre, else the main one.
fn visible(of: Rect) -> Rect {
    let (x, y) = (of.x + of.width / 2, of.y + of.height / 2);
    let holds = |s: &Rect| x >= s.x && x < s.x + s.width && y >= s.y && y < s.y + s.height;
    [MAIN, LEFT].into_iter().find(holds).unwrap_or(MAIN)
}

fn next(spot: &Spot, anchor: Rect, size: (i32, i32)) -> Rect {
    spot.next(anchor, size, LARGEST, visible)
}

/// The app opens or resizes the panel, and then hears that it moved.
fn put(spot: &mut Spot, anchor: Rect, size: (i32, i32)) -> Rect {
    let at = next(spot, anchor, size);
    spot.asked(at);
    assert!(!spot.seen((at.x, at.y)), "our own move to {at:?}");
    assert_eq!(spot.at(), Some(at));
    at
}

fn corner(at: Rect) -> (i32, i32) {
    (at.x, at.y)
}

/// Open by the anchor, then dragged to `to`.
fn dragged(anchor: Rect, to: (i32, i32)) -> Spot {
    let mut spot = Spot::default();
    put(&mut spot, anchor, SMALL);
    assert!(spot.seen(to), "{to:?}");
    spot
}

#[test]
fn it_starts_closed_and_places_as_before() {
    let mut spot = Spot::default();
    assert_eq!(spot.at(), None);
    assert!(!spot.by_hand());
    assert!(!spot.seen((500, 500)), "a closed panel cannot be moved");
    assert!(!spot.by_hand());
    for anchor in [ANCHOR, LOW, rect(1430, 100, 80, 20), rect(-1000, 0, 80, 20)] {
        let wanted = place(anchor, SMALL, LARGEST, visible(anchor), None);
        assert_eq!(next(&spot, anchor, SMALL), wanted, "{anchor:?}");
    }
    assert_eq!(spot.at(), None, "`next` changes nothing");
    // Open and not dragged: it keeps the side it has.
    for anchor in [ANCHOR, LOW] {
        let mut spot = Spot::default();
        let first = put(&mut spot, anchor, SMALL);
        for size in [BIG, SMALL] {
            let wanted = place(anchor, size, LARGEST, MAIN, spot.at());
            assert_eq!(put(&mut spot, anchor, size), wanted);
        }
        assert_eq!(spot.at(), Some(first));
        assert!(!spot.by_hand());
    }
}

#[test]
fn a_move_of_one_unit_is_ours_and_of_two_is_the_persons() {
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1)] {
        let mut spot = Spot::default();
        let at = put(&mut spot, ANCHOR, SMALL);
        assert!(!spot.seen((at.x + dx, at.y + dy)), "{dx},{dy}");
        assert!(!spot.by_hand());
        assert_eq!(spot.at(), Some(at));
    }
    for (dx, dy) in [(2, 0), (-2, 0), (0, 2), (0, -2), (1, 2), (300, 200)] {
        let mut spot = Spot::default();
        let at = put(&mut spot, ANCHOR, SMALL);
        assert!(spot.seen((at.x + dx, at.y + dy)), "{dx},{dy}");
        assert!(spot.by_hand());
        let moved = rect(at.x + dx, at.y + dy, at.width, at.height);
        assert_eq!(spot.at(), Some(moved), "{dx},{dy}");
    }
}

#[test]
fn a_slow_drag_is_still_seen() {
    let mut spot = Spot::default();
    let at = put(&mut spot, ANCHOR, SMALL);
    assert!(!spot.seen((at.x + 1, at.y)));
    assert!(spot.seen((at.x + 2, at.y)));
    // From the place taken from the person, the same again.
    assert!(!spot.seen((at.x + 3, at.y)));
    assert!(spot.seen((at.x + 4, at.y)));
    assert_eq!(spot.at().map(corner), Some((at.x + 4, at.y)));
}

#[test]
fn a_repeated_report_is_not_a_second_move_and_a_drag_back_is() {
    let mut spot = Spot::default();
    let home = put(&mut spot, ANCHOR, SMALL);
    assert!(spot.seen((600, 400)));
    assert!(!spot.seen((600, 400)));
    assert!(!spot.seen((601, 399)));
    assert!(
        spot.seen(corner(home)),
        "dragged back to where we had put it"
    );
    assert!(spot.by_hand());
    assert_eq!(spot.at(), Some(home));
    assert_eq!(corner(next(&spot, ANCHOR, BIG)), corner(home));
}

#[test]
fn after_a_drag_more_text_does_not_move_it() {
    for anchor in [ANCHOR, LOW] {
        let mut spot = dragged(anchor, (300, 300));
        // Also above the anchor, it grows downwards from the person's corner.
        for size in [BIG, (440, 200), SMALL, BIG] {
            assert_eq!(put(&mut spot, anchor, size), rect(300, 300, size.0, size.1));
        }
        assert!(spot.by_hand());
    }
}

#[test]
fn at_each_edge_it_moves_only_as_far_as_needed_and_goes_back() {
    let right = MAIN.x + MAIN.width;
    let bottom = MAIN.y + MAIN.height;
    for (to, grown) in [
        ((300, bottom - 150), (300, bottom - BIG.1)),
        ((right - 450, 300), (right - BIG.0, 300)),
        ((right - 450, bottom - 150), (right - BIG.0, bottom - BIG.1)),
    ] {
        let mut spot = dragged(ANCHOR, to);
        assert_eq!(corner(put(&mut spot, ANCHOR, BIG)), grown, "{to:?}");
        // Still pushed: the push did not become the person's corner.
        assert_eq!(corner(put(&mut spot, ANCHOR, BIG)), grown, "{to:?}");
        assert_eq!(corner(put(&mut spot, ANCHOR, SMALL)), to, "{to:?}");
        assert!(spot.by_hand());
    }
}

/// Dragged half off a screen: the next size brings it back inside.
#[test]
fn a_panel_dragged_past_an_edge_comes_inside() {
    for (to, inside) in [
        ((1300, 300), (1440 - 440, 300)),
        ((300, 860), (300, 900 - 120)),
        ((300, -10), (300, 25)),
    ] {
        let mut spot = dragged(ANCHOR, to);
        assert_eq!(corner(put(&mut spot, ANCHOR, SMALL)), inside, "{to:?}");
    }
}

#[test]
fn a_panel_larger_than_the_screen_keeps_its_top_left_corner_visible() {
    let spot = dragged(ANCHOR, (300, 300));
    let at = next(&spot, ANCHOR, (2000, 1000));
    assert_eq!(at, rect(MAIN.x, MAIN.y, 2000, 1000));
}

#[test]
fn on_a_second_screen_it_stays_there() {
    // By the anchor before any drag.
    let anchor = rect(-1500, 0, 80, 20);
    let spot = Spot::default();
    assert_eq!(
        next(&spot, anchor, SMALL),
        place(anchor, SMALL, LARGEST, LEFT, None)
    );
    // Dragged there from the main screen: that screen's edges count, not the anchor's.
    let mut spot = dragged(ANCHOR, (-1000, -150));
    assert_eq!(corner(put(&mut spot, ANCHOR, BIG)), (-1000, -150));
    let mut spot = dragged(ANCHOR, (-600, 700));
    assert_eq!(corner(put(&mut spot, ANCHOR, BIG)), (-BIG.0, 855 - BIG.1));
    assert_eq!(corner(put(&mut spot, ANCHOR, SMALL)), (-600, 700));
}

#[test]
fn the_screen_is_asked_about_the_anchor_before_a_drag_and_the_panel_after() {
    let asked = RefCell::new(Vec::new());
    let note = |of| {
        asked.borrow_mut().push(of);
        visible(of)
    };
    Spot::default().next(ANCHOR, SMALL, LARGEST, note);
    assert!(!asked.borrow().is_empty());
    assert!(asked.borrow().iter().all(|of| *of == ANCHOR), "{asked:?}");
    asked.borrow_mut().clear();
    dragged(ANCHOR, (-1000, 0)).next(ANCHOR, SMALL, LARGEST, note);
    assert!(!asked.borrow().is_empty());
    assert!(
        asked.borrow().iter().all(|of| corner(*of) == (-1000, 0)),
        "{asked:?}"
    );
}

/// A paste hides the panel; a refused one opens it again.
#[test]
fn a_panel_that_opens_again_without_a_press_is_where_the_person_left_it() {
    let mut spot = dragged(ANCHOR, (600, 400));
    put(&mut spot, ANCHOR, BIG);
    spot.closed();
    assert_eq!(spot.at(), None);
    assert!(spot.by_hand());
    assert!(!spot.seen((0, 100)), "a hidden window is not dragged");
    assert_eq!(put(&mut spot, ANCHOR, SMALL), rect(600, 400, 440, 120));
}

#[test]
fn a_new_press_places_it_afresh() {
    let mut spot = dragged(ANCHOR, (600, 400));
    spot.closed();
    spot.pressed();
    let fresh = place(LOW, SMALL, LARGEST, MAIN, None);
    assert_eq!(put(&mut spot, LOW, SMALL), fresh);
    assert!(!spot.by_hand());
    // And it stays afresh: the old corner does not come back.
    spot.closed();
    assert_eq!(
        put(&mut spot, ANCHOR, SMALL),
        place(ANCHOR, SMALL, LARGEST, MAIN, None)
    );
}

#[test]
fn a_press_while_the_panel_is_open_leaves_it_until_it_closes() {
    let mut spot = dragged(ANCHOR, (600, 400));
    spot.pressed();
    assert_eq!(spot.at(), Some(rect(600, 400, 440, 120)));
    assert_eq!(put(&mut spot, LOW, BIG), rect(600, 400, BIG.0, BIG.1));
    assert!(spot.by_hand());
    spot.closed();
    let fresh = place(LOW, SMALL, LARGEST, MAIN, None);
    assert_eq!(put(&mut spot, LOW, SMALL), fresh);
    assert!(!spot.by_hand());
}
