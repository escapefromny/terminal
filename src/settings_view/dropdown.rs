//! A button that opens a list to pick from.

use gpui::{
    App, Context, IntoElement, MouseButton, ParentElement, Pixels, SharedString, Styled, Window,
    anchored, deferred, div, point, prelude::*, px,
};

use super::SettingsView;
use crate::settings::{self, Settings};
use crate::title_bar;

const LIST_HEIGHT: Pixels = px(260.0);

/// The lists there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum List {
    Font,
    Weight,
}

/// Something in a list.
pub(super) struct Entry {
    pub label: SharedString,
    /// Drawn in this font rather than the window's.
    pub font: Option<SharedString>,
    pub note: Option<&'static str>,
    pub is_chosen: bool,
    pub pick: Box<dyn Fn(&mut Settings)>,
}

impl SettingsView {
    pub(super) fn dropdown(
        &self,
        list: List,
        entries: Vec<Entry>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let chosen = entries.iter().find(|entry| entry.is_chosen);
        let label = chosen.map(|entry| entry.label.clone()).unwrap_or_default();
        let faint = self.palette.faint();
        let button = div()
            .id(format!("{list:?}"))
            .debug_selector(move || format!("open-{list:?}"))
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .h(px(28.0))
            .px_2()
            .rounded_md()
            .border_1()
            .border_color(faint)
            .cursor_pointer()
            .when(title_bar::mouse_is_inside(window), |button| {
                button.hover(move |style| style.bg(faint))
            })
            .child(div().min_w_0().truncate().child(label))
            .child(
                div()
                    .flex_none()
                    .text_color(self.color(self.palette.muted))
                    .child("▾"),
            )
            .on_click(cx.listener(move |view, _, _, cx| {
                view.open_list = Some(list);
                cx.notify();
            }));
        let open = (self.open_list == Some(list)).then(|| self.list(entries, window, cx));
        div().child(button).children(open)
    }

    fn list(
        &self,
        entries: Vec<Entry>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let lit = self.palette.faint();
        let hoverable = title_bar::mouse_is_inside(window);
        let rows: Vec<_> =
            entries
                .into_iter()
                .enumerate()
                .map(|(index, entry)| {
                    let pick = entry.pick;
                    div()
                        .id(("entry", index))
                        .debug_selector(move || format!("entry-{index}"))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_between()
                        .gap_6()
                        .h(px(28.0))
                        .px_3()
                        .rounded_sm()
                        .cursor_pointer()
                        .when(entry.is_chosen, |row| row.bg(lit))
                        .when(hoverable && !entry.is_chosen, |row| {
                            row.hover(move |style| style.bg(lit.opacity(0.08)))
                        })
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.open_list = None;
                            settings::change(cx, |settings| pick(settings));
                            settings::save(cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .when_some(entry.font, |name, font| name.font_family(font))
                                .child(entry.label),
                        )
                        .children(entry.note.map(|note| {
                            div().text_color(self.color(self.palette.muted)).child(note)
                        }))
                })
                .collect();
        let panel = div()
            .id("list")
            .debug_selector(|| "list".into())
            .occlude()
            .flex()
            .flex_col()
            .max_h(LIST_HEIGHT)
            .min_w(px(150.0))
            .overflow_y_scroll()
            .p_1()
            .rounded_md()
            .border_1()
            .border_color(self.color(self.palette.outline))
            .bg(self.color(self.palette.panel))
            .shadow_lg()
            .text_color(self.color(self.palette.text))
            .children(rows);
        // Anything else that is clicked only closes the list.
        let everything = div()
            .size(window.viewport_size().width)
            .h(window.viewport_size().height)
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _, window: &mut Window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    view.open_list = None;
                    cx.notify();
                }),
            );
        div()
            .child(
                deferred(
                    anchored()
                        .position(point(px(0.0), px(0.0)))
                        .child(everything),
                )
                .with_priority(1),
            )
            .child(
                deferred(anchored().snap_to_window_with_margin(px(48.0)).child(panel))
                    .with_priority(2),
            )
    }

    pub(super) fn weights(&self, chosen: &Settings) -> Vec<Entry> {
        const NAMES: [(&str, f32); 5] = [
            ("Light", 300.0),
            ("Normal", 400.0),
            ("Medium", 500.0),
            ("Semibold", 600.0),
            ("Bold", 700.0),
        ];
        let entry = |label: SharedString, weight: f32| Entry {
            label,
            font: None,
            note: None,
            is_chosen: weight == chosen.font_weight,
            pick: Box::new(move |settings| settings.font_weight = weight),
        };
        let mut entries: Vec<_> = NAMES
            .iter()
            .map(|&(name, weight)| entry(name.into(), weight))
            .collect();
        // The file can have any other.
        if entries.iter().all(|entry| !entry.is_chosen) {
            let weight = chosen.font_weight;
            entries.push(entry(weight.to_string().into(), weight));
        }
        entries
    }
}

/// Keeps what a control changed.
pub(super) fn apply(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    settings::change(cx, change);
    settings::save(cx);
}
