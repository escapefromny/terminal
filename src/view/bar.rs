//! The bar for typing what to find, or what to filter a block by.

use gpui::{
    Context, Entity, IntoElement, KeyDownEvent, MouseButton, ParentElement, SharedString, Stateful,
    Styled, Subscription, Window, div, prelude::*, px,
};

use super::TerminalView;
use super::tip::tip;
use crate::field::{Field, FieldEvent};
use crate::screen::BlockId;
use crate::screen::filter::Filter;
use crate::screen::find::{Direction, MAX_MATCHES};

const MAX_CONTEXT: usize = 99;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// Finding in one block, or in all of them.
    Find(Option<BlockId>),
    Filter(BlockId),
}

pub(super) struct Bar {
    pub purpose: Purpose,
    pub field: Entity<Field>,
    /// Finding uses only its query.
    options: Filter,
    _changes: Subscription,
}

impl TerminalView {
    /// What the bar is open for, if it is.
    pub fn bar(&self) -> Option<Purpose> {
        self.bar.as_ref().map(|bar| bar.purpose)
    }

    pub(super) fn open_bar(
        &mut self,
        purpose: Purpose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(bar) = self.bar.as_ref().filter(|bar| bar.purpose == purpose) {
            let field = bar.field.clone();
            field.update(cx, |field, cx| field.focus(window, cx));
            return;
        }
        self.close_bar(true, window, cx);

        let (placeholder, options) = match purpose {
            Purpose::Find(None) => ("Find", Filter::default()),
            Purpose::Find(Some(_)) => ("Find in block", Filter::default()),
            Purpose::Filter(id) => {
                let screen = self.session.screen.lock();
                if !screen.can_filter(id) {
                    return;
                }
                let filter = screen.filter(id).cloned();
                ("Filter block", filter.unwrap_or_default())
            }
        };
        let text = options.query.text.clone();
        let palette = self.palette.clone();
        let field = cx.new(|cx| Field::new(text, placeholder, palette, cx));
        let changes = cx.subscribe(&field, |view, field, _: &FieldEvent, cx| {
            let text = field.read(cx).text().to_owned();
            view.change_options(|options| options.query.text = text, cx);
        });
        field.update(cx, |field, cx| field.focus(window, cx));
        self.bar = Some(Bar {
            purpose,
            field,
            options,
            _changes: changes,
        });
        self.change_options(|_| {}, cx);
    }

