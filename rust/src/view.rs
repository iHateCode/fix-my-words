//! The two parts of the screens that need no screen to test: where the panel goes, and how the changes
//! are turned into styled text.

use slint::StyledText;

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
    Rect {
        // `max` last: a panel larger than the screen keeps its top left corner visible.
        x: x.min(right - size.0).max(visible.x),
        y: y.min(bottom - size.1).max(visible.y),
        width: size.0,
        height: size.1,
    }
}

/// Which of `screens` holds `rect`: the one with its centre, else the one it overlaps most, else the first.
/// None only when there are no screens. So a panel that was dragged half off a screen still belongs to it.
pub fn screen_of(_rect: Rect, _screens: &[Rect]) -> Option<usize> {
    todo!()
}

/// "Press ⌘⇧W to go to this panel.", with the shortcut as `shortcut` writes it. Only for a refused paste
/// (`NotPasted`) in a panel that does not have the keyboard as it is shown, and only if there is a shortcut:
/// None or an empty text gives no line.
pub fn go_to_line(
    _state: &PanelState,
    _has_keyboard: bool,
    _shortcut: Option<&str>,
) -> Option<String> {
    todo!()
}

/// Removed words in red and struck through, added words in green. The user's text is escaped, so none of
/// it can act as markup. Only the picture changes: the pasted text never passes through here.
pub fn markup(spans: &[DiffSpan]) -> StyledText {
    StyledText::from_markdown(&to_markdown(spans)).unwrap_or_else(|_| {
        let plain: String = spans
            .iter()
            .filter(|span| span.kind != DiffKind::Removed)
            .map(|span| span.text.as_str())
            .collect();
        StyledText::from_plain_text(&plain)
    })
}

fn to_markdown(spans: &[DiffSpan]) -> String {
    // Line endings are evened out first: a span can end between a `\r` and its `\n`.
    let mut chars = spans
        .iter()
        .flat_map(|span| span.text.chars().map(|c| (span.kind, c)))
        .peekable();
    let mut lines: Vec<Vec<(DiffKind, char)>> = vec![vec![]];
    while let Some((kind, c)) = chars.next() {
        match c {
            '\r' if chars.peek().is_some_and(|(_, next)| *next == '\n') => {}
            '\r' | '\n' => lines.push(vec![]),
            // Slint's own placeholder, which it reports as an error.
            '\u{e541}' => lines.last_mut().unwrap().push((kind, '\u{fffd}')),
            _ => lines.last_mut().unwrap().push((kind, c)),
        }
    }
    if lines.len() == 1 && lines[0].is_empty() {
        return String::new();
    }
    let lines: Vec<String> = lines.into_iter().map(line_to_markdown).collect();
    lines.join("\n")
}

fn line_to_markdown(mut line: Vec<(DiffKind, char)>) -> String {
    if line.is_empty() {
        return "\u{a0}".to_string();
    }
    // Markdown drops spaces at the edges of a line and reads tabs as code.
    let blank = |c: char| c.is_ascii_whitespace() || c == '\u{b}';
    let lead = line.iter().take_while(|(_, c)| blank(*c)).count();
    let trail = line.iter().rev().take_while(|(_, c)| blank(*c)).count();
    let length = line.len();
    for (index, (_, c)) in line.iter_mut().enumerate() {
        if *c == '\t' || index < lead || index >= length - trail {
            *c = '\u{a0}';
        }
    }

    let mut out = String::new();
    for run in line.chunk_by(|a, b| a.0 == b.0) {
        let text: String = run.iter().map(|(_, c)| *c).collect();
        let (open, close) = match run[0].0 {
            DiffKind::Same => ("", ""),
            // The tags around `~~` also make Markdown accept the marks next to any character.
            DiffKind::Removed => ("<font color=\"#d13438\">~~", "~~</font>"),
            DiffKind::Added => ("<font color=\"#2e8b57\">", "</font>"),
        };
        // Spaces at the edge of a piece stay outside the marks, or Markdown ignores the marks.
        let core = text.trim();
        if core.is_empty() || open.is_empty() {
            escape(&mut out, &text);
            continue;
        }
        let start = text.len() - text.trim_start().len();
        escape(&mut out, &text[..start]);
        out.push_str(open);
        escape(&mut out, core);
        out.push_str(close);
        escape(&mut out, &text[start + core.len()..]);
    }
    out
}

fn escape(out: &mut String, text: &str) {
    for c in text.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
}
