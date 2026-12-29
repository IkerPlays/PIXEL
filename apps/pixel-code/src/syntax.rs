//! A small tokenizer for coloring and outlining source files.

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    Keyword,
    Text,
    Number,
    Comment,
    Tag,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Plain,
    Rust,
    Python,
    Script,
    C,
    Markup,
    Style,
    Data,
    Shell,
    Markdown,
}

impl Language {
    pub fn of(name: &str) -> Self {
        let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
        match extension.to_ascii_lowercase().as_str() {
            "rs" => Self::Rust,
            "py" => Self::Python,
            "js" | "ts" | "jsx" | "tsx" | "mjs" | "java" | "kt" | "swift" | "go" | "cs" => {
                Self::Script
            }
            "c" | "h" | "cpp" | "hpp" | "cc" | "glsl" | "wgsl" => Self::C,
            "html" | "htm" | "xml" | "svg" => Self::Markup,
            "css" | "scss" => Self::Style,
            "json" | "toml" | "yaml" | "yml" | "ini" => Self::Data,
            "sh" | "bash" | "ps1" => Self::Shell,
            "md" => Self::Markdown,
            _ => Self::Plain,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Plain => "Text",
            Self::Rust => "Rust",
            Self::Python => "Python",
            Self::Script => "JavaScript / Java / Go",
            Self::C => "C / C++",
            Self::Markup => "HTML / XML",
            Self::Style => "CSS",
            Self::Data => "JSON / TOML / YAML",
            Self::Shell => "Shell",
            Self::Markdown => "Markdown",
        }
    }

    fn keywords(self) -> &'static str {
        match self {
            Self::Rust => "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while",
            Self::Python => "False None True and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return try while with yield self",
            Self::Script => "abstract async await boolean break case catch class const continue default defer do else enum export extends false final finally for from func function go if implements import in instanceof int interface let new null package private protected public return static struct super switch this throw true try type typeof undefined val var void while yield",
            Self::C => "auto bool break case char class const continue default delete do double else enum extern false float for goto if inline int long namespace new nullptr private public return short signed sizeof static struct switch template this throw true try typedef union unsigned using virtual void volatile while fn let var",
            Self::Data => "true false null",
            Self::Shell => "case do done elif else esac exit export fi for function if in local return set then until while",
            _ => "",
        }
    }

    /// What starts a comment that runs to the end of the line.
    pub fn line_comment(self) -> Option<&'static str> {
        self.line_comments().first().copied()
    }

    fn line_comments(self) -> &'static [&'static str] {
        match self {
            Self::Rust | Self::Script | Self::C => &["//"],
            Self::Python | Self::Shell => &["#"],
            Self::Data => &["#"],
            _ => &[],
        }
    }

    fn block_comment(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Rust | Self::Script | Self::C | Self::Style => Some(("/*", "*/")),
            Self::Markup | Self::Markdown => Some(("<!--", "-->")),
            _ => None,
        }
    }
}

/// The colored stretches of a source, as byte ranges in order.
pub fn highlight(source: &str, language: Language) -> Vec<(Range<usize>, Token)> {
    let mut out = Vec::new();
    if language == Language::Plain {
        return out;
    }
    let bytes = source.as_bytes();
    let mut i = 0;
    let word = |c: char| c.is_alphanumeric() || c == '_';
    while i < bytes.len() {
        let rest = &source[i..];
        let c = rest.chars().next().unwrap_or(' ');
        let line_end = rest.find('\n').unwrap_or(rest.len());
        let line_start = i == 0 || bytes[i - 1] == b'\n';
        if let Some((open, close)) = language.block_comment() {
            if let Some(body) = rest.strip_prefix(open) {
                let end = body
                    .find(close)
                    .map_or(rest.len(), |p| p + open.len() + close.len());
                out.push((i..i + end, Token::Comment));
                i += end;
                continue;
            }
        }
        if language.line_comments().iter().any(|p| rest.starts_with(p)) {
            out.push((i..i + line_end, Token::Comment));
            i += line_end;
            continue;
        }
        if language == Language::Markdown {
            if line_start && c == '#' {
                out.push((i..i + line_end, Token::Keyword));
                i += line_end;
            } else if c == '`' {
                let end = rest[1..].find('`').map_or(line_end, |p| p + 2);
                out.push((i..i + end, Token::Text));
                i += end;
            } else {
                i += c.len_utf8();
            }
            continue;
        }
        if language == Language::Markup {
            // Tag names after "<" or "</", and quoted values.
            if c == '<' {
                let skip = 1 + usize::from(rest[1..].starts_with('/'));
                let len: usize = rest[skip..]
                    .chars()
                    .take_while(|&c| word(c) || c == '-' || c == ':')
                    .map(char::len_utf8)
                    .sum();
                out.push((i..i + skip + len, Token::Tag));
                i += skip + len;
                continue;
            }
            if c == '>' {
                out.push((i..i + 1, Token::Tag));
                i += 1;
                continue;
            }
        }
        // An apostrophe in Rust is usually a lifetime, and in markup text is prose.
        let quoted = c == '"'
            || (c == '`' && language == Language::Script)
            || (c == '\'' && !matches!(language, Language::Rust | Language::Markup));
        if quoted {
            let mut end = 1;
            let mut escaped = false;
            for d in rest[1..].chars() {
                end += d.len_utf8();
                if !escaped && d == c {
                    break;
                }
                // A forgotten quote colors one line, not the whole file.
                if d == '\n' && c != '`' && language != Language::Rust {
                    break;
                }
                escaped = !escaped && d == '\\';
            }
            out.push((i..i + end, Token::Text));
            i += end;
            continue;
        }
        if word(c) {
            let len: usize = rest
                .chars()
                .take_while(|&d| word(d) || (c.is_ascii_digit() && d == '.'))
                .map(char::len_utf8)
                .sum();
            if c.is_ascii_digit() {
                out.push((i..i + len, Token::Number));
            } else if language.keywords().split(' ').any(|k| k == &rest[..len]) {
                out.push((i..i + len, Token::Keyword));
            }
            i += len;
            continue;
        }
        i += c.len_utf8();
    }
    out
}

/// Definitions and headings, with their line number from zero.
pub fn outline(source: &str, language: Language) -> Vec<(usize, String)> {
    const DEFINERS: [&str; 10] = [
        "fn ",
        "def ",
        "class ",
        "function ",
        "struct ",
        "enum ",
        "trait ",
        "impl ",
        "interface ",
        "func ",
    ];
    source
        .lines()
        .enumerate()
        .filter_map(|(number, line)| {
            let mut text = line.trim_start();
            if language == Language::Markdown {
                return text.starts_with('#').then(|| (number, line.to_owned()));
            }
            for prefix in [
                "pub(crate) ",
                "pub ",
                "export ",
                "default ",
                "async ",
                "public ",
            ] {
                text = text.strip_prefix(prefix).unwrap_or(text);
            }
            DEFINERS
                .iter()
                .any(|d| text.starts_with(d))
                .then(|| (number, text.trim_end_matches(['{', ':', ' ']).to_owned()))
        })
        .collect()
}
