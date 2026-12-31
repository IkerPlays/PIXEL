//! The page of Recorder and Live on Android: one big button and what to capture.

use pixel_media::capture::{stream_url, Settings};
use pixel_ui::phone::{self, Capture};
use pixel_ui::{widgets, Shell};

/// The options the capture service understands.
pub fn options(
    settings: &Settings,
    url: Option<&str>,
    words: impl Fn(&str) -> String,
) -> Vec<(&'static str, String)> {
    let flag = |on: bool| String::from(if on { "1" } else { "0" });
    let mut out = vec![
        (
            "mode",
            String::from(if url.is_some() { "stream" } else { "record" }),
        ),
        ("height", settings.height.to_string()),
        ("fps", settings.fps.to_string()),
        ("bitrate", settings.bitrate.to_string()),
        ("mic", flag(!settings.audio.is_empty())),
        ("micVolume", settings.volume.to_string()),
        ("device", flag(!settings.desktop.is_empty())),
        ("deviceVolume", settings.desktop_volume.to_string()),
        ("camera", flag(settings.bubble)),
        ("floating", flag(settings.floating)),
        // The notification speaks the application's language.
        ("recordingText", words("Recording")),
        ("streamingText", words("Live")),
        ("pausedText", words("Paused")),
        ("pauseText", words("Pause")),
        ("resumeText", words("Resume")),
        ("stopText", words("Stop")),
    ];
    if let Some(url) = url {
        out.push(("url", url.to_owned()));
    }
    out
}

fn sound(ui: &mut egui::Ui, label: String, device: &mut String, volume: &mut u32) {
    let mut on = !device.is_empty();
    widgets::switch(ui, &mut on, label);
    if on != !device.is_empty() {
        *device = if on { "default".into() } else { String::new() };
    }
    if on {
        let mut value = *volume as f32;
        widgets::slider(ui, "", &mut value, 0.0..=200.0, false, |v| {
            format!("{v:.0}%")
        });
        *volume = value.round() as u32;
    }
}

/// `target` is the server and stream key of PIXEL Live; `None` records to a file.
pub fn page(
    ui: &mut egui::Ui,
    shell: &mut Shell,
    settings: &mut Settings,
    target: Option<(&mut String, &mut String)>,
) {
    let state = phone::capture_state();
    // The service reports twice a second.
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(500));
    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.set_max_width((ui.available_width() - 24.0).min(420.0));
                ui.add_space(12.0);
                content(ui, shell, settings, target, &state);
                ui.add_space(24.0);
            });
        });
}

fn content(
    ui: &mut egui::Ui,
    shell: &mut Shell,
    settings: &mut Settings,
    mut target: Option<(&mut String, &mut String)>,
    state: &Capture,
) {
    let big = |ui: &mut egui::Ui, seconds: u64| {
        ui.label(
            egui::RichText::new(crate::clock(seconds as f64))
                .size(56.0)
                .color(egui::Color32::from_rgb(235, 60, 90)),
        );
    };
    match state {
        Capture::Starting => {
            ui.spinner();
            ui.label(shell.t("Starting…"));
        }
        Capture::Recording(seconds) | Capture::Paused(seconds) => {
            big(ui, *seconds);
            let paused = matches!(state, Capture::Paused(_));
            let label = shell.t(if paused { "Resume" } else { "Pause" });
            if ui.button(label).clicked() {
                phone::capture_pause();
            }
        }
        Capture::Streaming(seconds) => big(ui, *seconds),
        _ => {}
    }
    if state.busy() {
        let stop = shell.t(if target.is_some() {
            "End stream"
        } else {
            "Stop recording"
        });
        if widgets::primary_button(ui, &stop).clicked() {
            phone::capture_stop();
        }
        ui.add_space(8.0);
        ui.weak(shell.t("You can leave PIXEL: the capture goes on in the background."));
        return;
    }
    match state {
        Capture::Done(path) if !path.is_empty() => {
            ui.label(format!("{}: {path}", shell.t("Recording saved")));
        }
        Capture::Failed(message) => {
            let text = egui::RichText::new(message).color(ui.visuals().error_fg_color);
            ui.add(egui::Label::new(text).wrap());
        }
        Capture::NeedsOverlay => {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                shell.t("Allow PIXEL to show over other apps, then press the button again."),
            );
        }
        _ => {}
    }
    if let Some((server, key)) = target.as_mut() {
        ui.label(shell.t("Server"));
        ui.add(
            egui::TextEdit::singleline(*server)
                .hint_text("rtmp://…")
                .desired_width(f32::INFINITY),
        );
        ui.label(shell.t("Stream key"));
        ui.add(
            egui::TextEdit::singleline(*key)
                .password(true)
                .desired_width(f32::INFINITY),
        );
        ui.weak(shell.t("The key is not saved."));
    }
    let start = shell.t(if target.is_some() {
        "Go live"
    } else {
        "Start recording"
    });
    if widgets::primary_button(ui, &start).clicked() {
        let url = match &target {
            Some((server, key)) => match stream_url(server, key) {
                Ok(url) => Some(url),
                Err(e) => return shell.error(e),
            },
            None => None,
        };
        phone::capture_start(&options(settings, url.as_deref(), |key| shell.t(key)));
    }
    ui.add_space(12.0);
    ui.separator();
    // The options share a left edge.
    ui.vertical(|ui| options_ui(ui, shell, settings));
}

fn options_ui(ui: &mut egui::Ui, shell: &mut Shell, settings: &mut Settings) {
    sound(
        ui,
        shell.t("Record sound"),
        &mut settings.audio,
        &mut settings.volume,
    );
    sound(
        ui,
        shell.t("Device sound"),
        &mut settings.desktop,
        &mut settings.desktop_volume,
    );
    widgets::switch(ui, &mut settings.bubble, shell.t("Camera bubble"));
    widgets::switch(ui, &mut settings.floating, shell.t("Floating buttons"));
    ui.separator();
    ui.label(shell.t("Height"));
    ui.horizontal_wrapped(|ui| {
        for height in [480, 720, 1080] {
            ui.selectable_value(&mut settings.height, height, format!("{height}p"));
        }
    });
    ui.label("FPS");
    ui.horizontal(|ui| {
        for fps in [24, 30, 60] {
            ui.selectable_value(&mut settings.fps, fps, fps.to_string());
        }
    });
    let mut rate = settings.bitrate as f32;
    widgets::slider(
        ui,
        &shell.t("Bit rate"),
        &mut rate,
        1000.0..=20000.0,
        false,
        |v| format!("{v:.0} kbit/s"),
    );
    settings.bitrate = rate.round() as u32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_follow_the_settings() {
        let mut settings = Settings {
            audio: "default".into(),
            bubble: true,
            ..Settings::default()
        };
        settings.floating = false;
        let found = options(&settings, Some("rtmp://a/live/k"), str::to_owned);
        let get = |key| {
            found
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get("mode"), Some("stream"));
        assert_eq!(get("mic"), Some("1"));
        assert_eq!(get("device"), Some("0"));
        assert_eq!(get("camera"), Some("1"));
        assert_eq!(get("floating"), Some("0"));
        assert_eq!(get("url"), Some("rtmp://a/live/k"));
    }
}
