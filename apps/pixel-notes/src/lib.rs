//! PIXEL Notes: Markdown notes with pictures and attached files.

pub mod doc;
pub mod edit;
pub mod markdown;
mod view;

use doc::{Note, Notebook, MAX_ATTACHMENT};
use pixel_core::{AppInfo, Error, Result};
use pixel_media::{kind_of, MediaKind};
use pixel_project::Project;
use pixel_ui::icons::Icon;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use std::ops::Range;
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-notes.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-notes",
    name: "PIXEL Notes",
    tagline: "Markdown notes with pictures and attachments.",
    accent: [240, 190, 50],
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Write,
    Split,
    Read,
}

/// A change to the text asked for by a button or a shortcut.
#[derive(Debug, Clone, Copy)]
enum Format {
    Wrap(&'static str),
    Prefix(&'static str),
}

pub struct App {
    pub book: Notebook,
    saved: Notebook,
    pub current: usize,
    pub mode: Mode,
    pub query: String,
    project_path: Option<PathBuf>,
    /// The selected characters of the editor, for formatting.
    selection: Range<usize>,
    pictures: view::Pictures,
    confirm_delete: bool,
    /// The attachment a save dialog is open for.
    exporting: Option<String>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            book: Notebook::default(),
            saved: Notebook::default(),
            current: 0,
            mode: Mode::Split,
            query: String::new(),
            project_path: None,
            selection: 0..0,
            pictures: view::Pictures::new(),
            confirm_delete: false,
            exporting: None,
        }
    }
}

impl App {
    pub fn note(&self) -> &Note {
        &self.book.notes[self.current]
    }

    fn body(&mut self) -> &mut String {
        &mut self.book.notes[self.current].body
    }

    pub fn unsaved(&self) -> bool {
        self.book != self.saved
    }

    pub fn open_note(&mut self, index: usize) {
        self.current = index.min(self.book.notes.len() - 1);
        self.selection = 0..0;
        self.confirm_delete = false;
    }

    pub fn new_note(&mut self, body: String) {
        // An untouched empty note is reused instead of piling up.
        if !self.note().body.is_empty() {
            self.book.notes.push(Note::default());
            self.open_note(self.book.notes.len() - 1);
        }
        *self.body() = body;
    }

    /// Opens the note with this title, writing it first if there is none.
    pub fn follow(&mut self, title: &str) {
        let wanted = title.to_lowercase();
        let found = self
            .book
            .notes
            .iter()
            .position(|n| n.title().to_lowercase() == wanted);
        match found {
            Some(index) => self.open_note(index),
            None => self.new_note(format!("# {title}\n\n")),
        }
    }

    /// The other notes with a `[[link]]` to the open one.
    pub fn backlinks(&self) -> Vec<usize> {
        let title = self.note().title().to_lowercase();
        if title.is_empty() {
            return Vec::new();
        }
        let link = format!("[[{title}]]");
        self.book
            .notes
            .iter()
            .enumerate()
            .filter(|(i, n)| *i != self.current && n.body.to_lowercase().contains(&link))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn delete_note(&mut self) {
        self.book.notes.remove(self.current);
        if self.book.notes.is_empty() {
            self.book.notes.push(Note::default());
        }
        self.open_note(self.current);
    }

    fn format(&mut self, format: Format) {
        let selection = self.selection.clone();
        let body = self.body();
        let end = body.chars().count();
        let selection = selection.start.min(end)..selection.end.min(end);
        self.selection = match format {
            Format::Wrap(mark) => edit::wrap(body, selection, mark),
            Format::Prefix(mark) => edit::prefix(body, selection, mark),
        };
    }

    /// Copies a file into the notebook and links it at the end of the note.
    pub fn attach(&mut self, path: &Path) -> Result<String> {
        if std::fs::metadata(path)?.len() > MAX_ATTACHMENT {
            return Err(Error::msg("the file is too large to attach"));
        }
        let bytes = std::fs::read(path)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let name = self.book.attach(&name, bytes);
        let mark = if kind_of(path) == MediaKind::Image {
            "!"
        } else {
            ""
        };
        let body = self.body();
        if !body.is_empty() && !body.ends_with('\n') {
            body.push('\n');
        }
        body.push_str(&format!("\n{mark}[{name}]({name})\n"));
        self.pictures.remove(&name);
        Ok(name)
    }

    /// Reads a Markdown or text file as a new note.
    pub fn import_text(&mut self, path: &Path) -> Result<()> {
        if std::fs::metadata(path)?.len() > MAX_ATTACHMENT {
            return Err(Error::msg("the file is too large to import"));
        }
        let text = pixel_core::decode_text(&std::fs::read(path)?);
        self.new_note(text.replace("\r\n", "\n"));
        Ok(())
    }

    /// What saving under `name` would write.
    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        self.book.store(&mut project)?;
        Ok(project)
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = self.project(&name)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved = self.book.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let book = Notebook::load(&project)?;
        let mode = self.mode;
        *self = Self {
            saved: book.clone(),
            book,
            mode,
            project_path: Some(path.to_path_buf()),
            ..Self::default()
        };
        Ok(())
    }

