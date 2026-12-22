# terminal

A terminal built on [gpui](https://gpui.rs) and `alacritty_terminal`. The name is a placeholder.

    cargo run --release          # run it
    scripts/bundle-macos.sh      # build target/bundle/TerminalDev.app
    cargo test                   # includes real shells on real PTYs

## Layout

| File | Job |
|---|---|
| `pty_loop.rs` | The thread that owns a PTY. Ours, not alacritty's, so command blocks can watch the byte stream |
| `session.rs` | One shell: emulator, PTY thread, and events for the UI |
| `frame.rs` | Turns the grid into rectangles and text spans, testable without a window |
| `element.rs`, `glyphs.rs` | Paint a frame |
| `view.rs`, `view/pointer.rs` | Keyboard, clipboard, selection, scrolling, mouse |
| `keys.rs`, `mouse.rs` | Input to escape sequences |
| `workspace.rs`, `workspace/`, `tabs.rs` | The window: its tab bar and which tab shows |
| `tab_drag.rs` | Sideways on a tab reorders it; any other drag in the bar moves the window |
| `tab_strip.rs` | Tab widths, and scrolling once they no longer fit |
| `tab_title.rs` | Tab labels, without our own user and host |
| `title_bar.rs` | Window buttons and the space kept free for grabbing the window |
| `app.rs` | Shortcuts, menus, the window |

No Tokio: each session has one thread, and it reaches the UI through a channel.
