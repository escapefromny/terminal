//! The buttons beside a block's command.

use gpui::{
    Bounds, Context, ElementId, Hsla, IntoElement, MouseButton, MouseDownEvent, ParentElement,
    PathBuilder, Pixels, Stateful, Styled, Window, canvas, div, fill, point, prelude::*, px, size,
};

use super::pointer::Placed;
use super::tip::{shortcut, tip};
use super::{FilterBlock, PADDING, TerminalView};
use crate::screen::{BlockId, rows};
use crate::session::SessionScreen;

const WIDTH: f32 = 22.0;
const GAP: f32 = 4.0;
/// Between the last button and the edge.
pub(super) const MARGIN: f32 = 12.0;

impl TerminalView {
    /// How far down the view a number of buttons fit beside a block's command: on its first row in
    /// view that leaves space at the end. A command that wraps fills all of its rows but the last.
    pub(super) fn room_for_buttons(
        &self,
        screen: &SessionScreen,
        placed: &Placed,
        count: usize,
    ) -> Option<f32> {
        let layout = self.layout?;
        let cell = layout.cell.map(f32::from);
        let block = screen.block_by_id(placed.id)?;
        let end = block.info.output_row.max(1).min(block.rows);
        let end = end.min(placed.first_row + placed.spacing.rows);
        let taken = count as f32 * (WIDTH + GAP) + MARGIN;
        let space = f32::from(layout.bounds.size.width - PADDING) - taken;
        (placed.first_row..end).find_map(|row| {
            let top = placed.top + placed.spacing.top_of(row - placed.first_row, cell.height);
            let used = rows::length(block.grid, row) as f32 * cell.width;
            (top >= 0.0 && used <= space).then_some(top)
        })
    }

    /// `behind` is what to hide text with, for a button that has to go on top of some.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn block_buttons(
        &self,
        id: BlockId,
        top: f32,
        wanted: bool,
        filtered: bool,
        behind: Option<Hsla>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let lit = Hsla::from(self.palette.accent);
        let muted = Hsla::from(self.palette.muted);
        let shortcut = shortcut(&FilterBlock, &self.focus_handle, window);
        let tip_text = shortcut.map_or("Filter block".into(), |keys| {
            format!("Filter block  {keys}")
        });
        let filter = self
            .block_button(
                ("filter-block", id),
                if filtered { lit } else { muted },
                behind,
                funnel,
            )
            .debug_selector(move || format!("filter-{id}"))
            .tooltip(tip(tip_text, &self.palette))
            .on_click(cx.listener(move |view, _, window, cx| view.toggle_filter(id, window, cx)));
        let more = wanted.then(|| {
            self.block_button(("more", id), muted, behind, dots)
                .debug_selector(move || format!("more-{id}"))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                        view.open_menu(id, event.position, window, cx);
                    }),
                )
        });
        div()
            .absolute()
            .top(px(top))
            .right(px(MARGIN))
            .flex()
            .gap(px(GAP))
            .child(filter)
            .children(more)
    }

    pub(super) fn block_button(
        &self,
        id: impl Into<ElementId>,
        color: Hsla,
        behind: Option<Hsla>,
        draw: fn(Bounds<Pixels>, Hsla, &mut Window),
    ) -> Stateful<gpui::Div> {
        let light = Hsla::from(self.palette.text).opacity(0.15);
        let hover = behind.map_or(light, |behind| behind.blend(light));
        div()
            .id(id)
            .w(px(WIDTH))
            // Exactly a row, to stay clear of the text above and below.
            .h(self.layout.map_or(px(16.0), |layout| layout.cell.height))
            .rounded_sm()
            .when_some(behind, |button, behind| button.bg(behind))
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
    let center = bounds.center();
    let corners = corners.map(|(x, y)| {
        point(
            center.x + px(20.0 * (x - 0.5)),
            center.y + px(20.0 * (y - 0.5)),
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
