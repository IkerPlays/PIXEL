//! The window layout common to all applications: menu bar, toolbar, dockable panels
//! (bottom tabs on narrow screens), status bar, notifications and settings.

use crate::dialogs::{self, Browser, DialogKind, Request};
use crate::i18n::{languages, Strings};
use crate::motion::{appear, entrance};
use crate::theme::Palette;
use crate::updates::{artifact_name, Updater};
use crate::widgets;
use egui::{Key, KeyboardShortcut, Modifiers};
use pixel_core::AppInfo;
use pixel_settings::{Settings, ThemeChoice};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dock {
    Left,
    Right,
    Bottom,
}

#[derive(Debug, Clone, Copy)]
pub struct PanelSpec {
    pub id: &'static str,
    /// Localization key.
    pub title: &'static str,
    pub dock: Dock,
    /// Initial width (side panels) or height (bottom panel).
    pub size: f32,
}

/// What an application provides; the shell does the rest.
pub trait PixelApp: 'static {
    fn info(&self) -> AppInfo;
    fn panels(&self) -> Vec<PanelSpec>;
    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell);
    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell);
    fn has_toolbar(&self) -> bool {
        true
    }
    fn toolbar(&mut self, _ui: &mut egui::Ui, _shell: &mut Shell) {}
    /// Application menus, placed before the shared View and Settings menus.
    fn menus(&mut self, _ui: &mut egui::Ui, _shell: &mut Shell) {}
    fn status(&self) -> String {
        String::new()
    }
    /// Keyboard shortcuts, timers and modal windows. Called once per frame.
    fn update(&mut self, _ctx: &egui::Context, _shell: &mut Shell) {}
    /// Projects with work worth keeping, for autosave. Identical ones are only
    /// stored once, so this may return the same content again.
    fn snapshots(&mut self) -> Vec<pixel_project::Project> {
        Vec::new()
    }
    /// The work on screen as a picture, to hand over to another application.
    fn output_picture(&mut self) -> Option<pixel_renderer::Raster> {
        None
    }
    /// A file chosen in a dialog (`tag` identifies the request).
    fn file_chosen(&mut self, tag: &str, path: PathBuf, shell: &mut Shell);
    /// A file dropped on the window.
    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell);
}

struct Toast {
    text: String,
    error: bool,
    born: f64,
    until: f64,
}

/// Shows a message; one already on screen stays longer instead of appearing twice.
fn add_toast(toasts: &mut Vec<Toast>, text: String, error: bool, now: f64) {
    let until = now + if error { 8.0 } else { 3.5 };
    match toasts
        .iter_mut()
        .find(|t| t.text == text && t.error == error && t.until > now)
    {
        Some(shown) => shown.until = until,
        None => toasts.push(Toast {
            text,
            error,
            born: now,
            until,
        }),
    }
}

pub struct Shell {
    pub settings: Settings,
    strings: Strings,
    settings_path: Option<PathBuf>,
    toasts: Vec<Toast>,
    pending_toasts: Vec<(String, bool)>,
    request: Option<Request>,
    browser: Option<Browser>,
    /// The request waiting for the system file picker.
    picking: Option<&'static str>,
    restyle: bool,
    about: bool,
    compact: bool,
    mobile_tab: Option<&'static str>,
    /// Kept while the sheet slides closed.
    sheet_tab: Option<&'static str>,
    updater: Updater,
    /// The application whose package is installed (the Hub hosts several).
    package: Option<&'static str>,
}

impl Shell {
    pub fn new(settings: Settings, settings_path: Option<PathBuf>) -> Self {
        Self {
            strings: Strings::load(&settings.language),
            settings,
            settings_path,
            toasts: Vec::new(),
            pending_toasts: Vec::new(),
            request: None,
            browser: None,
            picking: None,
            restyle: true,
            about: false,
            compact: false,
            mobile_tab: None,
            sheet_tab: None,
            updater: Updater::Idle,
            package: None,
        }
    }

    pub fn load() -> Self {
        let path = Settings::file_in(&pixel_platform::config_dir());
        let first_run = !path.exists();
        let mut settings = Settings::load(&path);
        if first_run {
            // Start in the system's language when there is a translation for it.
            let system = sys_locale::get_locale().unwrap_or_default();
            if let Some((code, _)) = languages().into_iter().find(|(c, _)| system.starts_with(c)) {
                settings.language = code.to_owned();
            }
        }
        Self::new(settings, Some(path))
    }

