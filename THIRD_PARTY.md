# Third-party software

PIXEL is Apache-2.0. It builds on these libraries, under their own licenses:

| Library | Use | License |
|---|---|---|
| egui / eframe, winit, wgpu | interface and GPU presentation | MIT or Apache-2.0 |
| image | image formats | MIT or Apache-2.0 |
| Symphonia | audio decoding | MPL-2.0 |
| cpal, hound | audio output, WAV | Apache-2.0 |
| pulldown-cmark | Markdown in PIXEL Notes | MIT |
| qrcode, rqrr | making and reading QR codes in PIXEL QR | MIT or Apache-2.0 (rqrr also ISC) |
| kamadak-exif | reading picture metadata in PIXEL Inspector | BSD-2-Clause |
| wasmi | plugin interpreter | MIT or Apache-2.0 |
| rfd | native file dialogs | MIT |
| zip, serde, ureq, rustls | containers, data, updates | MIT / Apache-2.0 / ISC |
| ab_glyph | text shapes | Apache-2.0 |
| usvg | SVG reading | Apache-2.0 or MIT |
| tiny-skia | vector drawing | BSD-3-Clause |
| i_overlay | boolean operations in PIXEL Vector | MIT or Apache-2.0 |
| Inter (bundled) | interface text | OFL-1.1 |
| Noto Sans CJK, subset (bundled) | Chinese, Japanese and Korean interface text | OFL-1.1 |
| Fallback fonts bundled by egui | symbols | OFL-1.1, Ubuntu Font Licence, MIT |

The complete list is in `Cargo.lock` (`cargo metadata` prints each license).
FFmpeg, where used, runs as a separate program installed by the user; PIXEL does not distribute it.
Starter assets in `web/store` are CC0-1.0.

## FFmpeg in the Android packages

The Android APKs of PIXEL Video, Motion, 3D and Hub include the `ffmpeg` and `ffprobe` programs
of FFmpeg 7.1.1 (https://ffmpeg.org), built without GPL parts and distributed under the
LGPL 2.1 or later. They run as separate programs. `scripts/build/ffmpeg-android.sh`
downloads the unmodified sources and contains the whole build configuration. On other
platforms FFmpeg is not included.
