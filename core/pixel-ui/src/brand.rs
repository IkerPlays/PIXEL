//! Application icons as textures.

fn bytes(id: &str) -> &'static [u8] {
    match id {
        "pixel-draw" => include_bytes!("../../../shared/icons/pixel-draw.png"),
        "pixel-audio" => include_bytes!("../../../shared/icons/pixel-audio.png"),
        "pixel-video" => include_bytes!("../../../shared/icons/pixel-video.png"),
        "pixel-motion" => include_bytes!("../../../shared/icons/pixel-motion.png"),
        "pixel-3d" => include_bytes!("../../../shared/icons/pixel-3d.png"),
        "pixel-vector" => include_bytes!("../../../shared/icons/pixel-vector.png"),
        "pixel-recovery" => include_bytes!("../../../shared/icons/pixel-recovery.png"),
        "pixel-notes" => include_bytes!("../../../shared/icons/pixel-notes.png"),
        "pixel-qr" => include_bytes!("../../../shared/icons/pixel-qr.png"),
        "pixel-inspector" => include_bytes!("../../../shared/icons/pixel-inspector.png"),
        "pixel-photo" => include_bytes!("../../../shared/icons/pixel-photo.png"),
        "pixel-subtitles" => include_bytes!("../../../shared/icons/pixel-subtitles.png"),
        "pixel-slides" => include_bytes!("../../../shared/icons/pixel-slides.png"),
        "pixel-font" => include_bytes!("../../../shared/icons/pixel-font.png"),
        "pixel-publisher" => include_bytes!("../../../shared/icons/pixel-publisher.png"),
        "pixel-comic" => include_bytes!("../../../shared/icons/pixel-comic.png"),
        "pixel-code" => include_bytes!("../../../shared/icons/pixel-code.png"),
        "pixel-mockup" => include_bytes!("../../../shared/icons/pixel-mockup.png"),
        "pixel-texture" => include_bytes!("../../../shared/icons/pixel-texture.png"),
        "pixel-cad" => include_bytes!("../../../shared/icons/pixel-cad.png"),
        "pixel-engine" => include_bytes!("../../../shared/icons/pixel-engine.png"),
        "pixel-recorder" => include_bytes!("../../../shared/icons/pixel-recorder.png"),
        "pixel-live" => include_bytes!("../../../shared/icons/pixel-live.png"),
        "pixel-assets" => include_bytes!("../../../shared/icons/pixel-assets.png"),
        _ => include_bytes!("../../../shared/icons/pixel-hub.png"),
    }
}

/// The icon of an application, loaded once.
pub fn icon(ctx: &egui::Context, id: &'static str) -> egui::TextureHandle {
    let key = egui::Id::unique(("pixel-icon", id));
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(key)) {
        return texture;
    }
    let image = pixel_media::images::decode(bytes(id))
        .unwrap_or_else(|_| pixel_renderer::Raster::filled(1, 1, [0; 4]));
    let pixels =
        egui::ColorImage::from_rgba_unmultiplied([image.width, image.height], &image.pixels);
    let options = egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
    let texture = ctx.load_texture(id, pixels, options);
    ctx.data_mut(|d| d.insert_temp(key, texture.clone()));
    texture
}
