//! What a tab holds: terminals, or the settings.

use gpui::{App, Entity, FocusHandle, SharedString, Subscription};

use crate::panes::{PaneId, Panes};
use crate::settings_view::SettingsView;
use crate::tab_drag::Slide;
use crate::view::TerminalView;

pub(super) type TabId = u64;

pub(super) struct Tab {
    pub id: TabId,
    pub contents: Contents,
    pub slide: Option<Slide>,
}

pub(super) enum Contents {
    Terminals(Terminals),
    Settings(Entity<SettingsView>),
}

/// Terminals side by side. There is always at least one.
pub(super) struct Terminals {
    pub panes: Panes,
    pub views: Vec<Pane>,
}

pub(super) struct Pane {
    pub id: PaneId,
    pub view: Entity<TerminalView>,
    pub _events: Subscription,
}

impl Terminals {
    pub fn new(pane: Pane) -> Self {
        Self {
            panes: Panes::new(pane.id),
            views: vec![pane],
        }
    }

    pub fn view(&self, id: PaneId) -> Option<&Entity<TerminalView>> {
        let pane = self.views.iter().find(|pane| pane.id == id)?;
        Some(&pane.view)
    }

    pub fn active_view(&self) -> Option<&Entity<TerminalView>> {
        self.view(self.panes.active())
    }
}

impl Tab {
    pub fn terminals(&self) -> Option<&Terminals> {
        match &self.contents {
            Contents::Terminals(terminals) => Some(terminals),
            Contents::Settings(_) => None,
        }
    }

    pub fn terminals_mut(&mut self) -> Option<&mut Terminals> {
        match &mut self.contents {
            Contents::Terminals(terminals) => Some(terminals),
            Contents::Settings(_) => None,
        }
    }

    pub fn is_settings(&self) -> bool {
        matches!(self.contents, Contents::Settings(_))
    }

    pub fn views(&self) -> impl Iterator<Item = (PaneId, &Entity<TerminalView>)> {
        let panes = self.terminals().into_iter().flat_map(|it| &it.views);
        panes.map(|pane| (pane.id, &pane.view))
    }

    pub fn active_view(&self) -> Option<&Entity<TerminalView>> {
        self.terminals()?.active_view()
    }

    pub fn pane_of(&self, view: &Entity<TerminalView>) -> Option<PaneId> {
        let (id, _) = self.views().find(|(_, it)| *it == view)?;
        Some(id)
    }

    pub fn title(&self, cx: &App) -> SharedString {
        match &self.contents {
            Contents::Terminals(terminals) => terminals
                .active_view()
                .map(|view| view.read(cx).title())
                .unwrap_or_default(),
            Contents::Settings(_) => "Settings".into(),
        }
    }

    /// What gets the keyboard when the tab is shown.
    pub fn focus_handle(&self, cx: &App) -> Option<FocusHandle> {
        match &self.contents {
            Contents::Terminals(terminals) => {
                let view = terminals.active_view()?.read(cx);
                Some(view.focus_handle().clone())
            }
            Contents::Settings(view) => Some(view.read(cx).focus_handle().clone()),
        }
    }
}
