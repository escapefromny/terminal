//! Editing the line at the prompt as in any text field, with the shell doing the work.

use gpui::{Context, KeyDownEvent, Keystroke, Window};

use super::{Cut, SelectInput, TerminalView};
use crate::keys::{self, KeyStyle};
use crate::screen::extend::Reach;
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

    /// Handles Ctrl-A and Ctrl-X as other programs on a PC do, returning whether it was one with
    /// something to do. Otherwise they are the shell's or the running program's.
    pub(super) fn edit_as_pc(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let is = |letter| keys::is_edit(&event.keystroke, letter, KeyStyle::NATIVE);
        if is("a") {
            let is_ours = self.session.screen.lock().select_input();
            if is_ours {
                cx.notify();
            }
            return is_ours;
        }
        let is_ours = is("x") && self.session.screen.lock().has_selected_input();
        if is_ours {
            self.cut_selected(cx);
        }
        is_ours
    }

    /// Handles a key that selects text, returning whether it was one. At a prompt they never go to
    /// the shell, which takes most of them for text.
    pub(super) fn select_by_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some((reach, forward)) = selecting(&event.keystroke) else {
            return false;
        };
        let keys = {
            let mut screen = self.session.screen.lock();
            let Some(keys) = screen.extend_input(reach, forward) else {
                return false;
            };
            keys
        };
        // Not as typed text, which would let go of the selection.
        self.session.write(keys);
        self.restart_blink();
        cx.notify();
        true
    }

    /// Puts the cursor where the prompt was clicked, returning whether it was.
    pub(super) fn click_input(&mut self, spot: Spot, cx: &mut Context<Self>) -> bool {
        let keys = self.session.screen.lock().move_cursor(spot);
        let is_ours = keys.is_some();
        self.type_bytes(keys.unwrap_or_default(), cx);
        is_ours
    }

    pub(super) fn cut(&mut self, _: &Cut, _: &mut Window, cx: &mut Context<Self>) {
        self.cut_selected(cx);
    }

    fn cut_selected(&mut self, cx: &mut Context<Self>) {
        if self.copy_selection(cx) {
            let keys = self.erase_selected();
            self.type_bytes(keys, cx);
        }
    }

    pub(super) fn select_input(&mut self, _: &SelectInput, _: &mut Window, cx: &mut Context<Self>) {
        self.with_screen(|screen| _ = screen.select_input(), cx);
    }
}

/// How far a key moves the end of the selection, and whether that is forward.
fn selecting(keystroke: &Keystroke) -> Option<(Reach, bool)> {
    let modifiers = keystroke.modifiers;
    let (word, line) = if cfg!(target_os = "macos") {
        (modifiers.alt, modifiers.platform)
    } else {
        (modifiers.control, false)
    };
    let sideways = match (word, line) {
        (_, true) => Reach::End,
        (true, false) => Reach::Word,
        (false, false) => Reach::Character,
    };
    match keystroke.key.as_str() {
        _ if !modifiers.shift => None,
        "left" => Some((sideways, false)),
        "right" => Some((sideways, true)),
        "up" => Some((Reach::End, false)),
        "down" => Some((Reach::End, true)),
        _ => None,
    }
}
