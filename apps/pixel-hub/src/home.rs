//! The start screen: side bar, search, shortcuts, suggestions, recent projects and
//! an information column.

mod widgets;

use egui::{vec2, Margin};
use pixel_ui::icons::Icon;
use pixel_ui::{brand, motion, theme, Shell};
use std::path::PathBuf;
use widgets::{
    backdrop, fade_edge, heading, info_row, list_row, pill, rail_item, recent_card, search_bar,
    shortcut, suggestion, surface, Picture,
};

const RELEASES: &str = "https://github.com/IkerPlays/PIXEL/releases";
const SOURCE: &str = "https://github.com/IkerPlays/PIXEL";

pub(crate) struct Entry {
    pub info: pixel_core::AppInfo,
}

/// A recent project and the application that made it.
pub(crate) struct Recent {
    pub path: PathBuf,
    pub app: &'static str,
}

impl Recent {
    fn name(&self) -> String {
        self.path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
}

pub(crate) enum Action {
    Launch(usize),
    OpenDialog,
    OpenFile(PathBuf),
    CheckUpdates,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Home,
    Apps,
    Files,
}

/// What the start screen remembers between frames.
#[derive(Default)]
pub struct Home {
    pub tab: Tab,
    pub search: String,
    /// Where the suggestions should scroll to after an arrow is pressed.
    scroll: Option<f32>,
    offset: f32,
}

const TABS: [(Tab, Icon, &str); 3] = [
    (Tab::Home, Icon::Home, "Home"),
    (Tab::Apps, Icon::Grid, "Apps"),
    (Tab::Files, Icon::Folder, "Files"),
];

/// Features worth knowing about: the application's index, a title and a sentence.
const SUGGESTED: [(usize, &str, &str); 5] = [
    (
        6,
        "Design a logo",
        "Draw with the pen, turn text into editable curves and export to SVG.",
    ),
    (
        0,
        "Paint with symmetry",
        "Mirror every stroke, steady your line and mix layers with seven blend modes.",
    ),
    (
        1,
        "Add titles to your videos",
        "Put text over the picture and correct brightness, contrast and color clip by clip.",
    ),
    (
        3,
        "Bring models to life",
        "Add bones, pose them, record keyframes and export the animation as GIF or MP4.",
    ),
    (
        2,
        "Rig a 2D character",
        "Attach layers to each other, choose where they turn and animate them.",
    ),
];

pub(crate) fn show(
    ui: &mut egui::Ui,
    shell: &Shell,
    home: &mut Home,
    entries: &[Entry],
    recent: &[Recent],
) -> Option<Action> {
    let area = ui.max_rect();
    let width = area.width();
    ui.painter().rect_filled(area, 0.0, surface(ui));
    let mut action = None;
    let bare = egui::Frame::new();
    let rail = width >= 640.0;
    if rail {
        egui::Panel::left("pixel-hub-rail")
            .exact_size(84.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(bare.inner_margin(Margin::symmetric(6, 14)))
            .show(ui, |ui| {
                for (tab, icon, label) in TABS {
                    if rail_item(ui, icon, &shell.t(label), home.tab == tab).clicked() {
                        home.tab = tab;
                        home.search.clear();
                    }
                }
            });
    }
    if width >= 1040.0 {
        egui::Panel::right("pixel-hub-side")
            .exact_size(272.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(bare.inner_margin(Margin::symmetric(18, 18)))
            .show(ui, |ui| side(ui, shell, home, &mut action));
    }
    egui::CentralPanel::default().frame(bare).show(ui, |ui| {
        let top = ui.max_rect();
        let glow = egui::Rect::from_min_size(top.min, vec2(top.width(), 330.0));
        let colors = [0, 4, 5].map(|i| entries[i].info.accent);
        backdrop(ui, glow, colors);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let margin = if rail { 28 } else { 14 };
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(margin, 14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        search_bar(ui, &shell.t("Search apps and projects"), &mut home.search);
                        ui.add_space(12.0);
                        if !rail {
                            ui.horizontal(|ui| {
                                for (tab, _, label) in TABS {
                                    let selected = home.tab == tab;
                                    if ui.selectable_label(selected, shell.t(label)).clicked() {
                                        home.tab = tab;
                                        home.search.clear();
                                    }
                                }
                            });
                            ui.add_space(8.0);
                        }
                        let query = home.search.trim().to_lowercase();
                        if !query.is_empty() {
                            results(ui, shell, &query, entries, recent, &mut action);
                        } else {
                            match home.tab {
                                Tab::Home => {
                                    dashboard(ui, shell, home, entries, recent, &mut action)
                                }
                                Tab::Apps => apps(ui, shell, entries, "", &mut action),
                                Tab::Files => files(ui, shell, recent, &mut action),
                            }
                        }
                        ui.add_space(24.0);
                    });
            });
    });
    action
}

