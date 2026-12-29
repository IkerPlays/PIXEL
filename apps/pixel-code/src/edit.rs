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

/// Comments the lines between two character positions with `mark`, or removes
/// the marks if every one of them already has it.
pub fn toggle_comment(text: &str, from: usize, to: usize, mark: &str) -> String {
    let line_of = |at: usize| text.chars().take(at).filter(|&c| c == '\n').count();
    let (first, last) = (line_of(from.min(to)), line_of(from.max(to)));
    let lines: Vec<&str> = text.split('\n').collect();
    let chosen = |i: usize, l: &str| i >= first && i <= last && !l.trim().is_empty();
    let commented = lines
        .iter()
        .enumerate()
        .filter(|(i, l)| chosen(*i, l))
        .all(|(_, l)| l.trim_start().starts_with(mark));
    lines
        .iter()
        .enumerate()
        .map(|(i, &line)| {
            if !chosen(i, line) {
                return line.to_owned();
            }
            let body = line.trim_start();
            let indent = &line[..line.len() - body.len()];
            if commented {
                let rest = &body[mark.len()..];
                format!("{indent}{}", rest.strip_prefix(' ').unwrap_or(rest))
            } else {
                format!("{indent}{mark} {body}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
