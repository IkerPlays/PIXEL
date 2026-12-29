//! PIXEL Engine: make small platform games.

pub mod game;
pub mod web;

use game::{Game, Input, Level, Tile, BODY, RATE};
use pixel_core::{AppInfo, Error, Result};
use pixel_media::{kind_of, MediaKind};
use pixel_project::Project;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-engine.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-engine",
    name: "PIXEL Engine",
    tagline: "Make platform games and share them.",
    accent: [90, 200, 90],
};

const ENTRY: &str = "level.json";
const UNDO: usize = 100;

pub struct App {
    pub level: Level,
    saved: Level,
    pub brush: Tile,
    /// The running game, when playing.
    pub game: Option<Game>,
    /// Buttons held on screen, for touch.
    touch: Input,
    pending: f32,
    project_path: Option<PathBuf>,
    undo: Vec<Level>,
    committed: Level,
}

impl Default for App {
    fn default() -> Self {
        Self {
            level: Level::demo(),
            saved: Level::demo(),
            brush: Tile::Wall,
            game: None,
            touch: Input::default(),
            pending: 0.0,
            project_path: None,
            undo: Vec::new(),
            committed: Level::demo(),
        }
    }
}

impl App {
    pub fn unsaved(&self) -> bool {
        self.level != self.saved
    }

    pub fn play(&mut self) {
        self.game = Some(Game::new(&self.level));
        self.pending = 0.0;
    }

    pub fn stop(&mut self) {
        self.game = None;
        self.touch = Input::default();
    }

    pub fn commit(&mut self) {
        if self.level != self.committed {
            self.undo
                .push(std::mem::replace(&mut self.committed, self.level.clone()));
            if self.undo.len() > UNDO {
                self.undo.remove(0);
            }
        }
    }

    pub fn undo(&mut self) {
        self.commit();
        if let Some(level) = self.undo.pop() {
            self.level = level.clone();
            self.committed = level;
        }
    }

    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        let json = serde_json::to_vec(&self.level).map_err(|e| Error::msg(e.to_string()))?;
        project.entries.insert(ENTRY.into(), json);
        Ok(project)
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = self.project(&name)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved = self.level.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let bytes = project
            .entries
            .get(ENTRY)
            .ok_or_else(|| Error::msg("the project has no level"))?;
        let level: Level =
            serde_json::from_slice(bytes).map_err(|e| Error::msg(format!("invalid level: {e}")))?;
        if !level.valid() {
            return Err(Error::msg("the level has an impossible size"));
        }
        *self = Self {
            saved: level.clone(),
            committed: level.clone(),
            level,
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
            _ => shell.save("save", "Save project…", "level.pixel", &["pixel"]),
        }
    }

    fn side(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if self.game.is_some() {
            if widgets::primary_button(ui, &shell.t("Stop")).clicked() {
                self.stop();
            }
            ui.weak(shell.t("Arrows or WASD to move, Space to jump, R to restart."));
            return;
        }
        if widgets::primary_button(ui, &shell.t("Play")).clicked() {
            self.play();
        }
        ui.separator();
        ui.label(shell.t("Brush"));
        for (tile, name) in Tile::ALL {
            ui.selectable_value(&mut self.brush, tile, shell.t(name));
        }
        ui.separator();
        ui.label(shell.t("Name"));
        ui.add(egui::TextEdit::singleline(&mut self.level.name).desired_width(f32::INFINITY));
        if ui.button(shell.t("Clear the level")).clicked() {
            // Undo brings it back.
            self.commit();
            self.level = Level::empty(&self.level.name);
        }
    }

    /// Runs the game for the time that has passed.
    fn run(&mut self, ctx: &egui::Context) {
        let Some(game) = &mut self.game else {
            return;
        };
        let typing = ctx.egui_wants_keyboard_input();
        let input = ctx.input(|i| {
            use egui::Key;
            let down = |keys: &[Key]| !typing && keys.iter().any(|&k| i.key_down(k));
            Input {
                left: self.touch.left || down(&[Key::ArrowLeft, Key::A]),
                right: self.touch.right || down(&[Key::ArrowRight, Key::D]),
                jump: self.touch.jump || down(&[Key::ArrowUp, Key::W, Key::Space]),
            }
        });
        if !typing && ctx.input(|i| i.key_pressed(egui::Key::R)) {
            *game = Game::new(&self.level);
        }
        self.pending = (self.pending + ctx.input(|i| i.stable_dt)).min(0.25);
        while self.pending >= 1.0 / RATE {
            game.step(input);
            self.pending -= 1.0 / RATE;
        }
        ctx.request_repaint();
    }

    fn canvas(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let playing = self.game.is_some();
        let touch = playing && ui.input(|i| i.has_touch_screen());
        let mut room = ui.available_size() - egui::vec2(24.0, 24.0);
        if touch {
            room.y -= 80.0;
        }
        let (w, h) = (self.level.width as f32, self.level.height as f32);
        let s = (room.x / w).min(room.y / h).max(4.0);
        ui.add_space(12.0);
        ui.vertical_centered(|ui| {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(w, h) * s, egui::Sense::click_and_drag());
            if !playing {
                if let Some(at) = response.interact_pointer_pos() {
                    let cell = (at - rect.min) / s;
                    if cell.x >= 0.0 && cell.y >= 0.0 {
                        let erase = ui.input(|i| i.pointer.secondary_down());
                        let tile = if erase { Tile::Empty } else { self.brush };
                        self.level.set(cell.x as usize, cell.y as usize, tile);
                    }
                }
            }
            draw(
                &ui.painter_at(rect),
                rect.min,
                s,
                self.game.as_ref(),
                &self.level,
            );
            if touch {
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() - 260.0).max(0.0) / 2.0);
                    let button = |ui: &mut egui::Ui, text| {
                        ui.add_sized([76.0, 56.0], egui::Button::new(text))
                            .is_pointer_button_down_on()
                    };
                    self.touch = Input {
                        left: button(ui, "◀"),
                        right: button(ui, "▶"),
                        jump: button(ui, "▲"),
                    };
                });
            }
            if self.game.as_ref().is_some_and(|g| g.won) {
                ui.heading(shell.t("You win!"));
            }
        });
    }
}

