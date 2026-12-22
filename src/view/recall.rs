//! The list of earlier commands that opens over the prompt.
//!
//! The one that is picked is put in the shell's own line, in place of what was there, so running or
//! changing it from there is up to the shell as always.

use alacritty_terminal::term::TermMode;
use gpui::{
    Context, Hsla, IntoElement, KeyDownEvent, MouseButton, ParentElement, SharedString, Styled,
    Window, div, prelude::*, px,
};

use super::TerminalView;
use crate::history::{self, Entry};
use crate::keys;
use crate::settings;

/// Most commands to show at once.
const SHOWN: usize = 9;
const ROW: f32 = 28.0;
const FOOTER: f32 = 30.0;

pub(super) struct Recall {
    /// Oldest first, as the newest are closest to the prompt.
    entries: Vec<Entry>,
    chosen: usize,
    /// The first that shows.
    first: usize,
    /// What was typed before the list opened.
    typed: String,
    /// What is in the shell's line now. The screen can be a moment behind.
    line: String,
}

impl Recall {
    fn choose(&mut self, index: usize) {
        self.chosen = index;
        let last = self.first + SHOWN - 1;
        self.first = self.first.min(index) + index.saturating_sub(last);
    }
}

impl TerminalView {
    /// Handles a key for the list, or the one that opens it, returning whether it was one.
    pub(super) fn recall_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let plain = !event.keystroke.modifiers.modified();
        let key = event.keystroke.key.as_str();
        let Some(recall) = &self.recall else {
            return plain && key == "up" && self.open_recall(cx);
        };
        let chosen = recall.chosen;
        match key {
            "up" if plain => self.recall_entry(chosen.saturating_sub(1), cx),
            "down" if plain && chosen + 1 < recall.entries.len() => {
                self.recall_entry(chosen + 1, cx)
            }
            "down" | "escape" if plain => {
                // Past the newest is what was being typed.
                let typed = recall.typed.clone();
                self.replace_line(&typed, cx);
                self.recall = None;
            }
            // Anything else is for the shell, which has the command by now.
            _ => {
                self.close_recall(cx);
                return false;
            }
        }
        cx.notify();
        true
    }

    /// Opens the list of commands that start with what is typed, if there are any.
    fn open_recall(&mut self, cx: &mut Context<Self>) -> bool {
        if !settings::current(cx).history {
            return false;
        }
        let typed = {
            let screen = self.session.screen.lock();
            screen.typed().filter(|_| screen.is_one_line())
        };
        let Some(typed) = typed else {
            return false;
        };
        let mut entries = history::matching(&typed, cx);
        if !self.mode().contains(TermMode::BRACKETED_PASTE) {
            // Without it the shell would run each line as it arrives.
            entries.retain(|entry| !entry.command.contains('\n'));
        }
        // It would seem that nothing happened.
        entries.retain(|entry| entry.command != typed);
        if entries.is_empty() {
            return false;
        }
        let newest = entries.len() - 1;
        self.recall = Some(Recall {
            first: entries.len().saturating_sub(SHOWN),
            chosen: newest,
            entries,
            line: typed.clone(),
            typed,
        });
        let to_end = {
            let mut screen = self.session.screen.lock();
            screen.deselect();
            screen.move_to_end()
        };
        self.type_bytes(to_end.unwrap_or_default(), cx);
        self.recall_entry(newest, cx);
        true
    }

    fn recall_entry(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(recall) = &mut self.recall else {
            return;
        };
        recall.choose(index);
        let command = recall.entries[index].command.clone();
        self.replace_line(&command, cx);
    }

    /// Puts something else in the shell's line. The cursor is at its end.
    fn replace_line(&mut self, text: &str, cx: &mut Context<Self>) {
        let mode = self.mode();
        let Some(recall) = &mut self.recall else {
            return;
        };
        if recall.line != text {
            let keys = keys::replace_line(&recall.line, text, mode);
            recall.line = text.to_owned();
            self.type_bytes(keys, cx);
        }
    }

    pub(super) fn close_recall(&mut self, cx: &mut Context<Self>) {
        if self.recall.take().is_some() {
            cx.notify();
        }
    }

    /// Remembers the commands that have started since the last time.
    pub(super) fn remember_commands(&mut self, cx: &mut Context<Self>) {
        let started = self.session.screen.lock().take_started();
        if settings::current(cx).history {
            for entry in started {
                history::record(entry, cx);
            }
        }
    }

    fn scroll_recall(&mut self, lines: f32, cx: &mut Context<Self>) {
        if let Some(recall) = &mut self.recall {
            let last = recall.entries.len().saturating_sub(SHOWN);
            let first = recall.first as f32 - lines;
            recall.first = (first.round().max(0.0) as usize).min(last);
            cx.notify();
        }
    }

    pub(super) fn render_recall(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let recall = self.recall.as_ref()?;
        let layout = self.layout?;
        let prompt = self.prompt.as_ref().or(self.placed.last())?;
        let view = f32::from(layout.bounds.size.height);
        // As many as there is room for, above the prompt or else below it.
        let below = view - prompt.top - prompt.height;
        let goes_above = prompt.top >= below;
        let room = prompt.top.max(below) - FOOTER - 2.0;
        let shown = SHOWN.min((room / ROW).max(1.0) as usize);
        // With less room than usual, keep the one that is chosen in view.
        let first = if shown == SHOWN {
            recall.first
        } else {
            (recall.chosen + 1).saturating_sub(shown)
        };
        let count = shown.min(recall.entries.len());
        let height = count as f32 * ROW + FOOTER + 2.0;
        let top = if goes_above {
            prompt.top - height
        } else {
            prompt.top + prompt.height
        };

        let lit = Hsla::from(self.palette.text).opacity(0.12);
        let (font, now) = (settings::font(cx), history::now());
        let entries = recall.entries.iter().enumerate().skip(first).take(shown);
        let rows: Vec<_> = entries
            .map(|(index, entry)| {
                let when = entry.time.map(|time| history::ago(time, now));
                // On one row, however many it has.
                let command = entry.command.replace('\n', " ⏎ ");
                div()
                    .id(("recall", index))
                    .debug_selector(move || format!("recall-{index}"))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_6()
                    .h(px(ROW))
                    .px(px(8.0))
                    .rounded_sm()
                    .cursor_pointer()
                    .when(index == recall.chosen, |row| row.bg(lit))
                    .hover(move |style| style.bg(lit))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font(font.clone())
                            .child(SharedString::from(command)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(12.0))
                            .text_color(self.color(self.palette.muted))
                            .children(when),
                    )
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.recall_entry(index, cx);
                        view.close_recall(cx);
                    }))
            })
            .collect();
        Some(
            div()
                .debug_selector(|| "recall".into())
                .occlude()
                .cursor_default()
                .absolute()
                .top(px(top))
                .left_0()
                .w_full()
                .h(px(height))
                .flex()
                .flex_col()
                .border_t_1()
                .border_b_1()
                .border_color(self.color(self.palette.outline))
                .bg(self.color(self.palette.panel))
                .text_size(px(13.0))
                .text_color(self.color(self.palette.text))
                .on_mouse_down(MouseButton::Left, |_, window: &mut Window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_scroll(cx.listener(|view, event: &gpui::ScrollEvent, _, cx| {
                    cx.stop_propagation();
                    let lines = event.delta.pixel_delta(px(ROW)).y / px(ROW);
                    view.scroll_recall(lines, cx);
                }))
                .child(div().px(px(8.0)).flex().flex_col().children(rows))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(FOOTER))
                        .px(px(16.0))
                        .text_size(px(12.0))
                        .text_color(self.color(self.palette.muted))
                        .child("↑ ↓ to look through    Enter to run    Esc to go back"),
                ),
        )
    }
}
