//! Text operations of the editor, apart from the interface.

/// The character position where line `line` (from zero) starts.
pub fn line_start(text: &str, line: usize) -> usize {
    text.split('\n')
        .take(line)
        .map(|l| l.chars().count() + 1)
        .sum::<usize>()
        .min(text.chars().count())
}

/// Byte positions of every match.
pub fn matches(text: &str, query: &str) -> Vec<usize> {
    if query.is_empty() {
        return Vec::new();
    }
    text.match_indices(query).map(|(i, _)| i).collect()
}

/// After a single new line was typed at character `cursor`, the indentation to
/// add there.
pub fn indent_after(old: &str, new: &str, cursor: usize) -> Option<String> {
    let at = new.char_indices().nth(cursor.checked_sub(1)?)?.0;
    let typed = new.len() == old.len() + 1
        && new.as_bytes()[at] == b'\n'
        && old.get(..at) == new.get(..at)
        && old.get(at..) == new.get(at + 1..);
    if !typed {
        return None;
    }
    let line = new[..at].rsplit('\n').next().unwrap_or("");
    let mut indent: String = line
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    if line.trim_end().ends_with(['{', '(', '[', ':']) {
        indent.push_str("    ");
    }
    (!indent.is_empty()).then_some(indent)
}
