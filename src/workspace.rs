//! A window's contents: the tab bar and the terminal that is showing.

use std::sync::Arc;

use gpui::{
    Action, Context, Entity, Hsla, IntoElement, MouseButton, ParentElement, Pixels, PromptLevel,
    Render, Styled, Subscription, Window, actions, div, prelude::*, px, size,
};

use crate::element::{cell_size, grid_size};
use crate::palette::Palette;
use crate::session::{GridSize, SessionOptions};
use crate::tabs::TabList;
use crate::view::{PADDING, TerminalEvent, TerminalView};

actions!(
    workspace,
    [NewTab, CloseTab, NextTab, PreviousTab, SelectLastTab]
);

/// Shows the tab at a zero-based position.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = workspace, no_json)]
pub struct SelectTab(pub usize);

const TAB_BAR_HEIGHT: Pixels = px(34.0);
const TAB_MAX_WIDTH: Pixels = px(220.0);

struct Tab {
    view: Entity<TerminalView>,
    _events: Subscription,
}

pub struct Workspace {
    tabs: TabList<Tab>,
    palette: Arc<Palette>,
    options: SessionOptions,
}

impl Workspace {
    /// Opens with one tab. `options` applies to every tab opened here.
    pub fn new(options: SessionOptions, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut workspace = Self {
            tabs: TabList::default(),
            palette: Arc::new(Palette::solarized_dark()),
            options,
        };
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
        let started = TerminalView::start(self.options.clone(), size, self.palette.clone());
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
            _events: events,
        });
        self.active_changed(window, cx);
    }

    /// The grid a tab will get, so its shell starts at the right size and never redraws a prompt.
    fn available_grid(window: &Window) -> GridSize {
        let viewport = window.viewport_size();
        let area = size(
            viewport.width - PADDING * 2.0,
            viewport.height - TAB_BAR_HEIGHT - PADDING * 2.0,
        );
        grid_size(area, cell_size(window))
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

    fn render_tab(&self, index: usize, tab: &Tab, cx: &mut Context<Self>) -> impl IntoElement {
        let active = index == self.tabs.active_index();
        let color = |rgb| Hsla::from(rgb);
        let (background, text) = if active {
            (self.palette.background, self.palette.ansi[14])
        } else {
            (self.palette.bar, self.palette.muted)
        };
        let group = format!("tab-{index}");

        div()
            .id(("tab", index))
            .debug_selector(|| format!("tab-{index}"))
            .group(group.clone())
            .flex()
            .flex_1()
            .min_w_0()
            .max_w(TAB_MAX_WIDTH)
            .h_full()
            .items_center()
            .gap_1()
            .pl_3()
            .pr_1()
            .bg(color(background))
            .text_color(color(text))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |workspace, _, window, cx| {
                    // Otherwise the click's default handling takes focus from the terminal.
                    window.prevent_default();
                    workspace.select_tab(index, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |workspace, _, window, cx| {
                    workspace.close_tab(index, window, cx);
                }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(tab.view.read(cx).title()),
            )
            .child(
                self.bar_button(("close-tab", index), "×")
                    .debug_selector(|| format!("close-tab-{index}"))
                    .when(!active, |button| {
                        button
                            .invisible()
                            .group_hover(group, |style| style.visible())
                    })
                    .on_click(cx.listener(move |workspace, _, window, cx| {
                        workspace.close_tab(index, window, cx);
                    })),
            )
    }

    fn bar_button(
        &self,
        id: impl Into<gpui::ElementId>,
        label: &'static str,
    ) -> gpui::Stateful<gpui::Div> {
        let hover = Hsla::from(self.palette.selection);
        div()
            .id(id)
            .flex()
            .flex_none()
            .size(px(20.0))
            .items_center()
            .justify_center()
            .rounded_sm()
            .text_color(Hsla::from(self.palette.muted))
            .hover(move |style| style.bg(hover))
            // Keep a press here from also selecting the tab underneath.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .child(label)
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs: Vec<_> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| self.render_tab(index, tab, cx).into_any_element())
            .collect();

        div()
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
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(TAB_BAR_HEIGHT)
                    .bg(Hsla::from(self.palette.bar))
                    .text_size(px(12.0))
                    .children(tabs)
                    .child(
                        div().px_1().child(
                            self.bar_button("new-tab", "+")
                                .debug_selector(|| "new-tab".into())
                                .on_click(cx.listener(|workspace, _, window, cx| {
                                    workspace.open_tab(window, cx);
                                })),
                        ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .children(self.active_view().cloned()),
            )
    }
}
