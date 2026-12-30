//! PIXEL Inspector: what a file is, what is in it and what it says about you.

pub mod psd;
pub mod report;
pub mod strip;

use pixel_core::{AppInfo, Result};
use pixel_media::{kind_of, MediaKind};
use pixel_ui::{widgets, PanelSpec, PixelApp, Shell};
use report::Report;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-inspector.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-inspector",
    name: "PIXEL Inspector",
    tagline: "Details, fingerprint and hidden metadata of any file.",
    accent: [60, 190, 220],
};

#[derive(Default)]
pub struct App {
    pub report: Option<Report>,
    /// A file being read in the background.
    pending: Option<Receiver<Result<Report>>>,
    /// A fingerprint to compare with.
    pub expected: String,
    picture: Option<egui::TextureHandle>,
    picture_of: Option<PathBuf>,
}

impl App {
    /// Starts reading a file; `update` picks up the result.
    pub fn open(&mut self, path: PathBuf) {
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = send.send(report::inspect(&path));
        });
        self.pending = Some(receive);
    }

    /// Writes a copy of the current picture without metadata.
    pub fn clean_copy(&self, to: &Path) -> Result<()> {
        let Some(report) = &self.report else {
            return Ok(());
        };
        let bytes = std::fs::read(&report.path)?;
        pixel_core::write_atomic(to, &strip::strip(&bytes)?)
    }

    fn can_clean(&self) -> bool {
        self.report.as_ref().is_some_and(|r| {
            r.sections.iter().any(|s| {
                s.rows
                    .iter()
                    .any(|(_, v)| v == "JPEG" || v == "PNG" || v == "WebP")
            })
        })
    }

    fn show_picture(&mut self, ui: &mut egui::Ui) {
        let Some(report) = &self.report else {
            return;
        };
        if self.picture_of.as_ref() != Some(&report.path) {
            self.picture_of = Some(report.path.clone());
            self.picture = (kind_of(&report.path) == MediaKind::Image)
                .then(|| pixel_media::images::thumbnail(&report.path, 640).ok())
                .flatten()
                .map(|image| pixel_ui::media::texture(ui.ctx(), "inspected", &image));
        }
        if let Some(texture) = &self.picture {
            let size = texture.resolution_vec2();
            let scale = (ui.available_width() / size.x).min(240.0 / size.y).min(1.0);
            ui.image((texture.id(), size * scale));
        }
    }

    fn body(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.horizontal_wrapped(|ui| {
            if widgets::primary_button(ui, &shell.t("Open a file…")).clicked() {
                shell.open("inspect", "Open a file…", &[]);
            }
            if self.report.is_some() && ui.button(shell.t("Save report…")).clicked() {
                shell.save("report", "Save report…", "report.txt", &["txt"]);
            }
            if self.can_clean()
                && ui
                    .button(shell.t("Save a copy without metadata…"))
                    .clicked()
            {
                let report = self.report.as_ref();
                let extension = report
                    .and_then(|r| r.path.extension())
                    .map_or_else(|| "jpg".into(), |e| e.to_string_lossy().to_lowercase());
                shell.save(
                    "clean",
                    "Save a copy without metadata…",
                    &format!("clean.{extension}"),
                    &[],
                );
            }
            if self.pending.is_some() {
                ui.spinner();
            }
        });
        ui.add_space(8.0);
        if self.report.is_none() {
            ui.weak(shell.t("Drop a file here to see what is inside it."));
            return;
        }
        self.show_picture(ui);
        let Some(report) = &self.report else {
            return;
        };
        if let Some(format) = report.misnamed {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!(
                    "{} {format}",
                    shell.t("The extension does not match the content:")
                ),
            );
        }
        for (index, section) in report.sections.iter().enumerate() {
            widgets::card(ui).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.strong(shell.t(section.title));
                egui::Grid::new(("section", index))
                    .num_columns(2)
                    .spacing([18.0, 6.0])
                    .show(ui, |ui| {
                        for (label, value) in &section.rows {
                            if section.translated {
                                ui.weak(shell.t(label));
                            } else {
                                ui.weak(label);
                            }
                            ui.add(egui::Label::new(value).wrap().selectable(true));
                            ui.end_row();
                        }
                    });
            });
            ui.add_space(8.0);
        }
        let digest = report.sections.first().and_then(|s| {
            s.rows
                .iter()
                .find(|(label, _)| label == "SHA-256")
                .map(|(_, v)| v.as_str())
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.expected)
                .hint_text(shell.t("Paste a SHA-256 to compare"))
                .background_color(ui.visuals().widgets.inactive.weak_bg_fill)
                .desired_width(f32::INFINITY),
        );
        let expected = self.expected.trim();
        if !expected.is_empty() {
            if digest.is_some_and(|d| d.eq_ignore_ascii_case(expected)) {
                let green = egui::Color32::from_rgb(90, 200, 110);
                ui.colored_label(green, shell.t("The fingerprint matches."));
            } else {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    shell.t("The fingerprint does not match."),
                );
            }
        }
        ui.add_space(8.0);
        ui.collapsing(shell.t("Contents"), |ui| {
            egui::ScrollArea::horizontal().show(ui, |ui| {
                ui.add(
                    egui::Label::new(egui::RichText::new(&report.preview).monospace())
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
        });
    }
}

impl PixelApp for App {
    fn info(&self) -> AppInfo {
        INFO
    }

    fn panels(&self) -> Vec<PanelSpec> {
        Vec::new()
    }

    fn panel(&mut self, _id: &str, _ui: &mut egui::Ui, _shell: &mut Shell) {}

    fn has_toolbar(&self) -> bool {
        false
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(20, 14))
                    .show(ui, |ui| {
                        ui.set_max_width(760.0);
                        self.body(ui, shell);
                    });
            });
    }

    fn status(&self) -> String {
        self.report
            .as_ref()
            .map_or_else(String::new, |r| r.path.display().to_string())
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        let Some(receive) = &self.pending else {
            return;
        };
        match receive.try_recv() {
            Ok(Ok(report)) => {
                self.report = Some(report);
                self.picture_of = None;
                self.pending = None;
            }
            Ok(Err(e)) => {
                shell.error(e);
                self.pending = None;
            }
            Err(TryRecvError::Empty) => ctx.request_repaint(),
            Err(TryRecvError::Disconnected) => self.pending = None,
        }
    }

    fn file_chosen(&mut self, tag: &str, path: PathBuf, shell: &mut Shell) {
        match tag {
            "inspect" => self.open(path),
            "report" => {
                let path = path.with_extension("txt");
                let text = self.report.as_ref().map(Report::text).unwrap_or_default();
                let result = std::fs::write(&path, text);
                if result.is_ok() {
                    shell.exported(&path);
                }
                shell.report(result, "Copy exported");
            }
            "clean" => {
                // Never over the original: it is the only copy of the metadata.
                if self.report.as_ref().is_some_and(|r| r.path == path) {
                    return shell.error("Choose another name for the copy");
                }
                let result = self.clean_copy(&path);
                if result.is_ok() {
                    shell.exported(&path);
                }
                shell.report(result, "Copy exported");
            }
            _ => {}
        }
    }

    fn file_dropped(&mut self, path: PathBuf, _shell: &mut Shell) {
        self.open(path);
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
