//! A window's contents: the tab bar and the terminal that is showing.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    Action, Bounds, Context, Entity, EntityId, Hsla, IntoElement, ParentElement, Pixels,
    PromptLevel, Render, ScrollHandle, Styled, Subscription, Window, actions, div, prelude::*,
    size,
};

use crate::element::{cell_size, grid_in};
use crate::palette::Palette;
use crate::session::{GridSize, SessionOptions};
use crate::tab_drag::{BarDrag, Slide};
use crate::tab_title;
use crate::tabs::TabList;
use crate::title_bar::{self, ButtonSource};
use crate::view::{TerminalEvent, TerminalView};
use crate::window_frame::WindowFrame;

mod dragging;
mod tab_bar;

actions!(
    workspace,
    [NewTab, CloseTab, NextTab, PreviousTab, SelectLastTab]
);

/// Shows the tab at a zero-based position.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = workspace, no_json)]
pub struct SelectTab(pub usize);

struct Tab {
    view: Entity<TerminalView>,
    slide: Option<Slide>,
    _events: Subscription,
}

pub struct Workspace {
    tabs: TabList<Tab>,
    palette: Arc<Palette>,
    options: SessionOptions,
    button_source: ButtonSource,
    user: String,
    host: String,
    drag: BarDrag<EntityId>,
    /// The visible part of the tab strip, as last drawn.
    strip_bounds: Rc<Cell<Bounds<Pixels>>>,
    strip_scroll: ScrollHandle,
    /// When a drag last scrolled the strip, while it is doing so.
    drag_scrolled: Option<Instant>,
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
        let mut workspace = Self {
            tabs: TabList::default(),
            palette: Arc::new(Palette::solarized_dark()),
            options,
            button_source,
            user: std::env::var("USER").unwrap_or_default(),
            host: tab_title::host(),
            drag: BarDrag::default(),
            strip_bounds: Rc::default(),
            strip_scroll: ScrollHandle::new(),
            drag_scrolled: None,
        };
        cx.observe_button_layout_changed(window, |_, _, cx| cx.notify())
            .detach();
        workspace.open_tab(window, cx);
        workspace
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    pub fn active_index(&self) -> usize {
        self.tabs.active_index()
    }

    pub fn active_view(&self) -> Option<&Entity<TerminalView>> {
        self.tabs.active().map(|tab| &tab.view)
    }

    fn open_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let size = Self::available_grid(window);
        let mut options = self.options.clone();
        let folder = self.active_view().and_then(|view| view.read(cx).folder());
        if let Some(folder) = folder {
            options.working_directory = Some(folder);
        }
        let started = TerminalView::start(options, size, self.palette.clone());
        let started = match started {
            Ok(started) => started,
            Err(err) => {
                log::error!("could not start a shell: {err}");
                let detail = err.to_string();
                // There is only one answer, so there is nothing to wait for.
                drop(window.prompt(
                    PromptLevel::Critical,
                    "The shell could not be started",
                    Some(&detail),
                    &["OK"],
                    cx,
                ));
                return;
            }
        };
        let view = cx.new(|cx| TerminalView::new(started, window, cx));
        let events = cx.subscribe_in(&view, window, Self::terminal_event);
        self.tabs.open(Tab {
            view,
            slide: None,
            _events: events,
        });
        self.active_changed(window, cx);
    }

    /// The grid a tab will get, so its shell starts at the right size and never redraws a prompt.
    fn available_grid(window: &Window) -> GridSize {
        let viewport = WindowFrame::of(window).inner_size(window.viewport_size());
        let view = size(viewport.width, viewport.height - title_bar::HEIGHT);
        grid_in(view, cell_size(window))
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
        if let Some(view) = self.active_view() {
            let view = view.read(cx);
            let (focus_handle, title) = (view.focus_handle().clone(), view.title());
            window.set_window_title(&title);
            window.focus(&focus_handle, cx);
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
        let Some(index) = self.tabs.position(|tab| tab.view == *view) else {
            return;
        };
        match event {
            TerminalEvent::Exited => self.close_tab(index, window, cx),
            TerminalEvent::TitleChanged => {
                if index == self.tabs.active_index() {
                    window.set_window_title(&view.read(cx).title());
                }
                cx.notify();
            }
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.scroll_for_drag(window);
        let contents = div()
            .key_context("Workspace")
            .size_full()
            .flex()
            .flex_col()
            .bg(Hsla::from(self.palette.background))
            .on_action(cx.listener(|workspace, _: &NewTab, window, cx| {
                workspace.open_tab(window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &CloseTab, window, cx| {
                workspace.close_tab(workspace.tabs.active_index(), window, cx);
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
            .child(self.render_tab_bar(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .children(self.active_view().cloned()),
            );
        WindowFrame::of(window).wrap(contents, window)
    }
}
