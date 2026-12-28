//! Window creation on every platform.

use crate::shell::{Host, PixelApp, Shell};
use pixel_core::Result;

fn options(app: &dyn PixelAppInfo, icon: &[u8]) -> eframe::NativeOptions {
    let info = app.app_info();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(info.name)
        .with_app_id(info.id)
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([360.0, 480.0])
        .with_drag_and_drop(true);
    if let Ok(img) = pixel_media::images::decode(icon) {
        viewport = viewport.with_icon(egui::IconData {
            width: img.width as u32,
            height: img.height as u32,
            rgba: img.pixels,
        });
    }
    eframe::NativeOptions {
        viewport,
        ..Default::default()
    }
}

trait PixelAppInfo {
    fn app_info(&self) -> pixel_core::AppInfo;
}

impl<A: PixelApp> PixelAppInfo for A {
    fn app_info(&self) -> pixel_core::AppInfo {
        self.info()
    }
}

fn start<A: PixelApp>(app: A, options: eframe::NativeOptions) -> Result<()> {
    let id = app.info().id;
    pixel_update::cleanup();
    eframe::run_native(
        id,
        options,
        Box::new(move |cc| {
            let mut shell = Shell::load();
            crate::theme::install_fonts(&cc.egui_ctx, &shell.settings.language);
            shell.start_update_check(id, false);
            Ok(Box::new(Host::new(app, shell)))
        }),
    )
    .map_err(|e| pixel_core::Error::msg(format!("cannot open the window: {e}")))
}

/// Desktop and iOS entry point. Files given on the command line are opened on start.
pub fn run<A: PixelApp>(mut app: A, icon: &[u8]) -> Result<()> {
    pixel_core::init_logging();
    let mut shell = Shell::load();
    for arg in std::env::args_os().skip(1) {
        app.file_dropped(arg.into(), &mut shell);
    }
    if let Some(message) = shell.last_message() {
        log::warn!("{message}");
    }
    let options = options(&app, icon);
    start(app, options)
}

#[cfg(target_os = "android")]
pub use winit::platform::android::activity::AndroidApp;

/// Android entry point.
#[cfg(target_os = "android")]
pub fn run_android<A: PixelApp>(android: AndroidApp, make: impl FnOnce() -> A, icon: &[u8]) {
    pixel_core::init_logging();
    if let Some(dir) = android
        .external_data_path()
        .or_else(|| android.internal_data_path())
    {
        // Android's default temporary folder cannot be written by applications.
        let tmp = dir.join("tmp");
        if std::fs::create_dir_all(&tmp).is_ok() {
            std::env::set_var("TMPDIR", tmp);
        }
        pixel_platform::set_sandbox_dir(dir);
    }
    if let Some(libs) = crate::bridge::library_dir() {
        std::env::set_var("PIXEL_FFMPEG", libs.join("libffmpeg.so"));
    }
    let app = make();
    let mut options = options(&app, icon);
    options.android_app = Some(android);
    if let Err(e) = start(app, options) {
        log::error!("{e}");
    }
}
