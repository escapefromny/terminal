//! Where tabs are. They share the strip equally until they would be too narrow to read, and then
//! the strip scrolls.

use gpui::{Bounds, Pixels, px};

pub const MAX_TAB_WIDTH: Pixels = px(220.0);
pub const MIN_TAB_WIDTH: Pixels = px(120.0);

/// The arrow over an end of the strip that has more tabs. Tabs scrolled into view stay clear of it.
pub const ARROW_WIDTH: Pixels = px(28.0);

/// Dragging a tab this close to an end of the strip scrolls it.
const SCROLL_EDGE: Pixels = px(32.0);
const SCROLL_PER_SECOND: f32 = 700.0;

/// Positions along the strip start from its first tab, not from what is visible.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TabStrip {
    /// The visible part, in the window.
    visible_left: Pixels,
    visible_width: Pixels,
    /// Zero, or negative once scrolled.
    scroll: Pixels,
    pub tab_width: Pixels,
    count: usize,
}

impl TabStrip {
    pub fn new(visible: Bounds<Pixels>, scroll: Pixels, count: usize) -> Self {
        let share = visible.size.width / count.max(1) as f32;
        Self {
            visible_left: visible.left(),
            visible_width: visible.size.width,
            scroll,
            tab_width: share.max(MIN_TAB_WIDTH),
            count,
        }
    }

    /// Converts a horizontal position in the window.
    pub fn position(&self, x: Pixels) -> Pixels {
        x - self.visible_left - self.scroll
    }

    pub fn slot_left(&self, slot: usize) -> Pixels {
        self.tab_width * slot as f32
    }

    /// The slot a tab belongs in when its left edge is here: the one it covers most of.
    pub fn slot_at(&self, left: Pixels) -> usize {
        let slot = (left / self.tab_width.max(px(1.0))).round().max(0.0) as usize;
        slot.min(self.count.saturating_sub(1))
    }

    /// Keeps a dragged tab's left edge inside the strip, and in view.
    pub fn confine(&self, left: Pixels) -> Pixels {
        let first = -self.scroll;
        let last = first + self.visible_width - self.tab_width;
        let end = self.slot_left(self.count.saturating_sub(1));
        left.min(last).min(end).max(first).max(px(0.0))
    }

    fn furthest_scroll(&self) -> Pixels {
        (self.visible_width - self.slot_left(self.count)).min(px(0.0))
    }

    fn clamp_scroll(&self, scroll: Pixels) -> Pixels {
        scroll.max(self.furthest_scroll()).min(px(0.0))
    }

    /// The least scrolling that shows a whole tab, clear of the arrows.
    pub fn scroll_to_show(&self, slot: usize) -> Pixels {
        let left = self.slot_left(slot) - ARROW_WIDTH;
        let right = self.slot_left(slot + 1) + ARROW_WIDTH;
        let scroll = if left + self.scroll < px(0.0) {
            -left
        } else if right + self.scroll > self.visible_width {
            self.visible_width - right
        } else {
            self.scroll
        };
        self.clamp_scroll(scroll)
    }

    /// The scroll after `seconds` of holding a dragged tab at this window position, or `None` if
    /// it isn't near an end that has more to show.
    pub fn scroll_while_dragging(&self, x: Pixels, seconds: f32) -> Option<Pixels> {
        let distance = px(SCROLL_PER_SECOND * seconds);
        let more = self.hidden();
        if more.left && x < self.visible_left + SCROLL_EDGE {
            Some(self.clamp_scroll(self.scroll + distance))
        } else if more.right && x > self.visible_left + self.visible_width - SCROLL_EDGE {
            Some(self.clamp_scroll(self.scroll - distance))
        } else {
            None
        }
    }

    /// The scroll after paging toward one end, keeping one tab from the last page.
    pub fn scroll_page(&self, toward: End) -> Pixels {
        let page = (self.visible_width - ARROW_WIDTH * 2.0 - self.tab_width).max(self.tab_width);
        self.clamp_scroll(match toward {
            End::Left => self.scroll + page,
            End::Right => self.scroll - page,
        })
    }

