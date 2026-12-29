//! PIXEL Video: track based video editing through FFmpeg.

mod preview;

use pixel_core::{timecode, AppInfo, Error, Result};
use pixel_media::editing::Session;
use pixel_media::ffmpeg::{self, ExportSettings};
use pixel_media::timeline::{self, Source, Timeline, Track, TrackKind};
use pixel_media::{audio, kind_of, MediaKind};
use pixel_project::Project;
use pixel_renderer::Raster;
use pixel_ui::icons::{icon_button, Icon};
use pixel_ui::jobs::Job;
use pixel_ui::timeline_view::TimelineView;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use preview::Preview;
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-video.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-video",
    name: "PIXEL Video",
    tagline: "Video editing and post-production.",
    accent: [90, 140, 255],
};

/// How long an image lasts when added; it can be stretched afterwards.
const STILL: f64 = 5.0;
const STILL_LIMIT: f64 = 3600.0;

struct Loading {
    index: usize,
    place: bool,
    job: Job<Result<Source>>,
}

pub struct App {
    pub session: Session,
    view: TimelineView,
    preview: Preview,
    loading: Vec<Loading>,
    exporting: Option<Job<Result<PathBuf>>>,
    project_path: Option<PathBuf>,
    /// Text of the next title.
    title: String,
    pub settings: ExportSettings,
    /// Whether FFmpeg can be run, checked once.
    engine: Option<Job<bool>>,
    ready: Option<bool>,
}

impl Deref for App {
    type Target = Session;

    fn deref(&self) -> &Session {
        &self.session
    }
}

impl DerefMut for App {
    fn deref_mut(&mut self) -> &mut Session {
        &mut self.session
    }
}

fn empty_timeline() -> Timeline {
    Timeline {
        tracks: vec![
            Track::new("Video 1", TrackKind::Video),
            Track::new("Audio 1", TrackKind::Audio),
        ],
    }
}

impl Default for App {
    fn default() -> Self {
        Self {
            session: Session::new(empty_timeline()),
            view: TimelineView::default(),
            preview: Preview::default(),
            loading: Vec::new(),
            exporting: None,
            project_path: None,
            title: "PIXEL".into(),
            settings: ExportSettings::default(),
            engine: None,
            ready: None,
        }
    }
}

/// Reads what the timeline needs from a media file.
fn read(path: PathBuf) -> Result<Source> {
    match kind_of(&path) {
        MediaKind::Image => Ok(Source::new(path, MediaKind::Image, STILL_LIMIT, None)),
        MediaKind::Audio => {
            let sound = audio::decode(&path)?;
            let duration = sound.duration();
            Ok(Source::new(path, MediaKind::Audio, duration, Some(sound)))
        }
        _ => {
            let probe = ffmpeg::probe(&path)?;
            if !probe.has_video || probe.duration <= 0.0 {
                return Err(Error::msg(format!("no video in {}", path.display())));
            }
            let sound = probe
                .has_audio
                .then(|| ffmpeg::decode_audio(&path))
                .transpose()?;
            Ok(Source::new(path, MediaKind::Video, probe.duration, sound))
        }
    }
}

/// Stands for a file that is still being read.
fn placeholder(path: PathBuf) -> Source {
    let kind = kind_of(&path);
    Source::new(path, kind, 0.0, None)
}

/// A full frame, transparent but for the text in its lower part.
fn title_picture(text: &str) -> Raster {
    let (width, height) = (1280, 720);
    let letters = pixel_renderer::text(text, 76.0);
    let mut out = Raster::new(width, height);
    let left = width.saturating_sub(letters.width) / 2;
    let top = (height * 4 / 5).saturating_sub(letters.height / 2);
    // A dark copy behind, a few pixels lower, keeps it readable.
    for (shift, shade) in [(4, 0_u8), (0, 255)] {
        for y in 0..letters.height.min(height) {
            for x in 0..letters.width.min(width) {
                let alpha = letters.pixel(x, y)[3];
                let (x, y) = (left + x + shift, top + y + shift);
                if alpha == 0 || x >= width || y >= height {
                    continue;
                }
                let alpha = if shade == 0 { alpha / 2 } else { alpha };
                let under = out.pixel(x, y);
                let a = f32::from(alpha) / 255.0;
                let value = (f32::from(shade) * a + f32::from(under[0]) * (1.0 - a)) as u8;
                out.set_pixel(x, y, [value, value, value, alpha.max(under[3])]);
            }
        }
    }
    out
}

impl App {
    pub fn busy(&self) -> bool {
        !self.loading.is_empty() || self.exporting.is_some()
    }

    fn load(&mut self, index: usize, path: PathBuf, place: bool) {
        self.loading.push(Loading {
            index,
            place,
            job: Job::spawn(move || read(path)),
        });
    }

