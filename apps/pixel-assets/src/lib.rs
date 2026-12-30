//! PIXEL Assets: the library of images, audio and projects.

mod grid;
pub mod library;

use library::{Item, Library, Meta};
use pixel_core::{human_size, AppInfo, Result};
use pixel_media::playback::Transport;
use pixel_media::{audio, images, MediaKind};
use pixel_renderer::Raster;
use pixel_ui::icons::{icon_button, Icon};
use pixel_ui::jobs::Job;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-assets.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-assets",
    name: "PIXEL Assets",
    tagline: "Asset and project management.",
    accent: [255, 194, 61],
};

/// Thumbnails decoded at the same time.
const WORKERS: usize = 3;
const THUMB: u32 = 192;

#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    All,
    Kind(MediaKind),
    Favorites,
    Tag(String),
    /// Files whose content is in the library more than once.
    Duplicates,
}

/// The order of what is shown. Folders always come first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Name,
    /// Largest first.
    Size,
    /// By file extension.
    Type,
}

enum Thumb {
    Loading(Job<Option<Raster>>),
    Ready(egui::TextureHandle),
    None,
}

pub struct App {
    pub library: Library,
    pub folder: PathBuf,
    pub selected: Option<PathBuf>,
    pub query: String,
    pub filter: Filter,
    pub sort: Sort,
    /// Set by the Hub: files can be opened in the other applications.
    pub can_open: bool,
    /// A file the user asked to open elsewhere; the Hub takes it.
    pub send: Option<PathBuf>,
    name_field: String,
    tag_field: String,
    folder_field: Option<String>,
    confirm_delete: Option<PathBuf>,
    thumbs: HashMap<PathBuf, Thumb>,
    preview: Option<(Job<Result<audio::AudioBuffer>>, PathBuf)>,
    /// The files that have a twin, from the last search for them.
    duplicates: HashSet<PathBuf>,
    searching: Option<Job<HashSet<PathBuf>>>,
    playing: Option<(Transport, f64)>,
}

impl Default for App {
    fn default() -> Self {
        Self::at(pixel_platform::config_dir().join("library"))
    }
}

impl App {
    pub fn at(root: PathBuf) -> Self {
        Self {
            folder: root.clone(),
            library: Library::open(root),
            selected: None,
            query: String::new(),
            filter: Filter::All,
            sort: Sort::default(),
            can_open: false,
            send: None,
            name_field: String::new(),
            tag_field: String::new(),
            folder_field: None,
            confirm_delete: None,
            thumbs: HashMap::new(),
            preview: None,
            duplicates: HashSet::new(),
            searching: None,
            playing: None,
        }
    }

