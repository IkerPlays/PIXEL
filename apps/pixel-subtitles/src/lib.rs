//! PIXEL Subtitles: write, time and check subtitles, by ear and against a video.

pub mod cues;

use cues::{time_text, Cue};
use pixel_core::{AppInfo, Error, Result};
use pixel_media::{audio, ffmpeg, kind_of, playback::Transport, MediaKind};
use pixel_project::Project;
use pixel_ui::jobs::Job;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-subtitles.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-subtitles",
    name: "PIXEL Subtitles",
    tagline: "Write, time and check subtitles.",
    accent: [235, 110, 150],
};

const ENTRY: &str = "cues.json";
const UNDO: usize = 100;
/// Waveform values kept per second of sound.
const PEAKS: f64 = 100.0;
/// Milliseconds of sound the waveform strip shows.
const WINDOW: u64 = 12_000;
/// Frame size requested from FFmpeg for the preview.
const FRAME: (usize, usize) = (640, 360);

struct Media {
    path: PathBuf,
    duration: u64,
    has_video: bool,
    /// The sound, once decoded.
    sound: Option<audio::AudioBuffer>,
    /// Loudness over time, for the waveform strip.
    peaks: Vec<f32>,
}

pub struct App {
    pub cues: Vec<Cue>,
    saved: Vec<Cue>,
    pub current: usize,
    project_path: Option<PathBuf>,
    media: Option<Media>,
    /// Playback position in milliseconds.
    pub time: u64,
    /// When playback started, and from where.
    playing: Option<(Instant, u64)>,
    player: Option<Transport>,
    /// The sound being decoded in the background.
    decoding: Option<Job<Result<audio::AudioBuffer>>>,
    /// The frame on screen and the moment it shows.
    frame: Option<(u64, egui::TextureHandle)>,
    pub shift_ms: i64,
    undo: Vec<Vec<Cue>>,
    committed: Vec<Cue>,
    /// A video with the subtitles being written in the background.
    writing: Option<Job<Result<PathBuf>>>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            cues: Vec::new(),
            saved: Vec::new(),
            current: 0,
            project_path: None,
            media: None,
            time: 0,
            playing: None,
            player: None,
            decoding: None,
            frame: None,
            shift_ms: 500,
            undo: Vec::new(),
            committed: Vec::new(),
            writing: None,
        }
    }
}

impl App {
    pub fn unsaved(&self) -> bool {
        self.cues != self.saved
    }

    /// Records the change made since the last call as one undo step.
    pub fn commit(&mut self) {
        if self.cues != self.committed {
            self.undo
                .push(std::mem::replace(&mut self.committed, self.cues.clone()));
            if self.undo.len() > UNDO {
                self.undo.remove(0);
            }
        }
    }

    pub fn undo(&mut self) {
        self.commit();
        if let Some(cues) = self.undo.pop() {
            self.cues = cues.clone();
            self.committed = cues;
            self.current = self.current.min(self.cues.len().saturating_sub(1));
        }
    }

    /// Adds a two second cue at the playback position and selects it.
    pub fn add(&mut self) {
        let start = self.time;
        let index = self.cues.partition_point(|c| c.start <= start);
        self.cues.insert(
            index,
            Cue {
                start,
                end: start + 2000,
                text: String::new(),
            },
        );
        self.current = index;
    }

    pub fn delete(&mut self) {
        if self.current < self.cues.len() {
            self.cues.remove(self.current);
            self.current = self.current.min(self.cues.len().saturating_sub(1));
        }
    }

    /// Moves the start or the end of the selected cue to the playback position.
    pub fn mark(&mut self, start: bool) {
        let time = self.time;
        if let Some(cue) = self.cues.get_mut(self.current) {
            if start {
                let length = cue.end.saturating_sub(cue.start);
                cue.start = time;
                if cue.end <= time {
                    cue.end = time + length;
                }
            } else {
                cue.end = time.max(cue.start + 1);
            }
        }
    }

    /// Moves every cue by `ms`, never before zero.
    pub fn shift(&mut self, ms: i64) {
        for cue in &mut self.cues {
            cue.start = cue.start.saturating_add_signed(ms);
            cue.end = cue.end.saturating_add_signed(ms);
        }
    }

