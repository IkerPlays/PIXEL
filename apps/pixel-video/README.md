# PIXEL Video

Track based video editor: video, image and audio clips that can be moved, trimmed, split
and duplicated, a preview monitor, track volume and mute, and export to MP4.

It works through FFmpeg: on desktop `ffmpeg` and `ffprobe` must be installed (on the PATH
or next to the application). The Android packages include them. iOS has no standalone
package because applications cannot run other programs there.

Titles over the picture, brightness, contrast and saturation per clip, clip volume with
normalize, and track balance. Clip speed from a quarter to four times (the pitch of the
sound follows it).

"Dissolve with previous" cross-fades the chosen clip with the one before it.

Not yet available: other transitions (wipes, slides), and effects.

Run with `cargo run --release -p pixel-video`.