    fn save(&mut self, shell: &mut Shell, ask: bool) {
        match self.project_path.clone() {
            Some(path) if !ask => {
                let result = self.save_project(&path);
                shell.report(result, "Project saved");
            }
            _ => shell.save("save", "Save project…", "notes.pixel", &["pixel"]),
        }
    }

    fn file_name(&self, extension: &str) -> String {
        let title: String = self
            .note()
            .title()
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == ' ')
            .take(40)
            .collect();
        match title.trim() {
            "" => format!("note.{extension}"),
            title => format!("{title}.{extension}"),
        }
    }

    fn list(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if widgets::primary_button(ui, &shell.t("New note")).clicked() {
            self.new_note(String::new());
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .hint_text(shell.t("Search"))
                .background_color(ui.visuals().widgets.inactive.weak_bg_fill)
                .desired_width(f32::INFINITY),
        );
        let mut tags: Vec<String> = self.book.notes.iter().flat_map(|n| n.tags()).collect();
        tags.sort();
        tags.dedup();
        ui.horizontal_wrapped(|ui| {
            for tag in &tags {
                let tag = format!("#{tag}");
                let chosen = self.query == tag;
                if ui.selectable_label(chosen, &tag).clicked() {
                    self.query = if chosen { String::new() } else { tag };
                }
            }
        });
        let query = self.query.to_lowercase();
        let mut open = None;
        for (index, note) in self.book.notes.iter().enumerate() {
            // A tag matches whole, so that #art does not bring #article.
            let matches = match query.strip_prefix('#') {
                Some(tag) if tags.iter().any(|t| t == tag) => note.tags().iter().any(|t| t == tag),
                _ => note.body.to_lowercase().contains(&query),
            };
            if !matches {
                continue;
            }
            let title = match note.title() {
                "" => shell.t("Empty note"),
                title => title.chars().take(60).collect(),
            };
            let row = egui::Button::selectable(index == self.current, title)
                .truncate()
                .min_size(egui::vec2(ui.available_width(), 30.0));
            if ui.add(row).clicked() {
                open = Some(index);
            }
        }
        if let Some(index) = open {
            self.open_note(index);
        }
    }

    fn attachments(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let linked = self.backlinks();
        if !linked.is_empty() {
            ui.weak(shell.t("Linked from"));
            let mut open = None;
            for i in linked {
                if ui.link(self.book.notes[i].title()).clicked() {
                    open = Some(i);
                }
            }
            if let Some(i) = open {
                self.open_note(i);
                return;
            }
            ui.separator();
        }
        if ui.button(shell.t("Attach file…")).clicked() {
            shell.open_many("attach", "Attach file…", &[]);
        }
        let mut remove = None;
        let mut export = None;
        for (name, bytes) in &self.book.attachments {
            ui.separator();
            ui.add(egui::Label::new(name).truncate());
            ui.horizontal(|ui| {
                ui.weak(format!("{} KB", bytes.len().div_ceil(1024)));
                if ui.button(shell.t("Export a copy…")).clicked() {
                    export = Some(name.clone());
                }
                // Only files that no note links to can be removed.
                let used = self
                    .book
                    .notes
                    .iter()
                    .any(|n| n.body.contains(&format!("]({name})")));
                if !used && ui.button(shell.t("Delete")).clicked() {
                    remove = Some(name.clone());
                }
            });
        }
        if let Some(name) = remove {
            self.book.attachments.remove(&name);
            self.pictures.remove(&name);
        }
        if let Some(name) = export {
            shell.save("extract", "Export a copy…", &name, &[]);
            self.exporting = Some(name);
        }
    }

    fn editor(&mut self, ui: &mut egui::Ui, shell: &Shell) {
        let id = egui::Id::unique(("pixel-notes-editor", self.current));
        let hint = shell.t("Write in Markdown…");
        let height = ui.available_height();
        egui::ScrollArea::vertical()
            .id_salt("editor")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let output = egui::TextEdit::multiline(&mut self.book.notes[self.current].body)
                    .id(id)
                    .hint_text(hint)
                    .desired_width(f32::INFINITY)
                    .min_size(egui::vec2(0.0, height - 8.0))
                    .margin(egui::Margin::same(12))
                    .show(ui);
                if let Some(range) = output.cursor_range {
                    let [a, b] = [range.primary.index.0, range.secondary.index.0];
                    self.selection = a.min(b)..a.max(b);
                }
            });
    }

    fn preview(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .id_salt("preview")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        let blocks = markdown::parse(&self.note().body);
                        let clicked = view::show(ui, &blocks, &self.book, &mut self.pictures);
                        match clicked {
                            Some(view::Clicked::Task(at)) => edit::toggle_task(self.body(), at),
                            Some(view::Clicked::Note(title)) => self.follow(&title),
                            None => {}
                        }
                    });
            });
    }
}

