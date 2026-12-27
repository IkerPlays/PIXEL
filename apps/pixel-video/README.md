# PIXEL Video

Track based video editor: video, image and audio clips that can be moved, trimmed, split
and duplicated, a preview monitor, track volume and mute, and export to MP4.

It works through FFmpeg: on desktop `ffmpeg` and `ffprobe` must be installed (on the PATH
or next to the application). The Android packages include them. iOS has no standalone
package because applications cannot run other programs there.

Not yet available: transitions, titles, effects, colour correction.

Run with `cargo run --release -p pixel-video`.