    pub fn import(&mut self, path: PathBuf) {
        let index = self.sources.len();
        self.sources.push(placeholder(path.clone()));
        self.load(index, path, true);
    }

    /// Puts a title over the picture at the playhead.
    pub fn add_title(&mut self, folder: &Path, text: &str) -> Result<()> {
        let path = pixel_core::unique_path(&folder.join("title.png"));
        std::fs::create_dir_all(folder)?;
        pixel_media::images::save_png(&title_picture(text), &path)?;
        let index = self.sources.len();
        self.sources
            .push(Source::new(path, MediaKind::Image, STILL_LIMIT, None));
        let start = self.playhead;
        self.edit(|s| {
            let free = |t: &Track| {
                t.name.starts_with("Titles")
                    && !t
                        .clips
                        .iter()
                        .any(|c| c.start < start + STILL && c.end() > start)
            };
            let track = s.timeline.tracks.iter().position(free).unwrap_or_else(|| {
                // Later tracks cover earlier ones.
                let n = 1 + s
                    .timeline
                    .tracks
                    .iter()
                    .filter(|t| t.name.starts_with("Titles"))
                    .count();
                s.timeline
                    .tracks
                    .push(Track::new(format!("Titles {n}"), TrackKind::Video));
                s.timeline.tracks.len() - 1
            });
            if let Some(clip) = s.timeline.append(track, index, STILL) {
                let c = &mut s.timeline.tracks[track].clips[clip];
                c.start = start;
                c.fade_in = 0.4;
                c.fade_out = 0.4;
                s.selected = Some((track, clip));
            }
        });
        Ok(())
    }

    /// Appends a source to the selected track, or to the first one that can hold it.
    fn place(&mut self, index: usize) {
        let Some(source) = self.sources.get(index) else {
            return;
        };
        let kind = source.kind;
        let length = match kind {
            MediaKind::Image => STILL,
            _ => source.duration,
        };
        if length <= 0.0 {
            return;
        }
        let fits = |t: &Track| match t.kind {
            TrackKind::Video => kind != MediaKind::Audio,
            TrackKind::Audio => kind == MediaKind::Audio,
        };
        let tracks = &self.timeline.tracks;
        let target = Some(self.track)
            .filter(|&i| tracks.get(i).is_some_and(fits))
            .or_else(|| tracks.iter().position(fits));
        if let Some(track) = target {
            self.edit(|s| {
                if let Some(clip) = s.timeline.append(track, index, length) {
                    s.selected = Some((track, clip));
                }
            });
        }
    }

    pub fn poll(&mut self, shell: &mut Shell) {
        let mut i = 0;
        while i < self.loading.len() {
            let Some(outcome) = self.loading[i].job.poll() else {
                i += 1;
                continue;
            };
            let loading = self.loading.remove(i);
            match outcome {
                Some(Ok(source)) => {
                    self.sources[loading.index] = source;
                    if loading.place {
                        self.place(loading.index);
                    }
                    self.refresh_voices();
                }
                Some(Err(e)) => shell.error(e),
                None => shell.error("could not read the file"),
            }
        }
        if let Some(outcome) = self.exporting.as_ref().and_then(Job::poll) {
            self.exporting = None;
            match outcome {
                Some(Ok(path)) => {
                    shell.exported(&path);
                    shell.info(shell.t("Video exported"));
                }
                Some(Err(e)) => shell.error(e),
                None => shell.error("the export stopped unexpectedly"),
            }
        }
    }

