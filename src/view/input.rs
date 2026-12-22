//! Editing the line at the prompt as in any text field, with the shell doing the work.

use gpui::{Context, KeyDownEvent, Window};

use super::{Cut, SelectInput, TerminalView};
use crate::screen::selection::Spot;

impl TerminalView {
    /// Types text, in place of any that is selected at the prompt.
    pub fn type_text(&mut self, text: Vec<u8>, cx: &mut Context<Self>) {
        self.close_recall(cx);
        let mut keys = self.erase_selected();
        keys.extend(text);
        self.type_bytes(keys, cx);
    }

    fn erase_selected(&mut self) -> Vec<u8> {
        let mut screen = self.session.screen.lock();
        screen.erase_selected().unwrap_or_default()
    }

    /// Handles a key that does something else while text at the prompt is selected, returning
    /// whether it was one.
    pub(super) fn edit_selected(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let keys = {
            let mut screen = self.session.screen.lock();
            let plain = !event.keystroke.modifiers.modified();
            match event.keystroke.key.as_str() {
                "backspace" | "delete" => screen.erase_selected(),
                "left" if plain => screen.collapse_selected(false),
                "right" if plain => screen.collapse_selected(true),
                _ => None,
            }
        };
        let is_ours = keys.is_some();
        self.type_bytes(keys.unwrap_or_default(), cx);
        if is_ours {
            cx.notify();
        }
        is_ours
    }

    /// Puts the cursor where the prompt was clicked, returning whether it was.
    pub(super) fn click_input(&mut self, spot: Spot, cx: &mut Context<Self>) -> bool {
        let keys = self.session.screen.lock().move_cursor(spot);
        let is_ours = keys.is_some();
        self.type_bytes(keys.unwrap_or_default(), cx);
        is_ours
    }

    pub(super) fn cut(&mut self, _: &Cut, _: &mut Window, cx: &mut Context<Self>) {
        if self.copy_selection(cx) {
            let keys = self.erase_selected();
            self.type_bytes(keys, cx);
        }
    }

    pub(super) fn select_input(&mut self, _: &SelectInput, _: &mut Window, cx: &mut Context<Self>) {
        self.with_screen(|screen| _ = screen.select_input(), cx);
    }
}
