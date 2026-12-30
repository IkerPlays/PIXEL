//! A notebook: notes in Markdown and the files attached to them.

use pixel_core::{Error, Result};
use pixel_project::{AssetRef, Project};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

const NOTES: &str = "notes.json";
const FOLDER: &str = "attachments/";
/// The largest file that can be attached.
pub const MAX_ATTACHMENT: u64 = 64 << 20;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub body: String,
}

impl Note {
    /// The `#words` written in the note, outside code. A heading has a space after
    /// its `#`, so it is not one.
    pub fn tags(&self) -> Vec<String> {
        let mut fenced = false;
        let mut found = Vec::new();
        for line in self.body.lines() {
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
                continue;
            }
            if fenced {
                continue;
            }
            // Every other piece between backticks is code.
            for text in line.split('`').step_by(2) {
                for word in text.split_whitespace() {
                    let Some(tag) = word.strip_prefix('#') else {
                        continue;
                    };
                    let tag: String = tag
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
                        .collect();
                    // "#12" is a number, not a tag.
                    if tag.chars().any(char::is_alphabetic) {
                        found.push(tag.to_lowercase());
                    }
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }

    /// The first line with text, without its Markdown marks.
    pub fn title(&self) -> &str {
        self.body
            .lines()
            .map(|l| l.trim_start_matches(['#', '>', '-', '*', ' ']).trim())
            .find(|l| !l.is_empty())
            .unwrap_or("")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Notebook {
    pub notes: Vec<Note>,
    /// By file name. Shared, so that copying a notebook stays cheap.
    pub attachments: BTreeMap<String, Arc<[u8]>>,
}

impl Default for Notebook {
    fn default() -> Self {
        Self {
            notes: vec![Note::default()],
            attachments: BTreeMap::new(),
        }
    }
}

/// A name usable inside a project and in a Markdown link.
fn clean(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| match c {
            c if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') => c,
            _ => '-',
        })
        .collect();
    match safe.trim_matches(['.', '-']) {
        "" => "file".into(),
        trimmed => trimmed.to_owned(),
    }
}

impl Notebook {
    /// Adds a file and returns the name it got. The same content is kept once.
    pub fn attach(&mut self, name: &str, bytes: Vec<u8>) -> String {
        let name = clean(name);
        let (stem, extension) = match name.rsplit_once('.') {
            Some((stem, extension)) => (stem.to_owned(), format!(".{extension}")),
            None => (name.clone(), String::new()),
        };
        let mut candidate = name;
        let mut number = 2;
        while let Some(existing) = self.attachments.get(&candidate) {
            if **existing == *bytes {
                return candidate;
            }
            candidate = format!("{stem}-{number}{extension}");
            number += 1;
        }
        self.attachments.insert(candidate.clone(), bytes.into());
        candidate
    }

    pub fn store(&self, project: &mut Project) -> Result<()> {
        let json = serde_json::to_vec_pretty(&self.notes).map_err(|e| Error::msg(e.to_string()))?;
        project.entries.insert(NOTES.into(), json);
        for (name, bytes) in &self.attachments {
            let path = format!("{FOLDER}{name}");
            project.entries.insert(path.clone(), bytes.to_vec());
            project.manifest.assets.push(AssetRef {
                name: name.clone(),
                path,
                kind: "attachment".into(),
                external: false,
            });
        }
        Ok(())
    }

    pub fn load(project: &Project) -> Result<Self> {
        let bytes = project
            .entries
            .get(NOTES)
            .ok_or_else(|| Error::msg("the project has no notes"))?;
        let mut notes: Vec<Note> =
            serde_json::from_slice(bytes).map_err(|e| Error::msg(format!("invalid notes: {e}")))?;
        if notes.is_empty() {
            notes.push(Note::default());
        }
        let attachments = project
            .entries
            .iter()
            .filter_map(|(path, bytes)| {
                let name = path.strip_prefix(FOLDER)?;
                Some((name.to_owned(), Arc::from(bytes.as_slice())))
            })
            .collect();
        Ok(Self { notes, attachments })
    }
}
