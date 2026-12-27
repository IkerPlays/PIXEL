//! PIXEL Audio: multitrack audio editing.

mod lanes;

use pixel_core::{timecode, AppInfo, Error, Result};
use pixel_media::audio::{self, AudioBuffer};
use pixel_media::playback::Transport;
use pixel_media::timeline::{self, Source, Timeline, Track, TrackKind};
use pixel_media::{kind_of, MediaKind, AUDIO_EXTENSIONS};
use pixel_project::Project;
use pixel_ui::icons::{icon_button, Icon};
use pixel_ui::jobs::Job;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-audio.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-audio",
    name: "PIXEL Audio",
    tagline: "Audio editing and production.",
    accent: [47, 208, 138],
};

const UNDO_LIMIT: usize = 100;

/// A file being decoded in the background.
struct Loading {
    index: usize,
    /// Add a clip once decoded (imports do, opening a project does not).
    place: bool,
    job: Job<Result<Source>>,
}

pub struct App {
    pub timeline: Timeline,
    pub sources: Vec<Source>,
    undo: Vec<Timeline>,
    redo: Vec<Timeline>,
    /// Selected track and clip.
    pub selected: Option<(usize, usize)>,
    pub track: usize,
    pub playhead: f64,
    transport: Option<Transport>,
    /// Horizontal zoom in points per second.
    pps: f32,
    drag: Option<lanes::Drag>,
    loading: Vec<Loading>,
    exporting: Option<Job<Result<PathBuf>>>,
    project_path: Option<PathBuf>,
    saved: Timeline,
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
            timeline: empty_timeline(),
            sources: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            selected: None,
            track: 0,
            playhead: 0.0,
            transport: None,
            pps: 80.0,
            drag: None,
            loading: Vec::new(),
            exporting: None,
            project_path: None,
            saved: empty_timeline(),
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
    pub fn unsaved(&self) -> bool {
        self.timeline != self.saved
    }

    pub fn busy(&self) -> bool {
        !self.loading.is_empty() || self.exporting.is_some()
    }

    pub fn playing(&self) -> bool {
        self.transport.is_some()
    }

