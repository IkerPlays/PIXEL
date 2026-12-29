//! Image filters provided by sandboxed plugins.

use pixel_plugin_api::Registry;
use pixel_renderer::{Document, History};
use pixel_ui::canvas::CanvasEditor;
use pixel_ui::Shell;
use std::path::PathBuf;

/// The bundled examples, so that filters work on every platform out of the box.
const BUNDLED: &[(&str, &str, &str)] = &[
    (
        "invert",
        include_str!("../../../plugins/examples/invert/plugin.toml"),
        include_str!("../../../plugins/examples/invert/filter.wat"),
    ),
    (
        "grayscale",
        include_str!("../../../plugins/examples/grayscale/plugin.toml"),
        include_str!("../../../plugins/examples/grayscale/filter.wat"),
    ),
    (
        "sepia",
        include_str!("../../../plugins/examples/sepia/plugin.toml"),
        include_str!("../../../plugins/examples/sepia/filter.wat"),
    ),
    (
        "threshold",
        include_str!("../../../plugins/examples/threshold/plugin.toml"),
        include_str!("../../../plugins/examples/threshold/filter.wat"),
    ),
    (
        "posterize",
        include_str!("../../../plugins/examples/posterize/plugin.toml"),
        include_str!("../../../plugins/examples/posterize/filter.wat"),
    ),
];

#[derive(Default)]
pub struct Filters {
    registry: Option<Registry>,
}

pub fn plugin_dir() -> PathBuf {
    pixel_platform::config_dir().join("plugins")
}

fn install_bundled() -> std::io::Result<()> {
    for (name, manifest, code) in BUNDLED {
        let dir = plugin_dir().join(name);
        if !dir.exists() {
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join("plugin.toml"), manifest)?;
            std::fs::write(dir.join("filter.wat"), code)?;
        }
    }
    Ok(())
}

fn scan(shell: &mut Shell) -> Registry {
    if let Err(e) = install_bundled() {
        shell.error(format!("cannot install the example plugins: {e}"));
    }
    let mut registry = Registry::default();
    registry.discover(&plugin_dir());
    for problem in &registry.problems {
        shell.error(problem);
    }
    registry
}

impl Filters {
    /// Applies a plugin to the active layer as one undoable step.
    pub fn apply(
        &mut self,
        id: &str,
        shell: &mut Shell,
        doc: &mut Document,
        history: &mut History,
        editor: &mut CanvasEditor,
    ) {
        editor.finish_stroke(history);
        let registry = self.registry.get_or_insert_with(|| scan(shell));
        let mut raster = doc.layers[doc.active].raster.clone();
        let result = registry
            .load(id)
            .and_then(|p| p.apply_image(&mut raster.pixels, raster.width, raster.height));
        match result {
            Ok(()) => {
                history.snapshot(doc);
                doc.layers[doc.active].raster = raster;
                editor.invalidate();
            }
            Err(e) => shell.error(e),
        }
    }

    pub fn menu(
        &mut self,
        ui: &mut egui::Ui,
        shell: &mut Shell,
        doc: &mut Document,
        history: &mut History,
        editor: &mut CanvasEditor,
    ) {
        ui.menu_button(shell.t("Filters"), |ui| {
            let registry = self.registry.get_or_insert_with(|| scan(shell));
            let found: Vec<(String, String)> = registry
                .for_app(super::INFO.id)
                .map(|d| (d.manifest.id.clone(), d.manifest.name.clone()))
                .collect();
            for (id, name) in found {
                if ui.button(name).clicked() {
                    self.apply(&id, shell, doc, history, editor);
                    ui.close();
                }
            }
            ui.separator();
            if ui.button(shell.t("Reload plugins")).clicked() {
                self.registry = None;
                ui.close();
            }
            if ui.button(shell.t("Plugins folder")).clicked() {
                shell.info(plugin_dir().display().to_string());
                ui.close();
            }
        });
    }
}