    pub fn import(&mut self, path: &Path) -> Result<()> {
        if std::fs::metadata(path)?.len() > 16 << 20 {
            return Err(Error::msg("the file is too large to be subtitles"));
        }
        let cues = cues::parse(&pixel_core::decode_text(&std::fs::read(path)?));
        if cues.is_empty() {
            return Err(Error::msg("no subtitles were found in the file"));
        }
        self.cues = cues;
        self.current = 0;
        Ok(())
    }

    /// Loads the video or audio the subtitles are for. Needs FFmpeg.
    pub fn open_media(&mut self, path: &Path) -> Result<()> {
        let probe = ffmpeg::probe(path)?;
        self.pause();
        self.media = Some(Media {
            path: path.to_path_buf(),
            duration: (probe.duration.max(0.0) * 1000.0) as u64,
            has_video: probe.has_video,
            sound: None,
            peaks: Vec::new(),
        });
        self.decoding = probe.has_audio.then(|| {
            let file = path.to_path_buf();
            Job::spawn(move || ffmpeg::decode_audio(&file))
        });
        self.time = 0;
        self.frame = None;
        Ok(())
    }

    /// Copies the open video into `path` with the subtitles as a track the
    /// player can turn on. Picture and sound are not encoded again.
    pub fn add_to_video(&self, path: &Path) -> Result<Job<Result<PathBuf>>> {
        let video = self
            .media
            .as_ref()
            .filter(|m| m.has_video)
            .ok_or_else(|| Error::msg("open a video first"))?
            .path
            .clone();
        let mkv = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("mkv"));
        let path = path.with_extension(if mkv { "mkv" } else { "mp4" });
        // Writing over the file being read would destroy it.
        if std::fs::canonicalize(&path).ok() == std::fs::canonicalize(&video).ok() {
            return Err(Error::msg(
                "choose a different file from the original video",
            ));
        }
        let text = cues::srt(&self.cues);
        Ok(Job::spawn(move || {
            let name = format!("pixel-subtitles-{}.srt", std::process::id());
            let subtitles = std::env::temp_dir().join(name);
            std::fs::write(&subtitles, text)?;
            let codec = if mkv { "srt" } else { "mov_text" };
            let mut args: Vec<std::ffi::OsString> = vec!["-i".into(), ffmpeg::arg_path(&video)];
            args.extend(["-i".into(), ffmpeg::arg_path(&subtitles)]);
            for a in [
                "-map", "0:v", "-map", "0:a?", "-map", "1:0", "-c", "copy", "-c:s", codec,
            ] {
                args.push(a.into());
            }
            args.push(ffmpeg::arg_path(&path));
            let result = ffmpeg::run_job(&args);
            let _ = std::fs::remove_file(&subtitles);
            result.map(|()| path)
        }))
    }

    fn length(&self) -> u64 {
        let last = self.cues.iter().map(|c| c.end).max().unwrap_or(0);
        let media = self.media.as_ref().map_or(0, |m| m.duration);
        (last + 5000).max(media)
    }

    fn pause(&mut self) {
        self.playing = None;
        self.player = None;
    }

    pub fn toggle_play(&mut self, shell: &mut Shell) {
        if self.playing.is_some() {
            return self.pause();
        }
        if let Some(buffer) = self.media.as_ref().and_then(|m| m.sound.clone()) {
            let voice = audio::Voice {
                to: buffer.duration(),
                buffer,
                start: 0.0,
                from: 0.0,
                gain: 1.0,
                fade_in: 0.0,
                fade_out: 0.0,
                pan: 0.0,
                speed: 1.0,
            };
            let (player, warning) = Transport::start(vec![voice], self.time as f64 / 1000.0);
            if let Some(warning) = warning {
                shell.info(warning);
            }
            self.player = Some(player);
        }
        self.playing = Some((Instant::now(), self.time));
    }

    pub fn seek(&mut self, ms: u64) {
        self.pause();
        self.time = ms;
    }

    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        let json = serde_json::to_vec_pretty(&self.cues).map_err(|e| Error::msg(e.to_string()))?;
        project.entries.insert(ENTRY.into(), json);
        Ok(project)
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = self.project(&name)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved = self.cues.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let bytes = project
            .entries
            .get(ENTRY)
            .ok_or_else(|| Error::msg("the project has no subtitles"))?;
        let cues: Vec<Cue> = serde_json::from_slice(bytes)
            .map_err(|e| Error::msg(format!("invalid subtitles: {e}")))?;
        *self = Self {
            saved: cues.clone(),
            committed: cues.clone(),
            cues,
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
            _ => shell.save("save", "Save project…", "subtitles.pixel", &["pixel"]),
        }
    }

    fn list(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if widgets::primary_button(ui, &shell.t("Add subtitle")).clicked() {
            self.add();
        }
        let mut chosen = None;
        for (i, cue) in self.cues.iter().enumerate() {
            let warning = if cues::problem(&self.cues, i).is_some() {
                "⚠ "
            } else {
                ""
            };
            let text = format!(
                "{warning}{}  {}",
                &time_text(cue.start, '.')[3..10],
                cue.text.replace('\n', " ")
            );
            let row = egui::Button::selectable(i == self.current, text)
                .truncate()
                .min_size(egui::vec2(ui.available_width(), 28.0));
            if ui.add(row).clicked() {
                chosen = Some(i);
            }
        }
        if let Some(i) = chosen {
            self.current = i;
            self.seek(self.cues[i].start);
        }
    }

    fn timing(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let problem =
            (self.current < self.cues.len()).then(|| cues::problem(&self.cues, self.current));
        let Some(cue) = self.cues.get_mut(self.current) else {
            ui.weak(shell.t("Add a subtitle or import a file."));
            return;
        };
        for (label, value) in [("Start", &mut cue.start), ("End", &mut cue.end)] {
            ui.horizontal(|ui| {
                ui.label(shell.t(label));
                let drag = egui::DragValue::new(value)
                    .speed(20.0)
                    .custom_formatter(|v, _| time_text(v as u64, '.'))
                    .custom_parser(|s| cues::parse_time(s).map(|ms| ms as f64));
                ui.add(drag);
            });
        }
        if let Some(Some(problem)) = problem {
            ui.colored_label(ui.visuals().warn_fg_color, shell.t(problem));
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(shell.t("Start here")).clicked() {
                self.mark(true);
            }
            if ui.button(shell.t("End here")).clicked() {
                self.mark(false);
            }
            if ui.button(shell.t("Delete")).clicked() {
                self.delete();
            }
        });
        ui.separator();
        ui.label(shell.t("Move all"));
        ui.add(
            egui::DragValue::new(&mut self.shift_ms)
                .speed(10.0)
                .range(0..=3_600_000)
                .suffix(" ms"),
        );
        ui.horizontal(|ui| {
            if ui.button(shell.t("Earlier")).clicked() {
                self.shift(-self.shift_ms);
            }
            if ui.button(shell.t("Later")).clicked() {
                self.shift(self.shift_ms);
            }
        });
    }

    /// The sound around the playback position, with the subtitles on top.
    /// Clicking moves there.
    fn strip(&mut self, ui: &mut egui::Ui, width: f32) {
        let Some(media) = self.media.as_ref().filter(|m| !m.peaks.is_empty()) else {
            return;
        };
        let size = egui::vec2(width, 72.0);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let from = self.time.saturating_sub(WINDOW / 2);
        let x =
            |ms: u64| rect.left() + (ms as f64 - from as f64) as f32 / WINDOW as f32 * rect.width();
        let visuals = ui.visuals();
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 6.0, visuals.extreme_bg_color);
        let accent = egui::Color32::from_rgb(INFO.accent[0], INFO.accent[1], INFO.accent[2]);
        for (index, cue) in self.cues.iter().enumerate() {
            if cue.end <= from || cue.start >= from + WINDOW {
                continue;
            }
            let block = egui::Rect::from_x_y_ranges(x(cue.start)..=x(cue.end), rect.y_range());
            let strength = if index == self.current { 0.45 } else { 0.2 };
            painter.rect_filled(
                block.shrink2(egui::vec2(1.0, 2.0)),
                4.0,
                accent.gamma_multiply(strength),
            );
        }
        pixel_ui::media::waveform(
            &painter,
            rect,
            &window(&media.peaks, from),
            visuals.text_color(),
        );
        painter.vline(x(self.time), rect.y_range(), (2.0, accent));
        if let Some(at) = response
            .interact_pointer_pos()
            .filter(|_| response.clicked())
        {
            let offset = ((at.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            let ms = from + (f64::from(offset) * WINDOW as f64) as u64;
            if let Some(index) = self
                .cues
                .iter()
                .position(|c| (c.start..c.end).contains(&ms))
            {
                self.current = index;
            }
            self.seek(ms);
        }
    }

    /// The picture at the playback position, when there is a video.
    fn refresh_frame(&mut self, ctx: &egui::Context) {
        let Some(media) = self.media.as_ref().filter(|m| m.has_video) else {
            return;
        };
        // While playing, a few frames a second are enough to place cues.
        let moment = if self.playing.is_some() {
            self.time / 500 * 500
        } else {
            self.time
        };
        let dragging = ctx.input(|i| i.pointer.any_down());
        if self.frame.as_ref().is_some_and(|f| f.0 == moment) || dragging {
            return;
        }
        let last = media.duration.saturating_sub(50);
        if let Ok(image) = ffmpeg::frame(
            &media.path,
            moment.min(last) as f64 / 1000.0,
            FRAME.0,
            FRAME.1,
        ) {
            let texture = pixel_ui::media::texture(ctx, "pixel-subtitles", &image);
            self.frame = Some((moment, texture));
        }
    }
}