fn draw(painter: &egui::Painter, origin: egui::Pos2, s: f32, game: Option<&Game>, level: &Level) {
    let level = game.map_or(level, |g| &g.level);
    let rect = |x: f32, y: f32, w: f32, h: f32| {
        egui::Rect::from_min_size(origin + egui::vec2(x, y) * s, egui::vec2(w, h) * s)
    };
    let boxed = |x, y, w, h, color: [u8; 3]| {
        let color = egui::Color32::from_rgb(color[0], color[1], color[2]);
        painter.rect_filled(rect(x, y, w, h), 0.0, color);
    };
    boxed(
        0.0,
        0.0,
        level.width as f32,
        level.height as f32,
        [26, 31, 51],
    );
    let creature = |color, x: f32, y: f32| {
        boxed(x, y, BODY.0, BODY.1, color);
        for eye in [0.12, 0.42] {
            boxed(x + eye, y + 0.18, 0.16, 0.2, [255; 3]);
            boxed(x + eye + 0.06, y + 0.25, 0.08, 0.1, [17; 3]);
        }
    };
    for ty in 0..level.height {
        for tx in 0..level.width {
            let (x, y) = (tx as f32, ty as f32);
            let point = |px: f32, py: f32| origin + egui::vec2(x + px, y + py) * s;
            match level.tile(tx as i32, ty as i32) {
                Tile::Wall => {
                    boxed(x, y, 1.0, 1.0, [106, 115, 144]);
                    boxed(x, y, 1.0, 0.18, [132, 142, 174]);
                }
                Tile::Goal => {
                    boxed(x + 0.2, y, 0.1, 1.0, [232, 234, 242]);
                    boxed(x + 0.3, y + 0.05, 0.6, 0.4, [76, 217, 138]);
                }
                Tile::Coin => {
                    let gold = egui::Color32::from_rgb(255, 210, 74);
                    painter.circle_filled(point(0.5, 0.5), 0.25 * s, gold);
                }
                Tile::Spike => {
                    for i in 0..3 {
                        let left = i as f32 / 3.0;
                        painter.add(egui::Shape::convex_polygon(
                            vec![
                                point(left, 1.0),
                                point(left + 1.0 / 6.0, 0.4),
                                point(left + 1.0 / 3.0, 1.0),
                            ],
                            egui::Color32::from_rgb(232, 106, 106),
                            egui::Stroke::NONE,
                        ));
                    }
                }
                // Markers of the editor; while playing they are creatures.
                Tile::Start => {
                    if game.is_none() {
                        creature([74, 168, 255], x + 0.15, y + 0.1);
                    }
                }
                Tile::Enemy => creature([194, 86, 155], x + 0.15, y + 0.1),
                Tile::Empty => {}
            }
        }
    }
    if let Some(game) = game {
        for e in &game.enemies {
            creature([194, 86, 155], e.x, e.y);
        }
        creature([74, 168, 255], game.x, game.y);
        painter.text(
            origin + egui::vec2(0.4, 0.3) * s,
            egui::Align2::LEFT_TOP,
            format!("● {}   × {}", game.coins, game.deaths),
            egui::FontId::proportional((0.7 * s).max(10.0)),
            egui::Color32::WHITE,
        );
    } else {
        let faint = egui::Stroke::new(1.0, egui::Color32::from_white_alpha(14));
        for x in 1..level.width {
            let x = origin.x + x as f32 * s;
            painter.vline(x, origin.y..=origin.y + level.height as f32 * s, faint);
        }
        for y in 1..level.height {
            let y = origin.y + y as f32 * s;
            painter.hline(origin.x..=origin.x + level.width as f32 * s, y, faint);
        }
    }
}

impl PixelApp for App {
    fn info(&self) -> AppInfo {
        INFO
    }

    fn panels(&self) -> Vec<PanelSpec> {
        vec![PanelSpec {
            id: "level",
            title: "Level",
            dock: Dock::Left,
            size: 200.0,
        }]
    }

    fn panel(&mut self, _id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        self.side(ui, shell);
    }

    fn has_toolbar(&self) -> bool {
        false
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        self.canvas(ui, shell);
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
            if ui.button(shell.t("Export game…")).clicked() {
                shell.save("game", "Export game…", "game.html", &["html"]);
                ui.close();
            }
        });
    }

    fn status(&self) -> String {
        let mark = if self.unsaved() { " •" } else { "" };
        format!("{}{mark}", self.level.name)
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        self.run(ctx);
        if !ctx.input(|i| i.pointer.any_down()) && !ctx.egui_wants_keyboard_input() {
            self.commit();
        }
        if shell.shortcut(ctx, "file.save", "Ctrl+S") {
            self.save(shell, false);
        }
        if self.game.is_none() && shell.shortcut(ctx, "edit.undo", "Ctrl+Z") {
            self.undo();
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
            "game" => {
                let path = path.with_extension("html");
                let result = web::html(&self.level)
                    .and_then(|page| std::fs::write(&path, page).map_err(Error::from));
                if result.is_ok() {
                    shell.exported(&path);
                }
                shell.report(result, "Copy exported");
            }
            _ => {}
        }
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        match kind_of(&path) {
            MediaKind::Project => self.file_chosen("open", path, shell),
            _ => shell.error(format!("Unsupported file: {}", path.display())),
        }
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
