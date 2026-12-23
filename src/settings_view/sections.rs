//! What is in each part of the settings, apart from themes.

use std::ops::RangeInclusive;

use alacritty_terminal::vte::ansi::CursorShape;
use gpui::{
    App, ClickEvent, Context, Div, Entity, IntoElement, ParentElement, Styled, Subscription,
    Window, div, prelude::*, px,
};

use super::SettingsView;
use super::dropdown::{List, apply};
use crate::field::{Field, FieldEvent};
use crate::restore;
use crate::settings::{self, AcceptKey, COLUMNS, ROWS, Settings};

/// A field for one of the numbers.
pub(super) struct Number {
    field: Entity<Field>,
    range: RangeInclusive<f32>,
    of: fn(&mut Settings) -> &mut f32,
    _changes: Subscription,
}

impl Number {
    fn read(&self, cx: &App) -> Option<f32> {
        let number: u16 = self.field.read(cx).text().trim().parse().ok()?;
        Some(f32::from(number)).filter(|number| self.range.contains(number))
    }
}

impl SettingsView {
    pub(super) fn size_fields(cx: &mut Context<Self>) -> [Number; 2] {
        let number =
            |index: usize, range, of: fn(&mut Settings) -> &mut f32, cx: &mut Context<Self>| {
                let text = of(&mut settings::current(cx)).to_string();
                let palette = settings::palette(cx);
                let field = cx.new(|cx| Field::new(text, "", palette, cx));
                let changes = cx.subscribe(&field, move |view, _, _: &FieldEvent, cx| {
                    // Half of a number is often one too small to use.
                    if let Some(number) = view.numbers[index].read(cx) {
                        apply(cx, |settings| *of(settings) = number);
                    }
                    cx.notify();
                });
                Number {
                    field,
                    range,
                    of,
                    _changes: changes,
                }
            };
        [
            number(0, COLUMNS, |settings| &mut settings.columns, cx),
            number(1, ROWS, |settings| &mut settings.rows, cx),
        ]
    }

    /// Shows what the settings say, except in a field that is being typed in.
    pub(super) fn refresh_fields(&self, window: &Window, cx: &mut Context<Self>) {
        let mut current = settings::current(cx);
        for number in &self.numbers {
            let value = *(number.of)(&mut current);
            let is_same = number.read(cx) == Some(value);
            let palette = self.palette.clone();
            number.field.update(cx, |field, cx| {
                if !is_same && !field.focus_handle().is_focused(window) {
                    field.set_text(value.to_string());
                }
                field.set_palette(palette, cx);
            });
        }
    }

