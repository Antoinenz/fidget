# Decisions

## Name: Fidget

Short, says what the app does (small restless movements), and isn't taken by another keep-awake tool that turned up in a search. Others considered: Dither (good pun, harder to say), Budge, Stirr, Stay. The Rust crate `fidget` on crates.io belongs to an unrelated project; Fidget won't publish to crates.io, so the binary and crates use the `fidget-` prefix inside this workspace only.

## Rust, not Swift/C#/C++ per platform

One codebase for three systems and a single small binary each. The OS calls Fidget needs are all C or Objective-C APIs that Rust reaches through `objc2`, `windows` and `zbus`. Native UI per platform would look better in Settings but triple the work for a window people open a few times.

## egui for Settings, not Tauri, Slint or iced

| Option | For | Against |
|---|---|---|
| egui (glow) | Small, already used in Tagsort and Tagfill, so the menu, clipboard and Dock fixes carry over. MIT/Apache. | Doesn't look native. Needs a custom theme to look calm. |
| Tauri | HTML/CSS makes a polished window easy; tray support built in. | A system webview costs 30-80 MB while open, and on Linux pulls in WebKitGTK. Heavier than the whole rest of the app. |
| Slint | Native-looking styles, small. | Free use for desktop apps needs the Royalty-free licence with an attribution, or GPL. Fine, but one more thing to track. |
| iced | Pure Rust, nice look. | Tray integration and window recreation would need more custom work than egui. |

egui wins on size and on reuse. The window is created on demand and dropped when closed, so its cost only applies while it is open. If the result doesn't look good enough after M3, Slint is the fallback.

## Tray and menus: `tray-icon` + `muda`

Native menus on all three, maintained by the Tauri team, already used for Tagsort's macOS menu bar.

## Movement model: WindMouse

Well understood, a few lines of code, no recorded human data to ship. Bezier-based paths look smoother but more regular. Data-driven models need training data and add size.

## Never press keys

Caffeine's F15 trick reaches apps that react to unknown keys, and any key press can land in a text field. Pointer moves can't type anything.

## Sleep detection is not a setting

Turning off on intentional sleep is the main safety property. An option to keep running through it would invite the exact bug the feature exists to prevent. What happens after wake is a setting.

## Licence: MIT

The default for Antoine's personal projects.

## Open questions for Antoine

- Paid Apple developer account: needed for notarisation, which removes the Gatekeeper warning. Until then, the stable self-signed certificate in [release.md](release.md).
- Windows code signing: Azure Trusted Signing, or ship unsigned.
- Lid-closed mode on macOS needs a privileged helper and an admin password. Worth it in M4, or leave it out?
- Name: Fidget, unless something better comes up before 0.1.0.
