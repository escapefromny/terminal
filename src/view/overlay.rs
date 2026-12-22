//! What floats over the terminal: each block's buttons, and the bar with a query in it.
//!
//! This is drawn right after the terminal, so it knows where the blocks are in this very frame and
//! stays with them while they scroll.

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, Element, ElementId, Entity, GlobalElementId,
    Hsla, InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent, ParentElement,
    PathBuilder, Pixels, Position, Stateful, Style, Styled, Window, canvas, div, fill, point,
    prelude::*, px, relative, size,
};

use super::TerminalView;
use super::pointer::Placed;
use super::tip::tip;
use crate::palette::Rgb;
use crate::screen::{BLOCK_PADDING, BlockId};

const BUTTON: f32 = 22.0;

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
        let screen = self.session.screen.lock();
        let selected = screen.selected_block().map(|block| block.id);
        let full_screen = screen.is_full_screen();
        // Where each block's command is in view, with the pinned one standing in for its own.
        let pinned = self.pinned.iter();
        let placed = self.placed.iter();
        let placed = placed.filter(|it| self.pinned.is_none_or(|pinned| pinned.id != it.id));
        let rows: Vec<_> = pinned
            .chain(placed)
            .filter(|it| !full_screen && !screen.is_live(it.id))
            .filter_map(|it| {
                let filtered = screen.filter(it.id).is_some();
                let wanted = hovered == Some(it.id) || selected == Some(it.id);
                (filtered || wanted).then_some((*it, wanted, filtered))
            })
            .collect();
        drop(screen);

        let rows: Vec<_> = rows
            .into_iter()
            .filter_map(|(block, wanted, filtered)| {
                self.block_buttons(block, wanted, filtered, window, cx)
            })
            .collect();
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .children(rows)
            .children(self.render_bar(cx))
    }

    /// The buttons at the end of a block's command. One that is filtered always shows it.
    fn block_buttons(
        &self,
        block: Placed,
        wanted: bool,
        filtered: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let row_height = f32::from(self.layout?.cell.height);
        let top = block.top + BLOCK_PADDING + (row_height - BUTTON) / 2.0;
        let id = block.id;
        if block.top + BLOCK_PADDING < 0.0 && block.first_row == 0 && self.pinned.is_none() {
            return None;
        }
        let lit = Hsla::from(self.palette.ansi[4]);
        let muted = Hsla::from(self.palette.muted);
        let shortcut = super::tip::shortcut(&super::FilterBlock, &self.focus_handle, window);
        let tip_text = shortcut.map_or("Filter block".into(), |keys| {
            format!("Filter block  {keys}")
        });
        let filter = self
            .block_button(
                ("filter-block", id),
                if filtered { lit } else { muted },
                funnel,
            )
            .debug_selector(move || format!("filter-{id}"))
            .tooltip(tip(tip_text, &self.palette))
            .on_click(cx.listener(move |view, _, window, cx| view.toggle_filter(id, window, cx)));
        let more = wanted.then(|| {
            self.block_button(("more", id), muted, dots)
                .debug_selector(move || format!("more-{id}"))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                        view.open_menu(id, event.position, window, cx);
                    }),
                )
        });
        Some(
            div()
                .absolute()
                .top(px(top))
                .right(px(6.0))
                .flex()
                .gap_1()
                .child(filter)
                .children(more),
        )
    }

    fn block_button(
        &self,
        id: impl Into<ElementId>,
        color: Hsla,
        draw: fn(Bounds<Pixels>, Hsla, &mut Window),
    ) -> Stateful<gpui::Div> {
        let hover = Hsla::from(self.palette.selection);
        div()
            .id(id)
            .size(px(BUTTON))
            .rounded_sm()
            // Solid, since a long command can run underneath.
            .bg(Hsla::from(self.palette.background))
            .hover(move |style| style.bg(hover))
            .cursor_pointer()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| draw(bounds, color, window),
                )
                .size_full(),
            )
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
        let lowest = f32::from(layout.bounds.size.height) - ROOM;
        px(wanted.min(lowest).max(GAP))
    }
}

fn funnel(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let corners = [
        (0.24, 0.27),
        (0.76, 0.27),
        (0.56, 0.52),
        (0.56, 0.77),
        (0.44, 0.69),
        (0.44, 0.52),
    ];
    let corners = corners.map(|(x, y)| {
        point(
            bounds.left() + bounds.size.width * x,
            bounds.top() + bounds.size.height * y,
        )
    });
    let mut path = PathBuilder::stroke(px(1.3));
    path.add_polygon(&corners, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn dots(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let side = px(3.0);
    for offset in [-5.0, 0.0, 5.0] {
        let center = bounds.center();
        let origin = point(center.x - side / 2.0, center.y - side / 2.0 + px(offset));
        let dot = fill(Bounds::new(origin, size(side, side)), color);
        window.paint_quad(dot.corner_radii(side / 2.0));
    }
}