    pub fn t(&self, key: &str) -> String {
        self.strings.get(key)
    }

    /// True on narrow screens such as phones.
    pub fn compact(&self) -> bool {
        self.compact
    }

    pub fn info(&mut self, text: impl Into<String>) {
        self.pending_toasts.push((text.into(), false));
    }

    pub fn error(&mut self, text: impl std::fmt::Display) {
        log::error!("{text}");
        self.pending_toasts.push((text.to_string(), true));
    }

    /// Reports the outcome of an operation.
    pub fn report<E: std::fmt::Display>(&mut self, result: Result<(), E>, success: &str) {
        match result {
            Ok(()) => self.info(self.t(success)),
            Err(e) => self.error(e),
        }
    }

    pub fn last_message(&self) -> Option<&str> {
        self.pending_toasts
            .last()
            .map(|(t, _)| t.as_str())
            .or_else(|| self.toasts.last().map(|t| t.text.as_str()))
    }

    fn ask(
        &mut self,
        kind: DialogKind,
        tag: &'static str,
        title: &str,
        extensions: &'static [&'static str],
        file_name: &str,
    ) {
        self.request = Some(Request {
            kind,
            tag,
            title: self.t(title),
            extensions,
            file_name: file_name.to_owned(),
        });
    }

    /// Makes a saved file reachable by other applications where the system hides it.
    fn publish(paths: &[PathBuf]) {
        if cfg!(target_os = "android") {
            for path in paths {
                // Applications add the extension that the dialog's name may lack.
                let found = [
                    Some(path.clone()),
                    ["pixel", "png", "wav", "svg"]
                        .iter()
                        .map(|e| path.with_extension(e))
                        .find(|p| p.is_file()),
                ];
                if let Some(file) = found.into_iter().flatten().find(|p| p.is_file()) {
                    crate::bridge::publish(&file);
                }
            }
        }
    }

    /// Call when a file written in the background is complete.
    pub fn exported(&mut self, path: &std::path::Path) {
        Self::publish(&[path.to_path_buf()]);
    }

    pub fn open(&mut self, tag: &'static str, title: &str, extensions: &'static [&'static str]) {
        self.ask(DialogKind::Open, tag, title, extensions, "");
    }

    pub fn open_many(
        &mut self,
        tag: &'static str,
        title: &str,
        extensions: &'static [&'static str],
    ) {
        self.ask(DialogKind::OpenMany, tag, title, extensions, "");
    }

    pub fn save(
        &mut self,
        tag: &'static str,
        title: &str,
        file_name: &str,
        extensions: &'static [&'static str],
    ) {
        self.ask(DialogKind::Save, tag, title, extensions, file_name);
    }

    pub fn pick_folder(&mut self, tag: &'static str, title: &str) {
        self.ask(DialogKind::Folder, tag, title, &[], "");
    }

    /// True once when the shortcut for `action` is pressed. Settings may override `default`.
    pub fn shortcut(&self, ctx: &egui::Context, action: &str, default: &str) -> bool {
        let text = self
            .settings
            .shortcuts
            .get(action)
            .map_or(default, String::as_str);
        let Some(shortcut) = parse_shortcut(text) else {
            return false;
        };
        // Do not steal keys from text fields, except to save: nothing in a
        // text field uses that, and it is when one most wants to.
        let saves = action == "file.save" && shortcut.modifiers.command;
        if !saves && ctx.egui_wants_keyboard_input() {
            return false;
        }
        ctx.input_mut(|i| i.consume_shortcut(&shortcut))
    }

    /// Re-applies theme and accent on the next frame.
    pub fn restyle(&mut self) {
        self.restyle = true;
    }

    fn update_channel_allows_previews(&self) -> bool {
        self.settings.extra.get("preview_updates") == Some(&true.into())
    }

    /// Looks for a newer release now, showing the answer.
    pub fn check_updates(&mut self) {
        if let Some(id) = self.package {
            self.start_update_check(id, true);
        }
    }

    pub(crate) fn start_update_check(&mut self, app_id: &'static str, manual: bool) {
        self.package = Some(app_id);
        let automatic = self.settings.extra.get("check_updates") != Some(&false.into());
        if (manual || automatic) && matches!(self.updater, Updater::Idle | Updater::Available(_)) {
            let previews = self.update_channel_allows_previews();
            self.updater = Updater::check(artifact_name(app_id), previews, manual);
        }
    }

    fn update_banner(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        match std::mem::take(&mut self.updater) {
            Updater::Idle => {}
            Updater::Checking(job, manual) => match job.poll() {
                None => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(300));
                    self.updater = Updater::Checking(job, manual);
                }
                Some(Some(Ok(Some(update)))) => {
                    self.updater = Updater::Available(update);
                    ctx.request_repaint();
                }
                Some(Some(Ok(None))) if manual => self.info(self.t("PIXEL is up to date")),
                Some(Some(Err(e))) if manual => {
                    self.error(format!("{}: {e}", self.t("Could not check for updates")));
                }
                _ => {}
            },
            Updater::Available(update) => {
                let mut keep = true;
                let mut install = false;
                egui::Panel::top("pixel-update").show(ui, |ui| {
                    ui.add_space(3.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(format!(
                            "{} {}",
                            self.t("New version available:"),
                            update.version
                        ));
                        if update.package.is_some() {
                            install = ui.button(self.t("Update")).clicked();
                        } else {
                            ui.hyperlink_to(self.t("Open download page"), &update.page);
                        }
                        keep = !ui.button(self.t("Later")).clicked();
                    });
                });
                if install {
                    self.updater = Updater::install(update);
                    ctx.request_repaint();
                } else if keep {
                    self.updater = Updater::Available(update);
                }
            }
            Updater::Installing(job, update) => match job.poll() {
                None => {
                    egui::Panel::top("pixel-update").show(ui, |ui| {
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(self.t("Downloading update…"));
                        });
                    });
                    self.updater = Updater::Installing(job, update);
                }
                Some(Some(Ok(pixel_update::Outcome::Restart(program)))) => {
                    self.updater = Updater::Ready(program);
                    ctx.request_repaint();
                }
                Some(Some(Ok(pixel_update::Outcome::HandedOff(message)))) => self.info(message),
                Some(Some(Err(e))) => {
                    self.error(e);
                    self.updater = Updater::Available(update);
                }
                Some(None) => self.error("the update stopped unexpectedly"),
            },
            Updater::Ready(program) => {
                let mut restart = false;
                egui::Panel::top("pixel-update").show(ui, |ui| {
                    ui.add_space(3.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(self.t("Update installed. Save your work, then restart."));
                        restart = ui.button(self.t("Restart")).clicked();
                    });
                });
                if restart {
                    match pixel_update::restart(&program) {
                        Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                        Err(e) => self.error(e),
                    }
                }
                self.updater = Updater::Ready(program);
            }
        }
    }

    /// Projects of this application opened or saved lately, newest first.
    pub fn recent(&self, app_id: &str) -> Vec<PathBuf> {
        let list = self.settings.workspace.get(&format!("{app_id}.recent"));
        let list = list.and_then(|v| v.as_array());
        list.into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(PathBuf::from))
            .collect()
    }

    /// Remembers `path` if it now holds a project of this application.
    fn remember(&mut self, app_id: &str, path: &std::path::Path) {
        // Phones hand over temporary copies, which would not open again.
        if pixel_platform::is_mobile() {
            return;
        }
        // Saving may have added the extension that the dialog's name lacked.
        let path = match path.extension() {
            Some(e) if e.eq_ignore_ascii_case("pixel") => path.to_path_buf(),
            _ => path.with_extension("pixel"),
        };
        if !pixel_project::Project::load(&path).is_ok_and(|p| p.manifest.app_id == app_id) {
            return;
        }
        let path = std::path::absolute(&path).unwrap_or(path);
        let mut list = self.recent(app_id);
        list.retain(|p| p != &path);
        list.insert(0, path);
        list.truncate(8);
        let list: Vec<serde_json::Value> = list
            .iter()
            .filter_map(|p| p.to_str().map(Into::into))
            .collect();
        self.settings
            .workspace
            .insert(format!("{app_id}.recent"), list.into());
        self.persist();
    }

    fn animations(&self) -> bool {
        self.settings.extra.get("animations") != Some(&false.into())
    }

    /// Writes preferences that an application changed.
    pub fn save_settings(&mut self) {
        self.persist();
    }

    fn persist(&mut self) {
        if let Some(path) = &self.settings_path {
            if let Err(e) = self.settings.save(path) {
                self.error(format!("could not save settings: {e}"));
            }
        }
    }
}

