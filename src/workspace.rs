//! A window's contents: the tab bar and the terminal that is showing.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use alacritty_terminal::vte::ansi::CursorStyle;
use gpui::{
    Action, Bounds, Context, Entity, IntoElement, ParentElement, Pixels, Render, ScrollHandle,
    Styled, Window, actions, div, prelude::*,
};

use crate::app::{Place, Quit, open_window};
use crate::palette::Palette;
use crate::panes::{Axis, Divider, Side};
use crate::restore::WindowState;
use crate::session::SessionOptions;
use crate::settings;
use crate::tab_drag::BarDrag;
use crate::tab_title;
use crate::tabs::TabList;
use crate::title_bar::ButtonSource;
use crate::view::{TerminalEvent, TerminalView};
use crate::window_frame::WindowFrame;

mod bar_background;
mod closing;
mod dividers;
mod dragging;
mod gear;
mod panes;
mod saving;
mod tab;
mod tab_bar;
mod tabs_in_bar;

use closing::Target;
use saving::Recorded;
use tab::{Tab, TabId};

actions!(
    workspace,
    [
        NewWindow,
        NewTab,
        CloseTab,
        CloseWindow,
        NextTab,
        PreviousTab,
        SelectLastTab,
        SplitRight,
        SplitDown,
        FocusPaneLeft,
        FocusPaneRight,
        FocusPaneAbove,
        FocusPaneBelow,
        ClosePane,
        OpenSettings
    ]
);

/// Shows the tab at a zero-based position.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = workspace, no_json)]
pub struct SelectTab(pub usize);

pub struct Workspace {
    tabs: TabList<Tab>,
    palette: Arc<Palette>,
    cursor: CursorStyle,
    options: SessionOptions,
    button_source: ButtonSource,
    user: String,
    host: String,
    drag: BarDrag<TabId>,
    /// The divider between panes that is being dragged.
    divider: Option<Divider>,
    /// The last number given to a tab or pane.
    last_id: u64,
    /// Whether a question about closing something is waiting for an answer.
    asking: bool,
    /// The visible part of the tab strip, as last drawn.
    strip_bounds: Rc<Cell<Bounds<Pixels>>>,
    strip_scroll: ScrollHandle,
    /// When a drag last scrolled the strip, while it is doing so.
    drag_scrolled: Option<Instant>,
    /// What was last saved of each terminal.
    recorded: Recorded,
}

impl Workspace {
    /// Opens with one tab. `options` applies to every tab opened here, except that later ones start
    /// in the folder of the tab that was showing.
    pub fn new(
        options: SessionOptions,
        button_source: ButtonSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::opening(options, button_source, None, window, cx)
    }

