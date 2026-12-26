# terminal

A terminal built on [gpui](https://gpui.rs) and `alacritty_terminal`, with a block for each
command. Part of EscapeFromNY, as `org.escapefromny.Terminal`.

## Install

With [Homebrew](https://brew.sh) on macOS or Linux:

```sh
brew tap escapefromny/tap
brew trust escapefromny/tap
```

macOS (`.app` bundle in `/Applications` plus `efny-terminal` on `PATH`):

```sh
brew install --cask escapefromny/tap/efny-terminal
xattr -dr com.apple.quarantine "/Applications/EFNY Terminal.app"
```

Linux or macOS CLI binary:

```sh
brew install escapefromny/tap/efny-terminal
```

Or build from source:

    cargo run --release          # run it
    scripts/bundle-macos.sh      # build target/bundle/Terminal.app
    scripts/install-linux.sh     # install for this user, with a launcher and icon
    cargo test                   # includes real shells on real PTYs

## Blocks

Shells say where each prompt and command begins and ends with OSC 133 marks. The emulator only ever
holds the block in progress. At each new prompt its grid is lifted out whole and becomes a finished
block.

| Shell | |
|---|---|
| zsh | Is started with `ZDOTDIR` pointing at `shell/zshenv`, which puts it back, reads your own files and adds the marks |
| bash | Is started with `--rcfile shell/bashrc`, which reads your own files and adds the marks. In 3.2, which macOS has, commands in parentheses go unnoticed |
| fish | Has marks since version 4, so nothing is added. Older ones don't say where the prompt ends, which editing with the mouse and the list of earlier commands need |

None of this changes any file of yours, or anything outside this terminal. Any other shell that sends
the marks works too, and one that says its folder with OSC 7 gets that and the git branch in its
menu. Without marks, or over ssh, everything is one long block, which is an ordinary terminal.
Full-screen programs get the whole pane.

| Mac | Elsewhere | |
|---|---|---|
| Click | Click | Select a block |
| Cmd-Up, Cmd-Down | Ctrl-Shift-Up, Ctrl-Shift-Down | Step through blocks |
| Cmd-C | Ctrl-Shift-C | Copy the selected text, or the block's command and output |
| Cmd-Shift-C | Ctrl-Alt-C | Copy only its command |
| Cmd-Option-Shift-C | Ctrl-Alt-O | Copy only its output |
| Cmd-F | Ctrl-Shift-F | Find, in the selected block or else everywhere |
| Option-Shift-F | Ctrl-Alt-F | Filter the selected block, or else the running or newest one |
| Cmd-K | Ctrl-Shift-K | Clear finished blocks |
| Right-click | Right-click | Everything above, and copy the folder or git branch it ran in |
| Escape | Escape | Let go |

While you read a long output, its prompt and command stay pinned at the top. They act like the
original: click to select the block, drag to select text. A command that is still running is pinned
only once you scroll up, so nothing covers a program that draws its own screen.

Filtering leaves a block's command and the lines that match, or don't, with any number of lines
around them. Enter closes the bar and keeps the filter, Escape removes it. Copying takes only what
is showing. A command can be filtered while it runs, and then stays pinned so it is clear that
something is hidden. The line it is writing always shows, in case it is a question. Buttons for this and the menu are beside the command of the block under the mouse, if
there is space.

## Editing at the prompt

What is typed can be edited as in any text field: click to put the cursor somewhere, select and type
over it, or cut, paste and delete. The shell still owns the line, so its completion and keys work as
always. We send it the arrow keys and backspaces that do the same.

| Mac | Elsewhere | |
|---|---|---|
| Cmd-A | Ctrl-A, Ctrl-Shift-A | Select all that is typed, as a triple click does |
| Cmd-X | Ctrl-X, Ctrl-Shift-X | Cut |
| Shift-Left, Shift-Right | Shift-Left, Shift-Right | Select more or less |
| Option-Shift-Left, -Right | Ctrl-Shift-Left, -Right | The same by words |
| Shift-Up, Shift-Down | Shift-Up, Shift-Down | Select to the start or end, as Cmd-Shift-Left and -Right do on the Mac |

Ctrl-A and Ctrl-X still go to the shell or program when there is nothing typed to select, or none of
it is selected. Home goes to the start of the line, as Ctrl-A does in other terminals.

Commands, flags and arguments each have a color of the theme while they are typed. That goes by where
they are, so it doesn't say whether a command exists. A shell that colors the line itself, as fish
does, is left to it.

This needs a shell that marks where its prompt ends (OSC 133;B).

## History

Up at the prompt lists earlier commands, or those that start with what is typed. Up and Down go
through them, and the one that is picked is in the line to run or change. Escape brings back what was
there.

They come from every window and stay in `~/.local/state/escapefromny/terminal-history` (or under
`XDG_STATE_HOME`), which only you can read. It starts out as your shell's own history, read once. A command
typed with a space in front isn't kept. With `history = false` nothing is, and Up is the shell's.

While typing, the newest of them that goes on from the line shows faintly after the cursor.

| Mac | Elsewhere | |
|---|---|---|
| Tab, End | Tab, End | Accept it. The settings can have Right do this instead of Tab |
| Option-Right | Ctrl-Right | Accept its next word |
| Escape | Escape | Clear it, until more is typed |

It isn't part of the line until then, so Enter runs only what was typed. Tab is the shell's completion
when there is no suggestion, or once it is cleared, and always is with Right as the key.
A shell that makes suggestions of its own, as fish does, is left to it.

## Scrolling

The prompt stays at the bottom while the blocks scroll above it, so there can be typing at one while
reading another. Enter goes back to the newest output. A command that is running scrolls like the
rest, and a full-screen program has the whole view. The settings can have the prompt follow the output
instead, and scroll away with it.

The scrollbar comes out while scrolling, or with the mouse at the edge. Scrolled up, a button in the
corner goes back to the bottom, as does Shift-End.

## Previous session

Quitting, or closing the last window, keeps the windows for the next time: their tabs, panes, folders
and the last 1000 rows of each terminal, up to a line that says when that was. A command that was
running isn't started again, but what it had printed is there. Windows are saved as they change, so
they come back after a crash too.

What was on screen is kept in `~/.local/state/escapefromny/terminal-windows/`, which only you can
read. `restore = false` turns this off and removes it.

## Tabs and panes

| Mac | Elsewhere | |
|---|---|---|
| Cmd-N | Ctrl-Shift-N | New window, in the same folder |
| Cmd-T | Ctrl-Shift-T | New tab |
| Cmd-D | Ctrl-Shift-D | Split right |
| Cmd-Shift-D | Ctrl-Shift-E | Split down |
| Cmd-Option-arrow | Alt-Shift-arrow | Go to the pane that way |
| Cmd-W | Ctrl-Shift-W | Close the tab, with all its panes |
| Cmd-Shift-W | Ctrl-Alt-W | Close the window |

New tabs and panes start in the folder of the pane that had the keyboard. A pane closes when its
shell exits, or from the right-click menu. Drag the line between panes to resize them, and
double-click it to make them even.

Closing anything with a command still running asks first, and says which. A shell that doesn't mark
its commands (see Blocks) is closed without asking.

## Settings

The gear across from the window's buttons opens them in a tab. They are kept in
`~/.config/escapefromny/terminal.toml` (or under `XDG_CONFIG_HOME`), and an edit to that file applies
within a second. Saving from the tab leaves its comments and anything unknown in it alone.

```toml
[theme]
name = "Dracula"
follow_system = false   # true for the next two instead
light = "Solarized Light"
dark = "Solarized Dark"

[font]
family = "Fira Code"
size = 13            # 6 to 40
weight = 400         # 100 to 900
line_height = 1.0    # 0.8 to 2, times what the font asks for
minimum_contrast = true

[prompt]
pinned = true        # at the bottom
history = true
suggestions = true   # from the history
accept = "tab"       # or "right"
hint = true          # shows that key
colors = true        # for the parts of a command

[cursor]
shape = "block"      # or "bar" or "underline"
blink = false

[window]             # how large to open one
restore = true       # as it was the last time
custom_size = true
columns = 100        # 20 to 500
rows = 30            # 5 to 200

[background]
opacity = 0.9        # 0.3 to 1
blur = true          # Mac and KDE. GNOME can't.
```

A value that makes no sense is reported in the tab and left out. If the file can't be read at all, the
settings stay as they were and nothing is saved over it.

| Mac | Elsewhere | |
|---|---|---|
| Cmd-, | Ctrl-, | Settings |
| Cmd-+, Cmd-- | Ctrl-+, Ctrl-- | Larger and smaller text |
| Cmd-0 | Ctrl-0 | Usual text size |

Programs can still change the cursor for as long as they run.

Ten themes come with it: Solarized Dark and Light, Dracula, Nord, Gruvbox Dark, One Dark, Tokyo Night,
Catppuccin Mocha, Monokai and GitHub Light. A file in `themes/` next to the settings adds one, or
replaces ours of the same name. The rest of the window's colors are worked out from it.

```toml
name = "Mine"           # or else the file's name
background = "#101010"
foreground = "#f0f0f0"
accent = "#ff8800"      # the cursor, switches and selected blocks
ansi = [ "#000000", … ] # 16 of them
```

`minimum_contrast` changes text that is nearly the color of what is behind it, such as Solarized's
bright black. It leaves alone exact colors that a program asked for, and the shapes in prompts.

Where the background can be seen through, nothing may be painted over it twice: the terminals, the tab
bar and the settings each paint their own, and the window paints none.

## Ctrl-C

Ctrl-C copies if text or a block is selected, and lets go of it, so a second press interrupts.
With nothing selected it interrupts at once. Holding it for half a second always interrupts.

Off the Mac, Ctrl-V pastes too, except in full-screen programs, which get it themselves.

## Layout

| File | Job |
|---|---|
| `pty_loop.rs` | The thread that owns a PTY |
| `marks.rs`, `feed.rs` | Find the marks in a program's output, and take it to the screen |
| `screen.rs`, `screen/` | Finished blocks, the emulator, scrolling, selections, find and filter |
| `session.rs`, `shell_integration.rs` | Start a shell and pass its events to the UI |
| `frame.rs`, `frame/` | Turn what is in view into rectangles and text spans, testable without a window |
| `element.rs`, `element/`, `glyphs.rs` | Paint a frame |
| `view.rs`, `view/` | Keyboard, clipboard, mouse, Ctrl-C, block menu, find and filter bar |
| `field.rs`, `field/` | A one-line text field, which gpui doesn't have |
| `keys.rs`, `mouse.rs` | Input to escape sequences |
| `workspace.rs`, `workspace/`, `tabs.rs` | The window: its tab bar and which tab shows |
| `panes.rs` | How a tab is divided: splitting, closing, neighbors, dividers |
| `tab_drag.rs` | Sideways on a tab reorders it; any other drag in the bar moves the window |
| `tab_strip.rs` | Tab widths, and scrolling once they no longer fit |
| `tab_title.rs` | Tab labels, without our own user and host |
| `title_bar.rs` | Window buttons and the space kept free for grabbing the window |
| `window_frame.rs` | Shadow, rounded corners and resizing where the desktop leaves them to us |
| `prompt.rs` | The dialog for a question, where the desktop doesn't have one |
| `history.rs`, `history/` | The commands that have been run |
| `restore.rs` | Windows from the last time |
| `settings.rs`, `settings/` | What the user chose, and its file |
| `settings_view.rs`, `settings_view/` | The settings tab |
| `palette.rs`, `palette/`, `theme.rs` | Colors, keeping text readable, and the themes |
| `app.rs` | Shortcuts, menus, the window |

No Tokio: each session has one thread, and it reaches the UI through a channel.

## Icon

`assets/icon` has every size, drawn to each system's margins. 32 pixels and below are a simpler
drawing with only the prompt, since the city doesn't survive that small.

## License

[MIT](LICENSE).
