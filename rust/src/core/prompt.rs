//! Prompt formatting, answer clean-up, edge whitespace handling, and blank detection.

use unicode_segmentation::UnicodeSegmentation;

/// A selection split into leading whitespace, the text to fix, and trailing whitespace.
#[derive(Clone, PartialEq, Eq)]
pub struct Edges {
    pub lead: String,
    pub core: String,
    pub trail: String,
}

const WRAPPERS: &[(&str, &str)] = &[
    ("<text>", "</text>"),
    ("\"", "\""),
    ("\u{201C}", "\u{201D}"),
    ("```", "```"),
];

const WRAPPER_OPENERS: &[&str] = &["<text>", "\"", "\u{201C}", "```"];
const CURLY_QUOTES: &[char] = &['\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}'];

/// Formats the user message sent to OpenRouter.
pub fn user_message(text: &str, instruction: &str) -> String {
    format!("Instruction: {instruction}\n\n<text>\n{text}\n</text>")
}

/// True when there is nothing to fix: empty, or only Unicode whitespace and zero-width spaces.
pub fn is_blank(text: &str) -> bool {
    text.chars().all(|c| c.is_whitespace() || c == '\u{200B}')
}

/// Removes wrappers models add despite instructions. Applied once to the finished answer.
pub fn clean(answer: &str) -> String {
    let mut s = answer.trim().to_string();
    for &(open, close) in WRAPPERS {
        if s.starts_with(open)
            && s.ends_with(close)
            && s.len() > open.len() + close.len()
            && s.graphemes(true).count()
                > open.graphemes(true).count() + close.graphemes(true).count()
        {
            s = s[open.len()..s.len() - close.len()].trim().to_string();
        }
    }
    s
}

/// Separates leading whitespace, core text, and trailing whitespace.
pub fn split_edges(text: &str) -> Edges {
    let start = text
        .char_indices()
        .find(|&(_, c)| !c.is_whitespace())
        .map(|(i, _)| i)
        .unwrap_or(text.len());
    let end = text[start..]
        .char_indices()
        .rev()
        .find(|&(_, c)| !c.is_whitespace())
        .map(|(i, c)| start + i + c.len_utf8())
        .unwrap_or(start);
    Edges {
        lead: text[..start].to_string(),
        core: text[start..end].to_string(),
        trail: text[end..].to_string(),
    }
}

/// Swaps curly quotes for straight ones when the original text contained no curly quotes.
pub fn straighten_quotes(answer: &str, original: &str) -> String {
    if original.contains(CURLY_QUOTES) {
        return answer.to_string();
    }
    answer
        .chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            other => other,
        })
        .collect()
}

/// Cleans the answer unless the original text itself started with a wrapper (then only trims),
/// followed by straightening quotes if the original had no curly quotes.
pub fn clean_if_safe(answer: &str, original_core: &str) -> String {
    let wrapped = WRAPPER_OPENERS
        .iter()
        .any(|opener| original_core.starts_with(opener));
    let cleaned = if wrapped {
        answer.trim().to_string()
    } else {
        clean(answer)
    };
    straighten_quotes(&cleaned, original_core)
}
