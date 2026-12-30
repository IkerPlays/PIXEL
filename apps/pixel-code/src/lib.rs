//! PIXEL Code: a code editor.

pub mod edit;
pub mod syntax;

use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use pixel_core::{AppInfo, Error, Result};
use pixel_media::{kind_of, MediaKind};
use pixel_project::Project;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use syntax::{Language, Token};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-code.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-code",
    name: "PIXEL Code",
    tagline: "Code editor with highlighting and search.",
    accent: [50, 150, 240],
};

const ENTRY: &str = "workspace.json";
/// Larger files make typing slow.
const LIMIT: u64 = 1 << 20;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct File {
    pub name: String,
    /// Always with `\n` line ends.
    pub text: String,
    /// The file came with Windows line ends and keeps them.
    #[serde(default)]
    pub crlf: bool,
    /// Where it was read from; not stored in projects, which travel.
    #[serde(skip)]
    pub path: Option<PathBuf>,
    #[serde(skip)]
    pub changed: bool,
}

impl File {
    pub fn read(path: &Path) -> Result<File> {
        if std::fs::metadata(path)?.len() > LIMIT {
            return Err(Error::msg("the file is larger than 1 MB"));
        }
        let text = String::from_utf8(std::fs::read(path)?)
            .map_err(|_| Error::msg("the file is not UTF-8 text"))?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        Ok(File {
            name: name.into_owned(),
            crlf: text.contains("\r\n"),
            text: text.replace("\r\n", "\n"),
            path: Some(path.to_path_buf()),
            changed: false,
        })
    }

    pub fn write(&mut self, path: &Path) -> Result<()> {
        let data = if self.crlf {
            self.text.replace('\n', "\r\n")
        } else {
            self.text.clone()
        };
        std::fs::write(path, data)?;
        self.name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.path = Some(path.to_path_buf());
        self.changed = false;
        Ok(())
    }
}

pub struct App {
    pub files: Vec<File>,
    pub active: usize,
    pub query: String,
    pub replacement: String,
    goto: String,
    font_size: f32,
    /// Characters to select and show on the next frame.
    jump: Option<(usize, usize)>,
    /// Which match "Next" goes to.
    found: usize,
    closing: Option<usize>,
    project_path: Option<PathBuf>,
    /// The last coloring, so unchanged text is not tokenized again.
    cache: Option<(String, Language, bool, f32, LayoutJob)>,
}

fn untitled() -> File {
    File {
        name: "main.rs".into(),
        text: "fn main() {\n    println!(\"Hello, PIXEL!\");\n}\n".into(),
        ..File::default()
    }
}

impl Default for App {
    fn default() -> Self {
        Self {
            files: vec![untitled()],
            active: 0,
            query: String::new(),
            replacement: String::new(),
            goto: String::new(),
            font_size: 14.0,
            jump: None,
            found: 0,
            closing: None,
            project_path: None,
            cache: None,
        }
    }
}

fn color(token: Token, dark: bool) -> egui::Color32 {
    let [r, g, b] = match (token, dark) {
        (Token::Keyword, true) => [198, 146, 234],
        (Token::Keyword, false) => [125, 50, 180],
        (Token::Text, true) => [160, 215, 130],
        (Token::Text, false) => [40, 120, 40],
        (Token::Number, true) => [247, 170, 110],
        (Token::Number, false) => [170, 80, 20],
        (Token::Comment, true) => [120, 130, 150],
        (Token::Comment, false) => [110, 115, 125],
        (Token::Tag, true) => [110, 190, 255],
        (Token::Tag, false) => [20, 90, 180],
    };
    egui::Color32::from_rgb(r, g, b)
}

fn job(text: &str, language: Language, dark: bool, size: f32) -> LayoutJob {
    let plain = TextFormat {
        font_id: egui::FontId::monospace(size),
        color: if dark {
            egui::Color32::from_rgb(220, 224, 232)
        } else {
            egui::Color32::from_rgb(30, 32, 40)
        },
        ..TextFormat::default()
    };
    let mut job = LayoutJob::default();
    let mut end = 0;
    for (range, token) in syntax::highlight(text, language) {
        job.append(&text[end..range.start], 0.0, plain.clone());
        let mut format = plain.clone();
        format.color = color(token, dark);
        job.append(&text[range.clone()], 0.0, format);
        end = range.end;
    }
    job.append(&text[end..], 0.0, plain);
    job
}

impl App {
    pub fn file(&self) -> Option<&File> {
        self.files.get(self.active)
    }

    fn file_mut(&mut self) -> Option<&mut File> {
        self.files.get_mut(self.active)
    }

    pub fn unsaved(&self) -> bool {
        self.files.iter().any(|f| f.changed)
    }

