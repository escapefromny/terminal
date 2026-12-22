//! The settings tab.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, Bounds, Context, Div, ElementId, FocusHandle, Hsla, IntoElement, MouseButton,
    ParentElement, Pixels, Render, SharedString, Stateful, Styled, Window, div, prelude::*, px,
};

use crate::palette::{Palette, Rgb};
use crate::settings::{self, Settings};
use crate::title_bar;
use crate::window_frame::WindowFrame;

mod fonts;
mod slider;

const WIDTH: Pixels = px(560.0);
const FONT_LIST_HEIGHT: Pixels = px(220.0);

pub struct SettingsView {
    palette: Arc<Palette>,
    focus_handle: FocusHandle,
    fonts: Vec<SharedString>,
    /// Where the opacity slider is, as last drawn.
    slider: Rc<Cell<Bounds<Pixels>>>,
    sliding: bool,
}

impl SettingsView {
    pub fn new(palette: Arc<Palette>, window: &Window, cx: &mut Context<Self>) -> Self {
        Self {
            palette,
            focus_handle: cx.focus_handle(),
            fonts: fonts::fixed_width(window, cx),
            slider: Rc::default(),
            sliding: false,
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    fn color(&self, color: Rgb) -> Hsla {
        color.into()
    }

    fn section(&self, title: &'static str) -> Div {
        div().flex().flex_col().gap_3().child(
            div()
                .text_size(px(15.0))
                .text_color(self.color(self.palette.ansi[15]))
                .child(title),
        )
    }

    fn row(&self, label: &'static str, control: impl IntoElement) -> Div {
        div()
            .flex()
            .items_center()
            .justify_between()
            .min_h(px(28.0))
            .child(label)
            .child(control)
    }

    /// A small button with a border.
    fn button(
        &self,
        id: impl Into<ElementId>,
        name: &'static str,
        label: impl IntoElement,
        window: &Window,
    ) -> Stateful<Div> {
        let hover = self.color(self.palette.selection);
        div()
            .id(id)
            .debug_selector(move || name.into())
            .flex()
            .items_center()
            .justify_center()
            .h(px(26.0))
            .min_w(px(26.0))
            .px_2()
            .rounded_md()
            .border_1()
            .border_color(hover)
            .cursor_pointer()
            .when(title_bar::mouse_is_inside(window), |button| {
                button.hover(move |style| style.bg(hover))
            })
            .child(label)
    }

    fn font_list(&self, chosen: &Settings, window: &Window) -> impl IntoElement + use<> {
        let lit = self.color(self.palette.selection);
        let hoverable = title_bar::mouse_is_inside(window);
        let default = SharedString::from(settings::DEFAULT_FONT);
        let mut names = vec![(None, default.clone())];
        let others = self.fonts.iter().filter(|name| **name != default);
        names.extend(others.map(|name| (Some(name.to_string()), name.clone())));
        // Written in the file, but not found or not recognized.
        if let Some(family) = &chosen.font_family
            && names.iter().all(|(_, name)| name != family)
        {
            names.push((Some(family.clone()), family.clone().into()));
        }
        let rows =
            names
                .into_iter()
                .enumerate()
                .map(|(index, (family, name))| {
                    let is_chosen = match &chosen.font_family {
                        None => family.is_none(),
                        Some(chosen) => *chosen == *name,
                    };
                    let note = family.is_none().then_some("default");
                    div()
                        .id(("font", index))
                        .debug_selector(move || format!("font-{index}"))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_between()
                        .h(px(28.0))
                        .px_3()
                        .cursor_pointer()
                        .when(is_chosen, |row| row.bg(lit))
                        .when(hoverable && !is_chosen, |row| {
                            row.hover(move |style| style.bg(lit.opacity(0.5)))
                        })
                        .on_click(move |_, _, cx| {
                            settings::change(cx, |settings| settings.font_family = family.clone());
                            settings::save(cx);
                        })
                        .child(div().font_family(name.clone()).child(name))
                        .children(note.map(|note| {
                            div().text_color(self.color(self.palette.muted)).child(note)
                        }))
                });
        div()
            .id("fonts")
            .debug_selector(|| "fonts".into())
            .flex()
            .flex_col()
            .max_h(FONT_LIST_HEIGHT)
            .overflow_y_scroll()
            .rounded_md()
            .border_1()
            .border_color(lit)
            .children(rows)
    }

    fn size_control(&self, chosen: &Settings, window: &Window) -> impl IntoElement + use<> {
        let step = |by: f32| {
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                settings::change(cx, |settings| settings.resize_text(by));
                settings::save(cx);
            }
        };
        let smaller = self.button("smaller", "smaller", "−", window);
        let larger = self.button("larger", "larger", "+", window);
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(smaller.on_click(step(-1.0)))
            .child(
                div()
                    .min_w(px(32.0))
                    .text_center()
                    .child(chosen.font_size.to_string()),
            )
            .child(larger.on_click(step(1.0)))
    }

    fn blur_control(&self, chosen: &Settings) -> impl IntoElement + use<> {
        let (track, knob) = if chosen.blur {
            (self.palette.ansi[4], self.palette.ansi[15])
        } else {
            (self.palette.selection, self.palette.ansi[14])
        };
        div()
            .id("blur")
            .debug_selector(|| "blur".into())
            .flex()
            .when(chosen.blur, |switch| switch.justify_end())
            .w(px(36.0))
            .h(px(20.0))
            .p(px(3.0))
            .rounded_full()
            .cursor_pointer()
            .bg(self.color(track))
            .child(div().size(px(14.0)).rounded_full().bg(self.color(knob)))
            .on_click(|_, _, cx| {
                settings::change(cx, |settings| settings.blur = !settings.blur);
                settings::save(cx);
            })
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
        let show = self.button("show-file", "show-file", "Show File", window);
        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .text_color(self.color(self.palette.ansi[14]))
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
        let chosen = settings::current(cx);
        let corners = WindowFrame::of(window).corners();
        let background = self.color(self.palette.background);
        let text = self
            .section("Text")
            .child(self.font_list(&chosen, window))
            .child(self.row("Size", self.size_control(&chosen, window)));
        let behind = self
            .section("Background")
            .child(self.row("Opacity", self.slider(&chosen, cx)))
            // GNOME has no way to ask for it.
            .when(cfg!(target_os = "macos"), |section| {
                section.child(self.row("Blur what shows through", self.blur_control(&chosen)))
            });
        div()
            .id("settings")
            .debug_selector(|| "settings".into())
            .key_context("Settings")
            .track_focus(&self.focus_handle)
            .size_full()
            .overflow_y_scroll()
            .bg(background.opacity(chosen.opacity))
            .rounded_bl(corners.bottom_left)
            .rounded_br(corners.bottom_right)
            .text_size(px(13.0))
            .text_color(self.color(self.palette.foreground))
            // Nothing in here takes the keyboard for itself.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _, window, cx| {
                    window.prevent_default();
                    window.focus(&view.focus_handle, cx);
                }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(32.0))
                    .max_w(WIDTH)
                    .mx_auto()
                    .p(px(32.0))
                    .children(self.problems(cx))
                    .child(text)
                    .child(behind)
                    .children(self.file(window, cx)),
            )
    }
}
