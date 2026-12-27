# Third-party software

PIXEL is Apache-2.0. It builds on these libraries, under their own licenses:

| Library | Use | License |
|---|---|---|
| egui / eframe, winit, wgpu | interface and GPU presentation | MIT or Apache-2.0 |
| image | image formats | MIT or Apache-2.0 |
| Symphonia | audio decoding | MPL-2.0 |
| cpal, hound | audio output, WAV | Apache-2.0 |
| wasmi | plugin interpreter | MIT or Apache-2.0 |
| rfd | native file dialogs | MIT |
| zip, serde, ureq, rustls | containers, data, updates | MIT / Apache-2.0 / ISC |
| Inter (bundled) | interface text | OFL-1.1 |
| Fallback fonts bundled by egui | symbols | OFL-1.1, Ubuntu Font Licence, MIT |

The complete list is in `Cargo.lock` (`cargo metadata` prints each license).
FFmpeg, where used, runs as a separate program installed by the user; PIXEL does not distribute it.
Starter assets in `web/store` are CC0-1.0.
