# Contributing to PIXEL

## Setup
See [docs/building](docs/building/README.md). Before opening a pull request:

```sh
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

## Rules
- Shared behaviour belongs in `core/`; application specific behaviour in `apps/<app>/`.
- No placeholder or fake functionality. Unfinished features are documented or clearly marked "Coming soon".
- Do not claim platform support that has not been built and tested.
- Add a test with each change in behaviour.
- UI strings go through `shell.t("…")` and into `shared/localization/*.json`.
- Never commit keys, certificates or passwords.

## Good first issues
- Add a translation in `shared/localization/`.
- Add a theme in `shared/themes/`.
- Write an image filter plugin (see `docs/plugins/`).
- Add a brush preset to the brush panel.

## Discussions
Use GitHub Discussions for ideas and questions, and Issues for reproducible bugs.
