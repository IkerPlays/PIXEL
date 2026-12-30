//! PIXEL Font: draw letters and export them as a TrueType font.

pub mod font;
pub mod truetype;

use font::{Font, Glyph, Point, ASCENDER, BASIC, CAP_HEIGHT, DESCENDER, LIMIT, X_HEIGHT};
use pixel_core::{AppInfo, Error, Result};
use pixel_media::{kind_of, MediaKind};
use pixel_project::Project;
use pixel_renderer::Raster;
use pixel_ui::{widgets, Dock, PanelSpec, PixelApp, Shell};
use std::path::{Path, PathBuf};

pub const ICON: &[u8] = include_bytes!("../../../shared/icons/pixel-font.png");
pub const INFO: AppInfo = AppInfo {
    id: "pixel-font",
    name: "PIXEL Font",
    tagline: "Draw letters and export them as a font.",
    accent: [180, 110, 230],
};

const ENTRY: &str = "font.json";
const UNDO: usize = 200;
/// Points snap to this many units.
const SNAP: f32 = 10.0;

pub struct App {
    pub font: Font,
    saved: Font,
    pub current: char,
    /// The contour being drawn.
    pub drawing: Option<usize>,
    pub selected: Option<(usize, usize)>,
    dragging: bool,
    pub sample: String,
    new_char: String,
    /// The letter after the current one, for the kerning slider.
    pub next: String,
    /// The letter whose shapes can be copied into the current one.
    pub source: String,
    preview: Option<(Font, String, egui::TextureHandle)>,
    project_path: Option<PathBuf>,
    undo: Vec<Font>,
    committed: Font,
}

impl Default for App {
    fn default() -> Self {
        let font = Font::default();
        Self {
            saved: font.clone(),
            committed: font.clone(),
            font,
            current: 'A',
            drawing: None,
            selected: None,
            dragging: false,
            sample: "Hola ABC abc 123".into(),
            new_char: String::new(),
            next: "V".into(),
            source: String::new(),
            preview: None,
            project_path: None,
            undo: Vec::new(),
        }
    }
}

/// Draws `sample` with the exported font, as other programs will.
pub fn specimen(font: &Font, sample: &str, size: f32) -> Raster {
    use ab_glyph::{Font as _, FontRef, ScaleFont};
    let data = truetype::write(font);
    let (width, height) = (1200, (size * 1.5) as usize);
    let mut out = Raster::filled(width, height, [255, 255, 255, 255]);
    let Ok(face) = FontRef::try_from_slice(&data) else {
        return out;
    };
    let scaled = face.as_scaled(size);
    let mut x = 16.0;
    let mut before = None;
    for c in sample.chars() {
        let mut glyph = scaled.scaled_glyph(c);
        if let Some(before) = before {
            x += scaled.kern(before, glyph.id);
        }
        before = Some(glyph.id);
        glyph.position = ab_glyph::point(x, scaled.ascent() + size * 0.15);
        x += scaled.h_advance(glyph.id);
        let Some(outline) = scaled.outline_glyph(glyph) else {
            continue;
        };
        let b = outline.px_bounds();
        outline.draw(|px, py, cover| {
            let (px, py) = (
                b.min.x as i64 + i64::from(px),
                b.min.y as i64 + i64::from(py),
            );
            if px >= 0 && py >= 0 && (px as usize) < width && (py as usize) < height {
                let v = (255.0 * (1.0 - cover.clamp(0.0, 1.0))) as u8;
                let v = v.min(out.pixel(px as usize, py as usize)[0]);
                out.set_pixel(px as usize, py as usize, [v, v, v, 255]);
            }
        });
    }
    out
}

impl App {
    pub fn unsaved(&self) -> bool {
        self.font != self.saved
    }

    pub fn glyph(&self) -> Option<&Glyph> {
        self.font.glyphs.get(&self.current)
    }

    fn glyph_mut(&mut self) -> &mut Glyph {
        self.font.glyphs.entry(self.current).or_default()
    }

    /// Adds the shapes of another letter to the current one, and takes its
    /// width if this one is still empty. Accented letters start this way.
    pub fn copy_shapes(&mut self, from: char) -> bool {
        let Some(source) = self
            .font
            .glyphs
            .get(&from)
            .filter(|g| from != self.current && !g.contours.is_empty())
            .cloned()
        else {
            return false;
        };
        let glyph = self.glyph_mut();
        if glyph.contours.is_empty() {
            glyph.width = source.width;
        }
        glyph.contours.extend(source.contours);
        self.drawing = None;
        self.selected = None;
        true
    }