    /// The entries to show. Searching and filtering look through the whole library.
    pub fn visible(&self) -> Vec<Item> {
        let query = self.query.trim().to_lowercase();
        let deep = !query.is_empty() || self.filter != Filter::All;
        let folder = if deep {
            &self.library.root
        } else {
            &self.folder
        };
        let mut items: Vec<Item> = self
            .library
            .list(folder, deep)
            .into_iter()
            .filter(|item| {
                let meta = self.library.meta(&item.path);
                let matches_filter = match &self.filter {
                    Filter::All => true,
                    Filter::Kind(k) => !item.folder && item.kind == *k,
                    Filter::Favorites => meta.favorite,
                    Filter::Tag(t) => meta.tags.contains(t),
                    Filter::Duplicates => self.duplicates.contains(&item.path),
                };
                let matches_query = query.is_empty()
                    || item.name.to_lowercase().contains(&query)
                    || meta.tags.iter().any(|t| t.to_lowercase().contains(&query));
                matches_filter && matches_query
            })
            .collect();
        items.sort_by_cached_key(|item| {
            let kind = item
                .path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase());
            // Twins stay side by side.
            let sort = if self.filter == Filter::Duplicates {
                Sort::Size
            } else {
                self.sort
            };
            let group = match sort {
                Sort::Name => (0, None),
                Sort::Size => (u64::MAX - item.size, None),
                Sort::Type => (0, kind),
            };
            (!item.folder, group, item.name.to_lowercase())
        });
        items
    }

    /// Looks for repeated files in the background and shows them.
    pub fn find_duplicates(&mut self) {
        self.filter = Filter::Duplicates;
        let items = self.library.list(&self.library.root, true);
        self.searching = Some(Job::spawn(move || library::duplicates(&items)));
    }

    pub fn searching(&self) -> bool {
        self.searching.is_some()
    }

    pub fn select(&mut self, path: &Path) {
        self.selected = Some(path.to_path_buf());
        self.name_field = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.playing = None;
        self.preview = None;
    }

    pub fn import(&mut self, file: &Path) -> Result<PathBuf> {
        let added = self.library.import(file, &self.folder)?;
        self.select(&added);
        Ok(added)
    }

    pub(crate) fn thumbnail(
        &mut self,
        ctx: &egui::Context,
        item: &Item,
    ) -> Option<egui::TextureHandle> {
        if item.folder || item.kind != MediaKind::Image {
            return None;
        }
        let loading = self
            .thumbs
            .values()
            .filter(|t| matches!(t, Thumb::Loading(_)))
            .count();
        if !self.thumbs.contains_key(&item.path) && loading < WORKERS {
            let path = item.path.clone();
            let job = Job::spawn(move || images::thumbnail(&path, THUMB).ok());
            self.thumbs.insert(item.path.clone(), Thumb::Loading(job));
        }
        let thumb = self.thumbs.get_mut(&item.path)?;
        if let Thumb::Loading(job) = thumb {
            match job.poll() {
                None => ctx.request_repaint_after(std::time::Duration::from_millis(60)),
                Some(Some(Some(image))) => {
                    let name = item.path.to_string_lossy();
                    *thumb = Thumb::Ready(pixel_ui::media::texture(ctx, &name, &image));
                }
                _ => *thumb = Thumb::None,
            }
        }
        match thumb {
            Thumb::Ready(texture) => Some(texture.clone()),
            _ => None,
        }
    }

    fn play(&mut self, path: &Path) {
        if self.playing.take().is_some() {
            return;
        }
        let file = path.to_path_buf();
        let job = Job::spawn(move || audio::decode(&file));
        self.preview = Some((job, path.to_path_buf()));
    }

    fn poll_audio(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if let Some((job, _)) = &self.preview {
            match job.poll() {
                None => ctx.request_repaint_after(std::time::Duration::from_millis(80)),
                Some(outcome) => {
                    self.preview = None;
                    match outcome {
                        Some(Ok(buffer)) => {
                            let end = buffer.duration();
                            let voice = audio::Voice {
                                buffer,
                                start: 0.0,
                                from: 0.0,
                                to: end,
                                gain: 1.0,
                                fade_in: 0.0,
                                fade_out: 0.0,
                                pan: 0.0,
                                speed: 1.0,
                            };
                            let (transport, problem) = Transport::start(vec![voice], 0.0);
                            if let Some(problem) = problem {
                                shell.error(problem);
                            }
                            self.playing = Some((transport, end));
                        }
                        Some(Err(e)) => shell.error(e),
                        None => shell.error("could not read the audio file"),
                    }
                }
            }
        }
        if let Some((transport, end)) = &self.playing {
            if transport.position() >= *end {
                self.playing = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
    }

    fn details(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let Some(path) = self.selected.clone().filter(|p| p.exists()) else {
            ui.weak(shell.t("Select an item to see its details."));
            return;
        };
        let folder = path.is_dir();
        let kind = pixel_media::kind_of(&path);
        let item = Item {
            name: self.name_field.clone(),
            size: std::fs::metadata(&path).map_or(0, |m| m.len()),
            path: path.clone(),
            folder,
            kind,
        };
        if let Some(texture) = self.thumbnail(ui.ctx(), &item) {
            let size = texture.resolution_vec2();
            let scale = (ui.available_width() / size.x).min(180.0 / size.y);
            ui.add(egui::Image::new((texture.id(), size * scale)).corner_radius(10));
        }
        let response = ui.add(
            egui::TextEdit::singleline(&mut self.name_field)
                .margin(egui::Margin::symmetric(10, 6))
                .desired_width(f32::INFINITY),
        );
        if response.lost_focus() {
            match self.library.rename(&path, &self.name_field.clone()) {
                Ok(new) => self.selected = Some(new),
                Err(e) => {
                    shell.error(e);
                    self.select(&path);
                }
            }
            return;
        }
        if !folder {
            let what = shell.t(kind.label());
            ui.weak(format!("{what} · {}", human_size(item.size)));
        }
        let mut meta: Meta = self.library.meta(&path);
        let before = meta.clone();
        ui.horizontal(|ui| {
            let icon = if meta.favorite {
                Icon::StarFilled
            } else {
                Icon::Star
            };
            if icon_button(ui, icon, &shell.t("Favorite"), false).clicked() {
                meta.favorite = !meta.favorite;
            }
            if kind == MediaKind::Audio {
                let (icon, label) = if self.playing.is_some() {
                    (Icon::Stop, "Stop")
                } else {
                    (Icon::Play, "Play")
                };
                if icon_button(ui, icon, &shell.t(label), false).clicked() {
                    self.play(&path);
                }
            }
            if icon_button(ui, Icon::Trash, &shell.t("Delete"), false).clicked() {
                self.confirm_delete = Some(path.clone());
            }
        });
        ui.horizontal_wrapped(|ui| {
            let mut remove = None;
            for (i, tag) in meta.tags.iter().enumerate() {
                if ui.button(format!("{tag}  ×")).clicked() {
                    remove = Some(i);
                }
            }
            if let Some(i) = remove {
                meta.tags.remove(i);
            }
        });
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.tag_field)
                .hint_text(shell.t("Add tag"))
                .margin(egui::Margin::symmetric(10, 6))
                .desired_width(f32::INFINITY),
        );
        if field.lost_focus() {
            let tag = std::mem::take(&mut self.tag_field).trim().to_owned();
            if !tag.is_empty() && !meta.tags.contains(&tag) {
                meta.tags.push(tag);
            }
        }
        if meta != before {
            let result = self.library.set_meta(&path, meta);
            if let Err(e) = result {
                shell.error(e);
            }
        }
        if folder {
            return;
        }
        let openable = matches!(
            kind,
            MediaKind::Image | MediaKind::Audio | MediaKind::Project
        );
        if self.can_open && openable {
            let target = match kind {
                MediaKind::Audio => "Open in PIXEL Audio",
                MediaKind::Image => "Open in PIXEL Draw",
                _ => "Open project…",
            };
            if widgets::primary_button(ui, &shell.t(target)).clicked() {
                self.playing = None;
                self.send = Some(path.clone());
            }
        }
        if ui.button(shell.t("Export a copy…")).clicked() {
            shell.save("export", "Export a copy…", &item.name, &[]);
        }
    }

    fn categories(&mut self, ui: &mut egui::Ui, shell: &Shell) {
        let mut choices = vec![
            (Filter::All, shell.t("All")),
            (Filter::Kind(MediaKind::Image), shell.t("Images")),
            (Filter::Kind(MediaKind::Audio), shell.t("Audio")),
            (Filter::Kind(MediaKind::Video), shell.t("Video")),
            (Filter::Kind(MediaKind::Project), shell.t("Projects")),
            (Filter::Favorites, shell.t("Favorites")),
            (Filter::Duplicates, shell.t("Duplicates")),
        ];
        choices.extend(
            self.library
                .tags()
                .into_iter()
                .map(|t| (Filter::Tag(t.clone()), format!("#{t}"))),
        );
        for (filter, label) in choices {
            let selected = self.filter == filter;
            let button = egui::Button::selectable(selected, label).min_size(egui::vec2(
                ui.available_width(),
                ui.spacing().interact_size.y,
            ));
            if ui.add(button).clicked() {
                if filter == Filter::Duplicates {
                    self.find_duplicates();
                } else {
                    self.filter = filter;
                }
            }
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if let Some(name) = &mut self.folder_field {
            let mut done = None;
            egui::Modal::new(egui::Id::unique("pixel-assets-folder")).show(ctx, |ui| {
                ui.heading(shell.t("New folder"));
                ui.text_edit_singleline(name).request_focus();
                ui.horizontal(|ui| {
                    if ui.button(shell.t("Cancel")).clicked() {
                        done = Some(false);
                    }
                    if widgets::primary_button(ui, &shell.t("Create")).clicked() {
                        done = Some(true);
                    }
                });
            });
            if let Some(create) = done {
                let name = self.folder_field.take().unwrap_or_default();
                if create {
                    if let Err(e) = self.library.new_folder(&self.folder, &name) {
                        shell.error(e);
                    }
                }
            }
        }
        if let Some(path) = self.confirm_delete.clone() {
            let mut done = None;
            egui::Modal::new(egui::Id::unique("pixel-assets-delete")).show(ctx, |ui| {
                ui.heading(shell.t("Delete for good?"));
                ui.label(path.file_name().unwrap_or_default().to_string_lossy());
                ui.horizontal(|ui| {
                    if ui.button(shell.t("Cancel")).clicked() {
                        done = Some(false);
                    }
                    if ui.button(shell.t("Delete")).clicked() {
                        done = Some(true);
                    }
                });
            });
            if let Some(delete) = done {
                self.confirm_delete = None;
                if delete {
                    self.playing = None;
                    self.selected = None;
                    if let Err(e) = self.library.delete(&path) {
                        shell.error(e);
                    }
                    self.thumbs.clear();
                }
            }
        }
    }
}

