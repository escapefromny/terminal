//! Blinking the cursor.

use std::time::{Duration, Instant};

use gpui::{Context, Task};

use super::TerminalView;

/// How long the cursor shows, and then doesn't.
const HALF: Duration = Duration::from_millis(530);

#[derive(Default)]
pub(super) struct Blink {
    /// When the cursor last started over.
    since: Option<Instant>,
    /// Draws again when the cursor is due to change.
    next: Option<Task<()>>,
}

impl TerminalView {
    /// Shows the cursor for a full turn, as after typing, so it can be followed.
    pub(super) fn restart_blink(&mut self) {
        self.blink = Blink::default();
    }

    /// Whether the cursor shows right now. Asks to draw again when that changes.
    pub fn cursor_shows(&mut self, focused: bool, cx: &mut Context<Self>) -> bool {
        let blinks = focused && self.session.screen.lock().term.cursor_style().blinking;
        if !blinks {
            self.restart_blink();
            return true;
        }
        let now = cx.background_executor().now();
        let since = *self.blink.since.get_or_insert(now);
        let turns = now.duration_since(since).as_millis() / HALF.as_millis();
        if self.blink.next.is_none() {
            let due = HALF * (turns as u32 + 1);
            let timer = cx
                .background_executor()
                .timer(due.saturating_sub(now.duration_since(since)));
            self.blink.next = Some(cx.spawn(async move |view, cx| {
                timer.await;
                // Fails only if the terminal has closed in the meantime.
                let _ = view.update(cx, |view, cx| {
                    view.blink.next = None;
                    cx.notify();
                });
            }));
        }
        turns.is_multiple_of(2)
    }
}
