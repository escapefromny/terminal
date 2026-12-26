# Changelog

## 0.1.1

- Rename the macOS bundle and desktop app display name back to `Terminal` (`Terminal.app`).
- Strip macOS Gatekeeper quarantine automatically in the Homebrew cask `postflight`.
- Add `./install.sh` (debug by default, `--release` for release builds) for local macOS and Linux development installs.

## 0.1.0

Initial public release of EFNY Terminal (`efny-terminal`).

- Command blocks via OSC 133 shell integration for zsh, bash, and fish, with block selection, filtering, search, and copy actions.
- Tabs, split panes, tab drag reordering, and session restore across launches.
- Prompt editing with mouse and keyboard selection, history suggestions, and command syntax highlighting.
- Built-in themes, settings UI, and native macOS and Linux (Wayland/X11) builds.