    pub fn new_file(&mut self) {
        let name = (1..)
            .map(|n| format!("untitled-{n}.txt"))
            .find(|n| self.files.iter().all(|f| f.name != *n))
            .unwrap_or_default();
        self.files.push(File {
            name,
            ..File::default()
        });
        self.active = self.files.len() - 1;
    }

    /// Opens a file in a new tab, or shows the tab that already has it.
    pub fn open_file(&mut self, path: &Path) -> Result<()> {
        let open = self
            .files
            .iter()
            .position(|f| f.path.as_deref() == Some(path));
        match open {
            Some(i) => self.active = i,
            None => {
                self.files.push(File::read(path)?);
                self.active = self.files.len() - 1;
            }
        }
        Ok(())
    }

    pub fn close(&mut self, index: usize) {
        if index < self.files.len() {
            self.files.remove(index);
            if self.active > index || self.active >= self.files.len() {
                self.active = self.active.saturating_sub(1);
            }
        }
        self.closing = None;
    }

    /// Selects the next match after the one last shown.
    pub fn find_next(&mut self) {
        let Some(file) = self.file() else {
            return;
        };
        let all = edit::matches(&file.text, &self.query);
        if all.is_empty() {
            return;
        }
        let at = all[self.found % all.len()];
        let start = file.text[..at].chars().count();
        self.jump = Some((start, start + self.query.chars().count()));
        self.found += 1;
    }

    pub fn replace_all(&mut self) -> usize {
        let (query, replacement) = (self.query.clone(), self.replacement.clone());
        let Some(file) = self.file_mut() else {
            return 0;
        };
        let count = edit::matches(&file.text, &query).len();
        if count > 0 {
            file.text = file.text.replace(&query, &replacement);
            file.changed = true;
        }
        count
    }

    /// Comments or uncomments the lines between two character positions.
    pub fn toggle_comment(&mut self, from: usize, to: usize) {
        let Some(file) = self.file_mut() else {
            return;
        };
        if let Some(mark) = Language::of(&file.name).line_comment() {
            let text = edit::toggle_comment(&file.text, from, to, mark);
            file.changed |= text != file.text;
            file.text = text;
        }
    }

    /// Finishes the word at `cursor` with one from the file. Returns where the
    /// cursor ends up.
    pub fn complete(&mut self, cursor: usize) -> Option<usize> {
        let file = self.file_mut()?;
        let rest = edit::completion(&file.text, cursor)?;
        let byte = file
            .text
            .char_indices()
            .nth(cursor)
            .map_or(file.text.len(), |c| c.0);
        file.text.insert_str(byte, &rest);
        file.changed = true;
        Some(cursor + rest.chars().count())
    }

    /// Copies the line at `cursor` below itself and moves to the copy.
    pub fn duplicate_line(&mut self, cursor: usize) -> Option<usize> {
        let file = self.file_mut()?;
        let (text, cursor) = edit::duplicate_line(&file.text, cursor);
        file.text = text;
        file.changed = true;
        Some(cursor)
    }

    /// Moves the line at `cursor` one place up or down.
    pub fn move_line(&mut self, cursor: usize, down: bool) -> Option<usize> {
        let file = self.file_mut()?;
        let (text, cursor) = edit::move_line(&file.text, cursor, down)?;
        file.text = text;
        file.changed = true;
        Some(cursor)
    }

