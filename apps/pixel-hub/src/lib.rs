//! PIXEL Hub: one application with the whole suite inside.

mod home;

pub use home::{Home, Tab};

use home::{Action, Entry, Recent};
use pixel_core::AppInfo;
use pixel_media::{kind_of, MediaKind};
use pixel_ui::{PanelSpec, PixelApp, Shell};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-hub.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-hub",
    name: "PIXEL Hub",
    tagline: "The PIXEL creative suite in one application.",
    accent: [120, 150, 255],
};

const RECENT: usize = 12;

const ENTRIES: [Entry; 24] = [
    Entry {
        info: pixel_draw::INFO,
    },
    Entry {
        info: pixel_video::INFO,
    },
    Entry {
        info: pixel_motion::INFO,
    },
    Entry {
        info: pixel_3d::INFO,
    },
    Entry {
        info: pixel_audio::INFO,
    },
    Entry {
        info: pixel_assets::INFO,
    },
    Entry {
        info: pixel_vector::INFO,
    },
    Entry {
        info: pixel_recovery::INFO,
    },
    Entry {
        info: pixel_notes::INFO,
    },
    Entry {
        info: pixel_qr::INFO,
    },
    Entry {
        info: pixel_inspector::INFO,
    },
    Entry {
        info: pixel_photo::INFO,
    },
    Entry {
        info: pixel_subtitles::INFO,
    },
    Entry {
        info: pixel_slides::INFO,
    },
    Entry {
        info: pixel_font::INFO,
    },
    Entry {
        info: pixel_publisher::INFO,
    },
    Entry {
        info: pixel_comic::INFO,
    },
    Entry {
        info: pixel_code::INFO,
    },
    Entry {
        info: pixel_mockup::INFO,
    },
    Entry {
        info: pixel_texture::INFO,
    },
    Entry {
        info: pixel_cad::INFO,
    },
    Entry {
        info: pixel_engine::INFO,
    },
    Entry {
        info: pixel_recorder::INFO,
    },
    Entry {
        info: pixel_live::INFO,
    },
];

const SCREENS: [Screen; 24] = [
    Screen::Draw,
    Screen::Video,
    Screen::Motion,
    Screen::Model,
    Screen::Audio,
    Screen::Assets,
    Screen::Vector,
    Screen::Recovery,
    Screen::Notes,
    Screen::Qr,
    Screen::Inspector,
    Screen::Photo,
    Screen::Subtitles,
    Screen::Slides,
    Screen::Font,
    Screen::Publisher,
    Screen::Comic,
    Screen::Code,
    Screen::Mockup,
    Screen::Texture,
    Screen::Cad,
    Screen::Engine,
    Screen::Recorder,
    Screen::Live,
];

/// Seconds the opening animation lasts.
const OPENING: f64 = 0.55;