impl PixelApp for App {
    fn info(&self) -> AppInfo {
        INFO
    }

    fn panels(&self) -> Vec<PanelSpec> {
        let panel = |id, title, dock, size| PanelSpec {
            id,
            title,
            dock,
            size,
        };
        vec![
            panel("categories", "Categories", Dock::Left, 200.0),
            panel("details", "Metadata", Dock::Right, 260.0),
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "categories" => self.categories(ui, shell),
            _ => self.details(ui, shell),
        }
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        grid::show(self, ui, shell);
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if icon_button(ui, Icon::Import, &shell.t("Import files…"), false).clicked() {
            shell.open_many("import", "Import files…", &[]);
        }
        if icon_button(ui, Icon::Folder, &shell.t("New folder"), false).clicked() {
            self.folder_field = Some(String::new());
        }
    }

    fn status(&self) -> String {
        self.library.root.display().to_string()
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if let Some(found) = self.searching.as_ref().and_then(Job::poll) {
            self.searching = None;
            self.duplicates = found.unwrap_or_default();
        }
        if self.searching.is_some() {
            ctx.request_repaint();
        }
        self.poll_audio(ctx, shell);
        self.dialogs(ctx, shell);
    }

    fn file_chosen(&mut self, tag: &str, path: PathBuf, shell: &mut Shell) {
        match tag {
            "import" => {
                if let Err(e) = self.import(&path) {
                    shell.error(e);
                }
            }
            "export" => {
                if let Some(source) = self.selected.clone().filter(|s| *s != path) {
                    let result = std::fs::copy(source, &path).map(|_| ());
                    shell.report(result, "Copy exported");
                }
            }
            _ => {}
        }
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        if path.is_file() {
            self.file_chosen("import", path, shell);
        }
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