    pub fn go_to_line(&mut self, line: usize) {
        if let Some(file) = self.file() {
            let start = edit::line_start(&file.text, line);
            self.jump = Some((start, start));
        }
    }

    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        let json = serde_json::to_vec_pretty(&self.files).map_err(|e| Error::msg(e.to_string()))?;
        project.entries.insert(ENTRY.into(), json);
        Ok(project)
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = self.project(&name)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        // Files that live on disk are still pending there.
        for file in self.files.iter_mut().filter(|f| f.path.is_none()) {
            file.changed = false;
        }
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let bytes = project
            .entries
            .get(ENTRY)
            .ok_or_else(|| Error::msg("the project has no files"))?;
        let files: Vec<File> = serde_json::from_slice(bytes)
            .map_err(|e| Error::msg(format!("invalid workspace: {e}")))?;
        *self = Self {
            files,
            project_path: Some(path.to_path_buf()),
            ..Self::default()
        };
        Ok(())
    }

    fn save(&mut self, shell: &mut Shell, ask: bool) {
        let Some(file) = self.file_mut() else {
            return;
        };
        match file.path.clone() {
            Some(path) if !ask => {
                let result = file.write(&path);
                shell.report(result, "File saved");
            }
            _ => {
                let name = file.name.clone();
                shell.save("write", "Save file as…", &name, &[]);
            }
        }
    }

    fn side(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.label(shell.t("Find"));
        let query =
            ui.add(egui::TextEdit::singleline(&mut self.query).desired_width(f32::INFINITY));
        if query.changed() {
            self.found = 0;
        }
        let enter = query.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.horizontal(|ui| {
            if ui.button(shell.t("Next")).clicked() || enter {
                self.find_next();
            }
            let count = self
                .file()
                .map_or(0, |f| edit::matches(&f.text, &self.query).len());
            ui.weak(count.to_string());
        });
        ui.label(shell.t("Replace with"));
        ui.add(egui::TextEdit::singleline(&mut self.replacement).desired_width(f32::INFINITY));
        if ui.button(shell.t("Replace all")).clicked() {
            self.replace_all();
        }
        ui.separator();
        ui.label(shell.t("Go to line"));
        let line = ui.add(egui::TextEdit::singleline(&mut self.goto).desired_width(80.0));
        if line.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            if let Ok(n) = self.goto.trim().parse::<usize>() {
                self.go_to_line(n.saturating_sub(1));
            }
        }
        widgets::slider(
            ui,
            &shell.t("Size"),
            &mut self.font_size,
            10.0..=28.0,
            false,
            |v| format!("{v:.0}"),
        );
        ui.separator();
        ui.label(shell.t("Outline"));
        let outline = self.file().map_or_else(Vec::new, |f| {
            syntax::outline(&f.text, Language::of(&f.name))
        });
        for (line, name) in outline {
            if ui.selectable_label(false, name).clicked() {
                self.go_to_line(line);
            }
        }
    }

    fn tabs(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.horizontal_wrapped(|ui| {
            for i in 0..self.files.len() {
                let file = &self.files[i];
                let mark = if file.changed { " •" } else { "" };
                let label = format!("{}{mark}", file.name);
                if ui.selectable_label(i == self.active, label).clicked() {
                    self.active = i;
                    self.found = 0;
                }
                if i == self.active && ui.small_button("×").clicked() {
                    if self.files[i].changed {
                        self.closing = Some(i);
                    } else {
                        self.close(i);
                        break;
                    }
                }
            }
            if ui.button("+").clicked() {
                self.new_file();
            }
        });
        if let Some(i) = self.closing {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(ui.visuals().warn_fg_color, shell.t("Close without saving?"));
                if ui.button(shell.t("Close")).clicked() {
                    self.close(i);
                }
                if ui.button(shell.t("Cancel")).clicked() {
                    self.closing = None;
                }
            });
        }
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let dark = ui.visuals().dark_mode;
        let size = self.font_size;
        let jump = self.jump.take();
        let Some(file) = self.files.get_mut(self.active) else {
            return;
        };
        let language = Language::of(&file.name);
        let cache = &mut self.cache;
        let mut layouter = |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, _wrap: f32| {
            let text = buffer.as_str();
            let hit = cache.as_ref().is_some_and(|(t, l, d, s, _)| {
                t == text && *l == language && *d == dark && *s == size
            });
            if !hit {
                let colored = job(text, language, dark, size);
                *cache = Some((text.to_owned(), language, dark, size, colored));
            }
            let job = cache.as_ref().map(|c| c.4.clone()).unwrap_or_default();
            // Long lines scroll sideways instead of wrapping, so numbers line up.
            let galley: Arc<egui::Galley> = ui.fonts_mut(|f| f.layout_job(job));
            galley
        };
        let id = egui::Id::unique(("pixel-code", self.active));
        egui::ScrollArea::both()
            .id_salt(id)
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    let lines = file.text.split('\n').count();
                    let numbers: Vec<String> = (1..=lines).map(|n| n.to_string()).collect();
                    let digits = numbers.last().map_or(1, String::len);
                    let numbers: Vec<String> =
                        numbers.iter().map(|n| format!("{n:>digits$}")).collect();
                    ui.add(egui::Label::new(
                        egui::RichText::new(numbers.join("\n"))
                            .font(egui::FontId::monospace(size))
                            .weak(),
                    ));
                    let before = file.text.clone();
                    let mut output = egui::TextEdit::multiline(&mut file.text)
                        .id(id)
                        .code_editor()
                        .frame(egui::Frame::NONE)
                        .desired_width(f32::INFINITY)
                        .desired_rows(30)
                        .layouter(&mut layouter)
                        .show(ui);
                    if output.response.changed() {
                        file.changed = true;
                        if let Some(range) = output.cursor_range {
                            let at = range.primary.index.0;
                            if let Some(indent) = edit::indent_after(&before, &file.text, at) {
                                let byte = file
                                    .text
                                    .char_indices()
                                    .nth(at)
                                    .map_or(file.text.len(), |c| c.0);
                                file.text.insert_str(byte, &indent);
                                let cursor = CCursor::new(at + indent.len());
                                output
                                    .state
                                    .cursor
                                    .set_char_range(Some(CCursorRange::one(cursor)));
                                output.state.clone().store(ui.ctx(), id);
                            }
                        }
                    }
                    if let Some((from, to)) = jump {
                        let range = CCursorRange::two(CCursor::new(from), CCursor::new(to));
                        output.state.cursor.set_char_range(Some(range));
                        output.state.clone().store(ui.ctx(), id);
                        output.response.request_focus();
                        let place = output.galley.pos_from_cursor(CCursor::new(from));
                        ui.scroll_to_rect(
                            place.translate(output.galley_pos.to_vec2()),
                            Some(egui::Align::Center),
                        );
                    }
                });
            });
    }
}

