//! Ctrl-C, which copies when there is something to copy and interrupts otherwise.
//!
//! Copying lets go of the selection, so pressing it again interrupts. Holding it always
//! interrupts, for when a program needs stopping whatever is selected.

use std::time::Duration;

use gpui::{Context, KeyDownEvent, KeyUpEvent, Task, Window};

use super::TerminalView;
use crate::keys;

/// How long to hold Ctrl-C before it interrupts instead of only copying.
pub const HOLD: Duration = Duration::from_millis(500);

const INTERRUPT: u8 = 0x03;

/// A Ctrl-C that copied and hasn't been let go of. Dropping it means it won't interrupt.
pub(super) struct Held {
    _interrupt: Task<()>,
}

impl TerminalView {
    /// Returns whether this was a Ctrl-C to handle here. One that isn't is typed as usual, which
    /// interrupts.
    pub(super) fn control_c(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !keys::is_control_c(&event.keystroke) {
            self.held_c = None;
            return false;
        }
        if event.is_held && self.held_c.is_some() {
            // The timer decides. How soon keys repeat, or whether they do, is up to the system.
            return true;
        }
        self.held_c = None;
        if event.is_held || !self.copy_selection(cx) {
            return false;
        }

        self.session.screen.lock().deselect();
        cx.notify();
        let interrupt = cx.spawn_in(window, async move |view, cx| {
            cx.background_executor().timer(HOLD).await;
            // Fails only if the tab has closed.
            let _ = view.update_in(cx, |view, window, cx| {
                // The release goes elsewhere if focus does, so don't trust that it is still held.
                if view.has_focus(window) {
                    view.type_bytes(vec![INTERRUPT], cx);
                }
            });
        });
        self.held_c = Some(Held {
            _interrupt: interrupt,
        });
        true
    }

    pub(super) fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, _: &mut Context<Self>) {
        if event.keystroke.key == "c" {
            self.held_c = None;
        }
    }
}
