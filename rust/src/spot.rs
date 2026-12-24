//! Where the panel is, and whether the person put it there. No window: the app says where it asked the
//! panel to go and where it was seen, and asks where it goes next.

use crate::types::Rect;
use crate::view;

/// All places and sizes are in the units of `Rect`.
#[derive(Default)]
pub struct Spot {
    /// The panel while it is open.
    at: Option<Rect>,
    /// Where the person put the top left corner.
    put: Option<(i32, i32)>,
    /// Forget `put` when the panel closes.
    afresh: bool,
}

impl Spot {
    /// Where the panel is now, wherever the person dragged it. None while it is closed.
    pub fn at(&self) -> Option<Rect> {
        self.at
    }

    /// Whether the person's own place counts: from a drag until the first opening after a press of the
    /// shortcut.
    pub fn by_hand(&self) -> bool {
        self.put.is_some()
    }

    /// Where the panel goes for its new `size`. It changes nothing: `asked` does.
    ///
    /// Not dragged: `view::place`, with `anchor`, `largest`, and `at` as `before`.
    ///
    /// Dragged: the top left corner stays where the person put it, whatever the side of the anchor, and is
    /// moved only as far as the panel needs to be inside its screen. When it shrinks again it goes back to
    /// that corner. A panel larger than the screen keeps its top left corner visible.
    ///
    /// `visible_area` gives the usable part of the screen that holds a rectangle. It is asked about `anchor`
    /// before a drag, and about the panel itself afterwards, which may be on another screen.
    pub fn next(
        &self,
        anchor: Rect,
        size: (i32, i32),
        largest: (i32, i32),
        visible_area: impl Fn(Rect) -> Rect,
    ) -> Rect {
        let Some((x, y)) = self.put else {
            return view::place(anchor, size, largest, visible_area(anchor), self.at);
        };
        view::inside(
            Rect {
                x,
                y,
                width: size.0,
                height: size.1,
            },
            // Where it is now, not where it would grow to: a wide panel must not change screens by growing.
            visible_area(self.at.unwrap_or(Rect {
                x,
                y,
                width: size.0,
                height: size.1,
            })),
        )
    }

    /// The app has put the panel here, and it is open.
    pub fn asked(&mut self, at: Rect) {
        self.at = Some(at);
    }

    /// The top left corner of the panel, read from the window after a report that it moved. True: the person
    /// moved it, and this is its place from now on.
    ///
    /// It is the app's own move if it is within one unit, both ways, of the last place that was asked for or
    /// taken from the person. A slow drag is still seen, because an ignored place does not become the last
    /// one. False while the panel is closed.
    ///
    /// Call it from a later turn of the event loop than the report, with the place of that moment: while
    /// `show_panel` runs, the window is for an instant at a place that nobody asked for.
    pub fn seen(&mut self, corner: (i32, i32)) -> bool {
        let Some(at) = &mut self.at else {
            return false;
        };
        if corner.0.abs_diff(at.x) <= 1 && corner.1.abs_diff(at.y) <= 1 {
            return false;
        }
        (at.x, at.y) = corner;
        self.put = Some(corner);
        true
    }

    /// The panel was hidden. The person's place is kept, because a paste hides the panel, and a refused paste
    /// opens it again.
    pub fn closed(&mut self) {
        self.at = None;
        if std::mem::take(&mut self.afresh) {
            self.put = None;
        }
    }

    /// The shortcut was pressed. The next opening is placed afresh, by the anchor. A panel that is open stays
    /// where it is until it closes: the press may only bring it forward.
    pub fn pressed(&mut self) {
        self.afresh = self.at.is_some();
        if !self.afresh {
            self.put = None;
        }
    }
}
