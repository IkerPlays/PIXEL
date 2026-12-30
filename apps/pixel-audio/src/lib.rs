//! PIXEL Audio: multitrack audio editing.

use pixel_core::{timecode, AppInfo, Error, Result};
use pixel_media::capture;
use pixel_media::editing::Session;
use pixel_media::timeline::{self, Source, Timeline, Track, TrackKind};
use pixel_media::{audio, audio::AudioBuffer, ffmpeg};
use pixel_media::{kind_of, MediaKind, AUDIO_EXTENSIONS};
use pixel_project::Project;
use pixel_ui::icons::{icon_button, Icon};
use pixel_ui::jobs::Job;
use pixel_ui::timeline_view::TimelineView;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-audio.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-audio",
    name: "PIXEL Audio",
    tagline: "Audio editing and production.",
    accent: [47, 208, 138],
};

/// A file being decoded in the background.
struct Loading {
    index: usize,
    /// Add a clip once decoded (imports do, opening a project does not).
    place: bool,
    job: Job<Result<Source>>,
}

/// Export formats that go through FFmpeg.
const COMPRESSED: [&str; 3] = ["mp3", "flac", "ogg"];

pub struct App {
    pub session: Session,
    view: TimelineView,
    loading: Vec<Loading>,
    exporting: Option<Job<Result<PathBuf>>>,
    project_path: Option<PathBuf>,
    /// The microphone being recorded and the file it goes to.
    recording: Option<(capture::Session, PathBuf)>,
    /// The device to record from; empty means the usual microphone.
    pub device: String,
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

fn new_track(number: usize) -> Track {
    Track::new(format!("Track {number}"), TrackKind::Audio)
}

fn empty_timeline() -> Timeline {
    Timeline {
        tracks: vec![new_track(1), new_track(2)],
    }
}

impl Default for App {
    fn default() -> Self {
        Self {
            session: Session::new(empty_timeline()),
            view: TimelineView::default(),
            loading: Vec::new(),
            exporting: None,
            project_path: None,
            recording: None,
            device: String::new(),
        }
    }
}

fn decode(path: PathBuf) -> Result<Source> {
    let buffer: AudioBuffer = audio::decode(&path)?;
    Ok(Source::new(
        path,
        MediaKind::Audio,
        buffer.duration(),
        Some(buffer),
    ))
}

fn placeholder(path: PathBuf) -> Source {
    Source::new(path, MediaKind::Audio, 0.0, None)
}

impl App {
    pub fn busy(&self) -> bool {
        !self.loading.is_empty() || self.exporting.is_some()
    }

    pub fn import(&mut self, path: PathBuf) {
        let index = self.sources.len();
        self.sources.push(placeholder(path.clone()));
        self.loading.push(Loading {
            index,
            place: true,
            job: Job::spawn(move || decode(path)),
        });
    }

    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    /// Records the microphone into a WAV file until [`Self::stop_recording`].
    pub fn record(&mut self, path: &Path) -> Result<()> {
        let system = capture::System::current()
            .ok_or_else(|| Error::msg("recording is not available on this system"))?;
        let device = match self.device.trim() {
            "" => system.default_microphone(),
            device => device,
        };
        let path = path.with_extension("wav");
        // Recording over a sound in use would change the tracks that play it.
        if self.sources.iter().any(|s| s.path == path) {
            return Err(Error::msg(
                "that file is already in the project; choose another name",
            ));
        }
        self.recording = Some((capture::record_sound(device, &path)?, path));
        Ok(())
    }

    pub fn stop_recording(&mut self) {
        if let Some((capture, _)) = &mut self.recording {
            capture.stop();
        }
    }

