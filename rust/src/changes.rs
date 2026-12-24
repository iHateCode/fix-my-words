//! The "Changes" box in words and in places, and what Cmd+C copies. The rules need no window; only
//! `PanelText` touches the panel, and it works on any `PanelWindow`, so a test needs no app and no screen.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use i_slint_core::item_tree::ItemRc;
use i_slint_core::items::{TextCursorAffinity, TextInput};
use i_slint_core::window::WindowInner;
use slint::{ComponentHandle, ModelRc, VecModel};
use unicode_segmentation::UnicodeSegmentation;

use crate::types::{DiffKind, DiffSpan};
use crate::ui::{ChangeMark, PanelKind, PanelWindow};

/// The changes in words, for a screen reader: `[-removed-]` and `{+added+}`, everything else as it is.
/// The same text as `PreviewView.describe` of the Mac app, line endings included.
pub fn spoken(spans: &[DiffSpan]) -> String {
    spans
        .iter()
        .map(|span| match span.kind {
            DiffKind::Same => span.text.clone(),
            DiffKind::Removed => format!("[-{}-]", span.text),
            DiffKind::Added => format!("{{+{}+}}", span.text),
        })
        .collect()
}

/// The text with every line ending as `\n`: `\r\n` and a lone `\r` each become one. Nothing else changes,
/// so what is selected and copied has the person's own spaces and tabs. Both text boxes show this.
pub fn even_lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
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

pub fn shown(spans: &[DiffSpan]) -> Shown {
    let mut shown = Shown {
        text: String::new(),
        changes: Vec::new(),
    };
    let mut rest = spans.iter().peekable();
    while let Some(span) = rest.next() {
        let from = shown.text.len();
        // The other half of a line ending that is split over two spans comes with the next one.
        let next = rest.clone().find(|next| !next.text.is_empty());
        let text = match span.text.strip_suffix('\r') {
            Some(text) if next.is_some_and(|next| next.text.starts_with('\n')) => text,
            _ => &span.text,
        };
        shown.text.push_str(&even_lines(text));
        let bytes = from..shown.text.len();
        if span.kind != DiffKind::Same && !bytes.is_empty() {
            shown.changes.push(Change {
                kind: span.kind,
                bytes,
            });
        }
    }
    shown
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
    shown: &Shown,
    width: f32,
    letter: impl Fn(Range<usize>) -> Option<Letter>,
) -> Vec<Mark> {
    let mut marks: Vec<Mark> = Vec::new();
    for change in &shown.changes {
        let first = marks.len();
        for (at, text) in shown.text[change.bytes.clone()].grapheme_indices(true) {
            if text == "\n" {
                continue;
            }
            let from = change.bytes.start + at;
            let Some(place) = letter(from..from + text.len()) else {
                continue;
            };
            let (left, right) = (place.left.max(0.), place.right.min(width));
            if right <= left {
                continue;
            }
            match marks[first..].last_mut() {
                Some(last)
                    if (last.y - place.top).abs() < 0.5
                        && left - (last.x + last.width) < 1.
                        && last.x - right < 1. =>
                {
                    let end = right.max(last.x + last.width);
                    last.x = last.x.min(left);
                    last.width = end - last.x;
                    last.height = last.height.max(place.height);
                }
                _ => marks.push(Mark {
                    kind: change.kind,
                    x: left,
                    y: place.top,
                    width: right - left,
                    height: place.height,
                }),
            }
        }
    }
    marks
}

/// The part of `text` between the two ends of a selection, which may come in either order. None when nothing
/// is selected, or when an end is negative, past the text or inside a character.
pub fn selected(text: &str, anchor: i32, cursor: i32) -> Option<&str> {
    let (anchor, cursor) = (usize::try_from(anchor).ok()?, usize::try_from(cursor).ok()?);
    text.get(anchor.min(cursor)..anchor.max(cursor))
        .filter(|part| !part.is_empty())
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
pub fn copy_key(selected: Option<&str>, has_result: bool) -> CopyKey<'_> {
    match selected {
        Some(part) => CopyKey::Part(part),
        None if has_result => CopyKey::Whole,
        None => CopyKey::Nothing,
    }
}

/// Fills the text boxes of a panel, places the marks and answers Cmd+C.
pub struct PanelText {
    panel: slint::Weak<PanelWindow>,
    copy_part: Box<dyn Fn(&str)>,
    shown: RefCell<Shown>,
    /// The width of the box and the sharpness of the screen that the marks were placed for.
    placed_for: Cell<Option<(f32, f32)>>,
}

