//! Copying and pasting.

use gpui::{ClipboardItem, Context, Window};

use super::{Paste, TerminalView};
use crate::keys;
use crate::screen::Block;

impl TerminalView {
    /// Copies the selected text or block, returning whether there was anything to copy.
    pub(super) fn copy_selection(&self, cx: &mut Context<Self>) -> bool {
        let screen = self.session.screen.lock();
        let text = screen
            .selected_text()
            .or_else(|| screen.selected_block().map(|block| block.text()));
        drop(screen);
        Self::copy_text(text, cx)
    }

    fn copy_text(text: Option<String>, cx: &mut Context<Self>) -> bool {
        let text = text.filter(|text| !text.is_empty());
        let copied = text.is_some();
        if let Some(text) = text {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        copied
    }

    pub(super) fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|item| item.text());
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            self.type_bytes(keys::encode_paste(&text, self.mode()), cx);
        }
    }

    pub(super) fn copy_block(
        &self,
        text: impl Fn(Block) -> Option<String>,
        cx: &mut Context<Self>,
    ) {
        let screen = self.session.screen.lock();
        let text = screen.selected_block().and_then(text);
        drop(screen);
        Self::copy_text(text, cx);
    }
}
