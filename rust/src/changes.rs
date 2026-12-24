//! The "Changes" box in words and in places, and what Cmd+C copies. The rules need no window; only
//! `PanelText` touches the panel, and it works on any `PanelWindow`, so a test needs no app and no screen.

use std::ops::Range;
use std::rc::Rc;

use crate::types::{DiffKind, DiffSpan};
use crate::ui::PanelWindow;

/// The changes in words, for a screen reader: `[-removed-]` and `{+added+}`, everything else as it is.
/// The same text as `PreviewView.describe` of the Mac app, line endings included.
pub fn spoken(_spans: &[DiffSpan]) -> String {
    todo!()
}

/// The text with every line ending as `\n`: `\r\n` and a lone `\r` each become one. Nothing else changes,
/// so what is selected and copied has the person's own spaces and tabs. Both text boxes show this.
pub fn even_lines(_text: &str) -> String {
    todo!()
}

/// What the "Changes" box holds.
#[derive(Clone, PartialEq, Eq)]
pub struct Shown {
    /// The text of all the spans in order, removed ones included, as `even_lines` gives it. A `\r\n` that is
    /// split over two spans is still one line ending.
    pub text: String,
    /// The removed and added parts, in order. None is empty, and none overlaps another.
    pub changes: Vec<Change>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Change {
    /// Never `Same`.
    pub kind: DiffKind,
    /// Counts bytes in `Shown::text`, at letter boundaries. It may hold line endings.
    pub bytes: Range<usize>,
}

pub fn shown(_spans: &[DiffSpan]) -> Shown {
    todo!()
}

/// Where one letter is drawn, in logical pixels from the top left corner of the text.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Letter {
    /// `left` is never more than `right`, also in text that runs from right to left.
    pub left: f32,
    pub right: f32,
    /// Of its line.
    pub top: f32,
    pub height: f32,
}

/// One coloured rectangle behind changed words, in the same measure as `Letter`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mark {
    /// `Removed` is red and also struck through. `Added` is green. Never `Same`.
    pub kind: DiffKind,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The rectangles behind the changes, in the order of the changes.
///
/// `letter` is asked for each user-perceived letter of a change, by its bytes in `shown.text`, and never for
/// a line ending. None: it has no place, and is left out.
///
/// Letters of one change on one line that touch, or are less than a pixel apart, share a rectangle. So a
/// change that wraps gives one for each line, and one where writing directions mix may give more. Two changes
/// never share one. Nothing reaches past `width`, where the spaces at the end of a wrapped line hang, and no
/// rectangle is without a width.
pub fn marks(
    _shown: &Shown,
    _width: f32,
    _letter: impl Fn(Range<usize>) -> Option<Letter>,
) -> Vec<Mark> {
    todo!()
}

/// The part of `text` between the two ends of a selection, which may come in either order. None when nothing
/// is selected, or when an end is negative, past the text or inside a character.
pub fn selected(_text: &str, _anchor: i32, _cursor: i32) -> Option<&str> {
    todo!()
}

/// What Cmd+C does in the panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CopyKey<'a> {
    /// Copies this, and the panel stays open.
    Part(&'a str),
    /// Copies the whole result and closes the panel, as the Copy button does.
    Whole,
    /// Not ours: nothing is copied and the panel stays.
    Nothing,
}

/// A selection always wins, also while the panel is working. Without one, the whole result if the panel
/// offers it (`has_result`: a review, or a refused paste), else nothing.
pub fn copy_key(_selected: Option<&str>, _has_result: bool) -> CopyKey<'_> {
    todo!()
}

/// Fills the text boxes of a panel, places the marks and answers Cmd+C.
pub struct PanelText {
    // The next step fills this in.
    _panel: slint::Weak<PanelWindow>,
}

impl PanelText {
    /// Connects `copy-key` and `measure-changes` of the panel. `copy_part` gets the selected text and must
    /// make an ordinary copy of it. The whole result goes through the panel's own `copy` callback instead,
    /// once, and `copy_part` is then not called.
    pub fn new(_panel: &PanelWindow, _copy_part: impl Fn(&str) + 'static) -> Rc<PanelText> {
        todo!()
    }

    /// Sets the text, the spoken label and the marks of "Changes", and `body`: "New version" or the only box.
    /// With no `changes`, or no `body`, that box goes. A box whose text stays the same keeps its selection.
    pub fn show(&self, _changes: Option<&[DiffSpan]>, _body: Option<&str>) {
        todo!()
    }
}
