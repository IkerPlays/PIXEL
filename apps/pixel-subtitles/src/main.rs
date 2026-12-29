#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> pixel_core::Result<()> {
    pixel_ui::run(pixel_subtitles::App::default(), pixel_subtitles::ICON)
}
