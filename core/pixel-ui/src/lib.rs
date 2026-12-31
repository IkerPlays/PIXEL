//! PIXEL design system: shell, themes, localization, icons and shared widgets.

pub mod boxes;
pub mod brand;
mod bridge;
pub mod canvas;
mod dialogs;
pub mod i18n;
pub mod icons;
pub mod jobs;
mod launch;
pub mod media;
pub mod motion;
pub mod phone;
mod shell;
pub mod testing;
pub mod theme;
pub mod timeline_view;
mod updates;
pub mod widgets;

pub use launch::run;
#[cfg(target_os = "android")]
pub use launch::{run_android, AndroidApp};
pub use shell::{parse_shortcut, Dock, Host, PanelSpec, PixelApp, Shell};
