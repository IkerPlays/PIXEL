# Releases and updates

| Channel | Workflow | Tag | GitHub |
|---|---|---|---|
| Development | `devbuild.yml` (code pushed to `main` or `develop`) | `v0.1.0-dev.N` | prerelease |
| Nightly | `nightly.yml` (daily) | `v0.1.0-nightly.DATE.N` | prerelease |
| Stable | `release.yml` (tag `vX.Y.Z` matching `Cargo.toml`) | `vX.Y.Z` | latest release |

A stable release is published only if tests and every package succeed. Development and nightly
releases publish the targets that built. A beta channel is planned.

## The updater
On start the app asks GitHub for a newer version of its own channel (or stable). **Update**
downloads the right package, verifies it against `SHA256SUMS` and installs it.

| Installation | What happens |
|---|---|
| Windows (installer or ZIP), Linux ZIP, AppImage, macOS `.app` | replaced in place, then **Restart** |
| Linux DEB / RPM | the system package installer opens |
| Android | Android's confirmation window |
| iOS, read-only locations | link to the download page |

## Android signing key (required for Android updates)
Android only installs an update signed with the same key. Run `scripts/release/make-android-key.sh`
once and store the three secrets it prints. Without them every build uses a throwaway key and the
app must be uninstalled before installing a newer one.