    /// Which ends have tabs out of sight.
    pub fn hidden(&self) -> Hidden {
        // Layout rounds to device pixels, so less than one doesn't count.
        let slack = px(1.0);
        Hidden {
            left: self.scroll < -slack,
            right: self.scroll > self.furthest_scroll() + slack,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hidden {
    pub left: bool,
    pub right: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    /// A strip 600 wide, starting 80 into the window.
    fn strip(count: usize, scroll: f32) -> TabStrip {
        let visible = Bounds::new(point(px(80.0), px(0.0)), size(px(600.0), px(38.0)));
        TabStrip::new(visible, px(scroll), count)
    }

    fn hidden(left: bool, right: bool) -> Hidden {
        Hidden { left, right }
    }

    #[test]
    fn tabs_share_the_strip_until_they_would_be_unreadable() {
        assert_eq!(strip(3, 0.0).tab_width, px(200.0));
        assert_eq!(strip(5, 0.0).tab_width, px(120.0));
        assert_eq!(strip(50, 0.0).tab_width, MIN_TAB_WIDTH);
    }

    #[test]
    fn positions_account_for_scrolling() {
        assert_eq!(strip(10, 0.0).position(px(100.0)), px(20.0));
        assert_eq!(strip(10, -240.0).position(px(100.0)), px(260.0));
    }

    #[test]
    fn a_tab_takes_a_slot_once_it_covers_half_of_it() {
        for (left, slot) in [(-50.0, 0), (99.0, 0), (101.0, 1), (299.0, 1), (999.0, 2)] {
            assert_eq!(strip(3, 0.0).slot_at(px(left)), slot, "{left}");
        }
        assert_eq!(TabStrip::default().slot_at(px(10.0)), 0);
    }

    #[test]
    fn a_dragged_tab_stays_in_view() {
        assert_eq!(strip(3, 0.0).confine(px(-40.0)), px(0.0));
        assert_eq!(strip(3, 0.0).confine(px(150.0)), px(150.0));
        assert_eq!(strip(3, 0.0).confine(px(900.0)), px(400.0));
        // Ten tabs of 120, showing 240 to 840.
        assert_eq!(strip(10, -240.0).confine(px(0.0)), px(240.0));
        assert_eq!(strip(10, -240.0).confine(px(1000.0)), px(720.0));
    }

    #[test]
    fn showing_a_tab_scrolls_no_more_than_needed() {
        // Already in view.
        assert_eq!(strip(10, 0.0).scroll_to_show(2), px(0.0));
        assert_eq!(strip(10, -240.0).scroll_to_show(4), px(-240.0));
        // Off either end, leaving room for the arrow.
        assert_eq!(strip(10, 0.0).scroll_to_show(6), px(-268.0));
        assert_eq!(strip(10, -600.0).scroll_to_show(3), px(-332.0));
        // The first and last have no arrow beside them.
        assert_eq!(strip(10, -600.0).scroll_to_show(0), px(0.0));
        assert_eq!(strip(10, 0.0).scroll_to_show(9), px(-600.0));
    }

    #[test]
    fn a_strip_that_fits_never_scrolls() {
        for slot in 0..3 {
            assert_eq!(strip(3, 0.0).scroll_to_show(slot), px(0.0));
        }
        // Closing tabs can leave it scrolled too far.
        assert_eq!(strip(3, -300.0).scroll_to_show(2), px(0.0));
    }

    #[test]
    fn hidden_tabs_are_noticed() {
        assert_eq!(strip(5, 0.0).hidden(), hidden(false, false));
        assert_eq!(strip(10, 0.0).hidden(), hidden(false, true));
        assert_eq!(strip(10, -300.0).hidden(), hidden(true, true));
        assert_eq!(strip(10, -600.0).hidden(), hidden(true, false));
    }

    #[test]
    fn paging_stops_at_the_ends() {
        // A page is 600, less two arrows and a tab.
        assert_eq!(strip(20, 0.0).scroll_page(End::Right), px(-424.0));
        assert_eq!(strip(20, -500.0).scroll_page(End::Left), px(-76.0));
        assert_eq!(strip(20, -76.0).scroll_page(End::Left), px(0.0));
        assert_eq!(strip(20, -1700.0).scroll_page(End::Right), px(-1800.0));
        assert_eq!(strip(3, 0.0).scroll_page(End::Right), px(0.0));
    }

    #[test]
    fn dragging_to_an_end_scrolls_until_there_is_no_more() {
        let middle = strip(10, -300.0);
        assert_eq!(middle.scroll_while_dragging(px(380.0), 0.1), None);
        assert_eq!(
            middle.scroll_while_dragging(px(670.0), 0.1),
            Some(px(-370.0))
        );
        assert_eq!(
            middle.scroll_while_dragging(px(20.0), 0.1),
            Some(px(-230.0))
        );
        assert_eq!(
            middle.scroll_while_dragging(px(900.0), 9.0),
            Some(px(-600.0))
        );
        assert_eq!(
            strip(10, -600.0).scroll_while_dragging(px(900.0), 0.1),
            None
        );
        assert_eq!(strip(3, 0.0).scroll_while_dragging(px(900.0), 0.1), None);
    }
}
