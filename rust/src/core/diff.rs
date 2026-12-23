//! Word-by-word diff using Myers' shortest edit script over word and whitespace tokens.

use unicode_segmentation::UnicodeSegmentation;

use crate::types::{DiffKind, DiffSpan};

/// Selections longer than this (in user-perceived characters) skip highlighting.
pub const MAX_HIGHLIGHT_LENGTH: usize = 20_000;

/// Edit distance above which the differing middle is shown as one removed span and one added span.
const MAX_EDITS: usize = 2_000;

/// Counts user-perceived characters (Unicode extended grapheme clusters).
pub fn character_count(text: &str) -> usize {
    text.graphemes(true).count()
}

/// Splits text into alternating runs of whitespace and non-whitespace tokens.
pub fn tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut iter = text.char_indices();
    let Some((mut start, first)) = iter.next() else {
        return out;
    };
    let mut in_ws = first.is_whitespace();
    for (idx, ch) in iter {
        let ws = ch.is_whitespace();
        if ws != in_ws {
            out.push(&text[start..idx]);
            start = idx;
            in_ws = ws;
        }
    }
    out.push(&text[start..]);
    out
}

/// Computes merged word-by-word diff spans from `old` to `new`, with removals before additions.
pub fn spans(old: &str, new: &str) -> Vec<DiffSpan> {
    let a = tokens(old);
    let b = tokens(new);

    let mut pre = 0;
    while pre < a.len() && pre < b.len() && a[pre] == b[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < a.len() - pre
        && suf < b.len() - pre
        && a[a.len() - 1 - suf] == b[b.len() - 1 - suf]
    {
        suf += 1;
    }

    let mut raw = Vec::new();
    for &tok in &a[..pre] {
        raw.push(DiffSpan {
            kind: DiffKind::Same,
            text: tok.to_string(),
        });
    }

    let mid_a = &a[pre..a.len() - suf];
    let mid_b = &b[pre..b.len() - suf];
    diff_middle(mid_a, mid_b, &mut raw);

    for &tok in &a[a.len() - suf..] {
        raw.push(DiffSpan {
            kind: DiffKind::Same,
            text: tok.to_string(),
        });
    }

    merge(raw)
}

fn diff_middle(a: &[&str], b: &[&str], out: &mut Vec<DiffSpan>) {
    if a.is_empty() && b.is_empty() {
        return;
    }
    let Some((removed, added)) = myers(a, b) else {
        for &tok in a {
            out.push(DiffSpan {
                kind: DiffKind::Removed,
                text: tok.to_string(),
            });
        }
        for &tok in b {
            out.push(DiffSpan {
                kind: DiffKind::Added,
                text: tok.to_string(),
            });
        }
        return;
    };

    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && removed[i] {
            out.push(DiffSpan {
                kind: DiffKind::Removed,
                text: a[i].to_string(),
            });
            i += 1;
        } else if j < b.len() && added[j] {
            out.push(DiffSpan {
                kind: DiffKind::Added,
                text: b[j].to_string(),
            });
            j += 1;
        } else {
            out.push(DiffSpan {
                kind: DiffKind::Same,
                text: b[j].to_string(),
            });
            i += 1;
            j += 1;
        }
    }
}

fn myers(a: &[&str], b: &[&str]) -> Option<(Vec<bool>, Vec<bool>)> {
    let n = a.len() as isize;
    let m = b.len() as isize;
    let max = (a.len() + b.len()).min(MAX_EDITS) as isize;
    let offset = max + 1;
    let mut v = vec![0isize; (2 * max + 3) as usize];
    let mut trace = Vec::with_capacity((max + 1) as usize);

    for d in 0..=max {
        trace.push(v.clone());
        let mut k = -d;
        while k <= d {
            let mut x = if k == -d
                || (k != d && v[(offset + k - 1) as usize] < v[(offset + k + 1) as usize])
            {
                v[(offset + k + 1) as usize]
            } else {
                v[(offset + k - 1) as usize] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[(offset + k) as usize] = x;
            if x >= n && y >= m {
                return Some(backtrack(&trace, n, m, d, offset));
            }
            k += 2;
        }
    }
    None
}

fn backtrack(
    trace: &[Vec<isize>],
    n: isize,
    m: isize,
    d: isize,
    offset: isize,
) -> (Vec<bool>, Vec<bool>) {
    let mut removed = vec![false; n as usize];
    let mut added = vec![false; m as usize];
    let (mut x, mut y) = (n, m);

    for step in (1..=d).rev() {
        let v = &trace[step as usize];
        let k = x - y;
        let prev_k = if k == -step
            || (k != step && v[(offset + k - 1) as usize] < v[(offset + k + 1) as usize])
        {
            k + 1
        } else {
            k - 1
        };
        let prev_x = v[(offset + prev_k) as usize];
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            x -= 1;
            y -= 1;
        }
        if x == prev_x {
            added[prev_y as usize] = true;
        } else {
            removed[prev_x as usize] = true;
        }
        x = prev_x;
        y = prev_y;
    }

    (removed, added)
}

fn merge(spans: Vec<DiffSpan>) -> Vec<DiffSpan> {
    let mut out: Vec<DiffSpan> = Vec::with_capacity(spans.len());
    for span in spans {
        if let Some(last) = out.last_mut()
            && last.kind == span.kind
        {
            last.text.push_str(&span.text);
            continue;
        }
        out.push(span);
    }
    out
}
