//! Dragging in the tab bar: sideways on a tab reorders it, anything else moves the window.

use std::time::{Duration, Instant};

use gpui::{Bounds, MouseButton, Pixels, Point, px};

/// Movement below this is a click that wobbled.
const THRESHOLD: Pixels = px(4.0);

/// Where the tabs are. They all have the same width.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TabStrip {
    pub left: Pixels,
    pub tab_width: Pixels,
    pub count: usize,
}

impl TabStrip {
    pub fn new(bounds: Bounds<Pixels>, count: usize) -> Self {
        Self {
            left: bounds.left(),
            tab_width: bounds.size.width / count.max(1) as f32,
            count,
        }
    }

    /// The left edge of a slot, from the start of the strip.
    pub fn slot_left(&self, slot: usize) -> Pixels {
        self.tab_width * slot as f32
    }

    /// The slot a tab belongs in when its left edge is here: the one it covers most of.
    pub fn slot_at(&self, left: Pixels) -> usize {
        if self.tab_width <= px(0.0) {
            return 0;
        }
        let slot = (left / self.tab_width).round().max(0.0) as usize;
        slot.min(self.count.saturating_sub(1))
    }
}

/// What a movement turned out to mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    MoveWindow,
    Reorder,
}

/// Follows one press in the bar. `T` identifies a tab, since its position changes on the way.
#[derive(Debug, Default)]
pub enum BarDrag<T> {
    #[default]
    Idle,
    Pressed {
        at: Point<Pixels>,
        tab: Option<Grip<T>>,
    },
    Reordering {
        grip: Grip<T>,
        x: Pixels,
    },
}

/// A tab, and how far from its left edge it is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grip<T> {
    pub tab: T,
    pub offset: Pixels,
}

impl<T: Copy> BarDrag<T> {
    pub fn press(&mut self, at: Point<Pixels>, tab: Option<Grip<T>>) {
        *self = Self::Pressed { at, tab };
    }

    /// Follows the pointer. Moving the window is reported once: the system takes over from there,
    /// and we may never see the release. Reordering is reported for every movement.
    pub fn moved(
        &mut self,
        position: Point<Pixels>,
        pressed: Option<MouseButton>,
        tab_count: usize,
    ) -> Option<Gesture> {
        if pressed != Some(MouseButton::Left) {
            return None;
        }
        match self {
            Self::Idle => None,
            Self::Reordering { x, .. } => {
                *x = position.x;
                Some(Gesture::Reorder)
            }
            Self::Pressed { at, tab } => {
                let distance = position - *at;
                let (across, along) = (distance.x.abs(), distance.y.abs());
                if across.max(along) < THRESHOLD {
                    return None;
                }
                match *tab {
                    Some(grip) if tab_count > 1 && across >= along => {
                        *self = Self::Reordering {
                            grip,
                            x: position.x,
                        };
                        Some(Gesture::Reorder)
                    }
                    _ => {
                        *self = Self::Idle;
                        Some(Gesture::MoveWindow)
                    }
                }
            }
        }
    }

    /// The tab being reordered and its left edge, from the start of the strip and kept inside it.
    pub fn floating(&self, strip: TabStrip) -> Option<(T, Pixels)> {
        let Self::Reordering { grip, x } = self else {
            return None;
        };
        let last = strip.slot_left(strip.count.saturating_sub(1));
        let left = (*x - grip.offset - strip.left).min(last).max(px(0.0));
        Some((grip.tab, left))
    }

    pub fn is_reordering(&self) -> bool {
        matches!(self, Self::Reordering { .. })
    }

    pub fn end(&mut self) {
        *self = Self::Idle;
    }
}

/// A tab easing into its slot from somewhere else.
#[derive(Clone, Copy, Debug)]
pub struct Slide {
    from: Pixels,
    started: Instant,
}

impl Slide {
    const DURATION: Duration = Duration::from_millis(150);

    pub fn new(from: Pixels, now: Instant) -> Self {
        Self { from, started: now }
    }