/// The splash that grows out of the pressed card while an application appears.
struct Opening {
    start: f64,
    from: egui::Pos2,
    info: AppInfo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Screen {
    #[default]
    Home,
    Draw,
    Video,
    Motion,
    Model,
    Audio,
    Assets,
    Vector,
    Recovery,
    Notes,
    Qr,
    Inspector,
    Photo,
    Subtitles,
    Slides,
    Font,
    Publisher,
    Comic,
    Code,
    Mockup,
    Texture,
    Cad,
    Engine,
    Recorder,
    Live,
}

pub struct App {
    pub screen: Screen,
    draw: pixel_draw::App,
    video: pixel_video::App,
    motion: pixel_motion::App,
    model: pixel_3d::App,
    audio: pixel_audio::App,
    assets: pixel_assets::App,
    vector: pixel_vector::App,
    recovery: pixel_recovery::App,
    notes: pixel_notes::App,
    qr: pixel_qr::App,
    inspector: pixel_inspector::App,
    photo: pixel_photo::App,
    subtitles: pixel_subtitles::App,
    slides: pixel_slides::App,
    font: pixel_font::App,
    publisher: pixel_publisher::App,
    comic: pixel_comic::App,
    code: pixel_code::App,
    mockup: pixel_mockup::App,
    texture: pixel_texture::App,
    cad: pixel_cad::App,
    engine: pixel_engine::App,
    recorder: pixel_recorder::App,
    live: pixel_live::App,
    opening: Option<Opening>,
    pub home: Home,
    recent: Vec<Recent>,
    loaded_recent: bool,
}

impl Default for App {
    fn default() -> Self {
        let mut assets = pixel_assets::App::default();
        assets.can_open = true;
        let mut recovery = pixel_recovery::App::default();
        recovery.can_open = true;
        Self {
            screen: Screen::Home,
            draw: pixel_draw::App::default(),
            video: pixel_video::App::default(),
            motion: pixel_motion::App::default(),
            model: pixel_3d::App::default(),
            audio: pixel_audio::App::default(),
            assets,
            vector: pixel_vector::App::default(),
            recovery,
            notes: pixel_notes::App::default(),
            qr: pixel_qr::App::default(),
            inspector: pixel_inspector::App::default(),
            photo: pixel_photo::App::default(),
            subtitles: pixel_subtitles::App::default(),
            slides: pixel_slides::App::default(),
            font: pixel_font::App::default(),
            publisher: pixel_publisher::App::default(),
            comic: pixel_comic::App::default(),
            code: pixel_code::App::default(),
            mockup: pixel_mockup::App::default(),
            texture: pixel_texture::App::default(),
            cad: pixel_cad::App::default(),
            engine: pixel_engine::App::default(),
            recorder: pixel_recorder::App::default(),
            live: pixel_live::App::default(),
            opening: None,
            home: Home::default(),
            recent: Vec::new(),
            loaded_recent: false,
        }
    }
}

/// Finds out which application a project belongs to, to show its icon.
fn recent_of(path: PathBuf) -> Recent {
    let made_by = pixel_project::Project::load(&path)
        .map(|p| p.manifest.app_id)
        .unwrap_or_default();
    let app = ENTRIES
        .iter()
        .map(|e| e.info.id)
        .find(|id| *id == made_by)
        .unwrap_or(INFO.id);
    Recent { path, app }
}

impl App {
    fn current(&self) -> Option<&dyn PixelApp> {
        match self.screen {
            Screen::Home => None,
            Screen::Draw => Some(&self.draw),
            Screen::Video => Some(&self.video),
            Screen::Motion => Some(&self.motion),
            Screen::Model => Some(&self.model),
            Screen::Audio => Some(&self.audio),
            Screen::Assets => Some(&self.assets),
            Screen::Vector => Some(&self.vector),
            Screen::Recovery => Some(&self.recovery),
            Screen::Notes => Some(&self.notes),
            Screen::Qr => Some(&self.qr),
            Screen::Inspector => Some(&self.inspector),
            Screen::Photo => Some(&self.photo),
            Screen::Subtitles => Some(&self.subtitles),
            Screen::Slides => Some(&self.slides),
            Screen::Font => Some(&self.font),
            Screen::Publisher => Some(&self.publisher),
            Screen::Comic => Some(&self.comic),
            Screen::Code => Some(&self.code),
            Screen::Mockup => Some(&self.mockup),
            Screen::Texture => Some(&self.texture),
            Screen::Cad => Some(&self.cad),
            Screen::Engine => Some(&self.engine),
            Screen::Recorder => Some(&self.recorder),
            Screen::Live => Some(&self.live),
        }
    }

    fn current_mut(&mut self) -> Option<&mut dyn PixelApp> {
        match self.screen {
            Screen::Home => None,
            Screen::Draw => Some(&mut self.draw),
            Screen::Video => Some(&mut self.video),
            Screen::Motion => Some(&mut self.motion),
            Screen::Model => Some(&mut self.model),
            Screen::Audio => Some(&mut self.audio),
            Screen::Assets => Some(&mut self.assets),
            Screen::Vector => Some(&mut self.vector),
            Screen::Recovery => Some(&mut self.recovery),
            Screen::Notes => Some(&mut self.notes),
            Screen::Qr => Some(&mut self.qr),
            Screen::Inspector => Some(&mut self.inspector),
            Screen::Photo => Some(&mut self.photo),
            Screen::Subtitles => Some(&mut self.subtitles),
            Screen::Slides => Some(&mut self.slides),
            Screen::Font => Some(&mut self.font),
            Screen::Publisher => Some(&mut self.publisher),
            Screen::Comic => Some(&mut self.comic),
            Screen::Code => Some(&mut self.code),
            Screen::Mockup => Some(&mut self.mockup),
            Screen::Texture => Some(&mut self.texture),
            Screen::Cad => Some(&mut self.cad),
            Screen::Engine => Some(&mut self.engine),
            Screen::Recorder => Some(&mut self.recorder),
            Screen::Live => Some(&mut self.live),
        }
    }

