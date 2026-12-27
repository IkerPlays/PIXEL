# Development

- Logging: `PIXEL_LOG=debug`.
- `PIXEL_HOME` moves settings and plugins; `PIXEL_BUILTIN_DIALOGS=1` shows the mobile file browser on desktop.
- Debug builds accept `PIXEL_UPDATE_API` to test the updater against a local server.
- `pixel_ui::testing::Harness` runs the real interface headlessly in tests.
- Icons and store assets: `scripts/development/`.
