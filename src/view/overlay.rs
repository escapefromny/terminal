//! What floats over the terminal: each block's buttons, and the bar with a query in it.
//!
//! This is drawn right after the terminal, so it knows where the blocks are in this very frame and
//! stays with them while they scroll.

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, Element, ElementId, Entity, GlobalElementId,
    Hsla, InspectorElementId, IntoElement, LayoutId, ParentElement, Pixels, Position, Style,
    Styled, Window, div, px, relative,
};

use super::TerminalView;
use super::pointer::Placed;
use crate::palette::Rgb;
use crate::screen::{BLOCK_PADDING, BlockId};

pub struct Overlay {
    pub view: Entity<TerminalView>,
}

impl Element for Overlay {
    type RequestLayoutState = ();
    type PrepaintState = AnyElement;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style {
            position: Position::Absolute,
            ..Style::default()
        };
        style.size.width = relative(1.0).into();
        style.size.height = relative(1.0).into();
        style.inset.top = px(0.0).into();
        style.inset.left = px(0.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let mut contents = self
            .view
            .update(cx, |view, cx| view.floating(window, cx).into_any_element());
        let space = bounds.size.map(AvailableSpace::Definite);
        contents.prepaint_as_root(bounds.origin, space, window, cx);
        contents
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        contents: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        contents.paint(window, cx);
    }
}

impl TerminalView {
    fn floating(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let hovered = self.hovered_block();
        let mut screen = self.session.screen.lock();
        let extent = screen.extent();
        let is_away = !screen.is_full_screen() && !screen.is_at_bottom();
        let selected = screen.selected_block().map(|block| block.id);
        let full_screen = screen.is_full_screen();
        // Where each block's command is in view, with the pinned one standing in for its own.
        let pinned = self.pinned.iter();
        let placed = self.placed.iter();
        let placed = placed.filter(|it| self.pinned.is_none_or(|pinned| pinned.id != it.id));
        let rows: Vec<_> = pinned
            .chain(placed)
            .filter(|it| !full_screen && screen.can_filter(it.id))
            .filter_map(|it| {
                let filtered = screen.filter(it.id).is_some();
                let wanted = hovered == Some(it.id) || selected == Some(it.id);
                if !(filtered || wanted) {
                    return None;
                }
                let top = self.room_for_buttons(&screen, it, if wanted { 2 } else { 1 });
                // One that is filtered says so even if there is no room, since it is hiding things.
                let (top, wanted, behind) = match top {
                    Some(top) => (top, wanted, None),
                    None if filtered => {
                        let background = Hsla::from(self.palette.background);
                        let behind = if selected == Some(it.id) {
                            background.blend(self.palette.over_selected_block())
                        } else if screen
                            .block_by_id(it.id)
                            .is_some_and(|block| block.info.failed())
                        {
                            background.blend(self.palette.over_failed_block())
                        } else {
                            background
                        };
                        (self.top_of(it), false, Some(behind))
                    }
                    None => return None,
                };
                Some((it.id, top, wanted, filtered, behind))
            })
            .collect();
        drop(screen);
        let room = self.room();

        let rows: Vec<_> = rows
            .into_iter()
            .map(|(block, top, wanted, filtered, behind)| {
                self.block_buttons(block, top, wanted, filtered, behind, window, cx)
            })
            .collect();
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            // The prompt at the bottom goes over buttons that scroll under it.
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(px(room))
                    .overflow_hidden()
                    .children(rows)
                    .children(is_away.then(|| self.jump_button(window, cx))),
            )
            .children(self.render_scrollbar(extent, cx))
            .children(self.render_suggestion_hint(cx))
            .children(self.render_recall(cx))
            .children(self.render_bar(cx))
    }

    /// The first place in view on a block, for when its command isn't.
    fn top_of(&self, block: &Placed) -> f32 {
        let row_height = self.layout.map_or(0.0, |layout| layout.cell.height.into());
        let last = block.top + block.height - BLOCK_PADDING - row_height;
        (block.top + BLOCK_PADDING).max(BLOCK_PADDING).min(last)
    }

    pub(super) fn color(&self, color: Rgb) -> Hsla {
        color.into()
    }

    /// How far down the view the bar goes: under the command it is about, or out of the way of
    /// one that is pinned.
    pub(super) fn below_command(&self, block: Option<BlockId>) -> Pixels {
        const GAP: f32 = 6.0;
        /// Enough to keep the bar itself in view.
        const ROOM: f32 = 44.0;
        let Some(layout) = self.layout else {
            return px(GAP);
        };
        let pinned = self
            .pinned
            .filter(|it| block.is_none_or(|block| it.id == block));
        let wanted = if let Some(pinned) = pinned {
            pinned.top + pinned.height + GAP
        } else if let Some(placed) = self.placed.iter().find(|it| Some(it.id) == block) {
            let screen = self.session.screen.lock();
            let rows = screen
                .block_by_id(placed.id)
                .map_or(1, |block| block.info.output_row.max(1));
            placed.top + BLOCK_PADDING + rows as f32 * f32::from(layout.cell.height) + GAP
        } else {
            GAP
        };
        let lowest = self.room() - ROOM;
        px(wanted.min(lowest).max(GAP))
    }
}
