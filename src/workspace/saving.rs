//! Turning a window into what is saved of it, and back.

use std::collections::HashMap;

use gpui::{Context, Window};

use super::Workspace;
use super::panes::Start;
use super::tab::{Contents, Pane, Tab, Terminals};
use crate::panes::{PaneId, Panes};
use crate::restore::{self, PaneState, Seen, TabState, WindowState};

/// What a terminal looked like when it was last recorded. Recording them all every time would be a
/// waste, as most of them are only sitting there.
pub(super) type Recorded = HashMap<PaneId, (Seen, PaneState)>;

impl Workspace {
    /// Saves the window every so often, if anything has changed.
    pub(super) fn keep_saving(window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |workspace, cx| {
            loop {
                cx.background_executor().timer(restore::INTERVAL).await;
                let saved =
                    workspace.update_in(cx, |workspace, window, cx| workspace.save(window, cx));
                if saved.is_err() {
                    // The window has closed.
                    break;
                }
            }
        })
        .detach();
    }

    pub fn save(&mut self, window: &Window, cx: &mut Context<Self>) {
        let state = self.state(window, cx);
        // Without any terminals there is nothing to come back to.
        if !state.tabs.is_empty() {
            restore::update(window.window_handle().window_id(), state, cx);
        }
    }

    fn state(&mut self, window: &Window, cx: &mut Context<Self>) -> WindowState {
        let mut recorded = Recorded::new();
        let mut tabs = Vec::new();
        let mut active = 0;
        for (index, tab) in self.tabs.iter().enumerate() {
            let Some(terminals) = tab.terminals() else {
                continue;
            };
            for (id, view) in tab.views() {
                let view = view.read(cx);
                let seen = view.seen();
                let known = self.recorded.remove(&id).filter(|(at, _)| *at == seen);
                let known = known.unwrap_or_else(|| (seen, view.state()));
                recorded.insert(id, known);
            }
            if index <= self.tabs.active_index() {
                active = tabs.len();
            }
            let contents = tab.views().map(|(id, _)| (id, recorded[&id].1.clone()));
            tabs.push(TabState {
                panes: terminals.panes.clone(),
                contents: contents.collect(),
            });
        }
        self.recorded = recorded;
        WindowState {
            bounds: Some(window.bounds()),
            tabs,
            active,
            time: 0,
        }
    }

    /// Opens the tabs of a window that was saved.
    pub(super) fn bring_back(
        &mut self,
        state: WindowState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let note = restore::note(state.time);
        let area = Self::pane_area(window);
        for tab in state.tabs {
            let layout = tab.panes.layout(area);
            let mut contents = tab.contents;
            // Numbered again, as another window's tabs have numbers of their own.
            let mut names = HashMap::new();
            let mut views: Vec<Pane> = Vec::new();
            for (old, bounds) in layout.panes {
                let id = self.new_id();
                names.insert(old, id);
                let start = Start::Again(contents.remove(&old), note.clone());
                views.extend(self.start_pane(id, bounds, start, window, cx));
            }
            let panes: Panes = tab.panes.renamed(&names);
            // One that couldn't start leaves no hole.
            if views.len() == names.len() && !views.is_empty() {
                let id = self.new_id();
                self.tabs.open(Tab {
                    id,
                    contents: Contents::Terminals(Terminals { panes, views }),
                    slide: None,
                });
            }
        }
        self.tabs.select(state.active);
        if self.tabs.is_empty() {
            self.open_tab(window, cx);
        } else {
            self.active_changed(window, cx);
        }
    }
}
