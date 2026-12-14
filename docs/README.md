# Docs

The user guide is [help.md](help.md). The rest is the plan Fidget was built from, kept up to date as it changes, and notes for working on it.

## Plan

| Document | What's in it |
|---|---|
| [spec.md](plan/spec.md) | What Fidget does: modes, sessions, sleep settings, pointer dot, triggers, command line, size targets |
| [ux.md](plan/ux.md) | How other keep-awake apps work, the menu, settings window, first run, mockups |
| [sleep.md](plan/sleep.md) | How Fidget tells sleep the user asked for from idle sleep, per platform |
| [movement.md](plan/movement.md) | Classic and Personified movement, and how user input is told apart from Fidget's |
| [platforms.md](plan/platforms.md) | The system APIs and permissions on macOS, Windows, X11 and Wayland |
| [architecture.md](plan/architecture.md) | Crates, threads, the platform trait, settings file |
| [release.md](plan/release.md) | Versions, builds, installers, signing, self-update |
| [roadmap.md](plan/roadmap.md) | Milestones and where things stand |
| [decisions.md](plan/decisions.md) | Choices made and open questions |

Mockups are HTML in [plan/mockups](plan/mockups); render them with `scripts/render-mockups.sh`.

## Development

| Document | What's in it |
|---|---|
| [writing.md](development/writing.md) | How UI text and docs are written. Checked by `scripts/check-writing.sh`. |
| [sleep-tests.md](development/sleep-tests.md) | The sleep and lid checks to run on real laptops |