    pub fn go(&mut self, screen: Screen, shell: &mut Shell) {
        self.screen = screen;
        shell.restyle();
    }

    /// Where the current application's picture can go.
    fn destinations(&self) -> impl Iterator<Item = (Screen, &'static str)> {
        const SENDERS: [Screen; 12] = [
            Screen::Texture,
            Screen::Mockup,
            Screen::Publisher,
            Screen::Comic,
            Screen::Font,
            Screen::Draw,
            Screen::Vector,
            Screen::Photo,
            Screen::Slides,
            Screen::Qr,
            Screen::Motion,
            Screen::Model,
        ];
        let from = self.screen;
        [
            (Screen::Draw, pixel_draw::INFO.name),
            (Screen::Photo, pixel_photo::INFO.name),
            (Screen::Video, pixel_video::INFO.name),
            (Screen::Motion, pixel_motion::INFO.name),
            (Screen::Slides, pixel_slides::INFO.name),
            (Screen::Publisher, pixel_publisher::INFO.name),
            (Screen::Comic, pixel_comic::INFO.name),
            (Screen::Mockup, pixel_mockup::INFO.name),
            (Screen::Texture, pixel_texture::INFO.name),
            (Screen::Notes, pixel_notes::INFO.name),
            (Screen::Assets, pixel_assets::INFO.name),
        ]
        .into_iter()
        .filter(move |(to, _)| SENDERS.contains(&from) && *to != from)
    }

    /// StudioLink: hands the picture on screen to another application and goes
    /// there. The file stays in `folder`, since some applications only link it.
    pub fn send_to(&mut self, to: Screen, folder: &Path, shell: &mut Shell) {
        let from = self.current().map_or("pixel", |app| app.info().id);
        let Some(picture) = self.current_mut().and_then(|app| app.output_picture()) else {
            return shell.error("There is nothing to send yet");
        };
        let mut number = 1;
        let path = loop {
            let path = folder.join(format!("{from}-{number}.png"));
            if !path.exists() {
                break path;
            }
            number += 1;
        };
        let written = std::fs::create_dir_all(folder)
            .map_err(pixel_core::Error::from)
            .and_then(|()| pixel_media::images::save_png(&picture, &path));
        if let Err(e) = written {
            return shell.error(e);
        }
        self.go(to, shell);
        // A slide of its own, so that nothing on the current one is replaced.
        if to == Screen::Slides {
            self.slides.add(false);
        }
        if let Some(app) = self.current_mut() {
            app.file_dropped(path, shell);
        }
    }

    fn remember(&mut self, path: &Path, shell: &mut Shell) {
        let path = path.with_extension("pixel");
        if !path.is_file() {
            return;
        }
        self.recent.retain(|p| p.path != path);
        self.recent.insert(0, recent_of(path));
        self.recent.truncate(RECENT);
        let list: Vec<String> = self
            .recent
            .iter()
            .map(|p| p.path.to_string_lossy().into_owned())
            .collect();
        shell.settings.extra.insert("recent".into(), list.into());
        shell.save_settings();
    }

