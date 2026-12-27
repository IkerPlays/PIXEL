# Platform support

"Built" means CI produces the package. It does not mean someone has used it on a device.

| Platform | Arch | Packages | Tested |
|---|---|---|---|
| Linux | x64, arm64 | ZIP, DEB, RPM, AppImage | x64: automated tests and window startup |
| Windows | x64, arm64 | installer EXE, ZIP | automated tests on runners |
| macOS | Intel, Apple Silicon | DMG, app ZIP | automated tests on Apple Silicon |
| Android | arm64, API 26+ | APK, AAB | build only |
| iOS | arm64, 14+ | unsigned IPA | build only |

## Limitations
- Unsigned: Windows SmartScreen and macOS Gatekeeper warn. macOS is ad-hoc signed, not notarized.
- iOS: an unsigned IPA cannot be installed directly; sign it with your Apple account.
- Android: files are limited to the app's own folder (no system file picker yet), on-screen keyboard
  input is limited, and the layout is a first version.
- CI runners have no physical devices or GPUs; iOS and Android are not launched in CI.