const FORMATS: [(&str, &str, Format); 6] = [
    ("B", "Bold", Format::Wrap("**")),
    ("I", "Italic", Format::Wrap("*")),
    ("H", "Heading", Format::Prefix("# ")),
    ("•", "List", Format::Prefix("- ")),
    ("[ ]", "Task list", Format::Prefix("- [ ] ")),
    ("<>", "Code", Format::Wrap("`")),
];

impl PixelApp for App {
    fn info(&self) -> AppInfo {
        INFO
    }

    fn panels(&self) -> Vec<PanelSpec> {
        vec![
            PanelSpec {
                id: "notes",
                title: "Notes",
                dock: Dock::Left,
                size: 220.0,
            },
            PanelSpec {
                id: "attachments",
                title: "Attachments",
                dock: Dock::Right,
                size: 220.0,
            },
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "notes" => self.list(ui, shell),
            _ => self.attachments(ui, shell),
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        for (label, hint, format) in FORMATS {
            if ui.button(label).on_hover_text(shell.t(hint)).clicked() {
                self.format(format);
            }
        }
        ui.separator();
        for (mode, label) in [
            (Mode::Write, "Write"),
            (Mode::Split, "Split"),
            (Mode::Read, "Read"),
        ] {
            // Two columns do not fit on a narrow screen.
            if mode == Mode::Split && shell.compact() {
                continue;
            }
            // Split shows as writing where there is no room for two columns.
            let shown = match self.mode {
                Mode::Split if shell.compact() => Mode::Write,
                chosen => chosen,
            };
            if ui.selectable_label(shown == mode, shell.t(label)).clicked() {
                self.mode = mode;
            }
        }
        ui.separator();
        let label = if self.confirm_delete {
            shell.t("Delete for good?")
        } else {
            String::new()
        };
        if self.confirm_delete {
            if ui.button(label).clicked() {
                self.delete_note();
            }
        } else if pixel_ui::icons::icon_button(ui, Icon::Trash, &shell.t("Delete"), false).clicked()
        {
            self.confirm_delete = true;
        }
    }

    fn menus(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.menu_button(shell.t("File"), |ui| {
            if ui.button(shell.t("New")).clicked() {
                *self = App::default();
                ui.close();
            }
            if ui.button(shell.t("Open project…")).clicked() {
                shell.open("open", "Open project…", &["pixel"]);
                ui.close();
            }
            if ui.button(shell.t("Save project…")).clicked() {
                self.save(shell, true);
                ui.close();
            }
            if ui.button(shell.t("Import Markdown…")).clicked() {
                shell.open("import", "Import Markdown…", &["md", "markdown", "txt"]);
                ui.close();
            }
            ui.separator();
            if ui.button(shell.t("Export Markdown…")).clicked() {
                let name = self.file_name("md");
                shell.save("md", "Export Markdown…", &name, &["md"]);
                ui.close();
            }
            if ui.button(shell.t("Export HTML…")).clicked() {
                let name = self.file_name("html");
                shell.save("html", "Export HTML…", &name, &["html"]);
                ui.close();
            }
        });
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        // The toolbar floats over the top; text must start below it.
        // On a narrow screen it takes two rows.
        ui.add_space(if shell.compact() { 108.0 } else { 64.0 });
        let mode = match self.mode {
            Mode::Split if shell.compact() || ui.available_width() < 560.0 => Mode::Write,
            mode => mode,
        };
        match mode {
            Mode::Write => self.editor(ui, shell),
            Mode::Read => self.preview(ui),
            Mode::Split => ui.columns(2, |columns| {
                self.editor(&mut columns[0], shell);
                self.preview(&mut columns[1]);
            }),
        }
    }

    fn status(&self) -> String {
        let name = self
            .project_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(|| "untitled".into(), |n| n.to_string_lossy().into_owned());
        let mark = if self.unsaved() { " •" } else { "" };
        let words = self.note().body.split_whitespace().count();
        format!(
            "{name}{mark}  |  {} / {}  |  {words} Aa",
            self.current + 1,
            self.book.notes.len()
        )
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if shell.shortcut(ctx, "file.save", "Ctrl+S") {
            self.save(shell, false);
        }
        if shell.shortcut(ctx, "notes.bold", "Ctrl+B") {
            self.format(Format::Wrap("**"));
        }
        if shell.shortcut(ctx, "notes.italic", "Ctrl+I") {
            self.format(Format::Wrap("*"));
        }
    }

    fn snapshots(&mut self) -> Vec<Project> {
        if !self.unsaved() && self.project_path.is_none() {
            return Vec::new();
        }
        let name = self.project_path.as_ref().and_then(|p| p.file_stem());
        let name = name.map_or("untitled".into(), |n| n.to_string_lossy());
        self.project(&name).into_iter().collect()
    }

    fn file_chosen(&mut self, tag: &str, path: PathBuf, shell: &mut Shell) {
        let result = match tag {
            "open" => self.open_project(&path),
            "save" => {
                let result = self.save_project(&path);
                return shell.report(result, "Project saved");
            }
            "import" => self.import_text(&path),
            "attach" => self.attach(&path).map(|_| ()),
            "md" | "html" | "extract" => {
                let (path, bytes) = match tag {
                    "md" => (path.with_extension("md"), self.note().body.clone().into()),
                    "html" => (
                        path.with_extension("html"),
                        markdown::page(&self.book, self.note().title(), &self.note().body).into(),
                    ),
                    _ => {
                        let name = self.exporting.take().unwrap_or_default();
                        let Some(bytes) = self.book.attachments.get(&name) else {
                            return;
                        };
                        (path, bytes.to_vec())
                    }
                };
                let result = std::fs::write(&path, bytes);
                if result.is_ok() {
                    shell.exported(&path);
                }
                return shell.report(result, "Copy exported");
            }
            _ => return,
        };
        if let Err(e) = result {
            shell.error(e);
        }
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        let text = path.extension().is_some_and(|e| {
            ["md", "markdown", "txt"]
                .iter()
                .any(|x| e.eq_ignore_ascii_case(x))
        });
        let tag = match kind_of(&path) {
            MediaKind::Project => "open",
            _ if text => "import",
            _ => "attach",
        };
        self.file_chosen(tag, path, shell);
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
