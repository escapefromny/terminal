//! Selecting, scrolling and mouse reports.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::TermMode;
use gpui::{
    Context, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollEvent, Window, px,
};

use super::{PADDING, TerminalView};
use crate::frame::BlockFrame;
use crate::mouse::{self, MouseAction};
use crate::screen::BlockId;
use crate::screen::selection::{Spot, Unit};
use crate::screen::spacing::Spacing;
use crate::session::SessionScreen;

/// Where a block was last drawn.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub id: BlockId,
    pub top: f32,
    pub height: f32,
    pub first_row: usize,
    pub spacing: Spacing,
}

impl From<&BlockFrame> for Placed {
    fn from(block: &BlockFrame) -> Self {
        Self {
            id: block.id,
            top: block.top,
            height: block.height,
            first_row: block.first_row,
            spacing: block.spacing,
        }
    }
}

/// What is at a position.
struct Hit {
    /// The nearest cell with something in it.
    spot: Spot,
    /// The block the position is really inside.
    block: Option<BlockId>,
    /// The nearest cell of the running program's own screen, by line and column, or `None` over
    /// what has scrolled out of it.
    program: Option<(usize, usize)>,
    /// Whether this is on the pinned command rather than what it covers.
    pinned: bool,
}

impl TerminalView {
    /// Finds what is at a position, either on the pinned command or as if it weren't there.
    fn hit(&self, position: Point<Pixels>, with_pinned: bool) -> Option<Hit> {
        let layout = self.layout?;
        let columns = self.session.size().columns;
        let x = (position.x - layout.bounds.left() - PADDING) / layout.cell.width;
        let y = f32::from(position.y - layout.bounds.top());
        let row_height = f32::from(layout.cell.height);
        let column = (x.max(0.0) as usize).min(columns - 1);

        let live = self.prompt.as_ref().or(self.placed.last())?;
        let above = |it: &&Placed| y < it.top + it.height;
        let pinned = self.pinned.as_ref().filter(|_| with_pinned).filter(above);
        // It is over the end of any block that reaches under it.
        let prompt = self.prompt.as_ref().filter(|it| y >= it.top);
        let placed = pinned.or(prompt).or_else(|| self.placed.iter().find(above));
        let nearest = placed.unwrap_or(live);
        let row_in = |block: &Placed| block.spacing.row_at(y - block.top, row_height);
        let last = nearest.spacing.rows.saturating_sub(1);
        let shown = nearest.first_row + row_in(nearest).unwrap_or(0).min(last);

        let screen = self.session.screen.lock();
        let block = screen.block_by_id(nearest.id);
        let spot = Spot {
            block: nearest.id,
            row: block.map_or(shown, |block| block.row_at(shown)),
            column,
            right_half: x >= columns as f32 || (x > 0.0 && x.fract() >= 0.5),
        };
        let grid = screen.term.grid();
        let is_live = screen
            .block_by_id(live.id)
            .is_some_and(|block| std::ptr::eq(block.grid, grid));
        // A filter may have moved the program's rows together.
        let row = row_in(live).zip(screen.block_by_id(live.id));
        let row = row.map_or(-1, |(row, block)| block.row_at(row) as i64);
        let line = row - grid.history_size() as i64;
        let program = (is_live && line >= 0 && pinned.is_none())
            .then(|| ((line as usize).min(grid.screen_lines() - 1), column));
        Some(Hit {
            spot,
            block: placed.filter(|it| y >= it.top).map(|it| it.id),
            program,
            pinned: pinned.is_some(),
        })
    }

    /// Reports a mouse action if the program wants it. Holding shift keeps the mouse for us.
    fn report(&self, action: MouseAction, cell: Option<(usize, usize)>, mods: Modifiers) -> bool {
        let Some((line, column)) = cell.filter(|_| !mods.shift) else {
            return false;
        };
        let report = mouse::encode(action, column, line, mods, self.mode());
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
        self.close_recall(cx);
        let Some(hit) = self.hit(event.position, true) else {
            return;
        };
        let action = MouseAction::Press(event.button);
        if self.report(action, hit.program, event.modifiers) {
            self.reported_press = Some(event.button);
            return;
        }
        let control_click = cfg!(target_os = "macos") && event.modifiers.control;
        if event.button == MouseButton::Right
            || (event.button == MouseButton::Left && control_click)
        {
            self.menu_at(&hit, event.position, window, cx);
            return;
        }
        if event.button != MouseButton::Left {
            return;
        }

        let mut screen = self.session.screen.lock();
        if event.modifiers.shift && screen.selected().is_some() {
            screen.extend_selection(hit.spot);
        } else {
            self.click_block = screen.selected_block().map(|block| block.id);
            let unit = match event.click_count {
                0 | 1 => Unit::Character,
                2 => Unit::Word,
                _ => Unit::Line,
            };
            // The prompt itself isn't part of the line for this.
            if unit != Unit::Line || !screen.is_input(hit.spot) || !screen.select_input() {
                screen.select(unit, hit.spot);
            }
        }
        drop(screen);
        self.selecting = true;
        self.pressed_pinned = hit.pinned;
        cx.notify();
    }