/// The peaks of the strip that starts at `from` ms, silent past the end.
pub fn window(peaks: &[f32], from: u64) -> Vec<f32> {
    let first = (from as f64 * PEAKS / 1000.0) as usize;
    let count = (WINDOW as f64 * PEAKS / 1000.0) as usize;
    (first..first + count)
        .map(|i| peaks.get(i).copied().unwrap_or(0.0))
        .collect()
}

impl PixelApp for App {
    fn info(&self) -> AppInfo {
        INFO
    }

    fn panels(&self) -> Vec<PanelSpec> {
        vec![
            PanelSpec {
                id: "cues",
                title: "Subtitles",
                dock: Dock::Left,
                size: 260.0,
            },
            PanelSpec {
                id: "timing",
                title: "Timing",
                dock: Dock::Right,
                size: 230.0,
            },
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "cues" => self.list(ui, shell),
            _ => self.timing(ui, shell),
        }
    }

    fn has_toolbar(&self) -> bool {
        false
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        self.refresh_frame(ui.ctx());
        let width = (ui.available_width() - 32.0).clamp(160.0, 880.0);
        let screen = egui::vec2(width, width * 9.0 / 16.0);
        ui.vertical_centered(|ui| {
            ui.add_space(12.0);
            let (rect, _) = ui.allocate_exact_size(screen, egui::Sense::hover());
            ui.painter().rect_filled(rect, 8.0, egui::Color32::BLACK);
            if let Some((_, texture)) = &self.frame {
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter()
                    .image(texture.id(), rect, uv, egui::Color32::WHITE);
            }
            // The subtitle as it would show.
            let showing = self
                .cues
                .iter()
                .find(|c| (c.start..c.end).contains(&self.time));
            if let Some(cue) = showing.filter(|c| !c.text.is_empty()) {
                let font = egui::FontId::proportional((width / 30.0).max(12.0));
                let galley =
                    ui.painter()
                        .layout(cue.text.clone(), font, egui::Color32::WHITE, width - 32.0);
                let at = egui::pos2(
                    rect.center().x - galley.size().x / 2.0,
                    rect.bottom() - galley.size().y - 16.0,
                );
                let back = egui::Rect::from_min_size(at, galley.size()).expand(6.0);
                ui.painter()
                    .rect_filled(back, 4.0, egui::Color32::from_black_alpha(170));
                ui.painter().galley(at, galley, egui::Color32::WHITE);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let label = if self.playing.is_some() {
                    "Pause"
                } else {
                    "Play"
                };
                if ui.button(shell.t(label)).clicked() {
                    self.toggle_play(shell);
                }
                ui.monospace(time_text(self.time, '.'));
                if ui.button(shell.t("Open video or audio…")).clicked() {
                    shell.open("media", "Open video or audio…", &[]);
                }
                if self.decoding.is_some() {
                    ui.spinner();
                }
            });
            let mut time = self.time;
            ui.spacing_mut().slider_width = width - 16.0;
            let slider = egui::Slider::new(&mut time, 0..=self.length()).show_value(false);
            if ui.add(slider).changed() {
                self.seek(time);
            }
            self.strip(ui, width);
            ui.add_space(8.0);
            if let Some(cue) = self.cues.get_mut(self.current) {
                ui.add(
                    egui::TextEdit::multiline(&mut cue.text)
                        .hint_text(shell.t("Text"))
                        .background_color(ui.visuals().widgets.inactive.weak_bg_fill)
                        .desired_rows(2)
                        .desired_width(width),
                );
            }
        });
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
            if ui.button(shell.t("Import SRT or VTT…")).clicked() {
                shell.open("import", "Import SRT or VTT…", &["srt", "vtt"]);
                ui.close();
            }
            ui.separator();
            ui.add_enabled_ui(!self.cues.is_empty(), |ui| {
                if ui.button(shell.t("Export SRT…")).clicked() {
                    shell.save("srt", "Export SRT…", "subtitles.srt", &["srt"]);
                    ui.close();
                }
                if ui.button(shell.t("Export VTT…")).clicked() {
                    shell.save("vtt", "Export VTT…", "subtitles.vtt", &["vtt"]);
                    ui.close();
                }
                let video = self.media.as_ref().is_some_and(|m| m.has_video);
                if video && ui.button(shell.t("Save video with subtitles…")).clicked() {
                    shell.save(
                        "video",
                        "Save video with subtitles…",
                        "subtitled.mp4",
                        &["mp4", "mkv"],
                    );
                    ui.close();
                }
            });
        });
    }

    fn status(&self) -> String {
        let mark = if self.unsaved() { " •" } else { "" };
        let problems = (0..self.cues.len())
            .filter(|i| cues::problem(&self.cues, *i).is_some())
            .count();
        format!("{} cues{mark}  |  ⚠ {problems}", self.cues.len())
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        match self.writing.as_ref().map(Job::poll) {
            Some(None) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            Some(Some(outcome)) => {
                self.writing = None;
                match outcome {
                    Some(Ok(path)) => {
                        shell.exported(&path);
                        shell.info(shell.t("Video exported"));
                    }
                    Some(Err(e)) => shell.error(e),
                    None => shell.error("the export stopped unexpectedly"),
                }
            }
            None => {}
        }
        if let Some(outcome) = self.decoding.as_ref().map(Job::poll) {
            match outcome {
                None => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
                Some(result) => {
                    self.decoding = None;
                    match (result, &mut self.media) {
                        (Some(Ok(buffer)), Some(media)) => {
                            media.peaks = buffer.peaks((buffer.duration() * PEAKS) as usize);
                            media.sound = Some(buffer);
                        }
                        (Some(Err(e)), _) => shell.error(e),
                        _ => {}
                    }
                }
            }
        }
        if let Some((since, from)) = self.playing {
            self.time = from + since.elapsed().as_millis() as u64;
            if self.time >= self.length() {
                self.time = self.length();
                self.pause();
            }
            ctx.request_repaint();
        }
        if !ctx.input(|i| i.pointer.any_down()) && !ctx.egui_wants_keyboard_input() {
            self.commit();
        }
        if shell.shortcut(ctx, "file.save", "Ctrl+S") {
            self.save(shell, false);
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if shell.shortcut(ctx, "edit.undo", "Ctrl+Z") {
            self.undo();
        }
        if shell.shortcut(ctx, "subtitles.play", "Space") {
            self.toggle_play(shell);
        }
        if shell.shortcut(ctx, "subtitles.start", "I") {
            self.mark(true);
        }
        if shell.shortcut(ctx, "subtitles.end", "O") {
            self.mark(false);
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
            "import" => self.import(&path),
            "video" => self.add_to_video(&path).map(|job| self.writing = Some(job)),
            "media" => self.open_media(&path),
            "srt" | "vtt" => {
                let path = path.with_extension(tag);
                let text = if tag == "srt" {
                    cues::srt(&self.cues)
                } else {
                    cues::vtt(&self.cues)
                };
                let result = std::fs::write(&path, text);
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
        let subtitles = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("srt") || e.eq_ignore_ascii_case("vtt"));
        let tag = match kind_of(&path) {
            MediaKind::Project => "open",
            MediaKind::Video | MediaKind::Audio => "media",
            _ if subtitles => "import",
            _ => return shell.error(format!("Unsupported file: {}", path.display())),
        };
        self.file_chosen(tag, path, shell);
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
