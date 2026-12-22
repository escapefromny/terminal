//! The settings tab.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, Bounds, Context, FocusHandle, Hsla, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, Pixels, Render, SharedString, Styled, Window, div, prelude::*, px,
};

use crate::palette::{Palette, Rgb};
use crate::settings;
use crate::window_frame::WindowFrame;

mod controls;
mod dropdown;
mod fonts;
mod sections;
mod slider;
mod themes;

use dropdown::List;
use sections::Number;
use themes::Slot;

const WIDTH: Pixels = px(600.0);
pub struct SettingsView {
    palette: Arc<Palette>,
    focus_handle: FocusHandle,
    fonts: Vec<SharedString>,
    /// Where the opacity slider is, as last drawn.
    slider: Rc<Cell<Bounds<Pixels>>>,
    sliding: bool,
    /// Which theme is being chosen, while the panel for that is open.
    choosing: Option<Slot>,
    open_list: Option<List>,
    /// How many columns and rows to open windows with.
    numbers: [Number; 2],
}

impl SettingsView {
    pub fn new(palette: Arc<Palette>, window: &Window, cx: &mut Context<Self>) -> Self {
        Self {
            palette,
            focus_handle: cx.focus_handle(),
            fonts: fonts::fixed_width(window, cx),
            slider: Rc::default(),
            sliding: false,
            choosing: None,
            open_list: None,
            numbers: Self::size_fields(cx),
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    fn color(&self, color: Rgb) -> Hsla {
        color.into()
    }

    fn problems(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let problems = settings::problems(cx);
        if problems.is_empty() {
            return None;
        }
        let red = self.color(self.palette.ansi[1]);
        Some(
            div()
                .debug_selector(|| "settings-problems".into())
                .flex()
                .flex_col()
                .gap_1()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(red)
                .bg(red.opacity(0.15))
                .children(problems)
                .into_any_element(),
        )
    }

    /// Where the file is, for those who would rather edit that.
    fn file(&self, window: &Window, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let path = settings::path(cx)?;
        let shown = match std::env::home_dir().and_then(|home| {
            let rest = path.strip_prefix(home).ok()?;
            Some(format!("~/{}", rest.display()))
        }) {
            Some(shown) => shown,
            None => path.display().to_string(),
        };
        let show = self.button("show-file", "Show File", window);
        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .text_color(self.color(self.palette.subtle))
                .child(div().min_w_0().truncate().child(shown))
                .child(
                    show.flex_none()
                        .on_click(|_, _, cx| settings::show_file(cx)),
                ),
        )
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.palette = settings::palette(cx);
        let chosen = settings::current(cx);
        let corners = WindowFrame::of(window).corners();
        let background = self.color(self.palette.background);
        self.refresh_fields(window, cx);
        let text = self.text_section(&chosen, window, cx);
        let cursor = self.cursor_section(&chosen, window);
        let behind = self.window_section(&chosen, cx);
        let theme = self.theme_section(&chosen, window, cx);
        let panel = self.theme_panel(&chosen, window, cx);
        // The panel has the corner while it is open.
        let lower_left = if panel.is_some() {
            px(0.0)
        } else {
            corners.bottom_left
        };
        let page = div()
            .id("settings")
            .debug_selector(|| "settings".into())
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .bg(background.opacity(chosen.opacity))
            .rounded_bl(lower_left)
            .rounded_br(corners.bottom_right)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(24.0))
                    .max_w(WIDTH)
                    .mx_auto()
                    .p(px(32.0))
                    .children(self.problems(cx))
                    .child(theme)
                    .child(self.line())
                    .child(text)
                    .child(self.line())
                    .child(cursor)
                    .child(self.line())
                    .child(behind)
                    .child(self.line())
                    .children(self.file(window, cx)),
            );
        div()
            .key_context("Settings")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, _, cx| {
                let is_escape = event.keystroke.key == "escape";
                if is_escape && (view.open_list.take().is_some() || view.choosing.take().is_some())
                {
                    cx.notify();
                }
            }))
            .flex()
            .size_full()
            .overflow_hidden()
            .text_size(px(13.0))
            .text_color(self.color(self.palette.text))
            // Nothing in here takes the keyboard for itself.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _, window, cx| {
                    window.prevent_default();
                    window.focus(&view.focus_handle, cx);
                }),
            )
            .children(panel)
            .child(page)
    }
}