    /// Opens with the tabs that a window had before, if this is one that is coming back.
    pub fn opening(
        options: SessionOptions,
        button_source: ButtonSource,
        before: Option<WindowState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut workspace = Self {
            tabs: TabList::default(),
            palette: settings::palette(cx),
            cursor: settings::current(cx).cursor_style(),
            options,
            button_source,
            user: std::env::var("USER").unwrap_or_default(),
            host: tab_title::host(),
            drag: BarDrag::default(),
            divider: None,
            last_id: 0,
            asking: false,
            strip_bounds: Rc::default(),
            strip_scroll: ScrollHandle::new(),
            drag_scrolled: None,
            recorded: Recorded::new(),
        };
        cx.observe_button_layout_changed(window, |_, _, cx| cx.notify())
            .detach();
        window.set_background_appearance(settings::current(cx).appearance());
        settings::observe(window, cx, |workspace, window, cx| {
            window.set_background_appearance(settings::current(cx).appearance());
            workspace.use_palette(settings::palette(cx), cx);
            workspace.use_cursor(settings::current(cx).cursor_style(), cx);
        })
        .detach();
        cx.observe_window_appearance(window, |_, _, cx| settings::system_theme_changed(cx))
            .detach();
        let this = cx.weak_entity();
        // The system closes the window itself if this says it may.
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |workspace, cx| {
                workspace.save(window, cx);
                workspace.may_close(Target::Window, window, cx)
            })
            .unwrap_or(true)
        });
        match before {
            Some(before) => workspace.bring_back(before, window, cx),
            None => workspace.open_tab(window, cx),
        }
        Self::keep_saving(window, cx);
        workspace
    }

    fn use_cursor(&mut self, cursor: CursorStyle, cx: &Context<Self>) {
        if self.cursor != cursor {
            self.cursor = cursor;
            for (_, view) in self.tabs.iter().flat_map(Tab::views) {
                view.read(cx).session().set_cursor(cursor);
            }
        }
    }

    fn use_palette(&mut self, palette: Arc<Palette>, cx: &mut Context<Self>) {
        cx.notify();
        if self.palette == palette {
            return;
        }
        for (_, view) in self.tabs.iter().flat_map(Tab::views) {
            view.update(cx, |view, cx| view.set_palette(&palette, cx));
        }
        self.palette = palette;
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    pub fn active_index(&self) -> usize {
        self.tabs.active_index()
    }

    pub fn active_view(&self) -> Option<&Entity<TerminalView>> {
        self.tabs.active()?.active_view()
    }

    fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.close(index).is_none() {
            return;
        }
        if self.tabs.is_empty() {
            window.remove_window();
        } else {
            self.active_changed(window, cx);
        }
    }

    fn select_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.select(index) {
            self.active_changed(window, cx);
        }
    }

    fn active_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.active() {
            let (focus_handle, title) = (tab.focus_handle(cx), tab.title(cx));
            window.set_window_title(&title);
            if let Some(focus_handle) = focus_handle {
                window.focus(&focus_handle, cx);
            }
        }
        self.show_active_tab();
        cx.notify();
    }

    fn terminal_event(
        &mut self,
        view: &Entity<TerminalView>,
        event: &TerminalEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut tabs = self.tabs.iter().enumerate();
        let Some((index, pane)) = tabs.find_map(|(index, tab)| Some((index, tab.pane_of(view)?)))
        else {
            return;
        };
        match event {
            TerminalEvent::Exited => self.close_pane(index, pane, window, cx),
            TerminalEvent::TitleChanged => {
                if self.active_view() == Some(view) {
                    window.set_window_title(&view.read(cx).title());
                }
                cx.notify();
            }
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_focus(window, cx);
        self.scroll_for_drag(window);
        let is_split = self
            .tabs
            .active()
            .and_then(Tab::terminals)
            .is_some_and(|terminals| terminals.panes.is_split());
        let contents = div()
            .key_context("Workspace")
            .size_full()
            .flex()
            .flex_col()
            .on_action(cx.listener(|workspace, _: &NewWindow, window, cx| {
                let session = workspace.next_session(cx);
                let from = window.bounds().origin;
                open_window(session, workspace.button_source, Place::Beside(from), cx);
            }))
            .on_action(cx.listener(|workspace, _: &NewTab, window, cx| {
                workspace.open_tab(window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &OpenSettings, window, cx| {
                workspace.open_settings(window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &CloseTab, window, cx| {
                workspace.ask_to_close_tab(workspace.tabs.active_index(), window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &NextTab, window, cx| {
                workspace.tabs.select_next();
                workspace.active_changed(window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &PreviousTab, window, cx| {
                workspace.tabs.select_previous();
                workspace.active_changed(window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &SelectLastTab, window, cx| {
                workspace.tabs.select_last();
                workspace.active_changed(window, cx);
            }))
            .on_action(cx.listener(|workspace, tab: &SelectTab, window, cx| {
                workspace.select_tab(tab.0, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &CloseWindow, window, cx| {
                workspace.ask_to_close(Target::Window, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &Quit, window, cx| {
                workspace.ask_to_close(Target::App, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &SplitRight, window, cx| {
                workspace.split_pane(Axis::Across, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &SplitDown, window, cx| {
                workspace.split_pane(Axis::Down, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &FocusPaneLeft, window, cx| {
                workspace.focus_pane(Side::Left, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &FocusPaneRight, window, cx| {
                workspace.focus_pane(Side::Right, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &FocusPaneAbove, window, cx| {
                workspace.focus_pane(Side::Up, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &FocusPaneBelow, window, cx| {
                workspace.focus_pane(Side::Down, window, cx);
            }))
            // Whether this is here is also how the block menu knows to offer it.
            .when(is_split, |contents| {
                contents.on_action(cx.listener(|workspace, _: &ClosePane, window, cx| {
                    workspace.ask_to_close_active_pane(window, cx);
                }))
            })
            .child(self.render_tab_bar(window, cx))
            .child(self.render_contents(window, cx));
        WindowFrame::of(window).wrap(contents, settings::opacity(cx) < 1.0, window)
    }
}
