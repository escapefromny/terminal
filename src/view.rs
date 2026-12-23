//! One terminal: its session, and everything the user does to it.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use alacritty_terminal::term::TermMode;
use gpui::{
    ClipboardItem, Context, EventEmitter, FocusHandle, KeyDownEvent, MouseButton, Pixels, Point,
    SharedString, Task, Window, actions, px,
};

use crate::element::GridLayout;
pub use crate::element::{cell_size, grid_in};
use crate::frame::{Frame, Viewing};
use crate::keys::{self, KeyStyle};
use crate::palette::Palette;
use crate::restore::{self, PaneState, Seen};
use crate::screen::BlockId;
use crate::session::{GridSize, Session, SessionEvent, SessionOptions, SessionScreen};
use crate::settings;
use blink::Blink;
use recall::Recall;
use scrollbar::Scrollbar;
use suggest::Suggesting;

mod bar;
mod blink;
mod buttons;
mod choice;
mod clipboard;
mod control_c;
mod input;
mod menu;
mod overlay;
mod pointer;
mod recall;
mod render;
mod scrollbar;
mod suggest;
pub(crate) mod tip;

use bar::Bar;
pub use bar::Purpose;
pub use choice::Choice;
pub use control_c::HOLD;
use menu::BlockMenu;
use pointer::Placed;

actions!(
    terminal,
    [
        Cut,
        SelectInput,
        Copy,
        CopyCommand,
        CopyOutput,
        Paste,
        ScrollPageUp,
        ScrollPageDown,
        ScrollToTop,
        ScrollToBottom,
        SelectOlderBlock,
        SelectNewerBlock,
        Find,
        FilterBlock,
        ClearBlocks
    ]
);

/// Space on either side of the grid.
pub const PADDING: Pixels = px(16.0);

const DEFAULT_TITLE: &str = "Terminal";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalEvent {
    TitleChanged,
    Exited,
}

pub struct TerminalView {
    session: Session,
    palette: Arc<Palette>,
    focus_handle: FocusHandle,
    title: Option<SharedString>,
    /// Text an input method is still composing.
    composing: String,
    layout: Option<GridLayout>,
    /// The blocks in view, for finding what the mouse is over.
    placed: Vec<Placed>,
    /// The command drawn over the first of them.
    pinned: Option<Placed>,
    /// The prompt, if it is kept at the bottom.
    prompt: Option<Placed>,
    selecting: bool,
    /// Whether the mouse went down on the pinned command.
    pressed_pinned: bool,
    /// The block that was selected when the mouse went down.
    click_block: Option<BlockId>,
    /// Scrolling that hasn't added up to a whole line yet.
    scroll_remainder: f32,
    /// The button whose press the program was told about, so that it hears of the release.
    reported_press: Option<MouseButton>,
    /// The last cell reported while the mouse moved, so a cell is reported once.
    reported_cell: Option<(usize, usize)>,
    /// What the program was last told about focus.
    reported_focus: bool,
    held_c: Option<control_c::Held>,
    /// Where the mouse is, while it is over the terminal, and the block that was drawn as hovered.
    mouse: Option<Point<Pixels>>,
    hovered: Option<BlockId>,
    blink: Blink,
    scrollbar: Scrollbar,
    bar: Option<Bar>,
    menu: Option<BlockMenu>,
    recall: Option<Recall>,
    suggesting: Suggesting,
    _events: Task<()>,
}

impl EventEmitter<TerminalEvent> for TerminalView {}

impl TerminalView {
    /// Starts a session. The caller makes the entity, so a shell that can't start is its error to
    /// show rather than a dead tab.
    pub fn start(
        options: SessionOptions,
        size: GridSize,
        palette: Arc<Palette>,
    ) -> io::Result<Started> {
        let (session, events) = Session::spawn(options, size, palette.clone())?;
        Ok(Started {
            session,
            events,
            palette,
        })
    }