    /// What saving under `name` would write.
    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        timeline::store(&mut project, &self.timeline, &self.sources)?;
        Ok(project)
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = self.project(&name)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.mark_saved();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let (timeline, media) = timeline::restore(&project)?;
        self.session = Session::new(timeline);
        self.loading.clear();
        self.preview = Preview::default();
        self.project_path = Some(path.to_path_buf());
        for (index, path) in media.into_iter().enumerate() {
            self.sources.push(placeholder(path.clone()));
            self.load(index, path, false);
        }
        Ok(())
    }

    pub fn export(&mut self, path: &Path, shell: &mut Shell) {
        if self.timeline.duration() <= 0.0 {
            shell.error(shell.t("There is nothing to export"));
            return;
        }
        let path = path.with_extension("mp4");
        let (timeline, sources, settings) =
            (self.timeline.clone(), self.sources.clone(), self.settings);
        self.exporting = Some(Job::spawn(move || {
            ffmpeg::export(&timeline, &sources, settings, &path)?;
            Ok(path)
        }));
    }

    fn save(&mut self, shell: &mut Shell, ask: bool) {
        match self.project_path.clone() {
            Some(path) if !ask => {
                let result = self.save_project(&path);
                shell.report(result, "Project saved");
            }
            _ => shell.save("save", "Save project…", "video.pixel", &["pixel"]),
        }
    }

    fn import_dialog(shell: &mut Shell) {
        shell.open_many("import", "Import media…", &[]);
    }

    fn media_panel(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if widgets::primary_button(ui, &shell.t("Import media…")).clicked() {
            Self::import_dialog(shell);
        }
        let mut add = None;
        for (i, source) in self.session.sources.iter().enumerate() {
            ui.horizontal(|ui| {
                if icon_button(ui, Icon::Plus, &shell.t("Add to timeline"), false).clicked() {
                    add = Some(i);
                }
                if self.loading.iter().any(|l| l.index == i) {
                    ui.spinner();
                }
                ui.label(&source.name);
            });
        }
        if let Some(i) = add {
            self.place(i);
        }
        ui.separator();
        ui.add(egui::TextEdit::multiline(&mut self.title).desired_rows(2));
        if ui.button(shell.t("Add title")).clicked() && !self.title.trim().is_empty() {
            let folder = pixel_platform::user_dir().join("PIXEL titles");
            let text = self.title.clone();
            if let Err(e) = self.add_title(&folder, &text) {
                shell.error(e);
            }
        }
    }

    fn settings_panel(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let session = &mut self.session;
        if let Some(track) = session.timeline.tracks.get_mut(session.track) {
            ui.label(track.name.as_str());
            ui.horizontal(|ui| {
                ui.toggle_value(&mut track.mute, shell.t("Mute"));
                ui.toggle_value(&mut track.solo, shell.t("Solo"));
            });
            widgets::slider(
                ui,
                &shell.t("Volume"),
                &mut track.gain,
                0.0..=2.0,
                false,
                |v| format!("{:.0}%", v * 100.0),
            );
            widgets::slider(
                ui,
                &shell.t("Balance"),
                &mut track.pan,
                -1.0..=1.0,
                false,
                |v| format!("{:+.0}", v * 100.0),
            );
        }
        session.refresh_voices();
        self.view.clip_properties(ui, session, shell);
        ui.horizontal_wrapped(|ui| {
            for (kind, label) in [
                (TrackKind::Video, "Add video track"),
                (TrackKind::Audio, "Add audio track"),
            ] {
                if ui.button(shell.t(label)).clicked() {
                    session.edit(|s| {
                        let same = s.timeline.tracks.iter().filter(|t| t.kind == kind).count();
                        let name = format!("{kind:?} {}", same + 1);
                        s.timeline.tracks.push(Track::new(name, kind));
                        s.track = s.timeline.tracks.len() - 1;
                    });
                }
            }
        });
        ui.separator();
        widgets::title(ui, &shell.t("Export"));
        ui.horizontal_wrapped(|ui| {
            for (width, height, label) in [
                (854, 480, "480p"),
                (1280, 720, "720p"),
                (1920, 1080, "1080p"),
                (1080, 1920, "9:16"),
            ] {
                let selected = (self.settings.width, self.settings.height) == (width, height);
                if ui.selectable_label(selected, label).clicked() {
                    self.settings.width = width;
                    self.settings.height = height;
                }
            }
        });
        if self.exporting.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(shell.t("Exporting…"));
            });
        } else if widgets::primary_button(ui, &shell.t("Export video…")).clicked() {
            shell.save("export", "Export video…", "video.mp4", &["mp4"]);
        }
    }

    fn monitor(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let height = (ui.available_height() * 0.55).max(140.0);
        let (area, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), height),
            egui::Sense::hover(),
        );
        let ratio = preview::WIDTH as f32 / preview::HEIGHT as f32;
        let width = (area.width() - 24.0).min((area.height() - 8.0) * ratio);
        let screen = egui::Rect::from_center_size(area.center(), egui::vec2(width, width / ratio));
        ui.painter().rect_filled(screen, 12.0, egui::Color32::BLACK);
        for (texture, level) in self.preview.pictures(&self.session) {
            // Pictures keep their shape inside the screen.
            let size = texture.resolution_vec2();
            let scale = (screen.width() / size.x).min(screen.height() / size.y);
            let place = egui::Rect::from_center_size(screen.center(), size * scale);
            egui::Image::new(&texture)
                .tint(egui::Color32::WHITE.gamma_multiply(level))
                .paint_at(ui, place);
        }
        let message = if self.ready == Some(false) {
            Some(if cfg!(target_os = "ios") {
                "PIXEL Video is not available on iOS."
            } else {
                "PIXEL Video needs FFmpeg installed."
            })
        } else {
            None
        };
        if let Some(message) = message {
            ui.painter().text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                shell.t(message),
                egui::TextStyle::Body.resolve(ui.style()),
                egui::Color32::WHITE,
            );
        } else if self.sources.is_empty() {
            let button = egui::Rect::from_center_size(screen.center(), egui::vec2(180.0, 36.0));
            let text = egui::RichText::new(shell.t("Import media…"));
            if ui.put(button, egui::Button::new(text)).clicked() {
                Self::import_dialog(shell);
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
            panel("media", "Media", Dock::Left, 220.0),
            panel("settings", "Properties", Dock::Right, 240.0),
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "media" => self.media_panel(ui, shell),
            _ => self.settings_panel(ui, shell),
        }
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        // Room for the floating toolbar.
        ui.add_space(64.0);
        self.monitor(ui, shell);
        ui.add_space(6.0);
        self.view.show(ui, &mut self.session);
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let (icon, label) = if self.playing() {
            (Icon::Pause, "Pause")
        } else {
            (Icon::Play, "Play")
        };
        if icon_button(ui, icon, &shell.t(label), self.playing()).clicked() {
            if let Some(problem) = self.toggle_play() {
                shell.error(problem);
            }
        }
        if icon_button(ui, Icon::Stop, &shell.t("Stop"), false).clicked() {
            self.stop();
        }
        ui.add_sized([58.0, 20.0], egui::Label::new(timecode(self.playhead)));
        ui.separator();
        ui.add_enabled_ui(self.selected.is_some(), |ui| {
            if icon_button(ui, Icon::Scissors, &shell.t("Split"), false).clicked() {
                self.split();
            }
            if icon_button(ui, Icon::Copy, &shell.t("Duplicate"), false).clicked() {
                self.duplicate();
            }
            if icon_button(ui, Icon::Trash, &shell.t("Delete"), false).clicked() {
                self.delete();
            }
        });
        ui.separator();
        ui.add_enabled_ui(self.can_undo(), |ui| {
            if icon_button(ui, Icon::Undo, &shell.t("Undo"), false).clicked() {
                self.undo();
            }
        });
        ui.add_enabled_ui(self.can_redo(), |ui| {
            if icon_button(ui, Icon::Redo, &shell.t("Redo"), false).clicked() {
                self.redo();
            }
        });
        // Narrow screens keep the toolbar on one row; zoom is left out there.
        if ui.ctx().content_rect().width() >= 600.0 {
            if icon_button(ui, Icon::Minus, &shell.t("Zoom out"), false).clicked() {
                self.view.zoom(1.0 / 1.4);
            }
            if icon_button(ui, Icon::Plus, &shell.t("Zoom in"), false).clicked() {
                self.view.zoom(1.4);
            }
        }
    }

    fn menus(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.menu_button(shell.t("File"), |ui| {
            if ui.button(shell.t("New")).clicked() {
                *self = App {
                    ready: self.ready,
                    ..App::default()
                };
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
            ui.separator();
            if ui.button(shell.t("Import media…")).clicked() {
                Self::import_dialog(shell);
                ui.close();
            }
            if ui.button(shell.t("Export video…")).clicked() {
                shell.save("export", "Export video…", "video.mp4", &["mp4"]);
                ui.close();
            }
        });
    }

    fn status(&self) -> String {
        let name = self
            .project_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(|| "untitled".into(), |n| n.to_string_lossy().into_owned());
        let mark = if self.unsaved() { " •" } else { "" };
        format!("{name}{mark}  |  {}", timecode(self.timeline.duration()))
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if self.ready.is_none() {
            let engine = self
                .engine
                .get_or_insert_with(|| Job::spawn(ffmpeg::available));
            match engine.poll() {
                None => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
                Some(found) => self.ready = Some(found.unwrap_or(false)),
            }
        }
        self.poll(shell);
        if self.tick() {
            ctx.request_repaint();
        }
        if self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        self.preview.update(ctx, &self.session);
        if shell.shortcut(ctx, "transport.play", "Space") {
            if let Some(problem) = self.toggle_play() {
                shell.error(problem);
            }
        }
        if shell.shortcut(ctx, "edit.split", "S") {
            self.split();
        }
        if shell.shortcut(ctx, "edit.delete", "Delete") {
            self.delete();
        }
        if shell.shortcut(ctx, "edit.redo", "Ctrl+Shift+Z") {
            self.redo();
        }
        if shell.shortcut(ctx, "edit.undo", "Ctrl+Z") {
            self.undo();
        }
        if shell.shortcut(ctx, "file.save", "Ctrl+S") {
            self.save(shell, false);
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
        match tag {
            "open" => {
                if let Err(e) = self.open_project(&path) {
                    shell.error(e);
                }
            }
            "save" => {
                let result = self.save_project(&path);
                shell.report(result, "Project saved");
            }
            "import" => self.file_dropped(path, shell),
            "export" => self.export(&path, shell),
            _ => {}
        }
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        match kind_of(&path) {
            MediaKind::Project => self.file_chosen("open", path, shell),
            MediaKind::Audio | MediaKind::Image | MediaKind::Video => self.import(path),
            MediaKind::Other => shell.error(format!("Unsupported file: {}", path.display())),
        }
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
