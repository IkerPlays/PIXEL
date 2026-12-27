# Building

Requirements: stable Rust. Linux also needs `libasound2-dev libxkbcommon-dev`, and at run time
`libxkbcommon-x11-0 libegl1`.

```sh
cargo run --release -p pixel-hub      # everything in one app
cargo run --release -p pixel-draw     # PIXEL Draw alone
cargo test
```

## Packages
```sh
scripts/packaging/linux.sh   pixel-draw 0.1.0 x64 target/release/pixel-draw dist
scripts/packaging/windows.sh pixel-draw 0.1.0 x64 target/release/pixel-draw.exe dist   # Git Bash + NSIS + 7z
scripts/packaging/macos.sh   pixel-draw 0.1.0 arm64 target/release/pixel-draw dist
scripts/packaging/android.sh pixel-draw 0.1.0 dist                                     # SDK, NDK, JDK, cargo-ndk
scripts/packaging/ios.sh     pixel-draw 0.1.0 <binary> dist
```

## Optional signing secrets
`WINDOWS_CERTIFICATE_BASE64`, `WINDOWS_CERTIFICATE_PASSWORD`, `APPLE_CERTIFICATE_BASE64`,
`APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `ANDROID_KEYSTORE_BASE64`,
`ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`. Builds work without them.
iOS provisioning is not automated: unsigned IPAs only.
