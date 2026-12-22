//! One terminal: its session, and everything the user does to it.

use std::io;
use std::sync::Arc;

use alacritty_terminal::term::TermMode;
use gpui::{
    ClipboardItem, Context, EventEmitter, FocusHandle, IntoElement, KeyDownEvent, ParentElement,
    Pixels, Render, SharedString, Styled, Task, Window, actions, div, prelude::*, px,
};

pub use crate::element::cell_size;
use crate::element::{GridLayout, TerminalElement, grid_in};
use crate::frame::{Frame, Viewing};
use crate::keys::{self, KeyStyle};
use crate::palette::Palette;
use crate::screen::viewing::Step;
use crate::screen::{Block, BlockId};
use crate::session::{GridSize, Session, SessionEvent, SessionOptions, SessionScreen};

mod pointer;

use pointer::Placed;

actions!(
    terminal,
    [
        Copy,
        CopyCommand,
        CopyOutput,
        Paste,
        ScrollPageUp,
        ScrollPageDown,
        ScrollToTop,
        ScrollToBottom,
        SelectOlderBlock,
        SelectNewerBlock
    ]
);

/// Space on either side of the grid.
pub const PADDING: Pixels = px(8.0);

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
    selecting: bool,
    /// The block that was selected when the mouse went down.
    click_block: Option<BlockId>,
    /// Scrolling that hasn't added up to a whole line yet.
    scroll_remainder: f32,
    /// The last cell reported while the mouse moved, so a cell is reported once.
    reported_cell: Option<(usize, usize)>,
    /// What the program was last told about focus.
    reported_focus: bool,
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
            selecting: false,
            click_block: None,
            scroll_remainder: 0.0,
            reported_cell: None,
            reported_focus: false,
            _events: task,
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    pub fn title(&self) -> SharedString {
        self.title.clone().unwrap_or(DEFAULT_TITLE.into())
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Fits the session to the space it has and captures what to draw there.
    pub fn capture(&mut self, layout: GridLayout, window: &Window) -> Frame {
        self.layout = Some(layout);
        self.session
            .resize(grid_in(layout.bounds.size, layout.cell));
        self.session.begin_frame();
        let viewing = Viewing {
            palette: &self.palette,
            focused: self.has_focus(window),
            height: layout.bounds.size.height.into(),
            row_height: layout.cell.height.into(),
        };
        let frame = Frame::capture(&mut self.session.screen.lock(), viewing);
        self.placed = frame.blocks.iter().map(Placed::from).collect();
        frame
    }

    fn has_focus(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window) && window.is_window_active()
    }

    fn session_event(&mut self, event: SessionEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            SessionEvent::Changed => cx.notify(),
            SessionEvent::Title(title) => {
                self.title = title
                    .map(|title| title.trim().to_owned())
                    .filter(|title| !title.is_empty())
                    .map(SharedString::from);
                cx.emit(TerminalEvent::TitleChanged);
            }
            SessionEvent::Copy(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            SessionEvent::Bell => window.play_system_bell(),
            SessionEvent::Exited => cx.emit(TerminalEvent::Exited),
        }
    }

    pub fn mode(&self) -> TermMode {
        *self.session.screen.lock().term.mode()
    }

    /// Sends input the user typed, which also returns the view to the prompt.
    pub fn type_bytes(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        if bytes.is_empty() {
            return;
        }
        {
            let mut screen = self.session.screen.lock();
            screen.deselect();
            screen.scroll_to_bottom();
        }
        self.session.write(bytes);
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

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let plain_escape = event.keystroke.key == "escape" && !event.keystroke.modifiers.modified();
        if plain_escape && self.session.screen.lock().deselect() {
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if let Some(bytes) = keys::encode(&event.keystroke, self.mode(), KeyStyle::NATIVE) {
            self.type_bytes(bytes, cx);
            cx.stop_propagation();
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let text = self.session.screen.lock().selected_text();
        match text {
            Some(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            None => self.copy_block(|block| Some(block.text()), cx),
        }
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|item| item.text());
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            self.type_bytes(keys::encode_paste(&text, self.mode()), cx);
        }
    }

    fn copy_block(&self, text: impl Fn(Block) -> Option<String>, cx: &mut Context<Self>) {
        let screen = self.session.screen.lock();
        let text = screen.selected_block().and_then(text);
        drop(screen);
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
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

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.report_focus(window);
        div()
            .key_context("Terminal")
            .track_focus(&self.focus_handle)
            .size_full()
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(|view, _: &CopyCommand, _, cx| {
                view.copy_block(|block| block.info.command.clone(), cx);
            }))
            .on_action(cx.listener(|view, _: &CopyOutput, _, cx| {
                view.copy_block(|block| Some(block.output()), cx);
            }))
            .on_action(cx.listener(|view, _: &ScrollPageUp, _, cx| {
                view.with_screen(|screen| screen.scroll_page(-1.0), cx);
            }))
            .on_action(cx.listener(|view, _: &ScrollPageDown, _, cx| {
                view.with_screen(|screen| screen.scroll_page(1.0), cx);
            }))
            .on_action(cx.listener(|view, _: &ScrollToTop, _, cx| {
                view.with_screen(SessionScreen::scroll_to_top, cx);
            }))
            .on_action(cx.listener(|view, _: &ScrollToBottom, _, cx| {
                view.with_screen(SessionScreen::scroll_to_bottom, cx);
            }))
            .on_action(cx.listener(|view, _: &SelectOlderBlock, _, cx| {
                view.with_screen(|screen| screen.step_block(Step::Older), cx);
            }))
            .on_action(cx.listener(|view, _: &SelectNewerBlock, _, cx| {
                view.with_screen(|screen| screen.step_block(Step::Newer), cx);
            }))
            .on_key_down(cx.listener(Self::key_down))
            .child(TerminalElement::new(cx.entity()))
    }
}