    /// Sends a file to the application that understands it.
    pub fn open_file(&mut self, path: PathBuf, shell: &mut Shell) {
        let model = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("obj"));
        let drawing = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
        let text = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"));
        let captions = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("srt") || e.eq_ignore_ascii_case("vtt"));
        let screen = match kind_of(&path) {
            _ if text => Screen::Notes,
            _ if captions => Screen::Subtitles,
            _ if model => Screen::Model,
            _ if drawing => Screen::Vector,
            MediaKind::Audio => Screen::Audio,
            MediaKind::Image => Screen::Draw,
            MediaKind::Video => Screen::Video,
            MediaKind::Project => match pixel_project::Project::load(&path) {
                Ok(project) if project.manifest.app_id == pixel_audio::INFO.id => Screen::Audio,
                Ok(project) if project.manifest.app_id == pixel_video::INFO.id => Screen::Video,
                Ok(project) if project.manifest.app_id == pixel_motion::INFO.id => Screen::Motion,
                Ok(project) if project.manifest.app_id == pixel_3d::INFO.id => Screen::Model,
                Ok(project) if project.manifest.app_id == pixel_vector::INFO.id => Screen::Vector,
                Ok(project) if project.manifest.app_id == pixel_notes::INFO.id => Screen::Notes,
                Ok(project) if project.manifest.app_id == pixel_qr::INFO.id => Screen::Qr,
                Ok(project) if project.manifest.app_id == pixel_live::INFO.id => Screen::Live,
                Ok(project) if project.manifest.app_id == pixel_recorder::INFO.id => {
                    Screen::Recorder
                }
                Ok(project) if project.manifest.app_id == pixel_engine::INFO.id => Screen::Engine,
                Ok(project) if project.manifest.app_id == pixel_cad::INFO.id => Screen::Cad,
                Ok(project) if project.manifest.app_id == pixel_texture::INFO.id => Screen::Texture,
                Ok(project) if project.manifest.app_id == pixel_mockup::INFO.id => Screen::Mockup,
                Ok(project) if project.manifest.app_id == pixel_code::INFO.id => Screen::Code,
                Ok(project) if project.manifest.app_id == pixel_comic::INFO.id => Screen::Comic,
                Ok(project) if project.manifest.app_id == pixel_publisher::INFO.id => {
                    Screen::Publisher
                }
                Ok(project) if project.manifest.app_id == pixel_font::INFO.id => Screen::Font,
                Ok(project) if project.manifest.app_id == pixel_slides::INFO.id => Screen::Slides,
                Ok(project) if project.manifest.app_id == pixel_subtitles::INFO.id => {
                    Screen::Subtitles
                }
                Ok(project) if project.manifest.app_id == pixel_photo::INFO.id => Screen::Photo,
                _ if self.screen == Screen::Inspector => Screen::Inspector,
                Ok(_) => Screen::Draw,
                Err(e) => return shell.error(e),
            },
            _ => return shell.error(format!("Unsupported file: {}", path.display())),
        };
        if kind_of(&path) == MediaKind::Project {
            self.remember(&path, shell);
        }
        self.go(screen, shell);
        if let Some(app) = self.current_mut() {
            app.file_dropped(path, shell);
        }
    }

    fn home(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if !std::mem::replace(&mut self.loaded_recent, true) {
            if let Some(list) = shell
                .settings
                .extra
                .get("recent")
                .and_then(|v| v.as_array())
            {
                self.recent = list
                    .iter()
                    .filter_map(|v| v.as_str())
                    .map(PathBuf::from)
                    .filter(|p| p.is_file())
                    .take(RECENT)
                    .map(recent_of)
                    .collect();
            }
        }
        match home::show(ui, shell, &mut self.home, &ENTRIES, &self.recent) {
            Some(Action::CheckUpdates) => shell.check_updates(),
            Some(Action::Launch(index)) => {
                let (time, from) = ui.input(|i| (i.time, i.pointer.interact_pos()));
                if ui.style().animation_time > 0.0 {
                    self.opening = Some(Opening {
                        start: time,
                        from: from.unwrap_or(ui.max_rect().center()),
                        info: ENTRIES[index].info,
                    });
                }
                self.go(SCREENS[index], shell);
            }
            Some(Action::OpenDialog) => shell.open("hub-open", "Open project…", &["pixel"]),
            Some(Action::OpenFile(path)) => self.open_file(path, shell),
            None => {}
        }
    }

    /// Draws the splash of the application being opened.
    fn splash(&mut self, ctx: &egui::Context) {
        let Some(opening) = &self.opening else {
            return;
        };
        let t = ((ctx.input(|i| i.time) - opening.start) / OPENING) as f32;
        if t >= 1.0 {
            self.opening = None;
            return;
        }
        ctx.request_repaint();
        let screen = ctx.content_rect();
        let grow = egui::emath::easing::cubic_out((t / 0.6).min(1.0));
        let fade = 1.0 - ((t - 0.6) / 0.4).clamp(0.0, 1.0);
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("pixel-hub-splash"),
        ));
        let [r, g, b] = opening.info.accent;
        let accent = egui::Color32::from_rgb(r, g, b).lerp_to_gamma(egui::Color32::BLACK, 0.45);
        painter.circle_filled(
            opening.from,
            grow * screen.size().length(),
            accent.gamma_multiply(fade),
        );
        let icon = pixel_ui::brand::icon(ctx, opening.info.id);
        let side =
            72.0 + 48.0 * egui::emath::easing::back_out((t / 0.7).min(1.0)) + 40.0 * (1.0 - fade);
        painter.image(
            icon.id(),
            egui::Rect::from_center_size(screen.center(), egui::Vec2::splat(side)),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE.gamma_multiply(fade * grow),
        );
    }
}

impl PixelApp for App {
    fn info(&self) -> AppInfo {
        self.current().map_or(INFO, |app| app.info())
    }