    /// Records the current arrangement so that the next change can be undone.
    fn remember(&mut self, before: Timeline) {
        self.undo.push(before);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Applies an edit as one undoable step, if it changes something.
    pub fn edit(&mut self, change: impl FnOnce(&mut Self)) {
        let before = self.timeline.clone();
        change(self);
        if self.timeline != before {
            self.remember(before);
            self.refresh_voices();
        }
    }

    fn step(&mut self, forward: bool) {
        let (from, to) = if forward {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(previous) = from.pop() {
            to.push(std::mem::replace(&mut self.timeline, previous));
            self.selected = None;
            self.track = self.track.min(self.timeline.tracks.len().saturating_sub(1));
            self.refresh_voices();
        }
    }

    pub fn undo(&mut self) {
        self.step(false);
    }

    pub fn redo(&mut self) {
        self.step(true);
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

    /// Takes in the files that finished decoding and the finished export.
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
                    let duration = source.duration;
                    self.sources[loading.index] = source;
                    if loading.place {
                        let track = self.track;
                        self.edit(|app| {
                            if let Some(clip) = app.timeline.append(track, loading.index, duration)
                            {
                                app.selected = Some((track, clip));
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
                Some(Ok(_)) => shell.info(shell.t("Audio exported")),
                Some(Err(e)) => shell.error(e),
                None => shell.error("the export stopped unexpectedly"),
            }
        }
    }

    fn refresh_voices(&mut self) {
        if let Some(transport) = &self.transport {
            transport.set_voices(self.timeline.voices(&self.sources));
        }
    }

    pub fn toggle_play(&mut self, shell: &mut Shell) {
        if self.transport.take().is_some() {
            return;
        }
        if self.playhead >= self.timeline.duration() {
            self.playhead = 0.0;
        }
        let voices = self.timeline.voices(&self.sources);
        let (transport, problem) = Transport::start(voices, self.playhead);
        if let Some(problem) = problem {
            shell.error(problem);
        }
        self.transport = Some(transport);
    }

    pub fn stop(&mut self) {
        self.transport = None;
        self.playhead = 0.0;
    }

    pub fn seek(&mut self, time: f64) {
        self.playhead = time.max(0.0);
        if self.transport.take().is_some() {
            let voices = self.timeline.voices(&self.sources);
            self.transport = Some(Transport::start(voices, self.playhead).0);
        }
    }

    fn tick(&mut self, ctx: &egui::Context) {
        let Some(transport) = &self.transport else {
            return;
        };
        self.playhead = transport.position();
        if self.playhead >= self.timeline.duration() {
            self.playhead = self.timeline.duration();
            self.transport = None;
        }
        ctx.request_repaint();
    }

    /// Cuts the selected clip at the playhead.
    pub fn split(&mut self) {
        if let Some((track, clip)) = self.selected {
            let time = self.playhead;
            self.edit(|app| {
                app.timeline.split(track, clip, time);
            });
        }
    }

    pub fn delete(&mut self) {
        if let Some((track, clip)) = self.selected.take() {
            self.edit(|app| {
                if let Some(t) = app.timeline.tracks.get_mut(track) {
                    if clip < t.clips.len() {
                        t.clips.remove(clip);
                    }
                }
            });
        }
    }

    pub fn duplicate(&mut self) {
        if let Some((track, clip)) = self.selected {
            self.edit(|app| {
                let Some(t) = app.timeline.tracks.get_mut(track) else {
                    return;
                };
                if let Some(mut copy) = t.clips.get(clip).copied() {
                    copy.start = t.end();
                    t.clips.push(copy);
                    app.selected = Some((track, t.clips.len() - 1));
                }
            });
        }
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let mut project = Project::new(INFO.id, &name);
        timeline::store(&mut project, &self.timeline, &self.sources)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved = self.timeline.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let (timeline, media) = timeline::restore(&project)?;
        *self = App {
            saved: timeline.clone(),
            timeline,
            project_path: Some(path.to_path_buf()),
            pps: self.pps,
            ..App::default()
        };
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

    /// Mixes everything down to a WAV file in the background.
    pub fn export(&mut self, path: &Path, shell: &mut Shell) {
        let voices = self.timeline.voices(&self.sources);
        if voices.is_empty() {
            shell.error(shell.t("There is nothing to export"));
            return;
        }
        let path = path.with_extension("wav");
        self.exporting = Some(Job::spawn(move || {
            audio::save_wav(&audio::mixdown(&voices, 44_100), &path)?;
            Ok(path)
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
        let mut remove = None;
        let count = self.timeline.tracks.len();
        for (i, track) in self.timeline.tracks.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(self.track == i, track.name.as_str())
                        .clicked()
                    {
                        self.track = i;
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
        let mut add = None;
        for (i, source) in self.sources.iter().enumerate() {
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
        lanes::show(self, ui, shell);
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
        ui.add_enabled_ui(!self.undo.is_empty(), |ui| {
            if icon_button(ui, Icon::Undo, &shell.t("Undo"), false).clicked() {
                self.undo();
            }
        });
        ui.add_enabled_ui(!self.redo.is_empty(), |ui| {
            if icon_button(ui, Icon::Redo, &shell.t("Redo"), false).clicked() {
                self.redo();
            }
        });
        if icon_button(ui, Icon::Minus, &shell.t("Zoom out"), false).clicked() {
            self.pps = (self.pps / 1.4).max(4.0);
        }
        if icon_button(ui, Icon::Plus, &shell.t("Zoom in"), false).clicked() {
            self.pps = (self.pps * 1.4).min(600.0);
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
                shell.save("export", "Export audio…", "mix.wav", &["wav"]);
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
        self.tick(ctx);
        if self.busy() {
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
