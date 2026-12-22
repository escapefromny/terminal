//! Choosing a theme: a card for the current one, and a panel with all of them.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, FontWeight, Hsla, IntoElement,
    ParentElement, Pixels, SharedString, Styled, Window, div, ease_out_quint, prelude::*, px,
};

use super::SettingsView;
use crate::settings::{self, Settings};
use crate::theme::Theme;
use crate::title_bar;

const PANEL_WIDTH: Pixels = px(232.0);

/// Which of the chosen themes is being changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slot {
    /// The one used all the time.
    Always,
    Light,
    Dark,
}

impl Slot {
    fn label(self) -> &'static str {
        match self {
            Self::Always => "Current theme",
            Self::Light => "When it is light",
            Self::Dark => "When it is dark",
        }
    }

    fn chosen(self, settings: &mut Settings) -> &mut String {
        match self {
            Self::Always => &mut settings.theme,
            Self::Light => &mut settings.light_theme,
            Self::Dark => &mut settings.dark_theme,
        }
    }

    fn offers(self, theme: &Theme) -> bool {
        match self {
            Self::Always => true,
            Self::Light => theme.is_light(),
            Self::Dark => !theme.is_light(),
        }
    }
}

impl SettingsView {
    pub(super) fn theme_section(
        &self,
        chosen: &Settings,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let slots: &[Slot] = if chosen.follow_system {
            &[Slot::Light, Slot::Dark]
        } else {
            &[Slot::Always]
        };
        let cards = slots
            .iter()
            .map(|&slot| self.theme_card(slot, chosen, window, cx));
        let cards: Vec<_> = cards.map(IntoElement::into_any_element).collect();
        self.section("Theme")
            .child(self.row(
                "Follow the system between light and dark",
                self.switch("follow-system", chosen.follow_system, |_, cx| {
                    settings::follow_system(cx);
                }),
            ))
            .children(cards)
    }

    fn theme_card(
        &self,
        slot: Slot,
        chosen: &Settings,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let name = slot.chosen(&mut chosen.clone()).clone();
        let theme = settings::find_theme(&name, cx);
        let light = self.color(self.palette.text);
        let is_open = self.choosing == Some(slot);
        let border = if is_open {
            self.color(self.palette.accent)
        } else {
            gpui::transparent_black()
        };
        div()
            .id(slot.label())
            .debug_selector(move || format!("theme-{slot:?}"))
            .flex()
            .items_center()
            .gap_4()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(border)
            .bg(light.opacity(0.07))
            .when(title_bar::mouse_is_inside(window), |card| {
                card.hover(move |style| style.bg(light.opacity(0.12)))
            })
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| {
                view.choosing = (view.choosing != Some(slot)).then_some(slot);
                cx.notify();
            }))
            .child(
                div()
                    .w(px(120.0))
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(slot.label()),
            )
            .children(theme.map(|theme| {
                let text = px(9.0);
                preview(&theme, text, cx).w(px(130.0)).h(px(64.0))
            }))
            .child(div().min_w_0().truncate().child(name))
    }

    /// Slides in from the left with every theme that could go in the slot being chosen for.
    pub(super) fn theme_panel(
        &self,
        chosen: &Settings,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let slot = self.choosing?;
        let current = slot.chosen(&mut chosen.clone()).to_lowercase();
        let lit = self.color(self.palette.text);
        let hoverable = title_bar::mouse_is_inside(window);
        let themes = settings::themes(cx).into_iter();
        let rows = themes.filter(|theme| slot.offers(theme)).map(|theme| {
            let name = SharedString::from(theme.name.clone());
            let is_current = name.to_lowercase() == current;
            div()
                .id(name.clone())
                .debug_selector(|| format!("choose-{name}"))
                .flex()
                .flex_none()
                .flex_col()
                .gap_1()
                .px_4()
                .py_2()
                .cursor_pointer()
                .when(is_current, |row| row.bg(lit.opacity(0.12)))
                .when(hoverable && !is_current, |row| {
                    row.hover(move |style| style.bg(lit.opacity(0.06)))
                })
                .child(preview(&theme, px(12.0), cx).w_full().h(px(92.0)))
                .child(name.clone())
                .on_click(move |_, _, cx| {
                    settings::change(cx, |it| *slot.chosen(it) = name.to_string());
                    settings::save(cx);
                })
        });
        let rows: Vec<_> = rows.collect();
        let close = self.button("close-themes", "×", window);
        let panel = div()
            .debug_selector(|| "themes".into())
            .flex()
            .flex_none()
            .flex_col()
            .w(PANEL_WIDTH)
            .h_full()
            .bg(self.color(self.palette.bar).opacity(chosen.opacity))
            .rounded_bl(self.lower_left(window))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .p_4()
                    .pb_2()
                    .child(self.heading("Themes"))
                    .child(close.on_click(cx.listener(|view, _, _, cx| {
                        view.choosing = None;
                        cx.notify();
                    }))),
            )
            .child(
                div()
                    .id("theme-list")
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .pb_2()
                    .children(rows),
            );
        let slide = Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint());
        Some(
            panel
                .with_animation("themes-slide", slide, |panel, along| {
                    panel.ml(PANEL_WIDTH * (along - 1.0))
                })
                .into_any_element(),
        )
    }
}

/// A theme at work, in the terminal's own font.
fn preview(theme: &Theme, size: Pixels, cx: &App) -> gpui::Div {
    let palette = &theme.palette;
    let color = |color| Hsla::from(color);
    let font = settings::font(cx).family;
    let words = [
        ("folder", palette.ansi[4]),
        ("program", palette.ansi[2]),
        ("file", palette.foreground),
    ];
    div()
        .flex()
        .flex_none()
        .flex_col()
        .justify_between()
        .overflow_hidden()
        .rounded_sm()
        .border_1()
        .border_color(color(palette.selection))
        .bg(color(palette.background))
        .font_family(font)
        .text_size(size)
        .line_height(size * 1.4)
        .text_color(color(palette.foreground))
        .child(
            div().p(size * 0.6).child("ls").child(
                div()
                    .flex()
                    .gap(size * 0.8)
                    .children(words.map(|(word, tone)| div().text_color(color(tone)).child(word))),
            ),
        )
        .child(
            div()
                .p(size * 0.6)
                .border_t_1()
                .border_color(color(palette.selection))
                .child(div().w(px(2.0)).h(size * 1.2).bg(color(palette.cursor))),
        )
}
