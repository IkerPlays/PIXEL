//! Formatting applied to the text being edited. Positions count characters.

use std::ops::Range;

fn byte(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(i, _)| i)
}

/// Puts `mark` before and after the selection, or takes it off if it is there.
/// Returns the new selection.
pub fn wrap(text: &mut String, selection: Range<usize>, mark: &str) -> Range<usize> {
    let (start, end) = (byte(text, selection.start), byte(text, selection.end));
    let size = mark.chars().count();
    if text[..start].ends_with(mark) && text[end..].starts_with(mark) {
        text.replace_range(end..end + mark.len(), "");
        text.replace_range(start - mark.len()..start, "");
        return selection.start - size..selection.end - size;
    }
    text.insert_str(end, mark);
    text.insert_str(start, mark);
    selection.start + size..selection.end + size
}

/// Starts every selected line with `prefix`, or removes it when they all do.
pub fn prefix(text: &mut String, selection: Range<usize>, prefix: &str) -> Range<usize> {
    let (start, end) = (byte(text, selection.start), byte(text, selection.end));
    let first = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let last = text[end..].find('\n').map_or(text.len(), |i| end + i);
    let block = &text[first..last];
    let all = block.split('\n').all(|l| l.starts_with(prefix));
    let lines: Vec<String> = block
        .split('\n')
        .map(|l| {
            if all {
                l[prefix.len()..].to_owned()
            } else {
                format!("{prefix}{l}")
            }
        })
        .collect();
    let joined = lines.join("\n");
    let caret = text[..first].chars().count() + joined.chars().count();
    text.replace_range(first..last, &joined);
    caret..caret
}

/// Ticks or unticks the task box whose `[` is at byte `at`.
pub fn toggle_task(text: &mut String, at: usize) {
    let Some(mark) = text.get(at..at + 3) else {
        return;
    };
    let other = match mark {
        "[ ]" => "[x]",
        "[x]" | "[X]" => "[ ]",
        _ => return,
    };
    text.replace_range(at..at + 3, other);
}
