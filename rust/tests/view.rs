//! Where the panel goes.

use fix_my_words_poc::types::*;
use fix_my_words_poc::view::place;

// ---- Where the panel goes ----

const SCREEN: Rect = Rect {
    x: 0,
    y: 25,
    width: 1440,
    height: 875,
};
const SIZE: (i32, i32) = (400, 200);
const LARGEST: (i32, i32) = (600, 400);

fn anchor(x: i32, y: i32) -> Rect {
    Rect {
        x,
        y,
        width: 80,
        height: 20,
    }
}

/// Places the panel and checks what always holds: its size is kept and it is inside the screen.
fn placed(anchor: Rect, size: (i32, i32), visible: Rect) -> Rect {
    let at = place(anchor, size, LARGEST, visible, None);
    assert_eq!((at.width, at.height), size);
    assert!(
        at.x >= visible.x && at.x + at.width <= visible.x + visible.width,
        "{at:?}"
    );
    assert!(
        at.y >= visible.y && at.y + at.height <= visible.y + visible.height,
        "{at:?}"
    );
    at
}

/// A small gap is left to the builder.
fn is_below(at: Rect, anchor: Rect) -> bool {
    (0..=16).contains(&(at.y - (anchor.y + anchor.height)))
}

fn is_above(at: Rect, anchor: Rect) -> bool {
    (0..=16).contains(&(anchor.y - (at.y + at.height)))
}

#[test]
fn the_panel_hangs_below_the_anchor() {
    let anchor = anchor(100, 100);
    let at = placed(anchor, SIZE, SCREEN);
    assert!(is_below(at, anchor) && at.x == 100, "{at:?}");
}

#[test]
fn with_no_room_below_it_sits_above() {
    let anchor = anchor(100, 800);
    let at = placed(anchor, SIZE, SCREEN);
    assert!(is_above(at, anchor) && at.x == 100, "{at:?}");
}

/// The small panel would fit below here, but the largest would not, so it starts above and stays.
#[test]
fn the_side_is_chosen_once_for_the_largest_size() {
    let anchor = anchor(100, 600);
    for size in [SIZE, LARGEST] {
        let at = placed(anchor, size, SCREEN);
        assert!(is_above(at, anchor), "{at:?}");
    }
}

#[test]
fn it_is_always_moved_inside_the_screen() {
    for (x, y) in [(1430, 100), (-200, 100), (100, -300), (100, 2000)] {
        placed(anchor(x, y), SIZE, SCREEN);
        placed(anchor(x, y), LARGEST, SCREEN);
    }
    let whole = Rect {
        x: 0,
        y: 25,
        width: 1440,
        height: 875,
    };
    placed(whole, LARGEST, SCREEN);
}

#[test]
fn a_second_screen_left_of_the_main_one_works() {
    let screen = Rect {
        x: -1920,
        y: -200,
        width: 1920,
        height: 1080,
    };
    let anchor = anchor(-1500, 0);
    let at = placed(anchor, SIZE, screen);
    assert!(is_below(at, anchor) && at.x == -1500, "{at:?}");
}

/// A tall selection near the top leaves no room on either side, so the panel is pushed over it. The push
/// must not become the edge that the panel keeps.
#[test]
fn a_panel_with_no_room_on_either_side_keeps_its_top_edge_when_it_shrinks() {
    let tall = Rect {
        x: 100,
        y: 120,
        width: 700,
        height: 600,
    };
    let mut before = None;
    // The list, a search that leaves one row, the search cleared. Then the fix: working, a long text, and
    // a short error.
    for (size, widest) in [
        ((280, 207), 280),
        ((280, 95), 280),
        ((280, 207), 280),
        ((440, 100), 840),
        ((440, 430), 840),
        ((440, 130), 840),
    ] {
        let at = place(tall, size, (widest, 500), SCREEN, before);
        assert_eq!((at.x, at.y), (100, SCREEN.y), "{size:?}");
        before = Some(at);
    }
}