fn dashboard(
    ui: &mut egui::Ui,
    shell: &Shell,
    home: &mut Home,
    entries: &[Entry],
    recent: &[Recent],
    action: &mut Option<Action>,
) {
    let id = |n: usize| egui::Id::unique(("pixel-hub", n));
    heading(ui, &shell.t("Shortcuts"));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
        for (index, entry) in entries.iter().enumerate() {
            motion::appear(ui, id(index), 0.04 * index as f64, |ui| {
                let picture = Picture::Image(brand::icon(ui.ctx(), entry.info.id));
                let name = entry.info.name.trim_start_matches("PIXEL ");
                if shortcut(ui, picture, name).clicked() {
                    *action = Some(Action::Launch(index));
                }
            });
        }
        motion::appear(ui, id(20), 0.28, |ui| {
            if shortcut(ui, Picture::Icon(Icon::Grid), &shell.t("All apps")).clicked() {
                home.tab = Tab::Apps;
            }
        });
    });

    ui.add_space(22.0);
    motion::appear(ui, id(21), 0.2, |ui| {
        ui.horizontal(|ui| {
            heading(ui, &shell.t("Suggested"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (label, step) in [("›", 316.0), ("‹", -316.0)] {
                    if pill(ui, label, false).clicked() {
                        home.scroll = Some((home.offset + step).max(0.0));
                    }
                }
            });
        });
        let mut row = egui::ScrollArea::horizontal()
            .id_salt("pixel-hub-suggested")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        if let Some(offset) = home.scroll.take() {
            row = row.horizontal_scroll_offset(offset);
        }
        let shown = row.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                for (app, title, text) in SUGGESTED {
                    let icon = brand::icon(ui.ctx(), entries[app].info.id);
                    let open = shell.t("Open");
                    if suggestion(ui, &icon, &shell.t(title), &shell.t(text), &open) {
                        *action = Some(Action::Launch(app));
                    }
                }
            });
        });
        home.offset = shown.state.clamped_offset().x;
        // Cards leaving the view fade out instead of being cut.
        let mut view = shown.inner_rect;
        view.set_height(shown.content_size.y.min(view.height()));
        if home.offset > 1.0 {
            fade_edge(ui, view, false);
        }
        if home.offset + view.width() < shown.content_size.x - 1.0 {
            fade_edge(ui, view, true);
        }
    });

    ui.add_space(22.0);
    motion::appear(ui, id(22), 0.28, |ui| {
        ui.horizontal(|ui| {
            heading(ui, &shell.t("Recent"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pill(ui, &shell.t("Go to files"), false).clicked() {
                    home.tab = Tab::Files;
                }
            });
        });
        if recent.is_empty() {
            ui.weak(shell.t("Projects you save or open will appear here."));
            ui.add_space(8.0);
            if pill(ui, &shell.t("Open project…"), true).clicked() {
                *action = Some(Action::OpenDialog);
            }
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
            for project in recent.iter().take(8) {
                let icon = brand::icon(ui.ctx(), project.app);
                if recent_card(ui, &icon, &project.name()).clicked() {
                    *action = Some(Action::OpenFile(project.path.clone()));
                }
            }
        });
    });
}

