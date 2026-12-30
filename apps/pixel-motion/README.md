# PIXEL Motion

Keyframe animation for motion graphics: rectangles, ellipses, stars, polygons, text and images whose
position, size, rotation and opacity change over time, with easing and ready made
entrance presets. Exports to GIF, MP4 and PNG.

MP4 export needs FFmpeg (included in the Android packages, installed separately on
desktop, not available on iOS). GIF and PNG work everywhere.

A 2D rig: any layer can follow another (moving, turning and growing with it) and turn
around a chosen pivot, to build jointed characters.

A music or sound file can be added to the MP4; it is heard in the exported file, not in the
preview.

Not yet available: frame by frame drawing, vector paths, masks, effects and sound in the preview.

Run with `cargo run --release -p pixel-motion`.