    /// How far the tab still is from its slot, or `None` once it has arrived.
    pub fn offset(&self, now: Instant) -> Option<Pixels> {
        let elapsed = now.saturating_duration_since(self.started);
        if elapsed >= Self::DURATION {
            return None;
        }
        let remaining = 1.0 - elapsed.as_secs_f32() / Self::DURATION.as_secs_f32();
        Some(self.from * remaining.powi(3))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    const LEFT: Option<MouseButton> = Some(MouseButton::Left);

    fn at(x: f32, y: f32) -> Point<Pixels> {
        point(px(x), px(y))
    }

    fn strip() -> TabStrip {
        TabStrip::new(Bounds::new(at(80.0, 0.0), size(px(300.0), px(38.0))), 3)
    }

    /// Holding tab 7 in the middle, from (130, 20).
    fn held() -> BarDrag<u32> {
        let mut drag = BarDrag::default();
        let grip = Grip {
            tab: 7,
            offset: px(50.0),
        };
        drag.press(at(130.0, 20.0), Some(grip));
        drag
    }

    #[test]
    fn a_wobbly_click_is_not_a_drag() {
        let mut drag = held();
        assert_eq!(drag.moved(at(133.0, 18.0), LEFT, 3), None);
        assert!(!drag.is_reordering());
    }

    #[test]
    fn direction_decides_what_dragging_a_tab_does() {
        assert_eq!(
            held().moved(at(137.0, 22.0), LEFT, 3),
            Some(Gesture::Reorder)
        );
        assert_eq!(
            held().moved(at(123.0, 22.0), LEFT, 3),
            Some(Gesture::Reorder)
        );
        assert_eq!(
            held().moved(at(132.0, 27.0), LEFT, 3),
            Some(Gesture::MoveWindow)
        );
        assert_eq!(
            held().moved(at(132.0, 13.0), LEFT, 3),
            Some(Gesture::MoveWindow)
        );
    }

    #[test]
    fn a_lone_tab_moves_the_window_in_any_direction() {
        assert_eq!(
            held().moved(at(140.0, 20.0), LEFT, 1),
            Some(Gesture::MoveWindow)
        );
    }

    #[test]
    fn the_empty_bar_moves_the_window_once() {
        let mut drag = BarDrag::<u32>::default();
        drag.press(at(500.0, 20.0), None);
        assert_eq!(
            drag.moved(at(510.0, 20.0), LEFT, 3),
            Some(Gesture::MoveWindow)
        );
        assert_eq!(drag.moved(at(520.0, 20.0), LEFT, 3), None);
    }

    #[test]
    fn a_reorder_stays_one_whatever_the_direction() {
        let mut drag = held();
        drag.moved(at(140.0, 20.0), LEFT, 3);
        assert_eq!(
            drag.moved(at(140.0, 300.0), LEFT, 3),
            Some(Gesture::Reorder)
        );
    }

    #[test]
    fn nothing_moves_without_the_left_button() {
        assert_eq!(held().moved(at(300.0, 20.0), None, 3), None);
        let mut idle = BarDrag::<u32>::default();
        assert_eq!(idle.moved(at(300.0, 20.0), LEFT, 3), None);
    }

    #[test]
    fn the_floating_tab_follows_the_pointer_inside_the_strip() {
        let mut drag = held();
        assert_eq!(drag.floating(strip()), None);
        for (x, left) in [(190.0, 60.0), (-500.0, 0.0), (900.0, 200.0)] {
            drag.moved(at(x, 20.0), LEFT, 3);
            assert_eq!(drag.floating(strip()), Some((7, px(left))));
        }
        drag.end();
        assert_eq!(drag.floating(strip()), None);
    }

    #[test]
    fn a_tab_takes_a_slot_once_it_covers_half_of_it() {
        for (left, slot) in [(0.0, 0), (49.0, 0), (51.0, 1), (149.0, 1), (999.0, 2)] {
            assert_eq!(strip().slot_at(px(left)), slot, "{left}");
        }
        assert_eq!(TabStrip::default().slot_at(px(10.0)), 0);
    }

    #[test]
    fn a_slide_eases_to_rest() {
        let start = Instant::now();
        let slide = Slide::new(px(100.0), start);
        assert_eq!(slide.offset(start), Some(px(100.0)));
        let halfway = slide.offset(start + Slide::DURATION / 2).unwrap();
        assert!(halfway > px(0.0) && halfway < px(50.0));
        assert_eq!(slide.offset(start + Slide::DURATION), None);
    }
}
