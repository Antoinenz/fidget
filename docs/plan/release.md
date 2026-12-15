# Versions, installers and updates

This follows the setup already working in Tagsort and Tagfill, and most of it is copied from there.

## Versions

- SemVer. `0.y.z` until the 1.0 checklist in [roadmap.md](roadmap.md) is done.
- The version lives in the workspace `Cargo.toml` and nowhere else; the build script passes it to `Info.plist`, the Windows resource file and the Inno Setup script.
- `CHANGELOG.md` in Keep a Changelog form, written per [the writing guide](../development/writing.md). The release workflow copies the section for the tag into the GitHub release notes.
- A release is a `vX.Y.Z` tag on `main`. Nothing else triggers one.

## Builds

GitHub Actions, one workflow, run on every tag and by hand:

| Target | Runner | Output |
|---|---|---|
| macOS universal (arm64 + x86_64) | `macos-latest` | `Fidget-X.Y.Z-macos.dmg`, `Fidget-X.Y.Z-macos.zip` (for the updater) |
| Windows x86_64 and arm64 | `windows-latest` | `Fidget-X.Y.Z-windows-x64-setup.exe`, `...-arm64-setup.exe`, plus zips for the updater |
| Linux x86_64 and aarch64 | `ubuntu-latest`, `ubuntu-24.04-arm` | `.deb`, `.rpm`, `.tar.gz` (for the updater and other distros) |

Every pull request and push to `main` runs `cargo fmt --check`, `cargo clippy`, `cargo test` on all three systems, and `scripts/check-writing.sh`.

## Installers

| Platform | Installer | Notes |
|---|---|---|
| macOS | `.dmg` with the app and an Applications shortcut | `LSUIElement` so there's no Dock icon; the settings window turns the Dock icon on while open. |
| Windows | Inno Setup, per-user, no admin rights | Installs to `%LOCALAPPDATA%\Programs\Fidget`, adds a Start menu entry, asks about start at login. Uninstaller removes the settings folder only if asked. |
| Linux | `.deb` (cargo-deb), `.rpm` (cargo-generate-rpm), `.tar.gz` | `.desktop` file and icons; the packages recommend the AppIndicator extension on GNOME. |

Package managers after 1.0: Homebrew cask, winget, AUR, Flathub (Flatpak can't use uinput or logind inhibitors freely, so the Flatpak build will be Virtual plus portal-based movement only).

## Signing

| Platform | Plan | Why |
|---|---|---|
| macOS | Until there is a paid Apple developer account: sign with a self-signed certificate that stays the same across releases (kept in a repo secret). With a paid account: Developer ID and notarisation. | macOS ties the Accessibility permission to the app's signature. An ad-hoc signature changes every build, so every update would silently lose the permission and Classic would stop working. A stable certificate keeps the same designated requirement, so the permission survives updates. Gatekeeper will still warn on first open until notarisation; the README explains the right-click > Open step. |
| Windows | Unsigned at first; look at Azure Trusted Signing (cheap, per month) before 1.0. | SmartScreen warns on unsigned downloads until a file builds reputation. Input-sending apps also get flagged by some antivirus tools; signing reduces that. |
| Linux | Packages are not signed at first. | |

## Self-update

The updater from Tagsort, moved into `fidget-update`:

1. Once a day (and from "Check for updates"), fetch the latest release from the GitHub API.
2. If it's newer, download `SHA256SUMS` and `SHA256SUMS.sig`. Check the signature against the Ed25519 public key built into the app, then download the archive for this platform and check its hash.
3. Unpack next to the current install. On macOS swap the whole `.app` bundle; on Windows and Linux use `self-replace` for the binary.
4. Show "Restart to update" in the menu. Never restart during a session unless the user picks it. If the app quits normally, the new version is in place for next launch.

The macOS certificate ("Fidget Self-Signed", valid until 2046) is in the `FIDGET_MACOS_CERT` and `FIDGET_MACOS_CERT_PASSWORD` repo secrets and in `~/.config/fidget-release/` on the Mac; `scripts/bundle-macos.sh` signs with it when `MACOS_SIGN_IDENTITY` is set, and checks the result. Releases before 0.1.4 were signed ad hoc.

The signing key is generated once (`scripts/new-signing-key.sh`, copied from Tagsort), stored as the `FIDGET_SIGNING_KEY` repo secret and in `~/.config/fidget-release/` on the Mac. The release workflow signs `SHA256SUMS` with it.

Installs from `.deb`, `.rpm` or a package manager turn the updater off: the build sets a flag the app reads, and the Updates page says "Updated by your package manager".

`fidget --update` runs the same steps from a terminal.