pub fn parse_shortcut(text: &str) -> Option<KeyboardShortcut> {
    let mut modifiers = Modifiers::NONE;
    let mut key = None;
    for part in text.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "cmd" => modifiers = modifiers.plus(Modifiers::COMMAND),
            "shift" => modifiers = modifiers.plus(Modifiers::SHIFT),
            "alt" => modifiers = modifiers.plus(Modifiers::ALT),
            _ => key = Key::from_name(part),
        }
    }
    key.map(|k| KeyboardShortcut::new(modifiers, k))
}

/// Runs an application inside the shared shell.
pub struct Host<A: PixelApp> {
    pub app: A,
    pub shell: Shell,
    /// When work was last autosaved, in seconds of interface time.
    autosaved: f64,
}

/// Seconds between two autosaves.
const AUTOSAVE: f64 = 60.0;

impl<A: PixelApp> Host<A> {
    pub fn new(app: A, shell: Shell) -> Self {
        Self {
            app,
            shell,
            autosaved: 0.0,
        }
    }

    /// Keeps a version of the open work every so often and when closing.
    fn autosave(&mut self, ctx: &egui::Context) {
        // Without a settings file this is a test, which must not leave files behind.
        if self.shell.settings_path.is_none()
            || self.shell.settings.extra.get("autosave") == Some(&false.into())
        {
            return;
        }
        let (now, closing) = ctx.input(|i| (i.time, i.viewport().close_requested()));
        if now - self.autosaved >= AUTOSAVE || closing {
            self.autosaved = now;
            let root = pixel_platform::config_dir().join("history");
            for project in self.app.snapshots() {
                if let Err(e) = pixel_project::history::keep(&root, &project) {
                    self.shell.error(e);
                }
            }
        }
        // Wakes an idle window for the next one.
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(AUTOSAVE));
    }

    fn deliver(&mut self, tag: &str, paths: Vec<PathBuf>) {
        for path in paths {
            let app_id = self.app.info().id;
            self.app.file_chosen(tag, path.clone(), &mut self.shell);
            self.shell.remember(app_id, &path);
        }
    }

    /// Lays out one frame. Used by the window and by headless tests.
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let info = self.app.info();
        let mobile = pixel_platform::is_mobile();
        if std::mem::take(&mut self.shell.restyle) {
            let motion = self.shell.animations();
            Palette::load(self.shell.settings.theme).apply(&ctx, info.accent, mobile, motion);
            ctx.set_zoom_factor(self.shell.settings.ui_scale.clamp(0.6, 2.5));
            crate::theme::install_fonts(&ctx, &self.shell.settings.language);
        }
        self.shell.compact = ui.available_width() < 700.0;

        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| p.is_file() || p.is_dir())
                .collect()
        });
        for path in dropped {
            self.open_dropped(path);
        }
        self.autosave(&ctx);
        if self.shell.browser.is_none() {
            self.app.update(&ctx, &mut self.shell);
        }

        let palette = Palette::load(self.shell.settings.theme);
        let bar = |margin: egui::Margin| {
            egui::Frame::new()
                .fill(palette.panel())
                .inner_margin(margin)
        };
        egui::Panel::top("pixel-menu")
            .frame(bar(egui::Margin::symmetric(12, 7)))
            .show(ui, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    let logo = crate::brand::icon(&ctx, info.id);
                    ui.add(egui::Image::new((logo.id(), egui::vec2(22.0, 22.0))));
                    ui.label(
                        egui::RichText::new(info.name)
                            .family(crate::theme::strong_family())
                            .size(14.5),
                    );
                    ui.add_space(10.0);
                    self.app.menus(ui, &mut self.shell);
                    self.shared_menus(ui);
                });
            });
        egui::Panel::bottom("pixel-status")
            .frame(bar(egui::Margin::symmetric(12, 4)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.weak(egui::RichText::new(self.app.status()).small());
                    if !self.shell.compact {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let version = format!("PIXEL {}", pixel_core::build_version());
                            ui.weak(egui::RichText::new(version).small());
                        });
                    }
                });
            });
        self.shell.update_banner(ui);
        let panels = self.app.panels();
        if self.shell.compact {
            self.mobile_panels(ui, &panels);
        } else {
            self.docked_panels(ui, &panels);
        }
        let center = egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(palette.background()))
            .show(ui, |ui| {
                // Cross-fade when the Hub switches between its applications.
                appear(ui, egui::Id::unique(("pixel-view", info.id)), 0.0, |ui| {
                    self.app.workspace(ui, &mut self.shell)
                });
            })
            .response
            .rect;
        if self.app.has_toolbar() {
            self.floating_toolbar(&ctx, center);
        }

        self.overlays(&ctx, info);

        if let Some(request) = self.shell.request.take() {
            let tag = request.tag;
            let many = request.kind == DialogKind::OpenMany;
            let system_picker = many || request.kind == DialogKind::Open;
            if cfg!(target_os = "android") && system_picker {
                self.shell.picking = Some(tag);
                crate::bridge::pick(many);
            } else {
                let (paths, browser) = dialogs::start(request);
                self.shell.browser = browser;
                self.deliver(tag, paths);
            }
            ctx.request_repaint();
        }
        if cfg!(target_os = "android") {
            for path in crate::bridge::opened() {
                self.app.file_dropped(path, &mut self.shell);
            }
        }
        if let Some(tag) = self.shell.picking {
            if let Some(paths) = crate::bridge::picked() {
                self.shell.picking = None;
                self.deliver(tag, paths);
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
    }

    fn dock_of(&self, spec: &PanelSpec) -> Option<Dock> {
        match self
            .shell
            .settings
            .workspace
            .get(&self.panel_key(spec.id))
            .and_then(|v| v.as_str())
        {
            Some("hidden") => None,
            Some("left") => Some(Dock::Left),
            Some("right") => Some(Dock::Right),
            _ => Some(spec.dock),
        }
    }

    fn panel_key(&self, panel: &str) -> String {
        format!("{}.panel.{panel}", self.app.info().id)
    }

    fn floating_toolbar(&mut self, ctx: &egui::Context, center: egui::Rect) {
        let t = entrance(ctx, egui::Id::unique("pixel-toolbar-in"), 0.05);
        let position = center.center_top() + egui::vec2(0.0, 12.0 - (1.0 - t) * 18.0);
        egui::Area::new(egui::Id::unique("pixel-toolbar"))
            .order(egui::Order::Middle)
            .pivot(egui::Align2::CENTER_TOP)
            .fixed_pos(position)
            .show(ctx, |ui| {
                ui.multiply_opacity(t);
                widgets::card(ui)
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_max_width((center.width() - 32.0).max(200.0));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            self.app.toolbar(ui, &mut self.shell);
                        });
                    });
            });
    }

    fn panel_card(&mut self, ui: &mut egui::Ui, spec: PanelSpec, order: usize) {
        let id = egui::Id::unique(("pixel-card", spec.id));
        appear(ui, id, order as f64 * 0.05, |ui| {
            widgets::card(ui).show(ui, |ui| {
                ui.set_width(ui.available_width());
                widgets::title(ui, &self.shell.t(spec.title));
                ui.add_space(2.0);
                ui.push_id(spec.id, |ui| self.app.panel(spec.id, ui, &mut self.shell));
            });
        });
        ui.add_space(2.0);
    }

    fn docked_panels(&mut self, ui: &mut egui::Ui, panels: &[PanelSpec]) {
        let background = Palette::load(self.shell.settings.theme).background();
        let frame = egui::Frame::new()
            .fill(background)
            .inner_margin(egui::Margin::same(8));
        // The bottom panel goes first so that it spans the whole window.
        for dock in [Dock::Bottom, Dock::Left, Dock::Right] {
            let here: Vec<PanelSpec> = panels
                .iter()
                .filter(|p| self.dock_of(p) == Some(dock))
                .copied()
                .collect();
            let fallback = panels.iter().find(|p| p.dock == dock).map(|p| p.size);
            let Some(size) = here.iter().map(|p| p.size).reduce(f32::max).or(fallback) else {
                continue;
            };
            let id = ("pixel-dock", dock as u8);
            let panel = match dock {
                Dock::Left => egui::Panel::left(id),
                Dock::Right => egui::Panel::right(id),
                Dock::Bottom => egui::Panel::bottom(id),
            };
            // Slides in and out when panels are shown, hidden or moved.
            let mut open = !here.is_empty();
            panel
                .frame(frame)
                .show_separator_line(false)
                .resizable(true)
                .drag_to_open(false)
                .default_size(size)
                .show_collapsible(ui, &mut open, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (order, spec) in here.into_iter().enumerate() {
                                self.panel_card(ui, spec, order + dock as usize);
                            }
                        });
                });
        }
    }

    fn mobile_panels(&mut self, ui: &mut egui::Ui, panels: &[PanelSpec]) {
        if panels.is_empty() {
            return;
        }
        egui::Panel::bottom("pixel-tabs").show(ui, |ui| {
            // Equal segments with a highlight that slides to the open one.
            let height = ui.spacing().interact_size.y + 6.0;
            let (bar, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), height),
                egui::Sense::hover(),
            );
            let width = bar.width() / panels.len() as f32;
            let active = panels
                .iter()
                .position(|p| self.shell.mobile_tab == Some(p.id));
            let on = ui
                .ctx()
                .animate_bool(egui::Id::unique("pixel-tab-on"), active.is_some());
            let time = ui.style().animation_time;
            if let Some(index) = active {
                let x = ui.ctx().animate_value_with_time(
                    egui::Id::unique("pixel-tab-x"),
                    index as f32,
                    time,
                );
                let pill = egui::Rect::from_min_size(
                    bar.min + egui::vec2(x * width, 2.0),
                    egui::vec2(width, height - 4.0),
                );
                ui.painter().rect_filled(
                    pill.shrink2(egui::vec2(4.0, 0.0)),
                    height / 2.0,
                    ui.visuals().selection.bg_fill.gamma_multiply(on),
                );
            }
            for (i, spec) in panels.iter().enumerate() {
                let cell = egui::Rect::from_min_size(
                    bar.min + egui::vec2(i as f32 * width, 0.0),
                    egui::vec2(width, height),
                );
                let id = ui.scope_id().with(("tab", i));
                let response = ui.interact(cell, id, egui::Sense::click());
                let open = active == Some(i);
                let title = self.shell.t(spec.title);
                response.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Button, true, open, &title)
                });
                crate::motion::ripple(ui, &response, cell, ui.visuals().text_color());
                ui.painter().text(
                    cell.center(),
                    egui::Align2::CENTER_CENTER,
                    &title,
                    egui::TextStyle::Button.resolve(ui.style()),
                    if open {
                        ui.visuals().text_color()
                    } else {
                        ui.visuals().weak_text_color()
                    },
                );
                if response.clicked() {
                    self.shell.mobile_tab = (!open).then_some(spec.id);
                }
            }
        });
        let mut open = self.shell.mobile_tab.is_some();
        if open {
            self.shell.sheet_tab = self.shell.mobile_tab;
        }
        let Some(spec) = panels
            .iter()
            .find(|p| Some(p.id) == self.shell.sheet_tab)
            .copied()
        else {
            return;
        };
        let height = ui.available_height() * 0.45;
        egui::Panel::bottom("pixel-sheet")
            .exact_size(height)
            .show_collapsible(ui, &mut open, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.panel_card(ui, spec, 0));
            });
    }

    /// Hands the application a file that no dialog of its own asked for.
    pub fn open_dropped(&mut self, path: PathBuf) {
        self.app.file_dropped(path.clone(), &mut self.shell);
        let app_id = self.app.info().id;
        self.shell.remember(app_id, &path);
    }

    fn shared_menus(&mut self, ui: &mut egui::Ui) {
        let recent = self.shell.recent(self.app.info().id);
        if !recent.is_empty() {
            let mut chosen = None;
            ui.menu_button(self.shell.t("Recent"), |ui| {
                for path in &recent {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    if ui
                        .add_enabled(path.is_file(), egui::Button::new(name))
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    {
                        chosen = Some(path.clone());
                        ui.close();
                    }
                }
            });
            if let Some(path) = chosen {
                self.open_dropped(path);
            }
        }
        let shell = &mut self.shell;
        let panels = self.app.panels();
        let app_id = self.app.info().id;
        let mut changed = false;
        if !panels.is_empty() {
            ui.menu_button(shell.t("View"), |ui| {
                for spec in panels {
                    ui.menu_button(shell.t(spec.title), |ui| {
                        let key = format!("{app_id}.panel.{}", spec.id);
                        let mut choices = vec![("Show or hide", "hidden")];
                        if spec.dock != Dock::Bottom {
                            choices.extend([("Dock left", "left"), ("Dock right", "right")]);
                        }
                        for (label, value) in choices {
                            if ui.button(shell.t(label)).clicked() {
                                let hidden =
                                    shell.settings.workspace.get(&key) == Some(&"hidden".into());
                                if value == "hidden" && hidden {
                                    shell.settings.workspace.remove(&key);
                                } else {
                                    shell.settings.workspace.insert(key.clone(), value.into());
                                }
                                changed = true;
                                ui.close();
                            }
                        }
                    });
                }
            });
        }
        ui.menu_button(shell.t("Settings"), |ui| {
            ui.label(shell.t("Theme"));
            for (choice, label) in [
                (ThemeChoice::Dark, "Dark"),
                (ThemeChoice::Light, "Light"),
                (ThemeChoice::Custom, "Custom"),
            ] {
                let label = shell.t(label);
                if ui
                    .radio_value(&mut shell.settings.theme, choice, label)
                    .changed()
                {
                    changed = true;
                    shell.restyle = true;
                }
            }
            ui.separator();
            let current = languages()
                .find(|(code, _)| *code == shell.settings.language)
                .map_or("English", |(_, name)| name);
            ui.menu_button(format!("{}: {current}", shell.t("Language")), |ui| {
                for (code, name) in languages() {
                    if ui
                        .radio_value(&mut shell.settings.language, code.to_owned(), name)
                        .changed()
                    {
                        shell.strings = Strings::load(code);
                        shell.restyle = true;
                        changed = true;
                    }
                }
            });
            ui.separator();
            let mut motion = shell.animations();
            if crate::widgets::switch(ui, &mut motion, shell.t("Animations")).changed() {
                shell
                    .settings
                    .extra
                    .insert("animations".into(), motion.into());
                changed = true;
                shell.restyle = true;
            }
            ui.separator();
            ui.label(shell.t("Interface scale"));
            for scale in [0.8, 1.0, 1.25, 1.5] {
                let label = format!("{}%", (scale * 100.0) as u32);
                if ui
                    .radio_value(&mut shell.settings.ui_scale, scale, label)
                    .changed()
                {
                    changed = true;
                    shell.restyle = true;
                }
            }
            ui.separator();
            for (key, label, default) in [
                ("autosave", "Autosave", true),
                ("check_updates", "Check for updates automatically", true),
                ("preview_updates", "Include development versions", false),
            ] {
                let mut on = shell
                    .settings
                    .extra
                    .get(key)
                    .and_then(|v| v.as_bool())
                    .unwrap_or(default);
                if crate::widgets::switch(ui, &mut on, shell.t(label)).changed() {
                    shell.settings.extra.insert(key.into(), on.into());
                    changed = true;
                }
            }
            if ui.button(shell.t("Check for updates now")).clicked() {
                let id = shell.package.unwrap_or(app_id);
                shell.start_update_check(id, true);
                ui.close();
            }
            ui.separator();
            if ui.button(shell.t("About")).clicked() {
                shell.about = true;
                ui.close();
            }
        });
        if changed {
            shell.persist();
        }
    }

    fn overlays(&mut self, ctx: &egui::Context, info: AppInfo) {
        let shell = &mut self.shell;
        if shell.about {
            let close = egui::Modal::new(egui::Id::unique("pixel-about")).show(ctx, |ui| {
                let logo = crate::brand::icon(ui.ctx(), info.id);
                ui.add(egui::Image::new((logo.id(), egui::vec2(72.0, 72.0))));
                ui.heading(info.name);
                ui.label(info.tagline);
                ui.label(format!("Version {}", pixel_core::build_version()));
                ui.label("Free. Open Source. Built for Creators.");
                ui.label("A project by Iker's Studio — Apache-2.0");
                ui.button(shell.t("Close")).clicked()
            });
            if close.inner || close.should_close() {
                shell.about = false;
            }
        }
        if let Some(browser) = &mut shell.browser {
            let cancel = shell.strings.get("Cancel");
            let confirm = shell.strings.get("OK");
            let saving = browser.saving();
            if let Some((tag, paths)) = browser.show(ctx, &cancel, &confirm) {
                shell.browser = None;
                self.deliver(tag, paths.clone());
                if saving {
                    Shell::publish(&paths);
                }
                ctx.request_repaint();
            }
        }
        let now = ctx.input(|i| i.time);
        let shell = &mut self.shell;
        for (text, error) in shell.pending_toasts.drain(..) {
            add_toast(&mut shell.toasts, text, error, now);
        }
        shell.toasts.retain(|t| t.until > now);
        if shell.toasts.is_empty() {
            return;
        }
        let fade = f64::from(ctx.global_style().animation_time) * 1.5;
        let accent = egui::Color32::from_rgb(info.accent[0], info.accent[1], info.accent[2]);
        let mut moving = false;
        egui::Area::new(egui::Id::unique("pixel-toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -44.0))
            .order(egui::Order::Foreground)
            .interactable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                for toast in &shell.toasts {
                    let t = if fade > 0.0 {
                        let edge = (now - toast.born).min(toast.until - now);
                        egui::emath::easing::cubic_out((edge / fade).clamp(0.0, 1.0) as f32)
                    } else {
                        1.0
                    };
                    moving |= t < 1.0;
                    let slide = egui::emath::TSTransform::from_translation(egui::vec2(
                        (1.0 - t) * 40.0,
                        0.0,
                    ));
                    ui.with_visual_transform(slide, |ui| {
                        ui.multiply_opacity(t);
                        widgets::card(ui).show(ui, |ui| {
                            ui.set_max_width(340.0);
                            ui.horizontal(|ui| {
                                let (dot, _) = ui.allocate_exact_size(
                                    egui::vec2(8.0, 8.0),
                                    egui::Sense::hover(),
                                );
                                let color = if toast.error {
                                    ui.visuals().error_fg_color
                                } else {
                                    accent
                                };
                                ui.painter().circle_filled(dot.center(), 4.0, color);
                                ui.label(&toast.text);
                            });
                        });
                    });
                }
            });
        if moving {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}

impl<A: PixelApp> eframe::App for Host<A> {
    /// Keeps the interface out from under Android's status and navigation bars.
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        if !cfg!(target_os = "android") {
            return;
        }
        if let Some([left, top, right, bottom]) = crate::bridge::insets() {
            let scale = ctx.pixels_per_point();
            input.safe_area_insets = Some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
                left: left / scale,
                top: top / scale,
                right: right / scale,
                bottom: bottom / scale,
            }));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        inside_safe_area(ui, |ui| self.frame(ui));
    }
}