    pub(super) fn text_section(
        &self,
        chosen: &Settings,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let font = self.dropdown(List::Font, self.font_names(chosen), window, cx);
        let weight = self.dropdown(List::Weight, self.weights(chosen), window, cx);
        let size = self.stepper(
            ["smaller", "larger"],
            chosen.font_size.to_string(),
            |settings, steps| settings.resize_text(steps),
            window,
        );
        let spacing = self.stepper(
            ["closer", "apart"],
            format!("{:.1}", chosen.line_height),
            |settings, steps| settings.space_lines(steps / 10.0),
            window,
        );
        self.section("Text")
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap_4()
                    .child(self.labeled("Font", font).flex_1().min_w(px(150.0)))
                    .child(self.labeled("Weight", weight).w(px(104.0)))
                    .child(self.labeled("Size", size))
                    .child(self.labeled("Line height", spacing)),
            )
            .child(self.row(
                "Keep text readable where it nearly matches the background",
                self.switch("minimum-contrast", chosen.minimum_contrast, |_, cx| {
                    apply(cx, |it| it.minimum_contrast = !it.minimum_contrast);
                }),
            ))
    }

    fn labeled(&self, label: &'static str, control: impl IntoElement) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(self.color(self.palette.subtle))
                    .child(label),
            )
            .child(control)
    }

    /// A value with a button on either side to change it.
    fn stepper(
        &self,
        [less, more]: [&'static str; 2],
        value: String,
        change: fn(&mut Settings, f32),
        window: &Window,
    ) -> impl IntoElement + use<> {
        let step = |steps: f32| {
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                apply(cx, |settings| change(settings, steps));
            }
        };
        div()
            .flex()
            .items_center()
            .h(px(28.0))
            .gap_1()
            .child(self.button(less, "−", window).on_click(step(-1.0)))
            .child(div().min_w(px(30.0)).text_center().child(value))
            .child(self.button(more, "+", window).on_click(step(1.0)))
    }

    pub(super) fn prompt_section(&self, chosen: &Settings, window: &Window) -> Div {
        let shapes = [
            ("Block", CursorShape::Block),
            ("Bar", CursorShape::Beam),
            ("Underline", CursorShape::Underline),
        ];
        let shapes = shapes.map(|(name, shape)| {
            self.choice("cursor", name, shape == chosen.cursor, window)
                .on_click(move |_, _, cx| apply(cx, |settings| settings.cursor = shape))
        });
        let accept_keys = AcceptKey::ALL.map(|key| {
            self.choice("accept", key.label(), key == chosen.accept_key, window)
                .on_click(move |_, _, cx| apply(cx, |settings| settings.accept_key = key))
        });
        self.section("Prompt")
            .child(self.row(
                "Keep it at the bottom while output scrolls",
                self.switch("pinned-prompt", chosen.pinned_prompt, |_, cx| {
                    apply(cx, |it| it.pinned_prompt = !it.pinned_prompt);
                }),
            ))
            .child(self.row(
                "Remember commands, and list them for the up arrow",
                self.switch("history", chosen.history, |_, cx| {
                    apply(cx, |it| it.history = !it.history);
                }),
            ))
            .when(chosen.history, |section| {
                section.child(self.row(
                    "Suggest one of them while typing",
                    self.switch("suggestions", chosen.suggestions, |_, cx| {
                        apply(cx, |it| it.suggestions = !it.suggestions);
                    }),
                ))
            })
            .when(chosen.history && chosen.suggestions, |section| {
                let hint = self.switch("suggestion-hint-shows", chosen.suggestion_hint, |_, cx| {
                    apply(cx, |it| it.suggestion_hint = !it.suggestion_hint);
                });
                let keys = div().flex().gap_5().children(accept_keys);
                section
                    .child(self.row("Accept it with", keys).pl_4())
                    .child(self.row("Show that key beside it", hint).pl_4())
            })
            .child(self.row(
                "Color commands, flags and arguments while typing",
                self.switch("color-input", chosen.color_input, |_, cx| {
                    apply(cx, |it| it.color_input = !it.color_input);
                }),
            ))
            .child(self.row("Cursor", div().flex().gap_5().children(shapes)))
            .child(self.row(
                "Blinking cursor",
                self.switch("blink", chosen.blink, |_, cx| {
                    apply(cx, |settings| settings.blink = !settings.blink);
                }),
            ))
    }

    pub(super) fn window_section(&self, chosen: &Settings, cx: &mut Context<Self>) -> Div {
        let numbers = chosen.custom_size.then(|| {
            let labels = ["Columns", "Rows"].into_iter().zip(&self.numbers);
            let rows = labels.map(|(label, number)| {
                let border = if number.read(cx).is_some() {
                    self.palette.faint()
                } else {
                    self.color(self.palette.ansi[1])
                };
                let field = div()
                    .debug_selector(move || label.into())
                    .w(px(64.0))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(border)
                    .child(number.field.clone());
                self.row(label, field).pl_4()
            });
            rows.collect::<Vec<_>>()
        });
        self.section("Window")
            .child(self.row(
                "Bring back windows, tabs and what they showed",
                self.switch("restore", chosen.restore, |_, cx| {
                    apply(cx, |settings| settings.restore = !settings.restore);
                    if !settings::current(cx).restore {
                        restore::forget(cx);
                    }
                }),
            ))
            .child(self.row(
                "Open at a size of your own",
                self.switch("custom-size", chosen.custom_size, |_, cx| {
                    apply(cx, |settings| settings.custom_size = !settings.custom_size);
                }),
            ))
            .children(numbers.into_iter().flatten())
            .child(self.row("Opacity", self.slider(chosen, cx)))
            // GNOME has no way to ask for it.
            .when(cfg!(target_os = "macos"), |section| {
                section.child(self.row(
                    "Blur what shows through",
                    self.switch("blur", chosen.blur, |_, cx| {
                        apply(cx, |settings| settings.blur = !settings.blur);
                    }),
                ))
            })
    }
}