    /// Takes in the files that finished decoding and the finished export.
    pub fn poll(&mut self, shell: &mut Shell) {
        // A finished recording goes onto the current track like any import.
        if let Some(outcome) = self.recording.as_mut().and_then(|(c, _)| c.poll()) {
            let path = self.recording.take().map(|(_, path)| path);
            match (outcome, path) {
                (Ok(()), Some(path)) => self.import(path),
                (Err(e), _) => shell.error(e),
                _ => {}
            }
        }
        let mut i = 0;
        while i < self.loading.len() {
            let Some(outcome) = self.loading[i].job.poll() else {
                i += 1;
                continue;
            };
            let loading = self.loading.remove(i);
            match outcome {
                Some(Ok(source)) => {
                    let duration = source.duration;
                    self.sources[loading.index] = source;
                    if loading.place {
                        let track = self.track;
                        self.edit(|s| {
                            if let Some(clip) = s.timeline.append(track, loading.index, duration) {
                                s.selected = Some((track, clip));
                            }
                        });
                    }
                    self.refresh_voices();
                }
                Some(Err(e)) => shell.error(e),
                None => shell.error("could not read the audio file"),
            }
        }
        if let Some(outcome) = self.exporting.as_ref().and_then(Job::poll) {
            self.exporting = None;
            match outcome {
                Some(Ok(path)) => {
                    shell.exported(&path);
                    shell.info(shell.t("Audio exported"));
                }
                Some(Err(e)) => shell.error(e),
                None => shell.error("the export stopped unexpectedly"),
            }
        }
    }

