//! Splitting tabs into panes, and showing them.

use gpui::{
    AnyElement, Bounds, Context, CursorStyle, DispatchPhase, Entity, Hsla, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, PromptLevel,
    Styled, Subscription, Window, canvas, div, point, prelude::*, px, size,
};

use super::Workspace;
use crate::element::{cell_size, grid_in};
use crate::panes::{Axis, Divider, PaneId, Panes, Side};
use crate::tab_drag::Slide;
use crate::title_bar;
use crate::view::TerminalView;
use crate::window_frame::WindowFrame;

/// How close to a divider the mouse can take hold of it.
const REACH: Pixels = px(3.0);

/// Shows which pane has the keyboard.
const ACTIVE_LINE: Pixels = px(2.0);

pub(super) type TabId = u64;

pub(super) struct Tab {
    pub id: TabId,
    pub panes: Panes,
    views: Vec<Pane>,
    pub slide: Option<Slide>,
}

struct Pane {
    id: PaneId,
    view: Entity<TerminalView>,
    _events: Subscription,
}

impl Tab {
    fn view(&self, id: PaneId) -> Option<&Entity<TerminalView>> {
        let pane = self.views.iter().find(|pane| pane.id == id)?;
        Some(&pane.view)
    }

    pub fn active_view(&self) -> Option<&Entity<TerminalView>> {
        self.view(self.panes.active())
    }

    pub fn pane_of(&self, view: &Entity<TerminalView>) -> Option<PaneId> {
        let pane = self.views.iter().find(|pane| pane.view == *view)?;
        Some(pane.id)
    }
}

impl Workspace {
    /// The space below the tab bar. Panes are placed relative to it.
    fn pane_area(window: &Window) -> Bounds<Pixels> {
        let inner = WindowFrame::of(window).inner_size(window.viewport_size());
        let height = (inner.height - title_bar::HEIGHT).max(px(0.0));
        Bounds::new(point(px(0.0), px(0.0)), size(inner.width, height))
    }

    fn new_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    /// Starts a terminal at the size it will be shown, so its shell never redraws a prompt. It
    /// starts in the folder of the one that is showing.
    fn start_pane(
        &mut self,
        id: PaneId,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Pane> {
        let grid = grid_in(bounds.size, cell_size(window));
        let mut options = self.options.clone();
        let folder = self.active_view().and_then(|view| view.read(cx).folder());
        if let Some(folder) = folder {
            options.working_directory = Some(folder);
        }
        let started = match TerminalView::start(options, grid, self.palette.clone()) {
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
                return None;
            }
        };
        let view = cx.new(|cx| TerminalView::new(started, window, cx));
        let events = cx.subscribe_in(&view, window, Self::terminal_event);
        Some(Pane {
            id,
            view,
            _events: events,
        })
    }

