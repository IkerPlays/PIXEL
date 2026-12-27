//! File dialogs: native on desktop, a built-in browser on mobile
//! (or everywhere with `PIXEL_BUILTIN_DIALOGS=1`).

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    Open,
    OpenMany,
    Save,
    Folder,
}

#[derive(Debug, Clone)]
pub struct Request {
    pub kind: DialogKind,
    /// Returned to the application together with the chosen path.
    pub tag: &'static str,
    pub title: String,
    pub extensions: &'static [&'static str],
    pub file_name: String,
}

pub(crate) struct Browser {
    request: Request,
    dir: PathBuf,
}

fn builtin() -> bool {
    pixel_platform::is_mobile() || std::env::var_os("PIXEL_BUILTIN_DIALOGS").is_some()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn native(request: &Request) -> Vec<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_title(&request.title);
    if !request.extensions.is_empty() {
        dialog = dialog.add_filter("Supported files", request.extensions);
    }
    if !request.file_name.is_empty() {
        dialog = dialog.set_file_name(&request.file_name);
    }
    match request.kind {
        DialogKind::Open => dialog.pick_file().into_iter().collect(),
        DialogKind::OpenMany => dialog.pick_files().unwrap_or_default(),
        DialogKind::Save => dialog.save_file().into_iter().collect(),
        DialogKind::Folder => dialog.pick_folder().into_iter().collect(),
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn native(_: &Request) -> Vec<PathBuf> {
    Vec::new()
}

/// Starts a request. Native dialogs answer immediately; otherwise a browser is returned.
pub(crate) fn start(request: Request) -> (Vec<PathBuf>, Option<Browser>) {
    if builtin() {
        let dir = pixel_platform::user_dir();
        (Vec::new(), Some(Browser { request, dir }))
    } else {
        (native(&request), None)
    }
}

fn listing(dir: &Path, extensions: &[&str]) -> Vec<(bool, PathBuf)> {
    let mut items: Vec<(bool, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| (e.path().is_dir(), e.path()))
        .filter(|(is_dir, p)| {
            let hidden = p
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'));
            let wanted = extensions.is_empty()
                || p.extension()
                    .is_some_and(|x| extensions.iter().any(|w| x.eq_ignore_ascii_case(w)));
            !hidden && (*is_dir || wanted)
        })
        .collect();
    items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    items
}

impl Browser {
    pub(crate) fn saving(&self) -> bool {
        self.request.kind == DialogKind::Save
    }

    /// Returns `Some((tag, paths))` once finished; an empty list means cancelled.
    pub(crate) fn show(
        &mut self,
        ctx: &egui::Context,
        cancel: &str,
        confirm: &str,
    ) -> Option<(&'static str, Vec<PathBuf>)> {
        let mut result = None;
        let size = ctx.content_rect().size();
        egui::Modal::new(egui::Id::unique("pixel-file-browser")).show(ctx, |ui| {
            ui.set_width((size.x - 48.0).min(520.0));
            ui.heading(&self.request.title);
            ui.horizontal(|ui| {
                if ui.button("⬆").clicked() {
                    self.dir.pop();
                }
                ui.label(self.dir.display().to_string());
            });
            egui::ScrollArea::vertical()
                .max_height((size.y - 220.0).clamp(80.0, 420.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (is_dir, path) in listing(&self.dir, self.request.extensions) {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        let label = if is_dir {
                            format!("🗀  {name}")
                        } else {
                            name.to_string()
                        };
                        if ui.selectable_label(false, label).clicked() {
                            if is_dir {
                                self.dir = path.clone();
                            } else if self.request.kind == DialogKind::Save {
                                self.request.file_name = name.to_string();
                            } else if self.request.kind != DialogKind::Folder {
                                result = Some(vec![path.clone()]);
                            }
                        }
                    }
                });
            if self.request.kind == DialogKind::Save {
                ui.text_edit_singleline(&mut self.request.file_name);
            }
            ui.horizontal(|ui| {
                if ui.button(cancel).clicked() {
                    result = Some(Vec::new());
                }
                match self.request.kind {
                    DialogKind::Folder if ui.button(confirm).clicked() => {
                        result = Some(vec![self.dir.clone()]);
                    }
                    DialogKind::Save => {
                        let name = self.request.file_name.trim();
                        let ok = !name.is_empty() && !name.contains(['/', '\\']);
                        if ui.add_enabled(ok, egui::Button::new(confirm)).clicked() {
                            result = Some(vec![self.dir.join(name)]);
                        }
                    }
                    _ => {}
                }
            });
        });
        result.map(|paths| (self.request.tag, paths))
    }
}