    pub fn select(&mut self, c: char) {
        self.current = c;
        self.drawing = None;
        self.selected = None;
    }

    /// Adds a corner to the contour being drawn, starting one if needed.
    pub fn add_point(&mut self, x: i16, y: i16) {
        let drawing = self.drawing;
        let glyph = self.glyph_mut();
        let contour = match drawing.filter(|i| *i < glyph.contours.len()) {
            Some(i) => i,
            None => {
                glyph.contours.push(Vec::new());
                glyph.contours.len() - 1
            }
        };
        glyph.contours[contour].push(Point { x, y, on: true });
        let index = glyph.contours[contour].len() - 1;
        self.drawing = Some(contour);
        self.selected = Some((contour, index));
    }

    /// Ends the contour; one with fewer than three points is dropped.
    pub fn finish(&mut self) {
        if let Some(i) = self.drawing.take() {
            let glyph = self.glyph_mut();
            if glyph.contours.get(i).is_some_and(|c| c.len() < 3) {
                glyph.contours.remove(i);
                self.selected = None;
            }
        }
    }

    fn point(&mut self) -> Option<&mut Point> {
        let (c, p) = self.selected?;
        self.font
            .glyphs
            .get_mut(&self.current)?
            .contours
            .get_mut(c)?
            .get_mut(p)
    }

    /// Turns the selected point from a corner into a curve control and back.
    pub fn toggle_curve(&mut self) {
        if let Some(point) = self.point() {
            point.on = !point.on;
        }
    }

    pub fn delete_point(&mut self) {
        let Some((c, p)) = self.selected.take() else {
            return;
        };
        let glyph = self.glyph_mut();
        if let Some(contour) = glyph.contours.get_mut(c) {
            if p < contour.len() {
                contour.remove(p);
            }
            if contour.is_empty() {
                glyph.contours.remove(c);
                self.drawing = None;
            }
        }
    }

    pub fn commit(&mut self) {
        if self.font != self.committed {
            self.undo
                .push(std::mem::replace(&mut self.committed, self.font.clone()));
            if self.undo.len() > UNDO {
                self.undo.remove(0);
            }
        }
    }

    pub fn undo(&mut self) {
        self.commit();
        if let Some(font) = self.undo.pop() {
            self.font = font.clone();
            self.committed = font;
            self.drawing = None;
            self.selected = None;
        }
    }

    /// Takes the basic characters from a font file.
    pub fn import(&mut self, path: &Path) -> Result<()> {
        if std::fs::metadata(path)?.len() > 32 << 20 {
            return Err(Error::msg("the font file is too large"));
        }
        let data = std::fs::read(path)?;
        if self.font.import(&data, BASIC)? == 0 {
            return Err(Error::msg("the font has none of the basic characters"));
        }
        self.drawing = None;
        self.selected = None;
        Ok(())
    }

