//! The dialog for a question, for desktops where the system has none to offer.

use std::sync::Arc;

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, Hsla, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, PromptButton, PromptResponse, Render, SharedString,
    Styled, Window, div, prelude::*, px,
};

use crate::palette::Palette;
use crate::settings;
use crate::window_frame::WindowFrame;

/// Asks every question with our own dialog from now on.
pub fn install(cx: &mut App) {
    cx.set_prompt_builder(|_, message, detail, buttons, handle, window, cx| {
        let dialog = cx.new(|cx| Dialog {
            message: message.to_owned().into(),
            detail: detail.map(|detail| detail.to_owned().into()),
            buttons: buttons.to_vec(),
            chosen: 0,
            focus_handle: cx.focus_handle(),
            palette: settings::palette(cx),
        });
        handle.with_view(dialog, window, cx)
    });
}

struct Dialog {
    message: SharedString,
    detail: Option<SharedString>,
    buttons: Vec<PromptButton>,
    /// The button that Enter presses.
    chosen: usize,
    focus_handle: FocusHandle,
    palette: Arc<Palette>,
}

impl EventEmitter<PromptResponse> for Dialog {}

impl Focusable for Dialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Dialog {
    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let count = self.buttons.len();
        let back = event.keystroke.modifiers.shift;
        match event.keystroke.key.as_str() {
            "enter" | "space" => cx.emit(PromptResponse(self.chosen)),
            "escape" => {
                // A question with a single answer has no other way out.
                let cancel = self.buttons.iter().position(PromptButton::is_cancel);
                if let Some(index) = cancel.or((count == 1).then_some(0)) {
                    cx.emit(PromptResponse(index));
                }
            }
            "left" => self.chosen = (self.chosen + count - 1) % count,
            "tab" if back => self.chosen = (self.chosen + count - 1) % count,
            "right" | "tab" => self.chosen = (self.chosen + 1) % count,
            _ => return,
        }
        cx.notify();
    }

    fn button(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = &self.palette;
        let chosen = index == self.chosen;
        let (text, background) = if chosen {
            (palette.accent.text_on(), palette.accent)
        } else {
            (palette.text, palette.selection)
        };
        let background = Hsla::from(background);
        div()
            .id(index)
            .debug_selector(|| format!("answer-{index}"))
            .flex()
            .items_center()
            .justify_center()
            .min_w(px(84.0))
            .h(px(28.0))
            .px_3()
            .rounded_md()
            .bg(background)
            .hover(move |style| style.bg(background.opacity(0.8)))
            .text_color(Hsla::from(text))
            .child(self.buttons[index].label().clone())
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(PromptResponse(index));
            }))
    }
}

impl Render for Dialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = WindowFrame::of(window);
        let (margins, corners) = (frame.margins(), frame.corners());
        // The first button is the one to act on, and goes last, as GNOME and the Mac have it.
        let buttons: Vec<_> = (0..self.buttons.len())
            .rev()
            .map(|index| self.button(index, cx).into_any_element())
            .collect();
        let palette = &self.palette;
        let panel = div()
            .debug_selector(|| "dialog".into())
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::key_down))
            .flex()
            .flex_col()
            .gap_3()
            .min_w(px(280.0))
            .max_w(px(460.0))
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(Hsla::from(palette.outline))
            .bg(Hsla::from(palette.panel))
            .shadow_lg()
            .text_size(px(13.0))
            .text_color(Hsla::from(palette.subtle))
            .child(
                div()
                    .text_size(px(15.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Hsla::from(palette.text))
                    .child(self.message.clone()),
            )
            .children(self.detail.clone().map(|detail| div().child(detail)))
            .child(div().flex().justify_end().gap_2().pt_1().children(buttons));
        // Only the window is dimmed, not the shadow around it.
        div()
            .size_full()
            .pt(margins.top)
            .pr(margins.right)
            .pb(margins.bottom)
            .pl(margins.left)
            .child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_tl(corners.top_left)
                    .rounded_tr(corners.top_right)
                    .rounded_br(corners.bottom_right)
                    .rounded_bl(corners.bottom_left)
                    .bg(gpui::black().opacity(0.45))
                    .occlude()
                    .cursor_default()
                    // Otherwise a click beside the dialog takes the keyboard away from it.
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .child(panel),
            )
    }
}