    pub fn toggle_play(&mut self, shell: &mut Shell) {
        if let Some(problem) = self.session.toggle_play() {
            shell.error(problem);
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
        self.project_path = Some(path.to_path_buf());
        for (index, path) in media.into_iter().enumerate() {
            self.sources.push(placeholder(path.clone()));
            self.loading.push(Loading {
                index,
                place: false,
                job: Job::spawn(move || decode(path)),
            });
        }
        Ok(())
    }

    /// Mixes everything down in the background. WAV is written directly; MP3, FLAC
    /// and Ogg are converted with FFmpeg.
    pub fn export(&mut self, path: &Path, shell: &mut Shell) {
        let voices = self.timeline.voices(&self.sources);
        if voices.is_empty() {
            shell.error(shell.t("There is nothing to export"));
            return;
        }
        let extension = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .filter(|e| COMPRESSED.contains(&e.as_str()));
        let path = path.with_extension(extension.as_deref().unwrap_or("wav"));
        self.exporting = Some(Job::spawn(move || {
            let mix = audio::mixdown(&voices, 44_100);
            if extension.is_none() {
                audio::save_wav(&mix, &path)?;
                return Ok(path);
            }
            let name = format!("pixel-mix-{}.wav", std::process::id());
            let wav = std::env::temp_dir().join(name);
            let result = audio::save_wav(&mix, &wav).and_then(|()| ffmpeg::convert(&wav, &path));
            let _ = std::fs::remove_file(&wav);
            result.map(|()| path)
        }));
    }

    fn save(&mut self, shell: &mut Shell, ask: bool) {
        match self.project_path.clone() {
            Some(path) if !ask => {
                let result = self.save_project(&path);
                shell.report(result, "Project saved");
            }
            _ => shell.save("save", "Save project…", "audio.pixel", &["pixel"]),
        }
    }

    fn mixer_panel(&mut self, ui: &mut egui::Ui, shell: &Shell) {
        self.view.clip_properties(ui, &mut self.session, shell);
        let mut remove = None;
        let count = self.timeline.tracks.len();
        let session = &mut self.session;
        for (i, track) in session.timeline.tracks.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(session.track == i, track.name.as_str())
                        .clicked()
                    {
                        session.track = i;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if count > 1
                            && icon_button(ui, Icon::Trash, &shell.t("Delete"), false).clicked()
                        {
                            remove = Some(i);
                        }
                        ui.toggle_value(&mut track.solo, "S")
                            .on_hover_text(shell.t("Solo"));
                        ui.toggle_value(&mut track.mute, "M")
                            .on_hover_text(shell.t("Mute"));
                    });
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
            });
        }
        if let Some(i) = remove {
            self.edit(|app| {
                app.timeline.tracks.remove(i);
                app.selected = None;
                app.track = app.track.min(app.timeline.tracks.len() - 1);
            });
        }
        if ui.button(shell.t("Add track")).clicked() {
            self.edit(|app| {
                let number = app.timeline.tracks.len() + 1;
                app.timeline.tracks.push(new_track(number));
                app.track = number - 1;
            });
        }
        // Volume, mute and solo act on playback at once.
        self.refresh_voices();
    }

    fn media_panel(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if widgets::primary_button(ui, &shell.t("Import audio…")).clicked() {
            shell.open_many("import", "Import audio…", AUDIO_EXTENSIONS);
        }
        if capture::System::current().is_some() {
            if let Some((capture, _)) = &self.recording {
                let time = timecode(capture.stats().seconds);
                ui.colored_label(ui.visuals().error_fg_color, format!("● {time}"));
                if ui.button(shell.t("Stop recording")).clicked() {
                    self.stop_recording();
                }
            } else {
                if ui.button(shell.t("Record microphone…")).clicked() {
                    shell.save("record", "Record microphone…", "recording.wav", &["wav"]);
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.device)
                        .hint_text(shell.t("Device"))
                        .desired_width(f32::INFINITY),
                );
                pixel_ui::media::pick_device(
                    ui,
                    &shell.t("Devices"),
                    &shell.t("No devices found"),
                    capture::DeviceKind::Sound,
                    &mut self.device,
                );
            }
        }
        let mut add = None;
        for (i, source) in self.session.sources.iter().enumerate() {
            ui.horizontal(|ui| {
                if icon_button(ui, Icon::Plus, &shell.t("Add to timeline"), false).clicked()
                    && source.audio.is_some()
                {
                    add = Some((i, source.duration));
                }
                if source.audio.is_none() && self.loading.iter().any(|l| l.index == i) {
                    ui.spinner();
                }
                ui.label(&source.name);
            });
        }
        if let Some((source, duration)) = add {
            let track = self.track;
            self.edit(|app| {
                app.timeline.append(track, source, duration);
            });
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
            panel("media", "Media", Dock::Left, 230.0),
            panel("mixer", "Mixer", Dock::Right, 250.0),
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "media" => self.media_panel(ui, shell),
            _ => self.mixer_panel(ui, shell),
        }
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        // Room for the floating toolbar.
        ui.add_space(64.0);
        self.view.show(ui, &mut self.session);
        if self.sources.is_empty() {
            egui::Area::new(egui::Id::unique("pixel-audio-empty"))
                .fixed_pos(ui.min_rect().center() + egui::vec2(0.0, 40.0))
                .pivot(egui::Align2::CENTER_CENTER)
                .show(ui.ctx(), |ui| {
                    if widgets::primary_button(ui, &shell.t("Import audio…")).clicked() {
                        shell.open_many("import", "Import audio…", AUDIO_EXTENSIONS);
                    }
                });
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let (icon, label) = if self.playing() {
            (Icon::Pause, "Pause")
        } else {
            (Icon::Play, "Play")
        };
        if icon_button(ui, icon, &shell.t(label), self.playing()).clicked() {
            self.toggle_play(shell);
        }
        if icon_button(ui, Icon::Stop, &shell.t("Stop"), false).clicked() {
            self.stop();
        }
        ui.add_sized([58.0, 20.0], egui::Label::new(timecode(self.playhead)));
        ui.separator();
        let selected = self.selected.is_some();
        ui.add_enabled_ui(selected, |ui| {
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
            ui.separator();
            if ui.button(shell.t("Import audio…")).clicked() {
                shell.open_many("import", "Import audio…", AUDIO_EXTENSIONS);
                ui.close();
            }
            if ui.button(shell.t("Export audio…")).clicked() {
                shell.save(
                    "export",
                    "Export audio…",
                    "mix.wav",
                    &["wav", "mp3", "flac", "ogg"],
                );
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
        self.poll(shell);
        if self.tick() {
            ctx.request_repaint();
        }
        if self.busy() || self.recording() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if shell.shortcut(ctx, "transport.play", "Space") {
            self.toggle_play(shell);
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
            "import" => self.import(path),
            "export" => self.export(&path, shell),
            "record" => {
                if let Err(e) = self.record(&path) {
                    shell.error(e);
                }
            }
            _ => {}
        }
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        match kind_of(&path) {
            MediaKind::Project => self.file_chosen("open", path, shell),
            MediaKind::Audio => self.import(path),
            _ => shell.error(format!("Unsupported file: {}", path.display())),
        }
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
