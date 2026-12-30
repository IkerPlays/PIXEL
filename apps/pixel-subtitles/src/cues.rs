//! Subtitle cues and the SubRip (.srt) and WebVTT (.vtt) formats.

use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    /// Milliseconds from the start.
    pub start: u64,
    pub end: u64,
    pub text: String,
}

/// `01:02:03,450`, with the separator the format wants.
pub fn time_text(ms: u64, separator: char) -> String {
    format!(
        "{:02}:{:02}:{:02}{separator}{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

/// Reads `[[h:]m:]s[.mmm]`, with a comma or a dot before the milliseconds.
pub fn parse_time(text: &str) -> Option<u64> {
    let text = text.trim().replace(',', ".");
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let parts: Vec<&str> = whole.split(':').collect();
    if parts.len() > 3 || fraction.len() > 3 || !fraction.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut seconds: u64 = 0;
    for part in parts {
        if part.is_empty() || part.len() > 6 || !part.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        seconds = seconds * 60 + part.parse::<u64>().ok()?;
    }
    let millis: u64 = format!("{fraction:0<3}").parse().ok()?;
    Some(seconds * 1000 + millis)
}

/// The cues of an SRT or WebVTT file. Blocks without a time line are skipped.
pub fn parse(source: &str) -> Vec<Cue> {
    // A line with only spaces separates cues as an empty one does.
    let source: String = source
        .trim_start_matches('\u{feff}')
        .lines()
        .map(|l| if l.trim().is_empty() { "" } else { l })
        .collect::<Vec<_>>()
        .join("\n");
    let mut cues = Vec::new();
    for block in source.split("\n\n") {
        let mut lines = block.lines();
        let Some((start, rest)) = lines.by_ref().find_map(|l| l.split_once("-->")) else {
            continue;
        };
        // WebVTT puts position settings after the end time.
        let end = rest.split_whitespace().next().unwrap_or("");
        let (Some(start), Some(end)) = (parse_time(start), parse_time(end)) else {
            continue;
        };
        let text = lines.collect::<Vec<_>>().join("\n");
        cues.push(Cue { start, end, text });
    }
    cues
}

/// The text of a cue in a file, where an empty line would end it early.
fn body(text: &str) -> String {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.replace("-->", "->"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn srt(cues: &[Cue]) -> String {
    let mut out = String::new();
    for (i, cue) in cues.iter().enumerate() {
        let _ = write!(
            out,
            "{}\n{} --> {}\n{}\n\n",
            i + 1,
            time_text(cue.start, ','),
            time_text(cue.end, ','),
            body(&cue.text)
        );
    }
    out
}

pub fn vtt(cues: &[Cue]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for cue in cues {
        let _ = write!(
            out,
            "{} --> {}\n{}\n\n",
            time_text(cue.start, '.'),
            time_text(cue.end, '.'),
            body(&cue.text)
        );
    }
    out
}

/// What is hard to read or wrong about a cue, if anything.
pub fn problem(cues: &[Cue], index: usize) -> Option<&'static str> {
    let cue = &cues[index];
    if cue.end <= cue.start {
        return Some("Ends before it starts");
    }
    if cues.get(index + 1).is_some_and(|next| next.start < cue.end) {
        return Some("Overlaps the next one");
    }
    let letters = cue.text.chars().filter(|c| *c != '\n').count() as u64;
    // More than 20 characters a second is hard to follow.
    if letters * 1000 > (cue.end - cue.start) * 20 {
        return Some("Too fast to read");
    }
    if cue.text.lines().any(|l| l.chars().count() > 42) || cue.text.lines().count() > 2 {
        return Some("Too long for the screen");
    }
    None
}
