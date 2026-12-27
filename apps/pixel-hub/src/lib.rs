//! PIXEL Hub: one application with the whole suite inside.

mod home;

use home::{Action, Entry};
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

const RECENT: usize = 5;

const ENTRIES: [Entry; 3] = [
    Entry {
        info: pixel_draw::INFO,
        icon: pixel_draw::ICON,
    },
    Entry {
        info: pixel_audio::INFO,
        icon: pixel_audio::ICON,
    },
    Entry {
        info: pixel_assets::INFO,
        icon: pixel_assets::ICON,
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Screen {
    #[default]
    Home,
    Draw,
    Audio,
    Assets,
}

pub struct App {
    pub screen: Screen,
    draw: pixel_draw::App,
    audio: pixel_audio::App,
    assets: pixel_assets::App,
    icons: Vec<egui::TextureHandle>,
    recent: Vec<PathBuf>,
    loaded_recent: bool,
}

impl Default for App {
    fn default() -> Self {
        let mut assets = pixel_assets::App::default();
        assets.can_open = true;
        Self {
            screen: Screen::Home,
            draw: pixel_draw::App::default(),
            audio: pixel_audio::App::default(),
            assets,
            icons: Vec::new(),
            recent: Vec::new(),
            loaded_recent: false,
        }
    }
}

impl App {
    fn current(&self) -> Option<&dyn PixelApp> {
        match self.screen {
            Screen::Home => None,
            Screen::Draw => Some(&self.draw),
            Screen::Audio => Some(&self.audio),
            Screen::Assets => Some(&self.assets),
        }
    }

    fn current_mut(&mut self) -> Option<&mut dyn PixelApp> {
        match self.screen {
            Screen::Home => None,
            Screen::Draw => Some(&mut self.draw),
            Screen::Audio => Some(&mut self.audio),
            Screen::Assets => Some(&mut self.assets),
        }
    }

    pub fn go(&mut self, screen: Screen, shell: &mut Shell) {
        self.screen = screen;
        shell.restyle();
    }

    fn remember(&mut self, path: &Path, shell: &mut Shell) {
        let path = path.with_extension("pixel");
        if !path.is_file() {
            return;
        }
        self.recent.retain(|p| *p != path);
        self.recent.insert(0, path);
        self.recent.truncate(RECENT);
        let list: Vec<String> = self
            .recent
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        shell.settings.extra.insert("recent".into(), list.into());
        shell.save_settings();
    }

    /// Sends a file to the application that understands it.
    pub fn open_file(&mut self, path: PathBuf, shell: &mut Shell) {
        let screen = match kind_of(&path) {
            MediaKind::Audio => Screen::Audio,
            MediaKind::Image => Screen::Draw,
            MediaKind::Project => match pixel_project::Project::load(&path) {
                Ok(project) if project.manifest.app_id == pixel_audio::INFO.id => Screen::Audio,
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
                    .collect();
            }
        }
        if self.icons.is_empty() {
            for entry in &ENTRIES {
                let image = eframe::icon_data::from_png_bytes(entry.icon).unwrap_or_default();
                let size = [image.width as usize, image.height as usize];
                self.icons.push(ui.ctx().load_texture(
                    entry.info.id,
                    egui::ColorImage::from_rgba_unmultiplied(size, &image.rgba),
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        match home::show(ui, shell, &ENTRIES, &self.icons, &self.recent) {
            Some(Action::Launch(0)) => self.go(Screen::Draw, shell),
            Some(Action::Launch(1)) => self.go(Screen::Audio, shell),
            Some(Action::Launch(_)) => self.go(Screen::Assets, shell),
            Some(Action::OpenDialog) => shell.open("hub-open", "Open project…", &["pixel"]),
            Some(Action::OpenFile(path)) => self.open_file(path, shell),
            None => {}
        }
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
        if let Some(app) = self.current_mut() {
            app.update(ctx, shell);
        }
        // Audio keeps decoding and exporting while another screen is shown.
        if self.screen != Screen::Audio {
            self.audio.poll(shell);
        }
        if let Some(path) = self.assets.send.take() {
            self.open_file(path, shell);
        }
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
        if self.screen == Screen::Assets {
            self.assets.file_dropped(path, shell);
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