/// egui gives the root interface the whole screen, system bars and notches included,
/// so the application goes in what is left and only the background reaches the edges.
fn inside_safe_area(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let safe = ui.ctx().content_rect();
    if safe == ui.ctx().viewport_rect() {
        return content(ui);
    }
    let fill = ui.visuals().panel_fill;
    ui.painter()
        .rect_filled(ui.ctx().viewport_rect(), 0.0, fill);
    ui.scope_builder(egui::UiBuilder::new().max_rect(safe), |ui| {
        ui.shrink_clip_rect(safe);
        content(ui);
    });
}

#[cfg(test)]
mod safe_area_tests {
    #[test]
    fn panels_stay_clear_of_the_system_bars() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            safe_area_insets: Some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
                left: 0.0,
                top: 30.0,
                right: 0.0,
                bottom: 50.0,
            })),
            ..Default::default()
        };
        let mut panels = None;
        // A panel takes its size from the frame before, so the second one counts.
        for _ in 0..2 {
            let output = ctx.run_ui(input.clone(), |ui| {
                super::inside_safe_area(ui, |ui| {
                    let top = egui::Panel::top("top").show(ui, |ui| ui.label("title"));
                    let bottom = egui::Panel::bottom("bottom").show(ui, |ui| ui.label("status"));
                    panels = Some((top.response.rect, bottom.response.rect));
                });
            });
            output.drop_without_applying_deltas();
        }
        let (top, bottom) = panels.unwrap();
        assert_eq!(top.top(), 30.0);
        assert_eq!(bottom.bottom(), 550.0);
    }
}

#[cfg(test)]
mod toast_tests {
    #[test]
    fn a_repeated_message_shows_once() {
        let mut toasts = Vec::new();
        super::add_toast(&mut toasts, "offline".into(), true, 0.0);
        super::add_toast(&mut toasts, "offline".into(), true, 5.0);
        assert_eq!(toasts.len(), 1);
        assert_eq!(toasts[0].until, 13.0);
        super::add_toast(&mut toasts, "saved".into(), false, 5.0);
        assert_eq!(toasts.len(), 2);
    }
}
