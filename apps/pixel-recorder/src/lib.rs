//! PIXEL Recorder: screen and camera recording. PIXEL Live shares its scenes.

use pixel_core::{AppInfo, Error, Result};
use pixel_media::capture::{
    self, Corner, Device, DeviceKind, Output, Session, Settings, System, Video,
};
use pixel_media::{kind_of, MediaKind, IMAGE_EXTENSIONS};
use pixel_project::Project;
use pixel_renderer::Raster;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-recorder.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-recorder",
    name: "PIXEL Recorder",
    tagline: "Record your screen, camera and voice.",
    accent: [235, 60, 90],
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub name: String,
    pub settings: Settings,
}

/// A menu of the devices this computer has; they are looked for when asked.
fn pick_device(ui: &mut egui::Ui, shell: &Shell, kind: DeviceKind, device: &mut String) {
    let Some(system) = System::current() else {
        return;
    };
    let id = egui::Id::unique(("devices", kind == DeviceKind::Camera));
    let menu = ui.menu_button(shell.t("Devices"), |ui| {
        let found: Vec<Device> = ui.data_mut(|d| {
            d.get_temp_mut_or_insert_with(id, || capture::devices(system, kind))
                .clone()
        });
        if found.is_empty() {
            ui.weak(shell.t("No devices found"));
        }
        for one in found {
            if ui.selectable_label(*device == one.id, one.name).clicked() {
                *device = one.id;
                ui.close();
            }
        }
    });
    // Looked for again each time the menu is opened.
    if menu.response.clicked() {
        ui.data_mut(|d| d.remove::<Vec<Device>>(id));
    }
}

/// The name of a sound device and how loud it is recorded.
fn device_ui(ui: &mut egui::Ui, shell: &Shell, device: &mut String, volume: &mut u32) {
    ui.add(egui::TextEdit::singleline(device).desired_width(f32::INFINITY));
    pick_device(ui, shell, DeviceKind::Sound, device);
    ui.horizontal(|ui| {
        ui.label(shell.t("Volume"));
        ui.add(egui::DragValue::new(volume).range(0..=200).suffix("%"));
    });
}

/// The saved part of the application: named source setups.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scenes {
    pub list: Vec<Scene>,
    pub selected: usize,
}

impl Default for Scenes {
    fn default() -> Self {
        Self {
            list: vec![Scene {
                name: "Scene 1".into(),
                settings: Settings::default(),
            }],
            selected: 0,
        }
    }
}

impl Scenes {
    pub fn current(&self) -> &Settings {
        &self.list[self.selected.min(self.list.len() - 1)].settings
    }

    pub fn current_mut(&mut self) -> &mut Settings {
        let i = self.selected.min(self.list.len() - 1);
        &mut self.list[i].settings
    }

    pub fn valid(&self) -> bool {
        !self.list.is_empty() && self.selected < self.list.len()
    }

