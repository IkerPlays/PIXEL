# PIXEL Audio

Multitrack audio editor. Imports WAV, MP3, FLAC, Ogg and M4A/AAC; clips can be moved,
trimmed, split, duplicated and faded in or out; each track has volume, balance, mute and
solo; the mix exports to WAV, and to MP3, FLAC or Ogg with FFmpeg. Projects store the arrangement and reference the media files (they are not copied).

The microphone can be recorded onto a track (desktop only, needs FFmpeg; only Linux is
tested).

Not yet available: effects, tempo grid.

Run with `cargo run --release -p pixel-audio`.
