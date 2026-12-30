//! Text operations of the editor, apart from the interface.

use std::collections::HashMap;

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

/// The word of the file that best finishes the one ending at character `cursor`:
/// the most used one, and the nearest among equals. Returns only what is missing.
pub fn completion(text: &str, cursor: usize) -> Option<String> {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let chars: Vec<char> = text.chars().collect();
    let cursor = cursor.min(chars.len());
    // In the middle of a word there is nothing to finish.
    if chars.get(cursor).is_some_and(|&c| part(c)) {
        return None;
    }
    let start = chars[..cursor]
        .iter()
        .rposition(|&c| !part(c))
        .map_or(0, |i| i + 1);
    let typed: String = chars[start..cursor].iter().collect();
    if typed.is_empty() {
        return None;
    }
    // How often each longer word appears, and how close it gets.
    let mut found: HashMap<String, (usize, usize)> = HashMap::new();
    let mut at = 0;
    for piece in chars.split(|&c| !part(c)) {
        let word: String = piece.iter().collect();
        if at != start && word.len() > typed.len() && word.starts_with(&typed) {
            let entry = found.entry(word).or_insert((0, usize::MAX));
            entry.0 += 1;
            entry.1 = entry.1.min(at.abs_diff(start));
        }
        at += piece.len() + 1;
    }
    let (word, _) = found
        .into_iter()
        .max_by(|a, b| a.1 .0.cmp(&b.1 .0).then(b.1 .1.cmp(&a.1 .1)))?;
    Some(word[typed.len()..].to_owned())
}

/// Swaps the line holding character `cursor` with the one above or below. The
/// cursor goes with it. Nothing at the first or last line.
pub fn move_line(text: &str, cursor: usize, down: bool) -> Option<(String, usize)> {
    let number = text.chars().take(cursor).filter(|&c| c == '\n').count();
    let mut lines: Vec<&str> = text.split('\n').collect();
    let other = if down {
        number + 1
    } else {
        number.checked_sub(1)?
    };
    // The empty text after a final line break is not a line: it stays last.
    let after_break = |i: usize| i + 1 == lines.len() && lines[i].is_empty();
    if other >= lines.len() || after_break(number) || after_break(other) {
        return None;
    }
    let passed = lines[other].chars().count() + 1;
    lines.swap(number, other);
    let cursor = if down {
        cursor + passed
    } else {
        cursor - passed
    };
    Some((lines.join("\n"), cursor))
}

/// Copies the line holding character `cursor` below itself. Returns the text and
/// where the cursor goes: the same column of the copy.
pub fn duplicate_line(text: &str, cursor: usize) -> (String, usize) {
    let number = text.chars().take(cursor).filter(|&c| c == '\n').count();
    let mut lines: Vec<&str> = text.split('\n').collect();
    let line = lines[number];
    lines.insert(number, line);
    (lines.join("\n"), cursor + line.chars().count() + 1)
}