    /// Scene list and source controls. Returns true when an overlay is wanted.
    pub fn ui(&mut self, ui: &mut egui::Ui, shell: &mut Shell) -> bool {
        ui.horizontal_wrapped(|ui| {
            if ui.button(shell.t("New scene")).clicked() {
                let mut scene = self.list[self.selected.min(self.list.len() - 1)].clone();
                scene.name = format!("{} {}", shell.t("Scene"), self.list.len() + 1);
                self.list.push(scene);
                self.selected = self.list.len() - 1;
            }
            if ui.button(shell.t("Delete")).clicked() && self.list.len() > 1 {
                self.list.remove(self.selected);
                self.selected = self.selected.min(self.list.len() - 1);
            }
        });
        for (i, scene) in self.list.iter().enumerate() {
            if ui
                .selectable_label(i == self.selected, &scene.name)
                .clicked()
            {
                self.selected = i;
            }
        }
        ui.separator();
        let system = System::current().unwrap_or(System::Linux);
        let s = self.current_mut();
        ui.label(shell.t("Source"));
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(s.video == Video::Screen, shell.t("Screen"))
                .clicked()
            {
                s.video = Video::Screen;
            }
            let region = matches!(s.video, Video::Region { .. });
            if system != System::Mac && ui.selectable_label(region, shell.t("Region")).clicked() {
                s.video = Video::Region {
                    x: 0,
                    y: 0,
                    width: 1280,
                    height: 720,
                };
            }
            let camera = matches!(s.video, Video::Camera(_));
            if ui.selectable_label(camera, shell.t("Camera")).clicked() && !camera {
                s.video = Video::Camera(system.default_camera().into());
            }
            if ui
                .selectable_label(s.video == Video::Test, shell.t("Test pattern"))
                .clicked()
            {
                s.video = Video::Test;
            }
        });
        match &mut s.video {
            Video::Region {
                x,
                y,
                width,
                height,
            } => {
                for (name, value) in [("X", x), ("Y", y), ("W", width), ("H", height)] {
                    ui.horizontal(|ui| {
                        ui.label(name);
                        ui.add(egui::DragValue::new(value).range(0..=7680));
                    });
                }
            }
            Video::Camera(name) => {
                ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                pick_device(ui, shell, DeviceKind::Camera, name);
            }
            _ => {}
        }
        let mut sound = !s.audio.is_empty();
        widgets::switch(ui, &mut sound, shell.t("Record sound"));
        if sound != !s.audio.is_empty() {
            s.audio = if sound {
                system.default_microphone().into()
            } else {
                String::new()
            };
        }
        if sound {
            device_ui(ui, shell, &mut s.audio, &mut s.volume);
        }
        let mut computer = !s.desktop.is_empty();
        widgets::switch(ui, &mut computer, shell.t("Computer sound"));
        if computer != !s.desktop.is_empty() {
            s.desktop = if computer {
                system.default_desktop().into()
            } else {
                String::new()
            };
        }
        if computer {
            device_ui(ui, shell, &mut s.desktop, &mut s.desktop_volume);
        }
        ui.separator();
        ui.label(shell.t("Filters"));
        widgets::switch(ui, &mut s.mirror, shell.t("Mirror"));
        let mut light = s.brightness as f32;
        let percent = |v: f32| format!("{v:.0}%");
        widgets::slider(
            ui,
            &shell.t("Brightness"),
            &mut light,
            -100.0..=100.0,
            false,
            |v| format!("{v:.0}"),
        );
        s.brightness = light.round() as i32;
        for (label, value) in [
            ("Contrast", &mut s.contrast),
            ("Saturation", &mut s.saturation),
        ] {
            let mut number = *value as f32;
            widgets::slider(
                ui,
                &shell.t(label),
                &mut number,
                0.0..=200.0,
                false,
                percent,
            );
            *value = number.round() as u32;
        }
        ui.separator();
        ui.label(shell.t("Overlay picture"));
        let mut wanted = false;
        ui.horizontal_wrapped(|ui| {
            wanted = ui.button(shell.t("Choose picture…")).clicked();
            if !s.overlay.is_empty() && ui.button(shell.t("Remove")).clicked() {
                s.overlay.clear();
            }
        });
        if !s.overlay.is_empty() {
            let name = Path::new(&s.overlay).file_name().unwrap_or_default();
            ui.weak(name.to_string_lossy());
            ui.horizontal(|ui| {
                for (corner, mark) in [
                    (Corner::TopLeft, "↖"),
                    (Corner::TopRight, "↗"),
                    (Corner::BottomLeft, "↙"),
                    (Corner::BottomRight, "↘"),
                ] {
                    ui.selectable_value(&mut s.corner, corner, mark);
                }
            });
        }
        wanted
    }

    /// Frame rate, height and bit rate of the current scene.
    pub fn quality_ui(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let s = self.current_mut();
        ui.label(shell.t("Height"));
        ui.horizontal_wrapped(|ui| {
            for height in [480, 720, 1080, 1440] {
                ui.selectable_value(&mut s.height, height, format!("{height}p"));
            }
        });
        ui.label("FPS");
        ui.horizontal(|ui| {
            for fps in [24, 30, 60] {
                ui.selectable_value(&mut s.fps, fps, fps.to_string());
            }
        });
        let mut rate = s.bitrate as f32;
        widgets::slider(
            ui,
            &shell.t("Bit rate"),
            &mut rate,
            1000.0..=20000.0,
            false,
            |v| format!("{v:.0} kbit/s"),
        );
        s.bitrate = rate.round() as u32;
    }
}

/// `01:02:03`.
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// A running capture and the last picture taken of the scene.
#[derive(Default)]
pub struct Monitor {
    pub session: Option<Session>,
    preview: Option<egui::TextureHandle>,
    /// When the running capture's picture was last read.
    seen: Option<std::time::SystemTime>,
}

impl Monitor {
    pub fn start(&mut self, settings: &Settings, output: &Output) -> Result<()> {
        self.session = Some(capture::start(settings, output)?);
        Ok(())
    }