impl PanelText {
    /// Connects `copy-key` and `measure-changes` of the panel. `copy_part` gets the selected text and must
    /// make an ordinary copy of it. The whole result goes through the panel's own `copy` callback instead,
    /// once, and `copy_part` is then not called.
    pub fn new(panel: &PanelWindow, copy_part: impl Fn(&str) + 'static) -> Rc<PanelText> {
        let text = Rc::new(PanelText {
            panel: panel.as_weak(),
            copy_part: Box::new(copy_part),
            shown: RefCell::new(shown(&[])),
            placed_for: Cell::new(None),
        });
        // The panel holds these, so they must not hold the text, which knows the panel.
        let weak = Rc::downgrade(&text);
        panel.on_copy_key(move |text, anchor, cursor| {
            weak.upgrade()
                .is_some_and(|this| this.copy(selected(&text, anchor, cursor)))
        });
        let weak = Rc::downgrade(&text);
        panel.on_measure_changes(move || {
            if let Some(this) = weak.upgrade() {
                this.measure();
            }
        });
        text
    }

    /// Sets the text, the spoken label and the marks of "Changes", and `body`: "New version" or the only box.
    /// With no `changes`, or no `body`, that box goes. A box whose text stays the same keeps its selection,
    /// unless a box comes or goes. Set the panel's width first.
    pub fn show(&self, changes: Option<&[DiffSpan]>, body: Option<&str>) {
        let Some(panel) = self.panel.upgrade() else {
            return;
        };
        let (had_changes, had_body) = (panel.get_has_changes(), panel.get_has_body());
        let new = shown(changes.unwrap_or_default());
        panel.set_has_changes(changes.is_some());
        panel.set_has_body(body.is_some());
        panel.set_body(even_lines(body.unwrap_or_default()).into());
        if *self.shown.borrow() != new {
            panel.set_marks(ModelRc::default());
            panel.set_changes_text(new.text.as_str().into());
            panel.set_changes_spoken(spoken(changes.unwrap_or_default()).into());
            self.shown.replace(new);
            self.placed_for.set(None);
        }
        self.measure();
        // A box that has gone must not keep the keys: Return and Esc would reach nobody.
        if (had_changes, had_body) != (changes.is_some(), body.is_some()) {
            panel.invoke_take_keys();
        }
    }

    /// Places the marks, unless they are right already.
    fn measure(&self) {
        let shown = self.shown.borrow();
        let Some(panel) = self.panel.upgrade() else {
            return;
        };
        if shown.changes.is_empty() {
            return;
        }
        let window = WindowInner::from_pub(panel.window());
        let Some(item) = window
            .try_component()
            .and_then(|root| find_box(ItemRc::new_root(root), &shown.text))
        else {
            return;
        };
        let input = item.downcast::<TextInput>().expect("find_box found one");
        let input = input.as_pin_ref();
        let width = input.width().get();
        let placed_for = Some((width, panel.window().scale_factor()));
        if self.placed_for.get() == placed_for {
            return;
        }
        let adapter = window.window_adapter();
        let edge = |at: usize, side: TextCursorAffinity| {
            adapter
                .renderer()
                .text_input_cursor_rect_for_byte_offset(input, &item, at, side)
        };
        let places = places(&shown, |bytes| {
            let from = edge(bytes.start, TextCursorAffinity::NextCharacter);
            let to = edge(bytes.end, TextCursorAffinity::PreviousCharacter);
            (from.origin.y == to.origin.y).then(|| Letter {
                left: from.origin.x.min(to.origin.x),
                right: from.origin.x.max(to.origin.x),
                top: from.origin.y,
                height: from.size.height,
            })
        });
        let marks = marks(&shown, width, |bytes| {
            let at = places.binary_search_by_key(&bytes.start, |(from, _)| *from);
            at.ok().map(|at| places[at].1)
        });
        // With no marks the window was not ready to measure, or there is nothing to see: ask again.
        if !marks.is_empty() {
            self.placed_for.set(placed_for);
        }
        let marks = marks.into_iter().map(|mark| ChangeMark {
            x: mark.x,
            y: mark.y,
            width: mark.width,
            height: mark.height,
            added: mark.kind == DiffKind::Added,
        });
        panel.set_marks(ModelRc::new(VecModel::from_iter(marks)));
    }

    /// Says whether Cmd+C was ours.
    fn copy(&self, selected: Option<&str>) -> bool {
        let Some(panel) = self.panel.upgrade() else {
            return false;
        };
        match copy_key(
            selected,
            panel.get_kind() == PanelKind::Review || panel.get_has_copy(),
        ) {
            CopyKey::Part(part) => (self.copy_part)(part),
            CopyKey::Whole => panel.invoke_copy(),
            CopyKey::Nothing => return false,
        }
        true
    }
}

