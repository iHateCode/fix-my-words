//! Where the panel is, and whether the person put it there. No window: the app says where it asked the
//! panel to go and where it was seen, and asks where it goes next.

use crate::types::Rect;

/// All places and sizes are in the units of `Rect`.
#[derive(Default)]
pub struct Spot {
    // The next step fills this in.
    _private: (),
}

impl Spot {
    /// Where the panel is now, wherever the person dragged it. None while it is closed.
    pub fn at(&self) -> Option<Rect> {
        todo!()
    }

    /// Whether the person's own place counts: from a drag until the first opening after a press of the
    /// shortcut.
    pub fn by_hand(&self) -> bool {
        todo!()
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
        _anchor: Rect,
        _size: (i32, i32),
        _largest: (i32, i32),
        _visible_area: impl Fn(Rect) -> Rect,
    ) -> Rect {
        todo!()
    }

    /// The app has put the panel here, and it is open.
    pub fn asked(&mut self, _at: Rect) {
        todo!()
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
    pub fn seen(&mut self, _corner: (i32, i32)) -> bool {
        todo!()
    }

    /// The panel was hidden. The person's place is kept, because a paste hides the panel, and a refused paste
    /// opens it again.
    pub fn closed(&mut self) {
        todo!()
    }

    /// The shortcut was pressed. The next opening is placed afresh, by the anchor. A panel that is open stays
    /// where it is until it closes: the press may only bring it forward.
    pub fn pressed(&mut self) {
        todo!()
    }
}