    /// Captures one picture and keeps it to show.
    pub fn take_preview(&mut self, ctx: &egui::Context, settings: &Settings) -> Result<()> {
        let file = std::env::temp_dir().join(format!("pixel-preview-{}.png", std::process::id()));
        let mut session = capture::start(settings, &Output::Picture(file.clone()))?;
        for _ in 0..200 {
            if let Some(result) = session.poll() {
                result?;
                let image: Raster = pixel_media::images::load(&file)?;
                let _ = std::fs::remove_file(&file);
                self.preview = Some(pixel_ui::media::texture(ctx, "capture-preview", &image));
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        Err(Error::msg("the source did not send a picture"))
    }

    /// Ends the session when FFmpeg has, and says how it went.
    pub fn poll(&mut self, ctx: &egui::Context) -> Option<Result<()>> {
        let session = self.session.as_mut()?;
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        if let Some(path) = session.preview() {
            let written = std::fs::metadata(path).and_then(|m| m.modified()).ok();
            if written.is_some() && written != self.seen {
                if let Ok(image) = pixel_media::images::load(path) {
                    self.preview = Some(pixel_ui::media::texture(ctx, "capture-preview", &image));
                    self.seen = written;
                }
            }
        }
        let ended = session.poll();
        if ended.is_some() {
            self.session = None;
        }
        ended
    }

    /// The preview and, while running, the figures of the capture.
    pub fn ui(&self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.add_space(12.0);
        ui.vertical_centered(|ui| {
            if let Some(session) = &self.session {
                let stats = session.stats();
                ui.label(
                    egui::RichText::new(clock(stats.seconds))
                        .size(56.0)
                        .color(egui::Color32::from_rgb(235, 60, 90)),
                );
                ui.weak(format!(
                    "{:.0} FPS · {} · {} {}",
                    stats.fps,
                    stats.frames,
                    stats.dropped,
                    shell.t("dropped")
                ));
            }
            match &self.preview {
                Some(texture) => {
                    let room = ui.available_size() - egui::vec2(24.0, 24.0);
                    let size = texture.resolution_vec2();
                    let scale = (room.x / size.x).min(room.y / size.y).clamp(0.05, 1.0);
                    ui.image((texture.id(), size * scale));
                }
                None if self.session.is_none() => {
                    ui.add_space(40.0);
                    ui.weak(shell.t("Press Preview to see what will be captured."));
                }
                None => {}
            }
        });
    }
}

const ENTRY: &str = "scenes.json";

pub fn scenes_project(app_id: &str, name: &str, data: &impl Serialize) -> Result<Project> {
    let mut project = Project::new(app_id, name);
    let json = serde_json::to_vec_pretty(data).map_err(|e| Error::msg(e.to_string()))?;
    project.entries.insert(ENTRY.into(), json);
    Ok(project)
}

pub fn load_scenes<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
    let bytes = project
        .entries
        .get(ENTRY)
        .ok_or_else(|| Error::msg("the project has no scenes"))?;
    serde_json::from_slice(bytes).map_err(|e| Error::msg(format!("invalid scenes: {e}")))
}

#[derive(Default)]
pub struct App {
    pub scenes: Scenes,
    saved: Scenes,
    pub monitor: Monitor,
    recording: Option<PathBuf>,
    /// Seconds to wait before recording starts.
    pub countdown: u32,
    /// A recording that is waiting for its countdown.
    pending: Option<(std::time::Instant, PathBuf)>,
    project_path: Option<PathBuf>,
}

impl App {
    pub fn unsaved(&self) -> bool {
        self.scenes != self.saved
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = scenes_project(INFO.id, &name, &self.scenes)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved = self.scenes.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let scenes: Scenes = load_scenes(path)?;
        if !scenes.valid() {
            return Err(Error::msg("the project has no scenes"));
        }
        self.saved = scenes.clone();
        self.scenes = scenes;
        self.project_path = Some(path.to_path_buf());
        Ok(())
    }

    /// Records the current scene into `path` until stopped.
    pub fn record(&mut self, path: &Path) -> Result<()> {
        if self.monitor.session.is_some() {
            return Ok(());
        }
        // MKV stays readable if the computer stops in the middle.
        let path = match path.extension().and_then(|e| e.to_str()) {
            Some("mp4" | "mkv" | "mov") => path.to_path_buf(),
            _ => path.with_extension("mkv"),
        };
        self.monitor
            .start(self.scenes.current(), &Output::File(path.clone()))?;
        self.recording = Some(path);
        Ok(())
    }

    /// Records into `path`, after the countdown if there is one.
    pub fn record_soon(&mut self, path: &Path) -> Result<()> {
        if self.countdown == 0 {
            return self.record(path);
        }
        self.pending = Some((std::time::Instant::now(), path.to_path_buf()));
        Ok(())
    }

    /// Seconds left of the countdown, when one is running.
    pub fn waiting(&self) -> Option<u64> {
        let (since, _) = self.pending.as_ref()?;
        let left = std::time::Duration::from_secs(u64::from(self.countdown))
            .saturating_sub(since.elapsed());
        Some(left.as_secs_f64().ceil() as u64)
    }

    /// What the F9 key does: stop, give up on a countdown, or ask where to record.
    fn toggle(&mut self, shell: &mut Shell) {
        if let Some(session) = &mut self.monitor.session {
            session.stop();
        } else if self.pending.take().is_none() && System::current().is_some() {
            shell.save("record", "Record…", "recording.mkv", &["mkv", "mp4"]);
        }
    }

