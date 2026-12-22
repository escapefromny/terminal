//! The menu of what can be done with a block.

use gpui::{
    ClipboardItem, Context, Edges, FocusHandle, Hsla, IntoElement, KeyDownEvent, ParentElement,
    Pixels, Point, Styled, Subscription, Window, anchored, deferred, div, point, prelude::*, px,
};

use super::TerminalView;
use super::bar::Purpose;
use super::choice::{Choice, GROUPS};
use super::tip::shortcut;
use crate::screen::BlockId;
use crate::window_frame::WindowFrame;
use crate::workspace::ClosePane;

pub(super) struct BlockMenu {
    block: BlockId,
    position: Point<Pixels>,
    possible: Vec<Choice>,
    highlighted: Option<Choice>,
    pub focus_handle: FocusHandle,
    _blur: Subscription,
}

impl TerminalView {
    /// What the menu offers right now, if it is open.
    pub fn menu_choices(&self) -> Option<&[Choice]> {
        self.menu.as_ref().map(|menu| menu.possible.as_slice())
    }

    pub(super) fn open_menu(
        &mut self,
        block: BlockId,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_split = window.is_action_available_in(&ClosePane, &self.focus_handle, cx);
        let screen = self.session.screen.lock();
        let all = GROUPS.iter().copied().flatten().copied();
        let possible = all
            .filter(|it| it.is_possible(&screen, block, is_split))
            .collect();
        drop(screen);
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let blur = cx.on_blur(&focus_handle, window, |view, _, cx| {
            view.menu = None;
            cx.notify();
        });
        self.menu = Some(BlockMenu {
            block,
            position,
            possible,
            highlighted: None,
            focus_handle,
            _blur: blur,
        });
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<BlockId> {
        let menu = self.menu.take()?;
        window.focus(&self.focus_handle, cx);
        cx.notify();
        Some(menu.block)
    }

    fn choose(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.close_menu(window, cx) else {
            return;
        };
        match choice {
            Choice::Find => self.open_bar(Purpose::Find(Some(id)), window, cx),
            Choice::Filter => self.toggle_filter(id, window, cx),
            Choice::Clear => self.clear_blocks(window, cx),
            Choice::ClosePane => window.dispatch_action(Box::new(ClosePane), cx),
            _ => {
                let screen = self.session.screen.lock();
                let selected = screen.selected_text().filter(|_| choice == Choice::Copy);
                let text = selected.or_else(|| {
                    let block = screen.block_by_id(id)?;
                    match choice {
                        Choice::CopyCommand => block.info.command.clone(),
                        Choice::CopyOutput => Some(block.output()),
                        Choice::CopyFolder => block.info.whereabouts.folder.clone(),
                        Choice::CopyBranch => block.info.whereabouts.branch.clone(),
                        _ => Some(block.text()),
                    }
                });
                drop(screen);
                if let Some(text) = text.filter(|text| !text.is_empty()) {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }
        }
    }

    fn menu_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Nothing typed at a menu is for the shell.
        cx.stop_propagation();
        let Some(menu) = &mut self.menu else {
            return;
        };
        let count = menu.possible.len();
        let current = menu
            .possible
            .iter()
            .position(|it| Some(*it) == menu.highlighted);
        let next = match event.keystroke.key.as_str() {
            "down" => current.map_or(0, |index| (index + 1) % count),
            "up" => current.map_or(count - 1, |index| (index + count - 1) % count),
            "enter" | "space" => {
                if let Some(choice) = menu.highlighted {
                    self.choose(choice, window, cx);
                }
                return;
            }
            "escape" => {
                self.close_menu(window, cx);
                return;
            }
            _ => return,
        };
        menu.highlighted = menu.possible.get(next).copied();
        cx.notify();
    }

    pub(super) fn render_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let menu = self.menu.as_ref()?;
        let mut rows = Vec::new();
        for (index, group) in GROUPS.iter().enumerate() {
            if **group == [Choice::ClosePane] && !menu.possible.contains(&Choice::ClosePane) {
                continue;
            }
            if index > 0 {
                let line = div().my_1().mx_2().h(px(1.0));
                rows.push(
                    line.bg(self.color(self.palette.selection))
                        .into_any_element(),
                );
            }
            for &choice in *group {
                rows.push(self.menu_row(menu, choice, window, cx).into_any_element());
            }
        }
        // Anything else that is clicked only closes the menu.
        let dismiss = cx.listener(|view, _: &gpui::MouseDownEvent, window: &mut Window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            view.close_menu(window, cx);
        });
        let everything = div()
            .size(window.viewport_size().width)
            .h(window.viewport_size().height)
            .occlude()
            .on_any_mouse_down(dismiss);
        let panel = div()
            .debug_selector(|| "menu".into())
            .occlude()
            .cursor_default()
            .track_focus(&menu.focus_handle)
            .on_key_down(cx.listener(Self::menu_key))
            .on_any_mouse_down(|_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .min_w(px(250.0))
            .p_1()
            .rounded_md()
            .border_1()
            .border_color(self.color(self.palette.ansi[10]))
            .bg(self.color(self.palette.ansi[0]))
            .shadow_lg()
            .text_size(px(13.0))
            .children(rows);
        let margins = WindowFrame::of(window).margins();
        let edge = |margin: Pixels| margin + px(6.0);
        let margins = Edges {
            top: edge(margins.top),
            right: edge(margins.right),
            bottom: edge(margins.bottom),
            left: edge(margins.left),
        };
        let everything = anchored()
            .position(point(px(0.0), px(0.0)))
            .child(everything);
        let panel = anchored()
            .position(menu.position)
            .snap_to_window_with_margin(margins)
            .child(panel);
        Some(
            div()
                .child(deferred(everything).with_priority(1))
                .child(deferred(panel).with_priority(2)),
        )
    }

    fn menu_row(
        &self,
        menu: &BlockMenu,
        choice: Choice,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let possible = menu.possible.contains(&choice);
        let highlighted = menu.highlighted == Some(choice);
        let palette = &self.palette;
        let (text, keys) = match (possible, highlighted) {
            (_, true) => (palette.ansi[15], palette.ansi[7]),
            (true, false) => (palette.ansi[7], palette.muted),
            (false, false) => (palette.ansi[10], palette.ansi[10]),
        };
        let action = choice.action();
        let keys_text = action.and_then(|it| shortcut(it.as_ref(), &self.focus_handle, window));
        div()
            .id(choice.label())
            .debug_selector(move || format!("menu-{choice:?}"))
            .flex()
            .items_center()
            .justify_between()
            .gap_6()
            .px_2()
            .h(px(24.0))
            .rounded_sm()
            .text_color(self.color(text))
            .when(highlighted, |row| row.bg(Hsla::from(palette.ansi[4])))
            .child(choice.label())
            .children(keys_text.map(|text| div().text_color(self.color(keys)).child(text)))
            .when(possible, |row| {
                row.on_hover(cx.listener(move |view, over: &bool, _, cx| {
                    let Some(menu) = &mut view.menu else {
                        return;
                    };
                    if *over {
                        menu.highlighted = Some(choice);
                    } else if menu.highlighted == Some(choice) {
                        menu.highlighted = None;
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.choose(choice, window, cx);
                }))
            })
    }
}
