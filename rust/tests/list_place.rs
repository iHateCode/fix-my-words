//! Part 1C, test 32: where the panel goes when it is already open. It keeps its left edge and its side,
//! and moves only as far as it must to stay on the screen.

use fix_my_words_poc::types::Rect;
use fix_my_words_poc::view::place;

const LARGEST: (i32, i32) = (840, 500);
/// A second screen, left of and above the main one.
const SCREENS: [Rect; 2] = [rect(0, 0, 1440, 900), rect(-1920, -200, 1920, 1080)];

const fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// An anchor at this place on a screen.
fn anchor(screen: Rect, x: i32, y: i32) -> Rect {
    rect(screen.x + x, screen.y + y, 80, 20)
}

fn open(screen: Rect, anchor: Rect, size: (i32, i32)) -> Rect {
    place(anchor, size, LARGEST, screen, None)
}

fn again(screen: Rect, anchor: Rect, size: (i32, i32), before: Rect) -> Rect {
    place(anchor, size, LARGEST, screen, Some(before))
}

#[test]
fn a_panel_that_opens_is_placed_as_before() {
    let screen = SCREENS[0];
    // Below the anchor, 8 under it.
    assert_eq!(
        open(screen, anchor(screen, 100, 100), (440, 160)),
        rect(100, 128, 440, 160)
    );
    // No room below for the largest size: above.
    assert_eq!(
        open(screen, anchor(screen, 100, 700), (440, 160)),
        rect(100, 532, 440, 160)
    );
    // The left edge leaves room for the largest width.
    assert_eq!(
        open(screen, anchor(screen, 1200, 100), (440, 160)),
        rect(600, 128, 440, 160)
    );
}

#[test]
fn below_the_anchor_the_top_and_left_edges_stay() {
    for screen in SCREENS {
        let at = anchor(screen, 100, 100);
        // Not where a fresh panel would go: it stays where it is.
        let before = rect(screen.x + 300, screen.y + 128, 280, 200);
        for (width, height) in [(440, 160), (840, 500), (280, 90)] {
            assert_eq!(
                again(screen, at, (width, height), before),
                rect(before.x, before.y, width, height)
            );
        }
    }
}

#[test]
fn above_the_anchor_the_bottom_and_left_edges_stay() {
    for screen in SCREENS {
        let at = anchor(screen, 100, 700);
        let before = rect(screen.x + 300, screen.y + 492, 280, 200);
        let bottom = before.y + before.height;
        for (width, height) in [(440, 160), (840, 400), (280, 90)] {
            assert_eq!(
                again(screen, at, (width, height), before),
                rect(before.x, bottom - height, width, height)
            );
        }
    }
}

/// The side is kept even where a panel opening now would take the other one.
#[test]
fn the_side_does_not_change_when_the_panel_grows() {
    let screen = SCREENS[0];
    let at = anchor(screen, 100, 500);
    // Opened small above the anchor, though there is room below for this size.
    let above = rect(100, 292, 280, 200);
    assert_eq!(
        again(screen, at, (280, 100), above),
        rect(100, 392, 280, 100)
    );
    // Below the anchor, growing past the bottom: it moves up only as far as needed.
    let below = rect(100, 528, 280, 200);
    assert_eq!(
        again(screen, at, (440, 450), below),
        rect(100, 450, 440, 450)
    );
}

#[test]
fn it_moves_only_as_far_as_needed_at_each_edge() {
    for screen in SCREENS {
        let right = screen.x + screen.width;
        let bottom = screen.y + screen.height;
        let at = anchor(screen, 100, 100);
        // Right.
        let before = rect(right - 300, screen.y + 128, 280, 200);
        assert_eq!(
            again(screen, at, (840, 200), before),
            rect(right - 840, before.y, 840, 200)
        );
        // Bottom.
        let before = rect(screen.x + 100, screen.y + 128, 280, 200);
        let tall = screen.height - 100;
        assert_eq!(
            again(screen, at, (280, tall), before),
            rect(before.x, bottom - tall, 280, tall)
        );
        // Top, above the anchor.
        let low = anchor(screen, 100, 300);
        let before = rect(screen.x + 100, screen.y + 92, 280, 200);
        assert_eq!(
            again(screen, low, (280, 400), before),
            rect(before.x, screen.y, 280, 400)
        );
        // Left.
        let before = rect(screen.x - 50, screen.y + 128, 280, 200);
        assert_eq!(
            again(screen, at, (280, 200), before),
            rect(screen.x, before.y, 280, 200)
        );
    }
}