fn apps(
    ui: &mut egui::Ui,
    shell: &Shell,
    entries: &[Entry],
    query: &str,
    action: &mut Option<Action>,
) {
    if query.is_empty() {
        heading(ui, &shell.t("Apps"));
    }
    for (index, entry) in entries.iter().enumerate() {
        let about = shell.t(entry.info.tagline);
        let text = format!("{} {about}", entry.info.name).to_lowercase();
        if !text.contains(query) {
            continue;
        }
        let icon = brand::icon(ui.ctx(), entry.info.id);
        if list_row(ui, &icon, entry.info.name, &about, &shell.t("Open")) {
            *action = Some(Action::Launch(index));
        }
    }
}

fn file_rows<'a>(
    ui: &mut egui::Ui,
    shell: &Shell,
    projects: impl Iterator<Item = &'a Recent>,
    action: &mut Option<Action>,
) {
    for project in projects {
        let icon = brand::icon(ui.ctx(), project.app);
        let place = project.path.to_string_lossy();
        if list_row(ui, &icon, &project.name(), &place, &shell.t("Open")) {
            *action = Some(Action::OpenFile(project.path.clone()));
        }
    }
}

fn files(ui: &mut egui::Ui, shell: &Shell, recent: &[Recent], action: &mut Option<Action>) {
    ui.horizontal(|ui| {
        heading(ui, &shell.t("Files"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if pill(ui, &shell.t("Open project…"), true).clicked() {
                *action = Some(Action::OpenDialog);
            }
        });
    });
    if recent.is_empty() {
        ui.weak(shell.t("Projects you save or open will appear here."));
    }
    file_rows(ui, shell, recent.iter(), action);
}

fn results(
    ui: &mut egui::Ui,
    shell: &Shell,
    query: &str,
    entries: &[Entry],
    recent: &[Recent],
    action: &mut Option<Action>,
) {
    heading(ui, &shell.t("Results"));
    apps(ui, shell, entries, query, action);
    let matches = recent
        .iter()
        .filter(|p| p.name().to_lowercase().contains(query));
    file_rows(ui, shell, matches, action);
}

/// The column on the right of wide windows.
fn side(ui: &mut egui::Ui, shell: &Shell, home: &mut Home, action: &mut Option<Action>) {
    ui.horizontal(|ui| {
        let icon = brand::icon(ui.ctx(), "pixel-hub");
        ui.add(egui::Image::new((icon.id(), vec2(48.0, 48.0))));
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new("PIXEL")
                    .family(theme::strong_family())
                    .size(20.0),
            );
            ui.weak(format!(
                "{} {}",
                shell.t("Version"),
                pixel_core::build_version()
            ));
        });
    });
    ui.add_space(10.0);
    ui.separator();
    ui.add_space(8.0);
    heading(ui, &shell.t("All apps included"));
    ui.weak(shell.t("Free and open source. No account needed."));
    ui.add_space(10.0);
    ui.separator();
    ui.add_space(8.0);
    let rows: [(Icon, &str, &str); 3] = [
        (Icon::Grid, "Apps", "Open any app"),
        (Icon::Rotate, "Updates", "Check for new versions"),
        (Icon::Folder, "Open project…", "Pick a .pixel file"),
    ];
    for (index, (icon, title, about)) in rows.into_iter().enumerate() {
        if info_row(ui, icon, &shell.t(title), &shell.t(about)).clicked() {
            match index {
                0 => home.tab = Tab::Apps,
                1 => *action = Some(Action::CheckUpdates),
                _ => *action = Some(Action::OpenDialog),
            }
        }
    }
    for (icon, title, about, url) in [
        (
            Icon::Import,
            "Downloads",
            "PIXEL for your other devices",
            RELEASES,
        ),
        (
            Icon::Star,
            "Source code",
            "See it and help improve it",
            SOURCE,
        ),
    ] {
        if info_row(ui, icon, &shell.t(title), &shell.t(about)).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
    }
}