    pub(super) fn open_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (id, pane) = (self.new_id(), self.new_id());
        let area = Self::pane_area(window);
        if let Some(pane) = self.start_pane(pane, area, window, cx) {
            self.tabs.open(Tab {
                id,
                panes: Panes::new(pane.id),
                views: vec![pane],
                slide: None,
            });
            self.active_changed(window, cx);
        }
    }

    pub(super) fn split_pane(&mut self, axis: Axis, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.new_id();
        let area = Self::pane_area(window);
        let Some(mut panes) = self.tabs.active().map(|tab| tab.panes.clone()) else {
            return;
        };
        if !panes.split(axis, id, area) {
            window.play_system_bell();
            return;
        }
        let Some(bounds) = panes.layout(area).bounds(id) else {
            return;
        };
        if let Some(pane) = self.start_pane(id, bounds, window, cx)
            && let Some(tab) = self.tabs.active_mut()
        {
            tab.panes = panes;
            tab.views.push(pane);
            self.active_changed(window, cx);
        }
    }

    /// Closes a pane, and its tab along with the last one.
    pub(super) fn close_pane(
        &mut self,
        index: usize,
        pane: PaneId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.iter_mut().nth(index) else {
            return;
        };
        if !tab.panes.close(pane) {
            self.close_tab(index, window, cx);
            return;
        }
        tab.views.retain(|it| it.id != pane);
        if index == self.tabs.active_index() {
            self.active_changed(window, cx);
        } else {
            cx.notify();
        }
    }

    pub(super) fn close_active_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pane) = self.tabs.active().map(|tab| tab.panes.active()) {
            self.close_pane(self.tabs.active_index(), pane, window, cx);
        }
    }

    pub(super) fn focus_pane(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let area = Self::pane_area(window);
        let Some(tab) = self.tabs.active_mut() else {
            return;
        };
        if let Some(pane) = tab.panes.neighbor(side, area) {
            tab.panes.activate(pane);
            self.active_changed(window, cx);
        }
    }

    /// Makes the pane that has the keyboard the active one, as after it was clicked. A focus
    /// listener would miss that in a window that isn't active.
    pub(super) fn follow_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.active_mut() else {
            return;
        };
        let mut views = tab.views.iter();
        let focused = views.find(|pane| pane.view.read(cx).holds_focus(window, cx));
        if let Some(id) = focused.map(|pane| pane.id)
            && tab.panes.activate(id)
            && let Some(view) = tab.active_view()
        {
            window.set_window_title(&view.read(cx).title());
        }
    }

    pub(super) fn render_panes(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let mut shown: Vec<AnyElement> = Vec::new();
        if let Some(tab) = self.tabs.active() {
            let layout = tab.panes.layout(Self::pane_area(window));
            for (id, bounds) in &layout.panes {
                let pane = place(*bounds).children(tab.view(*id).cloned());
                let pane = pane.debug_selector({
                    let index = shown.len();
                    move || format!("pane-{index}")
                });
                shown.push(pane.into_any_element());
            }
            if tab.panes.is_split()
                && let Some(bounds) = layout.bounds(tab.panes.active())
            {
                let line = Bounds::new(bounds.origin, size(bounds.size.width, ACTIVE_LINE));
                let color = Hsla::from(self.palette.ansi[4]);
                shown.push(place(line).bg(color).into_any_element());
            }
            let hoverable = title_bar::mouse_is_inside(window);
            for (index, divider) in layout.dividers.into_iter().enumerate() {
                shown.push(
                    self.render_divider(index, divider, hoverable, cx)
                        .into_any_element(),
                );
            }
        }
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .children(shown)
            .children(
                self.divider
                    .is_some()
                    .then(|| divider_listener(cx.entity())),
            )
    }

    fn render_divider(
        &self,
        index: usize,
        divider: Divider,
        hoverable: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let hover = Hsla::from(self.palette.ansi[4]);
        let (line, cursor) = (
            divider.line,
            match divider.axis {
                Axis::Across => CursorStyle::ResizeColumn,
                Axis::Down => CursorStyle::ResizeRow,
            },
        );
        // The line itself, inside a wider strip that can be taken hold of.
        let strip = match divider.axis {
            Axis::Across => line.extend(gpui::Edges {
                left: REACH,
                right: REACH,
                ..gpui::Edges::default()
            }),
            Axis::Down => line.extend(gpui::Edges {
                top: REACH,
                bottom: REACH,
                ..gpui::Edges::default()
            }),
        };
        let group = format!("divider-{index}");
        let inner = Bounds::new(line.origin - strip.origin, line.size);
        place(strip)
            .id(("divider", index))
            .debug_selector(|| format!("divider-{index}"))
            .group(group.clone())
            .cursor(cursor)
            .occlude()
            .child(
                place(inner)
                    .bg(Hsla::from(self.palette.selection))
                    .when(hoverable, |line| {
                        line.group_hover(group, move |style| style.bg(hover))
                    }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |workspace, event: &MouseDownEvent, window, cx| {
                    // Otherwise the click's default handling takes focus from the terminal.
                    window.prevent_default();
                    cx.stop_propagation();
                    if event.click_count == 2 {
                        if let Some(tab) = workspace.tabs.active_mut() {
                            tab.panes.even_out(&divider);
                        }
                    } else {
                        workspace.divider = Some(divider.clone());
                    }
                    cx.notify();
                }),
            )
    }

    fn drag_divider(&mut self, event: &MouseMoveEvent, window: &Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            // The release happened where we couldn't see it.
            self.divider = None;
        }
        let margins = WindowFrame::of(window).margins();
        let origin = point(margins.left, margins.top + title_bar::HEIGHT);
        if let (Some(divider), Some(tab)) = (&self.divider, self.tabs.active_mut()) {
            tab.panes.drag(divider, event.position - origin);
        }
        cx.notify();
    }
}

fn place(bounds: Bounds<Pixels>) -> gpui::Div {
    div()
        .absolute()
        .left(bounds.left())
        .top(bounds.top())
        .w(bounds.size.width)
        .h(bounds.size.height)
}

/// Follows the mouse wherever it goes while a divider is held, ahead of the terminals.
fn divider_listener(workspace: Entity<Workspace>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.on_mouse_event({
                let workspace = workspace.clone();
                move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        workspace.update(cx, |it, cx| it.drag_divider(event, window, cx));
                        cx.stop_propagation();
                    }
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    workspace.update(cx, |workspace, cx| {
                        workspace.divider = None;
                        cx.notify();
                    });
                }
            });
        },
    )
    .absolute()
    .size_0()
}
