//! Puts a terminal on screen and connects its shortcuts.

use gpui::{App, Context, IntoElement, ParentElement, Render, Styled, Window, div, prelude::*};

use super::bar::Purpose;
use super::overlay::Overlay;
use super::{
    ClearBlocks, Copy, CopyCommand, CopyOutput, FilterBlock, Find, ScrollPageDown, ScrollPageUp,
    ScrollToBottom, ScrollToTop, SelectNewerBlock, SelectOlderBlock, TerminalView,
};
use crate::element::TerminalElement;
use crate::screen::viewing::Step;
use crate::session::SessionScreen;

impl TerminalView {
    /// Whether the keyboard is here, or in the menu or bar on top.
    pub fn holds_focus(&self, window: &Window, cx: &App) -> bool {
        let menu = self.menu.as_ref().map(|menu| &menu.focus_handle);
        let bar = self
            .bar
            .as_ref()
            .map(|bar| bar.field.read(cx).focus_handle());
        [Some(&self.focus_handle), menu, bar]
            .into_iter()
            .flatten()
            .any(|handle| handle.is_focused(window))
    }

    fn find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        let screen = self.session.screen.lock();
        if screen.is_full_screen() {
            return;
        }
        let scope = screen.selected_block().map(|block| block.id);
        drop(screen);
        self.open_bar(Purpose::Find(scope), window, cx);
    }

    /// Filters the selected block, or else the command that is running, or the newest block.
    fn filter_block(&mut self, _: &FilterBlock, window: &mut Window, cx: &mut Context<Self>) {
        let open = match self.bar() {
            Some(Purpose::Filter(id)) => Some(id),
            _ => None,
        };
        let screen = self.session.screen.lock();
        if screen.is_full_screen() {
            return;
        }
        let selected = screen.selected_block().map(|block| block.id);
        let newest = (0..screen.count())
            .rev()
            .map(|index| screen.block(index).id);
        let newest = newest.take(2).find(|id| screen.can_filter(*id));
        let block = open.or(selected).or(newest);
        drop(screen);
        if let Some(block) = block {
            self.toggle_filter(block, window, cx);
        }
    }

    pub(super) fn clear_blocks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_screen(SessionScreen::clear_blocks, cx);
        if matches!(self.bar(), Some(Purpose::Filter(_))) {
            self.close_bar(false, window, cx);
        }
    }

    /// Closes a filter whose block is gone, as after `clear`.
    fn drop_orphaned_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Purpose::Filter(id)) = self.bar() {
            let exists = self.session.screen.lock().block_by_id(id).is_some();
            if !exists {
                self.close_bar(false, window, cx);
            }
        }
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.report_focus(window);
        self.drop_orphaned_bar(window, cx);
        div()
            .key_context("Terminal")
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .on_action(cx.listener(|view, _: &Copy, _, cx| {
                view.copy_selection(cx);
            }))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::select_input))
            .on_action(cx.listener(|view, _: &CopyCommand, _, cx| {
                view.copy_block(|block| block.info.command.clone(), cx);
            }))
            .on_action(cx.listener(|view, _: &CopyOutput, _, cx| {
                view.copy_block(|block| Some(block.output()), cx);
            }))
            .on_action(cx.listener(Self::find))
            .on_action(cx.listener(Self::filter_block))
            .on_action(cx.listener(|view, _: &ClearBlocks, window, cx| {
                view.clear_blocks(window, cx);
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
            .on_key_up(cx.listener(Self::key_up))
            .child(TerminalElement::new(cx.entity()))
            .child(Overlay { view: cx.entity() })
            .children(self.render_menu(window, cx))
    }
}