    fn save(&mut self, shell: &mut Shell, ask: bool) {
        match self.project_path.clone() {
            Some(path) if !ask => {
                let result = self.save_project(&path);
                shell.report(result, "Project saved");
            }
            _ => shell.save("save", "Save project…", "scenes.pixel", &["pixel"]),
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if System::current().is_none() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                shell.t("Screen capture is not available on this system."),
            );
            return;
        }
        if let Some(left) = self.waiting() {
            ui.label(egui::RichText::new(left.to_string()).size(48.0));
            if ui.button(shell.t("Cancel")).clicked() {
                self.pending = None;
            }
            return;
        }
        match &mut self.monitor.session {
            Some(session) => {
                let stopping = session.stopping();
                if widgets::primary_button(ui, &shell.t("Stop recording")).clicked() && !stopping {
                    session.stop();
                }
            }
            None => {
                if widgets::primary_button(ui, &shell.t("Record…")).clicked() {
                    shell.save("record", "Record…", "recording.mkv", &["mkv", "mp4"]);
                }
                if ui.button(shell.t("Preview")).clicked() {
                    let ctx = ui.ctx().clone();
                    if let Err(e) = self.monitor.take_preview(&ctx, self.scenes.current()) {
                        shell.error(e);
                    }
                }
                ui.separator();
                ui.label(shell.t("Countdown"));
                ui.horizontal(|ui| {
                    for seconds in [0, 3, 5, 10] {
                        ui.selectable_value(&mut self.countdown, seconds, format!("{seconds} s"));
                    }
                });
                ui.weak("F9");
                self.scenes.quality_ui(ui, shell);
            }
        }
    }
}

impl PixelApp for App {
    fn info(&self) -> AppInfo {
        INFO
    }

    fn panels(&self) -> Vec<PanelSpec> {
        vec![
            PanelSpec {
                id: "scenes",
                title: "Scenes",
                dock: Dock::Left,
                size: 240.0,
            },
            PanelSpec {
                id: "record",
                title: "Recording",
                dock: Dock::Right,
                size: 230.0,
            },
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        if id == "record" {
            return self.controls(ui, shell);
        }
        // Sources cannot change under a running capture.
        let free = self.monitor.session.is_none() && self.pending.is_none();
        ui.add_enabled_ui(free, |ui| {
            if self.scenes.ui(ui, shell) {
                shell.open("overlay", "Choose picture…", IMAGE_EXTENSIONS);
            }
        });
    }

    fn has_toolbar(&self) -> bool {
        false
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        self.monitor.ui(ui, shell);
    }

    fn menus(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.menu_button(shell.t("File"), |ui| {
            if ui.button(shell.t("Open project…")).clicked() {
                shell.open("open", "Open project…", &["pixel"]);
                ui.close();
            }
            if ui.button(shell.t("Save project…")).clicked() {
                self.save(shell, true);
                ui.close();
            }
        });
    }

    fn status(&self) -> String {
        match &self.monitor.session {
            Some(s) => format!("● {}", clock(s.stats().seconds)),
            None => String::new(),
        }
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if let Some(result) = self.monitor.poll(ctx) {
            if let (Ok(()), Some(path)) = (&result, self.recording.take()) {
                shell.exported(&path);
            }
            shell.report(result, "Recording saved");
        }
        if shell.shortcut(ctx, "record.toggle", "F9") {
            self.toggle(shell);
        }
        if self.waiting() == Some(0) {
            if let Some((_, path)) = self.pending.take() {
                if let Err(e) = self.record(&path) {
                    shell.error(e);
                }
            }
        } else if self.pending.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if shell.shortcut(ctx, "file.save", "Ctrl+S") {
            self.save(shell, false);
        }
    }

    fn snapshots(&mut self) -> Vec<Project> {
        if !self.unsaved() {
            return Vec::new();
        }
        let name = self.project_path.as_ref().and_then(|p| p.file_stem());
        let name = name.map_or("untitled".into(), |n| n.to_string_lossy());
        scenes_project(INFO.id, &name, &self.scenes)
            .into_iter()
            .collect()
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
            "overlay" => {
                self.scenes.current_mut().overlay = path.to_string_lossy().into_owned();
            }
            "record" => {
                if let Err(e) = self.record_soon(&path) {
                    shell.error(e);
                }
            }
            _ => {}
        }
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        match kind_of(&path) {
            MediaKind::Project => self.file_chosen("open", path, shell),
            MediaKind::Image => self.file_chosen("overlay", path, shell),
            _ => shell.error(format!("Unsupported file: {}", path.display())),
        }
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
