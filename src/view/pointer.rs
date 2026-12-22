//! Selecting, scrolling and mouse reports.

use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Point as GridPoint, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::{TermMode, viewport_to_point};
use gpui::{
    Context, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollEvent, Window,
};

use super::TerminalView;
use crate::mouse::{self, MouseAction};

impl TerminalView {
    /// The visible cell nearest a position, and which half of it.
    fn cell_at(&self, position: Point<Pixels>) -> Option<(GridPoint<usize>, Side)> {
        let layout = self.layout?;
        let size = self.session.size();
        let x = (position.x - layout.origin.x) / layout.cell.width;
        let y = (position.y - layout.origin.y) / layout.cell.height;
        let column = x.max(0.0) as usize;
        let side = if column >= size.columns || (x > 0.0 && x.fract() >= 0.5) {
            Side::Right
        } else {
            Side::Left
        };
        let cell = GridPoint::new(
            (y.max(0.0) as usize).min(size.lines - 1),
            Column(column.min(size.columns - 1)),
        );
        Some((cell, side))
    }

    /// Reports a mouse action if the program wants it. Holding shift keeps the mouse for us.
    fn report(&self, action: MouseAction, cell: GridPoint<usize>, mods: Modifiers) -> bool {
        if mods.shift {
            return false;
        }
        let report = mouse::encode(action, cell.column.0, cell.line, mods, self.mode());
        let reported = report.is_some();
        if let Some(report) = report {
            self.session.write(report);
        }
        reported
    }

    pub fn mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        let Some((cell, side)) = self.cell_at(event.position) else {
            return;
        };
        let action = MouseAction::Press(event.button);
        if self.report(action, cell, event.modifiers) || event.button != MouseButton::Left {
            return;
        }

        let mut term = self.session.term.lock();
        let point = viewport_to_point(term.grid().display_offset(), cell);
        match &mut term.selection {
            Some(selection) if event.modifiers.shift => selection.update(point, side),
            selection => {
                let kind = match event.click_count {
                    0 | 1 => SelectionType::Simple,
                    2 => SelectionType::Semantic,
                    _ => SelectionType::Lines,
                };
                *selection = Some(Selection::new(kind, point, side));
            }
        }
        drop(term);
        self.selecting = true;
        cx.notify();
    }

    pub fn mouse_move(&mut self, event: &MouseMoveEvent, hovered: bool, cx: &mut Context<Self>) {
        let Some((cell, side)) = self.cell_at(event.position) else {
            return;
        };
        if self.selecting {
            let mut term = self.session.term.lock();
            // Dragging past an edge pulls more lines into view.
            if let Some(layout) = self.layout {
                let bottom = layout.origin.y + layout.cell.height * term.screen_lines() as f32;
                if event.position.y < layout.origin.y {
                    term.scroll_display(Scroll::Delta(1));
                } else if event.position.y > bottom {
                    term.scroll_display(Scroll::Delta(-1));
                }
            }
            let point = viewport_to_point(term.grid().display_offset(), cell);
            if let Some(selection) = &mut term.selection {
                selection.update(point, side);
            }
            drop(term);
            cx.notify();
        } else if hovered && self.reported_cell != Some(cell) {
            self.reported_cell = Some(cell);
            self.report(
                MouseAction::Move(event.pressed_button),
                cell,
                event.modifiers,
            );
        }
    }

    pub fn mouse_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if self.selecting {
            if event.button == MouseButton::Left {
                self.selecting = false;
                let mut term = self.session.term.lock();
                if term.selection.as_ref().is_some_and(Selection::is_empty) {
                    term.selection = None;
                }
                drop(term);
                cx.notify();
            }
        } else if let Some((cell, _)) = self.cell_at(event.position) {
            self.report(MouseAction::Release(event.button), cell, event.modifiers);
        }
    }

    pub fn scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let (Some(layout), Some((cell, _))) = (self.layout, self.cell_at(event.position)) else {
            return;
        };
        let delta = event.delta.pixel_delta(layout.cell.height).y / layout.cell.height;
        let total = self.scroll_remainder + delta;
        let lines = total.trunc();
        self.scroll_remainder = total - lines;
        let lines = lines as i32;
        if lines == 0 {
            return;
        }

        let (up, mode) = (lines > 0, self.mode());
        let action = if up {
            MouseAction::WheelUp
        } else {
            MouseAction::WheelDown
        };
        if self.report(action, cell, event.modifiers) {
            for _ in 1..lines.abs() {
                self.report(action, cell, event.modifiers);
            }
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL)
            && !event.modifiers.shift
        {
            // Pagers have no scrollback of ours to show, so scroll them with arrow keys.
            let arrow: &[u8] = match (mode.contains(TermMode::APP_CURSOR), up) {
                (true, true) => b"\x1bOA",
                (true, false) => b"\x1bOB",
                (false, true) => b"\x1b[A",
                (false, false) => b"\x1b[B",
            };
            self.session
                .write(arrow.repeat(lines.unsigned_abs() as usize));
        } else {
            self.scroll_by(Scroll::Delta(lines), cx);
        }
    }
}