    /// Closes the bar and goes back to the terminal. A filter can outlast its bar.
    pub(super) fn close_bar(
        &mut self,
        keep_filter: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(bar) = self.bar.take() else {
            return;
        };
        let mut screen = self.session.screen.lock();
        match bar.purpose {
            Purpose::Find(_) => screen.stop_finding(),
            Purpose::Filter(id) => {
                if !keep_filter || bar.options.query.text.is_empty() {
                    screen.set_filter(id, None);
                }
            }
        }
        drop(screen);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// Opens a block's filter, or removes it if it is already open.
    pub(super) fn toggle_filter(
        &mut self,
        id: BlockId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.bar() == Some(Purpose::Filter(id)) {
            self.close_bar(false, window, cx);
        } else {
            self.open_bar(Purpose::Filter(id), window, cx);
        }
    }

    fn change_options(&mut self, change: impl FnOnce(&mut Filter), cx: &mut Context<Self>) {
        let Some(bar) = &mut self.bar else {
            return;
        };
        change(&mut bar.options);
        let mut screen = self.session.screen.lock();
        match bar.purpose {
            Purpose::Find(scope) => screen.find(&bar.options.query, scope),
            Purpose::Filter(id) => screen.set_filter(id, Some(bar.options.clone())),
        }
        drop(screen);
        cx.notify();
    }

    fn step_find(&mut self, direction: Direction, cx: &mut Context<Self>) {
        self.with_screen(|screen| screen.step_find(direction), cx);
    }

    fn bar_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let finding = matches!(self.bar(), Some(Purpose::Find(_)));
        let shift = event.keystroke.modifiers.shift;
        match event.keystroke.key.as_str() {
            "escape" => self.close_bar(false, window, cx),
            "enter" if !finding => self.close_bar(true, window, cx),
            "enter" if shift => self.step_find(Direction::Up, cx),
            "enter" | "down" if finding => self.step_find(Direction::Down, cx),
            "up" if finding => self.step_find(Direction::Up, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn render_bar(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let bar = self.bar.as_ref()?;
        let options = &bar.options;
        let regex = self
            .bar_button("regex", ".*", "Regular expression", options.query.is_regex)
            .on_click(cx.listener(|view, _, _, cx| {
                view.change_options(|it| it.query.is_regex = !it.query.is_regex, cx);
            }));
        let case = self
            .bar_button("match-case", "Aa", "Match case", options.query.match_case)
            .on_click(cx.listener(|view, _, _, cx| {
                view.change_options(|it| it.query.match_case = !it.query.match_case, cx);
            }));
        let close = self
            .bar_button("close-bar", "×", "Close  Esc", false)
            .on_click(cx.listener(|view, _, window, cx| view.close_bar(false, window, cx)));

        let (block, rest) = match bar.purpose {
            Purpose::Find(block) => (block, self.find_controls(cx)),
            Purpose::Filter(block) => (Some(block), self.filter_controls(block, options, cx)),
        };
        // Finding stays put at the top while it moves through the output.
        let block = block.filter(|_| matches!(bar.purpose, Purpose::Filter(_)));
        let width = self.layout.map_or(px(0.0), |it| it.bounds.size.width);
        let border = if options.query.is_invalid() {
            self.palette.ansi[1]
        } else {
            self.palette.outline
        };
        let bar = div()
            .id("bar")
            .debug_selector(|| "bar".into())
            .occlude()
            .cursor_default()
            .absolute()
            .top(self.below_command(block))
            .right(px(6.0))
            .max_w(width - px(12.0))
            .flex()
            .items_center()
            .gap(px(2.0))
            .p_1()
            .rounded_md()
            .border_1()
            .border_color(self.color(border))
            .bg(self.color(self.palette.bar))
            .shadow_md()
            .text_size(px(12.0))
            .text_color(self.color(self.palette.muted))
            .on_key_down(cx.listener(Self::bar_key))
            // Otherwise a click between the controls takes focus from the field.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .child(
                div()
                    .w(px(200.0))
                    .min_w(px(40.0))
                    .px_1()
                    .child(bar.field.clone()),
            )
            .child(regex)
            .child(case)
            .children(rest)
            .child(close);
        Some(bar)
    }

    fn find_controls(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let progress = self.session.screen.lock().find_progress();
        let more = if progress.total >= MAX_MATCHES {
            "+"
        } else {
            ""
        };
        let label = format!("{}/{}{more}", progress.current, progress.total);
        vec![
            self.bar_button("find-up", "↑", "Previous  Shift-Enter", false)
                .on_click(cx.listener(|view, _, _, cx| view.step_find(Direction::Up, cx)))
                .into_any_element(),
            self.bar_button("find-down", "↓", "Next  Enter", false)
                .on_click(cx.listener(|view, _, _, cx| view.step_find(Direction::Down, cx)))
                .into_any_element(),
            count(label),
        ]
    }

    fn filter_controls(
        &self,
        block: BlockId,
        options: &Filter,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let context = options.context;
        let label = match self.session.screen.lock().filter_count(block) {
            None => String::new(),
            Some(1) => "1 line".into(),
            Some(count) => format!("{count} lines"),
        };
        vec![
            self.bar_button("invert", "⇄", "Show lines that don't match", options.invert)
                .on_click(cx.listener(|view, _, _, cx| {
                    view.change_options(|it| it.invert = !it.invert, cx);
                }))
                .into_any_element(),
            self.bar_button("less-context", "−", "Fewer lines around each match", false)
                .on_click(cx.listener(|view, _, _, cx| {
                    view.change_options(|it| it.context = it.context.saturating_sub(1), cx);
                }))
                .into_any_element(),
            div()
                .id("context")
                .flex_none()
                .min_w(px(14.0))
                .text_center()
                .tooltip(tip("Lines shown around each match", &self.palette))
                .child(context.to_string())
                .into_any_element(),
            self.bar_button("more-context", "+", "More lines around each match", false)
                .on_click(cx.listener(|view, _, _, cx| {
                    view.change_options(|it| it.context = (it.context + 1).min(MAX_CONTEXT), cx);
                }))
                .into_any_element(),
            count(label),
        ]
    }

    fn bar_button(
        &self,
        id: &'static str,
        label: &'static str,
        about: &'static str,
        on: bool,
    ) -> Stateful<gpui::Div> {
        let hover = self.palette.faint();
        let (text, background) = if on {
            (
                self.palette.accent.text_on(),
                self.color(self.palette.accent),
            )
        } else {
            (self.palette.muted, gpui::transparent_black())
        };
        div()
            .id(id)
            .debug_selector(move || id.into())
            .flex()
            .flex_none()
            .size(px(22.0))
            .items_center()
            .justify_center()
            .rounded_sm()
            .text_color(self.color(text))
            .bg(background)
            .when(!on, |button| button.hover(move |style| style.bg(hover)))
            .tooltip(tip(SharedString::from(about), &self.palette))
            .child(label)
    }
}

fn count(label: String) -> gpui::AnyElement {
    div()
        .flex_none()
        .min_w(px(44.0))
        .px_1()
        .text_right()
        .child(label)
        .into_any_element()
}