/// Where each letter of the changes is, by its first byte. `ask` takes a few microseconds, too long for each
/// letter of a long text. So it is asked for whole stretches of plain words, and each letter of a stretch
/// gets the place of the whole: `marks` joins them to the same rectangle.
///
/// Text in other scripts and emoji are asked letter by letter. Filling the panel and placing the marks took
/// under 50 ms for up to 5,000 letters in every script measured (Latin, Arabic, Hebrew, Thai, Hindi, emoji),
/// and up to about 90 ms for 20,000 in some, the longest text that gets marks. That is accepted.
fn places(shown: &Shown, ask: impl Fn(Range<usize>) -> Option<Letter>) -> Vec<(usize, Letter)> {
    let mut places = Vec::new();
    for change in &shown.changes {
        let text = &shown.text[change.bytes.clone()];
        let letters: Vec<Range<usize>> = text
            .grapheme_indices(true)
            .map(|(at, letter)| change.bytes.start + at..change.bytes.start + at + letter.len())
            .collect();
        let letter = |number: usize| &shown.text[letters[number].clone()];
        let mut from = 0;
        while from < letters.len() {
            // Spaces only inside: at the end of a stretch they may stand elsewhere, in text of two directions.
            let mut to = from + 1;
            if is_plain(letter(from)) {
                for next in from + 1..letters.len() {
                    if is_plain(letter(next)) {
                        to = next + 1;
                    } else if letter(next) != " " {
                        break;
                    }
                }
            }
            place_all(&letters[from..to], &ask, &mut places);
            from = to;
        }
    }
    places
}

/// A stretch with its two ends on one line is one place. Any other is halved.
fn place_all(
    letters: &[Range<usize>],
    ask: &impl Fn(Range<usize>) -> Option<Letter>,
    places: &mut Vec<(usize, Letter)>,
) {
    if let Some(place) = ask(letters[0].start..letters[letters.len() - 1].end) {
        places.extend(letters.iter().map(|letter| (letter.start, place)));
    } else if letters.len() > 1 {
        let (first, second) = letters.split_at(letters.len() / 2);
        place_all(first, ask, places);
        place_all(second, ask, places);
    }
}

/// Letters and digits that always run from left to right, so none of them can be drawn out of order.
fn is_plain(letter: &str) -> bool {
    // Every script before Hebrew, and the Chinese, Japanese and Korean ones.
    letter.chars().all(|c| {
        c.is_alphanumeric()
            && matches!(c, '\0'..='\u{58f}' | '\u{3040}'..='\u{9fff}' | '\u{ac00}'..='\u{d7a3}')
    })
}

/// The text box that holds `text`: the first one, and "Changes" comes before "New version".
fn find_box(item: ItemRc, text: &str) -> Option<ItemRc> {
    if item
        .downcast::<TextInput>()
        .is_some_and(|input| input.as_pin_ref().text() == text)
    {
        return Some(item);
    }
    let mut child = item.first_child();
    while let Some(item) = child {
        child = item.next_sibling();
        if let Some(found) = find_box(item, text) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `across` letters on a line, each ten wide, and Hebrew from right to left within its own stretch of a line.
    fn grid(text: &str, across: usize) -> impl Fn(Range<usize>) -> Option<Letter> {
        let mut edges = vec![(0., 0.); text.len() + 1];
        for (number, (at, letter)) in text.grapheme_indices(true).enumerate() {
            let left = (number % across) as f32 * 10.;
            let (a, b) = if letter.starts_with(|c: char| ('\u{590}'..='\u{5ff}').contains(&c)) {
                (left + 10., left)
            } else {
                (left, left + 10.)
            };
            edges[at] = (a, edges[at].1);
            edges[at + letter.len()].1 = b;
        }
        let line: Vec<usize> = (0..=text.len())
            .map(|at| text[..text.floor_char_boundary(at)].graphemes(true).count())
            .collect();
        move |bytes| {
            let (from, to) = (line[bytes.start] / across, (line[bytes.end] - 1) / across);
            let (a, b) = (edges[bytes.start].0, edges[bytes.end].1);
            (from == to).then(|| Letter {
                left: a.min(b),
                right: a.max(b),
                top: from as f32 * 16.,
                height: 16.,
            })
        }
    }

    #[test]
    fn whole_stretches_give_the_same_marks_as_single_letters_with_fewer_questions() {
        let long = "many plain words that wrap over a few lines ".repeat(3);
        for text in [
            long.as_str(),
            "one, two!  three",
            "שלום abc def עולם 12",
            "漢字かな交じり文が続きます",
            "a\nb c\n\nd",
            "👩‍👩‍👧 e\u{301}te",
        ] {
            for kind in [DiffKind::Removed, DiffKind::Added] {
                let shown = shown(&[
                    DiffSpan {
                        kind: DiffKind::Same,
                        text: "same ".into(),
                    },
                    DiffSpan {
                        kind,
                        text: text.into(),
                    },
                ]);
                let across = if text == long { 40 } else { 10 };
                let width = across as f32 * 10. - 5.;
                let letter = grid(&shown.text, across);
                let asked = Cell::new(0);
                let places = places(&shown, |bytes| {
                    asked.set(asked.get() + 1);
                    letter(bytes)
                });
                let quick = marks(&shown, width, |bytes| {
                    let at = places.binary_search_by_key(&bytes.start, |(from, _)| *from);
                    at.ok().map(|at| places[at].1)
                });
                assert!(!quick.is_empty());
                assert_eq!(quick, marks(&shown, width, &letter), "{text:?}");
                if text == long {
                    assert!(asked.get() < long.len() / 3, "{} questions", asked.get());
                }
            }
        }
    }
}