    fn panels(&self) -> Vec<PanelSpec> {
        self.current().map_or_else(Vec::new, |app| app.panels())
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        if let Some(app) = self.current_mut() {
            app.panel(id, ui, shell);
        }
    }

    fn has_toolbar(&self) -> bool {
        self.screen != Screen::Home
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if let Some(app) = self.current_mut() {
            app.toolbar(ui, shell);
        }
    }

    fn menus(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if self.screen != Screen::Home && ui.button(format!("‹ {}", shell.t("Home"))).clicked() {
            self.go(Screen::Home, shell);
        }
        if let Some(app) = self.current_mut() {
            app.menus(ui, shell);
        }
        let destinations: Vec<_> = self.destinations().collect();
        if destinations.is_empty() {
            return;
        }
        ui.menu_button(shell.t("Send to"), |ui| {
            for (to, name) in destinations {
                if ui.button(name).clicked() {
                    let folder = pixel_platform::config_dir().join("studiolink");
                    self.send_to(to, &folder, shell);
                    ui.close();
                }
            }
        });
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        match self.current_mut() {
            Some(app) => app.workspace(ui, shell),
            None => self.home(ui, shell),
        }
    }

    fn status(&self) -> String {
        self.current().map_or_else(String::new, |app| app.status())
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        self.splash(ctx);
        if let Some(app) = self.current_mut() {
            app.update(ctx, shell);
        }
        // Background work finishes even while another screen is shown.
        if self.screen != Screen::Video {
            self.video.poll(shell);
        }
        if self.screen != Screen::Audio {
            self.audio.poll(shell);
        }
        if let Some(path) = self
            .assets
            .send
            .take()
            .or_else(|| self.recovery.send.take())
        {
            self.open_file(path, shell);
        }
    }

    /// Every application keeps its work, not only the one on screen.
    fn snapshots(&mut self) -> Vec<pixel_project::Project> {
        [
            self.draw.snapshots(),
            self.video.snapshots(),
            self.motion.snapshots(),
            self.model.snapshots(),
            self.audio.snapshots(),
            self.vector.snapshots(),
            self.live.snapshots(),
            self.recorder.snapshots(),
            self.engine.snapshots(),
            self.cad.snapshots(),
            self.texture.snapshots(),
            self.mockup.snapshots(),
            self.code.snapshots(),
            self.comic.snapshots(),
            self.publisher.snapshots(),
            self.font.snapshots(),
            self.slides.snapshots(),
            self.subtitles.snapshots(),
            self.photo.snapshots(),
            self.qr.snapshots(),
            self.notes.snapshots(),
        ]
        .concat()
    }

    fn file_chosen(&mut self, tag: &str, path: PathBuf, shell: &mut Shell) {
        if tag == "hub-open" {
            return self.open_file(path, shell);
        }
        let project = matches!(tag, "open" | "save");
        if let Some(app) = self.current_mut() {
            app.file_chosen(tag, path.clone(), shell);
        }
        if project {
            self.remember(&path, shell);
        }
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        if self.screen == Screen::Inspector {
            self.inspector.file_dropped(path, shell);
        } else if self.screen == Screen::Assets {
            self.assets.file_dropped(path, shell);
        } else if self.screen == Screen::Notes && kind_of(&path) != MediaKind::Project {
            // Anything dropped on a note is meant to go into it.
            self.notes.file_dropped(path, shell);
        } else if self.screen == Screen::Qr && kind_of(&path) == MediaKind::Image {
            self.qr.file_dropped(path, shell);
        } else if self.screen == Screen::Photo && kind_of(&path) == MediaKind::Image {
            self.photo.file_dropped(path, shell);
        } else if self.screen == Screen::Code {
            self.code.file_dropped(path, shell);
        } else if self.screen == Screen::Comic && kind_of(&path) == MediaKind::Image {
            self.comic.file_dropped(path, shell);
        } else if self.screen == Screen::Publisher && kind_of(&path) == MediaKind::Image {
            self.publisher.file_dropped(path, shell);
        } else if self.screen == Screen::Font && kind_of(&path) != MediaKind::Project {
            self.font.file_dropped(path, shell);
        } else if self.screen == Screen::Slides && kind_of(&path) == MediaKind::Image {
            self.slides.file_dropped(path, shell);
        } else if self.screen == Screen::Subtitles && kind_of(&path) != MediaKind::Project {
            self.subtitles.file_dropped(path, shell);
        } else {
            self.open_file(path, shell);
        }
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
