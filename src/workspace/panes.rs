//! Splitting tabs into panes, and showing them.

use std::path::PathBuf;

use gpui::{
    AnyElement, Bounds, Context, Hsla, IntoElement, ParentElement, Pixels, PromptLevel, Styled,
    Window, div, point, prelude::*, px, size,
};

use super::Workspace;
use super::dividers::divider_listener;
use super::tab::{Contents, Pane, Tab, TabId, Terminals};
use crate::element::{cell_size, grid_in};
use crate::panes::{Axis, PaneId, Side};
use crate::restore::PaneState;
use crate::session::SessionOptions;
use crate::settings;
use crate::settings_view::SettingsView;
use crate::title_bar;
use crate::view::TerminalView;
use crate::window_frame::{WindowFrame, whole_pixels};

/// Shows which pane has the keyboard.
const ACTIVE_LINE: Pixels = px(2.0);

/// What a new pane starts with.
pub(super) enum Start {
    New,
    /// What it had before, and what to say after that.
    Again(Option<PaneState>, String),
}

impl Workspace {
    /// The space below the tab bar. Panes are placed relative to it.
    pub(super) fn pane_area(window: &Window) -> Bounds<Pixels> {
        let whole = |length| whole_pixels(length, window.scale_factor());
        let surface = window.viewport_size().map(whole);
        let inner = WindowFrame::of(window).inner_size(surface);
        let height = (inner.height - whole(title_bar::HEIGHT)).max(px(0.0));
        Bounds::new(point(px(0.0), px(0.0)), size(inner.width, height))
    }

    pub(super) fn new_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    /// What to start next, in the folder of the terminal that is showing.
    pub(super) fn next_session(&self, cx: &Context<Self>) -> SessionOptions {
        let mut options = self.options.clone();
        let folder = self.active_view().and_then(|view| view.read(cx).folder());
        if folder.is_some() {
            options.working_directory = folder;
        }
        options
    }

    /// Starts a terminal at the size it will be shown, so its shell never redraws a prompt.
    pub(super) fn start_pane(
        &mut self,
        id: PaneId,
        bounds: Bounds<Pixels>,
        start: Start,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Pane> {
        let grid = grid_in(bounds.size, cell_size(cx));
        let options = match start {
            Start::New => self.next_session(cx),
            Start::Again(state, note) => {
                let mut options = self.options.clone();
                if let Some(state) = state {
                    // It can have gone since.
                    let folder = state.folder.map(PathBuf::from).filter(|it| it.is_dir());
                    options.working_directory = folder.or(options.working_directory);
                    options.before = Some((state.recording, note));
                }
                options
            }
        };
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
        let cursor = settings::current(cx).cursor_style();
        view.read(cx).session().set_cursor(cursor);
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
        if let Some(pane) = self.start_pane(pane, area, Start::New, window, cx) {
            let contents = Contents::Terminals(Terminals::new(pane));
            self.show_new_tab(id, contents, window, cx);
        }
    }

    fn show_new_tab(
        &mut self,
        id: TabId,
        contents: Contents,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tabs.open(Tab {
            id,
            contents,
            slide: None,
        });
        self.active_changed(window, cx);
    }

    /// Shows the settings, in the tab that already has them if there is one.
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.tabs.position(Tab::is_settings) {
            self.select_tab(index, window, cx);
            return;
        }
        let palette = self.palette.clone();
        let view = cx.new(|cx| SettingsView::new(palette, window, cx));
        let id = self.new_id();
        self.show_new_tab(id, Contents::Settings(view), window, cx);
    }

    pub(super) fn split_pane(&mut self, axis: Axis, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.new_id();
        let area = Self::pane_area(window);
        let Some(terminals) = self.tabs.active().and_then(Tab::terminals) else {
            return;
        };
        let mut panes = terminals.panes.clone();
        if !panes.split(axis, id, area) {
            window.play_system_bell();
            return;
        }
        let Some(bounds) = panes.layout(area).bounds(id) else {
            return;
        };
        if let Some(pane) = self.start_pane(id, bounds, Start::New, window, cx)
            && let Some(terminals) = self.active_terminals_mut()
        {
            terminals.panes = panes;
            terminals.views.push(pane);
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
        let tab = self.tabs.iter_mut().nth(index);
        let Some(terminals) = tab.and_then(Tab::terminals_mut) else {
            return;
        };
        if !terminals.panes.close(pane) {
            self.close_tab(index, window, cx);
            return;
        }
        terminals.views.retain(|it| it.id != pane);
        if index == self.tabs.active_index() {
            self.active_changed(window, cx);
        } else {
            cx.notify();
        }
    }

    pub(super) fn focus_pane(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let area = Self::pane_area(window);
        let Some(terminals) = self.active_terminals_mut() else {
            return;
        };
        if let Some(pane) = terminals.panes.neighbor(side, area) {
            terminals.panes.activate(pane);
            self.active_changed(window, cx);
        }
    }

    /// Makes the pane that has the keyboard the active one, as after it was clicked. A focus
    /// listener would miss that in a window that isn't active.
    pub(super) fn follow_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(terminals) = self.active_terminals_mut() else {
            return;
        };
        let mut views = terminals.views.iter();
        let focused = views.find(|pane| pane.view.read(cx).holds_focus(window, cx));
        if let Some(id) = focused.map(|pane| pane.id)
            && terminals.panes.activate(id)
            && let Some(view) = terminals.active_view()
        {
            window.set_window_title(&view.read(cx).title());
        }
    }

    pub(super) fn active_terminals_mut(&mut self) -> Option<&mut Terminals> {
        self.tabs.active_mut()?.terminals_mut()
    }

    /// Everything below the tab bar.
    pub(super) fn render_contents(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let shown = match self.tabs.active().map(|tab| &tab.contents) {
            Some(Contents::Terminals(terminals)) => self.render_panes(terminals, window, cx),
            Some(Contents::Settings(view)) => vec![view.clone().into_any_element()],
            None => Vec::new(),
        };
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

    fn render_panes(
        &self,
        terminals: &Terminals,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut shown: Vec<AnyElement> = Vec::new();
        let layout = terminals.panes.layout(Self::pane_area(window));
        for (id, bounds) in &layout.panes {
            // By its edges, so that it meets its neighbors and the edge of the window.
            let whole = |at| whole_pixels(at, window.scale_factor());
            let bounds =
                Bounds::from_corners(bounds.origin.map(whole), bounds.bottom_right().map(whole));
            let pane = place(bounds).children(terminals.view(*id).cloned());
            let pane = pane.debug_selector({
                let index = shown.len();
                move || format!("pane-{index}")
            });
            shown.push(pane.into_any_element());
        }
        if terminals.panes.is_split()
            && let Some(bounds) = layout.bounds(terminals.panes.active())
        {
            let line = Bounds::new(bounds.origin, size(bounds.size.width, ACTIVE_LINE));
            let color = Hsla::from(self.palette.accent);
            shown.push(place(line).bg(color).into_any_element());
        }
        let hoverable = title_bar::mouse_is_inside(window);
        for (index, divider) in layout.dividers.into_iter().enumerate() {
            let divider = self.render_divider(index, divider, hoverable, cx);
            shown.push(divider.into_any_element());
        }
        shown
    }
}

pub(super) fn place(bounds: Bounds<Pixels>) -> gpui::Div {
    div()
        .absolute()
        .left(bounds.left())
        .top(bounds.top())
        .w(bounds.size.width)
        .h(bounds.size.height)
}