    fn project(&self, name: &str) -> Result<Project> {
        let mut project = Project::new(INFO.id, name);
        let json = serde_json::to_vec(&self.font).map_err(|e| Error::msg(e.to_string()))?;
        project.entries.insert(ENTRY.into(), json);
        Ok(project)
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let path = path.with_extension("pixel");
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let project = self.project(&name)?;
        project.save(&path).map_err(|e| Error::msg(e.to_string()))?;
        self.project_path = Some(path);
        self.saved = self.font.clone();
        Ok(())
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path).map_err(|e| Error::msg(e.to_string()))?;
        let bytes = project
            .entries
            .get(ENTRY)
            .ok_or_else(|| Error::msg("the project has no font"))?;
        let font: Font =
            serde_json::from_slice(bytes).map_err(|e| Error::msg(format!("invalid font: {e}")))?;
        if !font.valid() {
            return Err(Error::msg("the font has invalid values"));
        }
        *self = Self {
            saved: font.clone(),
            committed: font.clone(),
            font,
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
            _ => shell.save("save", "Save project…", "font.pixel", &["pixel"]),
        }
    }

    fn characters(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let mut chars: Vec<char> = BASIC.chars().collect();
        chars.extend(
            self.font
                .glyphs
                .keys()
                .filter(|c| **c != ' ' && !BASIC.contains(**c)),
        );
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
            for c in chars {
                let drawn = self
                    .font
                    .glyphs
                    .get(&c)
                    .is_some_and(|g| !g.contours.is_empty());
                let mut text = egui::RichText::new(c.to_string());
                if !drawn {
                    text = text.weak();
                }
                let cell = egui::Button::selectable(c == self.current, text)
                    .min_size(egui::vec2(30.0, 30.0));
                if ui.add(cell).clicked() {
                    chosen = Some(c);
                }
            }
        });
        if let Some(c) = chosen {
            self.select(c);
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_char)
                    .char_limit(1)
                    .background_color(ui.visuals().widgets.inactive.weak_bg_fill)
                    .desired_width(36.0),
            );
            if ui.button(shell.t("Add character")).clicked() {
                if let Some(c) = self
                    .new_char
                    .chars()
                    .next()
                    .filter(|c| u32::from(*c) < 0xFFFF)
                {
                    self.font.glyphs.entry(c).or_default();
                    self.new_char.clear();
                    self.select(c);
                }
            }
        });
    }

    fn glyph_panel(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.label(shell.t("Name"));
        ui.add(
            egui::TextEdit::singleline(&mut self.font.family)
                .char_limit(60)
                .background_color(ui.visuals().widgets.inactive.weak_bg_fill)
                .desired_width(f32::INFINITY),
        );
        let mut width = f32::from(self.glyph().map_or(600, |g| g.width));
        let response = widgets::slider(
            ui,
            &shell.t("Width"),
            &mut width,
            100.0..=1200.0,
            false,
            |v| format!("{v:.0}"),
        );
        if response.changed() {
            self.glyph_mut().width = width.round() as u16;
        }
        ui.separator();
        self.kerning_row(ui, shell);
        ui.separator();
        ui.weak(shell.t("Click to add points; press Enter to close the shape."));
        ui.horizontal_wrapped(|ui| {
            if ui.button(shell.t("Close shape")).clicked() {
                self.finish();
            }
            if ui.button(shell.t("Curve or corner")).clicked() {
                self.toggle_curve();
            }
            if ui.button(shell.t("Delete point")).clicked() {
                self.delete_point();
            }
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.source)
                        .background_color(ui.visuals().widgets.inactive.weak_bg_fill)
                        .char_limit(1)
                        .desired_width(32.0),
                );
                let from = self.source.chars().next();
                let ready = from.is_some_and(|c| {
                    c != self.current
                        && self
                            .font
                            .glyphs
                            .get(&c)
                            .is_some_and(|g| !g.contours.is_empty())
                });
                let button = egui::Button::new(shell.t("Copy shapes"));
                if ui.add_enabled(ready, button).clicked() {
                    if let Some(from) = from {
                        self.copy_shapes(from);
                    }
                }
            });
            if ui.button(shell.t("Clear letter")).clicked() {
                self.glyph_mut().contours.clear();
                self.drawing = None;
                self.selected = None;
            }
        });
    }

    /// Space between the current letter and the one typed in the box.
    fn kerning_row(&mut self, ui: &mut egui::Ui, shell: &Shell) {
        ui.horizontal(|ui| {
            ui.label(shell.t("Kerning"));
            ui.monospace(self.current.to_string());
            ui.add(
                egui::TextEdit::singleline(&mut self.next)
                    .char_limit(1)
                    .background_color(ui.visuals().widgets.inactive.weak_bg_fill)
                    .desired_width(32.0),
            );
            let Some(next) = self.next.chars().next() else {
                return;
            };
            let mut value = self.font.kern(self.current, next);
            let drag = egui::DragValue::new(&mut value)
                .range(-500..=500)
                .speed(2.0);
            if ui.add(drag).changed() {
                self.font.set_kern(self.current, next, value);
            }
        });
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let side = ui
            .available_width()
            .min(ui.available_height() - 120.0)
            .max(160.0);
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), side),
            egui::Sense::click_and_drag(),
        );
        let painter = ui.painter_at(rect);
        let scale = side / f32::from(ASCENDER - DESCENDER + 100);
        let width = f32::from(self.glyph().map_or(600, |g| g.width));
        let origin = egui::pos2(
            rect.center().x - width * scale / 2.0,
            rect.top() + f32::from(ASCENDER + 50) * scale,
        );
        let to_screen = |x: f32, y: f32| egui::pos2(origin.x + x * scale, origin.y - y * scale);
        let weak = ui.visuals().weak_text_color().gamma_multiply(0.4);
        let accent = ui.visuals().selection.stroke.color;
        for y in [ASCENDER, CAP_HEIGHT, X_HEIGHT, 0, DESCENDER] {
            let y = origin.y - f32::from(y) * scale;
            painter.hline(rect.x_range(), y, egui::Stroke::new(1.0, weak));
        }
        for x in [0.0, width] {
            painter.vline(
                origin.x + x * scale,
                rect.y_range(),
                egui::Stroke::new(1.0, weak),
            );
        }
        // The letter from the system font, faintly, to trace over.
        if self.glyph().is_none_or(|g| g.contours.is_empty()) {
            // Capitals of the system font are about 0.72 of its size.
            let size = f32::from(CAP_HEIGHT) * scale / 0.72;
            let font = egui::FontId::proportional(size);
            let guide = painter.layout_no_wrap(self.current.to_string(), font, weak);
            // Placed by its baseline, not by the box of the text.
            let baseline = guide
                .rows
                .first()
                .and_then(|row| row.row.glyphs.first().map(|g| row.pos.y + g.pos.y));
            if let Some(baseline) = baseline {
                let at = to_screen(width / 2.0, 0.0);
                let corner = egui::pos2(at.x - guide.size().x / 2.0, at.y - baseline);
                painter.galley(corner, guide, weak);
            }
        }

        let snap = |v: f32| {
            let v = (v / SNAP).round() * SNAP;
            v.clamp(f32::from(-LIMIT), f32::from(LIMIT)) as i16
        };
        let units = |p: egui::Pos2| {
            (
                snap((p.x - origin.x) / scale),
                snap((origin.y - p.y) / scale),
            )
        };
        let hit = |glyph: &Glyph, at: egui::Pos2| {
            glyph.contours.iter().enumerate().find_map(|(c, contour)| {
                contour
                    .iter()
                    .position(|p| to_screen(f32::from(p.x), f32::from(p.y)).distance(at) < 10.0)
                    .map(|p| (c, p))
            })
        };
        if let Some(at) = response.interact_pointer_pos() {
            let found = self.glyph().and_then(|g| hit(g, at));
            if response.drag_started() {
                self.dragging = found.is_some();
                self.selected = found.or(self.selected);
            }
            if response.dragged() && self.dragging {
                let (x, y) = units(at);
                if let Some(point) = self.point() {
                    (point.x, point.y) = (x, y);
                }
            }
            if response.clicked() {
                match found {
                    // Clicking the first point again closes the shape.
                    Some((c, 0)) if self.drawing == Some(c) => self.finish(),
                    Some(point) => self.selected = Some(point),
                    None => {
                        let (x, y) = units(at);
                        self.add_point(x, y);
                    }
                }
            }
        }

        let ink = ui.visuals().text_color();
        let drawing = self.drawing;
        if let Some(glyph) = self.glyph() {
            for (c, contour) in glyph.contours.iter().enumerate() {
                let mut line: Vec<egui::Pos2> = font::flatten(contour, 16)
                    .into_iter()
                    .map(|(x, y)| to_screen(x, y))
                    .collect();
                if drawing != Some(c) {
                    if let Some(first) = line.first().copied() {
                        line.push(first);
                    }
                }
                painter.add(egui::Shape::line(line, egui::Stroke::new(2.0, ink)));
                for (p, point) in contour.iter().enumerate() {
                    let at = to_screen(f32::from(point.x), f32::from(point.y));
                    let color = if self.selected == Some((c, p)) {
                        accent
                    } else {
                        ink
                    };
                    if point.on {
                        let square = egui::Rect::from_center_size(at, egui::vec2(8.0, 8.0));
                        painter.rect_filled(square, 0.0, color);
                    } else {
                        painter.circle_stroke(at, 4.5, egui::Stroke::new(2.0, color));
                    }
                }
            }
        }
    }

    fn sample_view(&mut self, ui: &mut egui::Ui, shell: &Shell) {
        ui.add(
            egui::TextEdit::singleline(&mut self.sample)
                .char_limit(60)
                .background_color(ui.visuals().widgets.inactive.weak_bg_fill)
                .desired_width(f32::INFINITY),
        );
        // A font with nothing drawn would only show empty boxes.
        if self.font.glyphs.values().all(|g| g.contours.is_empty()) {
            ui.weak(shell.t("Draw a letter to see it here."));
            return;
        }
        let dragging = ui.input(|i| i.pointer.any_down());
        let stale = self
            .preview
            .as_ref()
            .is_none_or(|(f, s, _)| *f != self.font || *s != self.sample);
        // Building the font again waits until a drag ends.
        if stale && !dragging {
            let image = specimen(&self.font, &self.sample, 64.0);
            let texture = pixel_ui::media::texture(ui.ctx(), "pixel-font", &image);
            self.preview = Some((self.font.clone(), self.sample.clone(), texture));
        }
        if let Some((_, _, texture)) = &self.preview {
            let size = texture.resolution_vec2();
            let scale = (ui.available_width() / size.x).min(1.0);
            ui.image((texture.id(), size * scale));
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
                id: "characters",
                title: "Characters",
                dock: Dock::Left,
                size: 230.0,
            },
            PanelSpec {
                id: "letter",
                title: "Letter",
                dock: Dock::Right,
                size: 240.0,
            },
        ]
    }

    fn panel(&mut self, id: &str, ui: &mut egui::Ui, shell: &mut Shell) {
        match id {
            "characters" => self.characters(ui, shell),
            _ => self.glyph_panel(ui, shell),
        }
    }

    fn has_toolbar(&self) -> bool {
        false
    }

    fn workspace(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                self.canvas(ui);
                self.sample_view(ui, shell);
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
            if ui.button(shell.t("Import a font…")).clicked() {
                shell.open("import", "Import a font…", &["ttf", "otf"]);
                ui.close();
            }
            ui.separator();
            if ui.button(shell.t("Export TTF…")).clicked() {
                let name = format!("{}.ttf", self.font.family.replace(['/', '\\'], "-"));
                shell.save("ttf", "Export TTF…", &name, &["ttf"]);
                ui.close();
            }
        });
    }

    fn status(&self) -> String {
        let drawn = self
            .font
            .glyphs
            .values()
            .filter(|g| !g.contours.is_empty())
            .count();
        let mark = if self.unsaved() { " •" } else { "" };
        format!(
            "{}{mark}  |  {}  |  {drawn} ✓",
            self.font.family, self.current
        )
    }

    fn update(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if !ctx.input(|i| i.pointer.any_down()) && !ctx.egui_wants_keyboard_input() {
            self.commit();
        }
        if shell.shortcut(ctx, "file.save", "Ctrl+S") {
            self.save(shell, false);
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape)) {
            self.finish();
        }
        if shell.shortcut(ctx, "edit.undo", "Ctrl+Z") {
            self.undo();
        }
        if shell.shortcut(ctx, "edit.delete", "Delete") {
            self.delete_point();
        }
        if shell.shortcut(ctx, "font.curve", "C") {
            self.toggle_curve();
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

    fn output_picture(&mut self) -> Option<Raster> {
        Some(specimen(&self.font, &self.sample, 96.0))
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
            "import" => {
                if let Err(e) = self.import(&path) {
                    shell.error(e);
                }
            }
            "ttf" => {
                self.finish();
                let path = path.with_extension("ttf");
                let result = std::fs::write(&path, truetype::write(&self.font));
                if result.is_ok() {
                    shell.exported(&path);
                }
                shell.report(result, "Copy exported");
            }
            _ => {}
        }
    }

    fn file_dropped(&mut self, path: PathBuf, shell: &mut Shell) {
        let is_font = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"));
        if is_font {
            self.file_chosen("import", path, shell);
        } else if kind_of(&path) == MediaKind::Project {
            self.file_chosen("open", path, shell);
        } else {
            shell.error(format!("Unsupported file: {}", path.display()));
        }
    }
}

#[cfg(all(target_os = "android", feature = "android-entry"))]
#[no_mangle]
fn android_main(app: pixel_ui::AndroidApp) {
    pixel_ui::run_android(app, App::default, ICON);
}
