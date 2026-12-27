//! Update notice: check in the background, then install with one button.

use crate::jobs::Job;
use pixel_update::{Outcome, Update};

#[derive(Default)]
pub(crate) enum Updater {
    #[default]
    Idle,
    /// The flag tells whether the user asked, so that "up to date" is reported.
    Checking(Job<Result<Option<Update>, String>>, bool),
    Available(Update),
    Installing(Job<Result<Outcome, String>>, Update),
    Ready(std::path::PathBuf),
}

impl Updater {
    pub(crate) fn check(app: &'static str, include_pre: bool, manual: bool) -> Self {
        let job = Job::spawn(move || {
            pixel_update::check(app, pixel_core::build_version(), include_pre)
                .map_err(|e| e.to_string())
        });
        Updater::Checking(job, manual)
    }

    pub(crate) fn install(update: Update) -> Self {
        let job_update = update.clone();
        let job = Job::spawn(move || {
            pixel_update::apply(&job_update, &mut |_| {}).map_err(|e| e.to_string())
        });
        Updater::Installing(job, update)
    }
}

/// Artifact name of an application id: `pixel-draw` is `Draw`.
pub(crate) fn artifact_name(id: &str) -> &'static str {
    match id {
        "pixel-draw" => "Draw",
        "pixel-motion" => "Motion",
        "pixel-video" => "Video",
        "pixel-audio" => "Audio",
        "pixel-assets" => "Assets",
        "pixel-3d" => "3D",
        _ => "Hub",
    }
}