    /// Opens the menu for the block that was hit, picking it so it is clear which one that is.
    fn menu_at(
        &mut self,
        hit: &Hit,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut screen = self.session.screen.lock();
        if screen.is_full_screen() {
            return;
        }
        let block = hit.block.unwrap_or(hit.spot.block);
        // Selected text stays, since copying it is what the menu may be for.
        if screen.selected().is_none() {
            screen.select_block(block);
        }
        drop(screen);
        // Otherwise the click's default handling gives the terminal the focus back.
        window.prevent_default();
        self.open_menu(block, position, window, cx);
    }

    /// The block under the mouse, wherever it has scrolled to since.
    pub(super) fn hovered_block(&self) -> Option<BlockId> {
        self.hit(self.mouse?, true)?.block
    }

    /// Keeps track of the mouse, including over what floats above the terminal.
    pub fn track_mouse(&mut self, position: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let bounds = self.layout.map(|layout| layout.bounds);
        self.mouse = position.filter(|at| bounds.is_some_and(|bounds| bounds.contains(at)));
        self.approach_scrollbar(cx);
        let hovered = self.hovered_block();
        if self.hovered != hovered {
            self.hovered = hovered;
            cx.notify();
        }
    }

    /// Whether the mouse is below what is in view. The prompt counts too while there is more to see
    /// above it.
    fn is_past_the_end(&self, y: Pixels, screen: &SessionScreen) -> bool {
        let Some(layout) = self.layout else {
            return false;
        };
        let end = if screen.is_at_bottom() {
            layout.bounds.size.height
        } else {
            px(self.room())
        };
        y > layout.bounds.top() + end
    }

    /// The height of the part that scrolls.
    pub(super) fn room(&self) -> f32 {
        let height = self.layout.map_or(0.0, |it| it.bounds.size.height.into());
        self.prompt.map_or(height, |prompt| prompt.top.max(0.0))
    }

    pub fn mouse_move(&mut self, event: &MouseMoveEvent, hovered: bool, cx: &mut Context<Self>) {
        self.track_mouse(Some(event.position), cx);
        if self.selecting {
            // Dragging past an edge pulls more into view.
            if let Some(layout) = self.layout {
                let row = f32::from(layout.cell.height);
                // The pinned command counts as an edge, since what it covers is out of view too.
                let covered = self.pinned.filter(|_| !self.pressed_pinned);
                let covered = covered.map_or(0.0, |it| it.top + it.height);
                let mut screen = self.session.screen.lock();
                if event.position.y < layout.bounds.top() + px(covered) {
                    screen.scroll_by(-row);
                } else if self.is_past_the_end(event.position.y, &screen) {
                    screen.scroll_by(row);
                }
            }
            if let Some(hit) = self.hit(event.position, self.pressed_pinned) {
                self.session.screen.lock().extend_selection(hit.spot);
            }
            cx.notify();
        } else if hovered
            && let Some(hit) = self.hit(event.position, true)
            && self.reported_cell != hit.program
        {
            self.reported_cell = hit.program;
            let action = MouseAction::Move(event.pressed_button);
            self.report(action, hit.program, event.modifiers);
        }
    }

    pub fn mouse_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        let hit = self.hit(event.position, !self.selecting || self.pressed_pinned);
        if !self.selecting {
            // One that went down elsewhere, such as in another pane, is none of its business.
            if self
                .reported_press
                .take_if(|it| *it == event.button)
                .is_none()
            {
                return;
            }
            let program = hit.and_then(|hit| hit.program);
            self.report(MouseAction::Release(event.button), program, event.modifiers);
            return;
        }
        if event.button != MouseButton::Left {
            return;
        }
        self.selecting = false;
        let previous = self.click_block.take();
        let mut screen = self.session.screen.lock();
        let selected = screen.selected().is_some();
        if !selected {
            screen.deselect();
        }
        drop(screen);
        // A click that selected no text puts the cursor there, or picks the block, or lets go of it.
        if !selected
            && let Some((id, spot)) = hit.and_then(|hit| Some((hit.block?, hit.spot)))
            && !self.click_input(spot, cx)
            && previous != Some(id)
        {
            self.session.screen.lock().toggle_block(id);
        }
        cx.notify();
    }

    pub fn scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let (Some(layout), Some(hit)) = (self.layout, self.hit(event.position, true)) else {
            return;
        };
        let distance = event.delta.pixel_delta(layout.cell.height).y;
        let mode = self.mode();
        let reports = mode.intersects(TermMode::MOUSE_MODE) && hit.program.is_some();
        let pages = mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL);
        if event.modifiers.shift || !(reports || pages) {
            if distance != px(0.0) {
                self.with_screen(|screen| screen.scroll_by(-f32::from(distance)), cx);
                self.show_scrollbar(cx);
            }
            return;
        }

        // Programs scroll by whole lines.
        let total = self.scroll_remainder + distance / layout.cell.height;
        self.scroll_remainder = total.fract();
        let (up, lines) = (total > 0.0, total.abs() as usize);
        if reports {
            let action = if up {
                MouseAction::WheelUp
            } else {
                MouseAction::WheelDown
            };
            for _ in 0..lines {
                self.report(action, hit.program, event.modifiers);
            }
        } else {
            // Pagers have no scrollback of ours to show, so scroll them with arrow keys.
            let arrow: &[u8] = match (mode.contains(TermMode::APP_CURSOR), up) {
                (true, true) => b"\x1bOA",
                (true, false) => b"\x1bOB",
                (false, true) => b"\x1b[A",
                (false, false) => b"\x1b[B",
            };
            self.session.write(arrow.repeat(lines));
        }
    }
}