impl PixelApp for App {
    fn info(&self) -> AppInfo {
        INFO
    }

    fn panels(&self) -> Vec<PanelSpec> {
        vec![PanelSpec {
            id: "search",
            title: "Search",
            dock: Dock::Right,
            size: 230.0,
        }]
    }

    fn panel(&mut self, _id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        self.side(ui, shell);
    }

    fn has_toolbar(&self) -> bool {
        false
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        egui::Frame::new()
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                self.tabs(ui, shell);
                ui.separator();
                self.editor(ui);
            });
    }

    fn menus(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.menu_button(shell.t("File"), |ui| {
            if ui.button(shell.t("New file")).clicked() {
                self.new_file();
                ui.close();
            }
            if ui.button(shell.t("Open files…")).clicked() {
                shell.open_many("file", "Open files…", &[]);
                ui.close();
            }
            if ui.button(shell.t("Save file")).clicked() {
                self.save(shell, false);
                ui.close();
            }
            if ui.button(shell.t("Save file as…")).clicked() {
                self.save(shell, true);
                ui.close();
            }
            ui.separator();
            if ui.button(shell.t("Open project…")).clicked() {
                shell.open("open", "Open project…", &["pixel"]);
                ui.close();
            }
            if ui.button(shell.t("Save project…")).clicked() {
                shell.save("save", "Save project…", "code.pixel", &["pixel"]);
                ui.close();
            }
        });
    }

    fn status(&self) -> String {
        self.file().map_or_else(String::new, |f| {
            let ends = if f.crlf { "CRLF" } else { "LF" };
            format!(
                "{} · {} · {ends}",
                Language::of(&f.name).name(),
                f.text.split('\n').count()
            )
        })
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if shell.shortcut(ctx, "file.save", "Ctrl+S") {
            self.save(shell, false);
        }
        // Read directly: general shortcuts stay out of text fields, and the
        // editor is where one types.
        let id = egui::Id::unique(("pixel-code", self.active));
        if !ctx.memory(|m| m.has_focus(id)) {
            return;
        }
        let Some(mut state) = egui::TextEdit::load_state(ctx, id) else {
            return;
        };
        let Some(range) = state.cursor.char_range() else {
            return;
        };
        let at = range.primary.index.0;
        let pressed = |modifiers, key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        if pressed(egui::Modifiers::COMMAND, egui::Key::Slash) {
            self.toggle_comment(at, range.secondary.index.0);
            return;
        }
        // Ctrl on every system: the Mac keeps Cmd+Space for itself.
        let moved = if pressed(egui::Modifiers::CTRL, egui::Key::Space) {
            self.complete(at)
        } else if pressed(egui::Modifiers::COMMAND, egui::Key::D) {
            self.duplicate_line(at)
        } else if pressed(egui::Modifiers::ALT, egui::Key::ArrowUp) {
            self.move_line(at, false)
        } else if pressed(egui::Modifiers::ALT, egui::Key::ArrowDown) {
            self.move_line(at, true)
        } else {
            None
        };
        if let Some(cursor) = moved {
            let cursor = CCursorRange::one(CCursor::new(cursor));
            state.cursor.set_char_range(Some(cursor));
            state.store(ctx, id);
        }
    }

    fn snapshots(&mut self) -> Vec<Project> {
        if !self.unsaved() {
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
            "file" => self.open_file(&path),
            "write" => {
                let result = self.file_mut().map_or(Ok(()), |f| f.write(&path));
                return shell.report(result, "File saved");
            }
            _ => return,
        };
        if let Err(e) = result {
            shell.error(e);
        }
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        let tag = if kind_of(&path) == MediaKind::Project {
            "open"
        } else {
            "file"
        };
        self.file_chosen(tag, path, shell);
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