    pub fn new(started: Started, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let events = started.events;
        let task = cx.spawn_in(window, async move |view, cx| {
            while let Ok(event) = events.recv().await {
                let handled =
                    view.update_in(cx, |view, window, cx| view.session_event(event, window, cx));
                if handled.is_err() {
                    break;
                }
            }
        });
        Self {
            session: started.session,
            palette: started.palette,
            focus_handle: cx.focus_handle(),
            title: None,
            composing: String::new(),
            layout: None,
            placed: Vec::new(),
            pinned: None,
            prompt: None,
            scrollbar: Scrollbar::default(),
            selecting: false,
            pressed_pinned: false,
            click_block: None,
            scroll_remainder: 0.0,
            reported_press: None,
            reported_cell: None,
            reported_focus: false,
            held_c: None,
            mouse: None,
            hovered: None,
            blink: Blink::default(),
            bar: None,
            menu: None,
            recall: None,
            suggesting: Suggesting::default(),
            _events: task,
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    pub fn set_palette(&mut self, palette: &Arc<Palette>, cx: &mut Context<Self>) {
        self.palette = palette.clone();
        self.session.set_palette(palette.clone());
        if let Some(bar) = &self.bar {
            bar.field
                .update(cx, |field, cx| field.set_palette(palette.clone(), cx));
        }
        cx.notify();
    }

    pub fn title(&self) -> SharedString {
        self.title.clone().unwrap_or(DEFAULT_TITLE.into())
    }

    /// The folder the shell was in at its last prompt, unless it has gone since or the shell
    /// doesn't say. While a command runs, over ssh for example, that is where it was started.
    pub fn folder(&self) -> Option<PathBuf> {
        let screen = self.session.screen.lock();
        let live = screen.block(screen.count() - 1);
        let folder = PathBuf::from(live.info.whereabouts.folder.as_ref()?);
        drop(screen);
        folder.is_dir().then_some(folder)
    }

    /// The command that closing this would stop, if there is one.
    pub fn running_command(&self) -> Option<String> {
        let screen = self.session.screen.lock();
        screen.running_command().map(str::to_owned)
    }

    /// What to save of this terminal.
    pub fn state(&self) -> PaneState {
        let screen = self.session.screen.lock();
        let live = screen.block(screen.count() - 1);
        PaneState {
            folder: live.info.whereabouts.folder.clone(),
            recording: screen.record(restore::ROWS),
        }
    }

    /// Changes when there is something new to save. Output of a running command counts now and
    /// then.
    pub fn seen(&self) -> Seen {
        const NOW_AND_THEN: usize = 100;
        let screen = self.session.screen.lock();
        let live = screen.block(screen.count() - 1);
        let running = screen.running_command().is_some();
        let rows = if running {
            1 + live.rows / NOW_AND_THEN
        } else {
            0
        };
        // How many there are says whether they were cleared.
        (live.id, screen.count(), rows)
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Fits the session to the space it has and captures what to draw there.
    pub fn capture(
        &mut self,
        layout: GridLayout,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Frame {
        self.layout = Some(layout);
        self.session
            .resize(grid_in(layout.bounds.size, layout.cell));
        self.session.begin_frame();
        self.remember_commands(cx);
        let focused = self.has_focus(window);
        let cursor_shows = self.cursor_shows(focused, cx);
        let chosen = settings::current(cx);
        let viewing = Viewing {
            palette: &self.palette,
            focused,
            cursor_shows,
            height: layout.bounds.size.height.into(),
            row_height: layout.cell.height.into(),
            pins_prompt: chosen.pinned_prompt,
            colors_input: chosen.color_input,
        };
        let mut frame = Frame::capture(&mut self.session.screen.lock(), viewing);
        self.placed = frame.blocks.iter().map(Placed::from).collect();
        self.pinned = frame.pinned.as_ref().map(Placed::from);
        self.prompt = frame.prompt.as_ref().map(Placed::from);
        self.suggest(&mut frame, layout, self.focus_handle.is_focused(window), cx);
        frame
    }

    fn has_focus(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window) && window.is_window_active()
    }

    fn session_event(&mut self, event: SessionEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            SessionEvent::Changed => {
                self.remember_commands(cx);
                cx.notify();
            }
            SessionEvent::Title(title) => {
                self.title = title
                    .map(|title| title.trim().to_owned())
                    .filter(|title| !title.is_empty())
                    .map(SharedString::from);
                cx.emit(TerminalEvent::TitleChanged);
            }
            SessionEvent::Copy(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            SessionEvent::Bell => window.play_system_bell(),
            SessionEvent::Exited => {
                self.remember_commands(cx);
                cx.emit(TerminalEvent::Exited);
            }
        }
    }

    pub fn mode(&self) -> TermMode {
        *self.session.screen.lock().term.mode()
    }

    /// Sends input the user typed, which also returns the view to the prompt. One that is in view
    /// anyway can be typed at while looking further up, until the command is sent.
    pub fn type_bytes(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        if bytes.is_empty() {
            return;
        }
        self.expect(&bytes, cx);
        {
            let mut screen = self.session.screen.lock();
            screen.deselect();
            if !screen.is_docked() || bytes.contains(&b'\r') {
                screen.scroll_to_bottom();
            }
        }
        self.session.write(bytes);
        self.restart_blink();
        cx.notify();
    }

    pub fn composing(&self) -> &str {
        &self.composing
    }

    pub fn set_composing(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.composing != text {
            self.composing = text.to_owned();
            cx.notify();
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Keys that a field or menu inside has no use for aren't meant for the shell either.
        if !self.focus_handle.is_focused(window) {
            return;
        }
        if self.recall_key(event, cx) {
            cx.stop_propagation();
            return;
        }
        if self.control_c(event, window, cx) || self.suggestion_key(event, cx) {
            cx.stop_propagation();
            return;
        }
        let full_screen = self.session.screen.lock().is_full_screen();
        if keys::is_paste(&event.keystroke, full_screen, KeyStyle::NATIVE) {
            self.paste(&Paste, window, cx);
            cx.stop_propagation();
            return;
        }
        let plain_escape = event.keystroke.key == "escape" && !event.keystroke.modifiers.modified();
        if plain_escape && self.session.screen.lock().deselect() {
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.edit_as_pc(event, cx)
            || self.select_by_key(event, cx)
            || self.edit_selected(event, cx)
        {
            cx.stop_propagation();
            return;
        }
        if let Some(bytes) = keys::encode(&event.keystroke, self.mode(), KeyStyle::NATIVE) {
            self.type_bytes(bytes, cx);
            cx.stop_propagation();
        }
    }

    fn with_screen(&self, change: impl FnOnce(&mut SessionScreen), cx: &mut Context<Self>) {
        change(&mut self.session.screen.lock());
        cx.notify();
    }

    fn report_focus(&mut self, window: &Window) {
        let focused = self.has_focus(window);
        if focused != self.reported_focus {
            self.reported_focus = focused;
            if self.mode().contains(TermMode::FOCUS_IN_OUT) {
                let report: &[u8] = if focused { b"\x1b[I" } else { b"\x1b[O" };
                self.session.write(report.to_vec());
            }
        }
    }
}

/// A session that is running but not yet on screen.
pub struct Started {
    session: Session,
    events: async_channel::Receiver<SessionEvent>,
    palette: Arc<Palette>,
}
