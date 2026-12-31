//! Sanitising of page-controlled strings (titles, dialog text) before they
//! reach browser chrome.
//!
//! Security assumptions: the chrome UI always inserts these strings with
//! `textContent` (never as HTML). This module additionally removes bidi
//! overrides/isolates, control and invisible characters so a page cannot
//! reorder or hide text shown next to trusted UI, and caps the length.

/// Maximum number of characters of page-provided text shown in chrome.
pub const MAX_PAGE_TEXT_CHARS: usize = 300;

/// Returns `input` with control, bidi-control and invisible characters
/// removed, runs of whitespace collapsed to a single space, and at most
/// `max_chars` characters (an ellipsis is appended when truncated).
pub fn sanitize_page_text(input: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(input.len().min(max_chars * 4));
    let mut count = 0usize;
    let mut pending_space = false;
    for c in input.chars() {
        if c.is_whitespace() {
            pending_space = !out.is_empty();
            continue;
        }
        if is_stripped(c) {
            continue;
        }
        if pending_space {
            if count + 1 >= max_chars {
                out.push('…');
                return out;
            }
            out.push(' ');
            count += 1;
            pending_space = false;
        }
        if count >= max_chars {
            out.push('…');
            return out;
        }
        out.push(c);
        count += 1;
    }
    out
}

/// Most characters of a page's dialog message (`alert`, `confirm`,
/// `prompt`) shown in the chrome, and of a prompt's default text.
pub const MAX_DIALOG_CHARS: usize = 1_000;
/// Most lines of a dialog message shown.
pub const MAX_DIALOG_LINES: usize = 12;

/// A page's dialog message for the chrome (2026-11-30): each line cleaned
/// as [`sanitize_page_text`] does (so no line can reorder or hide text
/// next to the chrome's own), blank lines kept singly, at most
/// [`MAX_DIALOG_LINES`] lines and `max_chars` characters in all (an
/// ellipsis marks a cut). Line breaks are `\n`.
pub fn sanitize_dialog_text(input: &str, max_chars: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut left = max_chars;
    let mut cut = false;
    for raw in input.split(['\n', '\r', '\u{2028}', '\u{2029}']) {
        let line = sanitize_page_text(raw, left.max(1));
        if line.is_empty() && lines.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        if lines.len() == MAX_DIALOG_LINES || left == 0 {
            cut = true;
            break;
        }
        let n = line.chars().count();
        cut = line.ends_with('…') && n > left;
        left = left.saturating_sub(n);
        lines.push(line);
        if cut {
            break;
        }
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let mut out = lines.join("\n");
    if cut && !out.ends_with('…') {
        out.push('…');
    }
    out
}

/// `input` without control, bidi-control and invisible characters; line
/// breaks and tabs stay. For page text that isn't shown in the chrome.
pub(crate) fn strip_invisible(input: &str) -> String {
    input.chars().filter(|&c| matches!(c, '\n' | '\t') || !is_stripped(c)).collect()
}

fn is_stripped(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{00AD}' | '\u{061C}' | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_bidi_and_controls() {
        let s = sanitize_page_text("Pay\u{202E}lapyap\u{202C}\n\tnow\u{0000}", 100);
        assert_eq!(s, "Paylapyap now");
    }

    #[test]
    fn truncates() {
        let s = sanitize_page_text(&"a".repeat(1000), 10);
        assert_eq!(s.chars().count(), 11);
        assert!(s.ends_with('…'));
    }

    #[test]
    fn dialog_text_keeps_its_lines() {
        let s = sanitize_dialog_text("Delete\u{202E}evil\r\n\n\n\tthe file?\nYes\u{0000} ", 100);
        assert_eq!(s, "Deleteevil\n\nthe file?\nYes");
        let many = (0..40).map(|i| i.to_string()).collect::<Vec<_>>().join("\n");
        let s = sanitize_dialog_text(&many, 1000);
        assert_eq!(s.lines().count(), MAX_DIALOG_LINES);
        assert!(s.ends_with('…'));
        let s = sanitize_dialog_text(&"a".repeat(5000), MAX_DIALOG_CHARS);
        assert!(s.chars().count() <= MAX_DIALOG_CHARS + 1 && s.ends_with('…'));
        assert_eq!(sanitize_dialog_text("\n\n  \n", 100), "");
    }

    #[test]
    fn collapses_whitespace() {
        assert_eq!(sanitize_page_text("  a   b  ", 100), "a b");
    }
}
