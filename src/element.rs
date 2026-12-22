//! The gpui element that paints a terminal's grid.

use gpui::{
    App, Bounds, ContentMask, Corners, CursorStyle, DispatchPhase, Element, ElementId, Entity,
    Font, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId, LayoutId,
    MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollEvent, ShapedLine,
    Size, StrikethroughStyle, Style, TextRun, UnderlineStyle, Window, fill, font, point, px,
    relative, size,
};

use crate::frame::{BlockFrame, Frame, TextStyle, Underline};
use crate::screen::BLOCK_PADDING;
use crate::session::GridSize;
use crate::text_input::TerminalInput;
use crate::view::{PADDING, TerminalView};
use crate::window_frame::WindowFrame;

mod paint;

const FONT_FAMILY: &str = if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "DejaVu Sans Mono"
};
const FONT_SIZE: Pixels = px(13.0);

/// The size of one character cell.
pub fn cell_size(window: &Window) -> Size<Pixels> {
    let text = window.text_system();
    let font_id = text.resolve_font(&font(FONT_FAMILY));
    let height = text.ascent(font_id, FONT_SIZE) + text.descent(font_id, FONT_SIZE).abs();
    size(
        text.layout_width(font_id, FONT_SIZE, 'm').max(px(1.0)),
        height.ceil().max(px(1.0)),
    )
}

pub fn grid_size(area: Size<Pixels>, cell: Size<Pixels>) -> GridSize {
    GridSize::fit(
        area.width.into(),
        area.height.into(),
        cell.width.into(),
        cell.height.into(),
    )
}

/// The grid that fits a view, leaving room for a block's padding.
pub fn grid_in(view: Size<Pixels>, cell: Size<Pixels>) -> GridSize {
    let area = size(
        view.width - PADDING * 2.0,
        view.height - px(BLOCK_PADDING * 2.0),
    );
    grid_size(area, cell)
}

/// Where the terminal was last painted, for turning mouse positions into cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridLayout {
    pub bounds: Bounds<Pixels>,
    pub cell: Size<Pixels>,
}

impl GridLayout {
    /// The bounds of some cells in a block.
    fn cells(
        &self,
        block: &BlockFrame,
        line: usize,
        column: usize,
        columns: usize,
    ) -> Bounds<Pixels> {
        let top = block.top + block.spacing.top_of(line, self.cell.height.into());
        Bounds::new(
            point(
                self.bounds.left() + PADDING + self.cell.width * column as f32,
                self.bounds.top() + px(top),
            ),
            size(self.cell.width * columns as f32, self.cell.height),
        )
    }
}

pub struct TerminalElement {
    view: Entity<TerminalView>,
}

impl TerminalElement {
    pub fn new(view: Entity<TerminalView>) -> Self {
        Self { view }
    }
}

pub struct Prepared {
    layout: GridLayout,
    frame: Frame,
    /// One per span of each block, in order.
    lines: Vec<Vec<ShapedLine>>,
    pinned_lines: Vec<ShapedLine>,
    composing: Option<ShapedLine>,
    hitbox: Hitbox,
}

impl Element for TerminalElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepared;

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
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = relative(1.0).into();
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
    ) -> Prepared {
        let layout = GridLayout {
            bounds: window.pixel_snap_bounds(bounds),
            cell: cell_size(window),
        };
        let (frame, composing) = self.view.update(cx, |view, _| {
            let frame = view.capture(layout, window);
            (frame, view.composing().to_owned())
        });

        let shape = |text: String, style: &TextStyle| {
            let run = text_run(text.len(), style);
            window
                .text_system()
                .shape_line(text.into(), FONT_SIZE, &[run], Some(layout.cell.width))
        };
        let shape_block = |block: &BlockFrame| {
            let spans = block.spans.iter();
            spans
                .map(|span| shape(span.text.clone(), &span.style))
                .collect::<Vec<_>>()
        };
        let lines = frame.blocks.iter().map(shape_block).collect();
        let pinned_lines = frame.pinned.as_ref().map(shape_block).unwrap_or_default();
        let composing = (!composing.is_empty()).then(|| {
            let color: Hsla = self.view.read(cx).palette().foreground.into();
            let run = TextRun {
                len: composing.len(),
                font: font(FONT_FAMILY),
                color,
                background_color: None,
                underline: Some(UnderlineStyle {
                    thickness: px(1.0),
                    color: Some(color),
                    wavy: false,
                }),
                strikethrough: None,
            };
            window
                .text_system()
                .shape_line(composing.into(), FONT_SIZE, &[run], None)
        });

        Prepared {
            layout,
            frame,
            lines,
            pinned_lines,
            composing,
            hitbox: window.insert_hitbox(bounds, HitboxBehavior::Normal),
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        prepared: &mut Prepared,
        window: &mut Window,
        cx: &mut App,
    ) {
        let layout = prepared.layout;
        let palette = self.view.read(cx).palette().clone();
        let mut cursor_bounds = None;
        let corners = lower_corners(bounds, window);

        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            let background = Hsla::from(prepared.frame.background);
            window.paint_quad(fill(bounds, background).corner_radii(corners));
            for (block, lines) in prepared.frame.blocks.iter().zip(&prepared.lines) {
                paint::surroundings(block, layout, corners, &palette, window);
                cursor_bounds = paint::contents(block, lines, layout, window, cx).or(cursor_bounds);
            }
            if let (Some(line), Some(cells)) = (&prepared.composing, cursor_bounds) {
                let area = Bounds::new(cells.origin, size(line.width(), layout.cell.height));
                window.paint_quad(fill(area, Hsla::from(prepared.frame.background)));
                paint::line(line, cells.origin, layout.cell.height, window, cx);
            }
            if let Some(block) = &prepared.frame.pinned {
                paint::behind_pinned(block, layout, background, &palette, window);
                paint::contents(block, &prepared.pinned_lines, layout, window, cx);
            }
        });

        window.set_cursor_style(CursorStyle::IBeam, &prepared.hitbox);
        let focus_handle = self.view.read(cx).focus_handle().clone();
        window.handle_input(
            &focus_handle,
            TerminalInput {
                view: self.view.clone(),
                cursor_bounds,
            },
            cx,
        );
        self.listen_for_mouse(prepared.hitbox.clone(), window);
    }
}

impl TerminalElement {
    fn listen_for_mouse(&self, hitbox: Hitbox, window: &mut Window) {
        window.on_mouse_event({
            let (view, hitbox) = (self.view.clone(), hitbox.clone());
            move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && hitbox.is_hovered(window) {
                    view.update(cx, |view, cx| view.mouse_down(event, window, cx));
                }
            }
        });
        // Releases and drags count even outside the terminal, or a selection could never end.
        window.on_mouse_event({
            let view = self.view.clone();
            move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble {
                    view.update(cx, |view, cx| view.mouse_up(event, cx));
                }
            }
        });
        window.on_mouse_event({
            let (view, hitbox) = (self.view.clone(), hitbox.clone());
            move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    let hovered = hitbox.is_hovered(window);
                    view.update(cx, |view, cx| view.mouse_move(event, hovered, cx));
                }
            }
        });
        window.on_mouse_event({
            let view = self.view.clone();
            move |_: &MouseExitEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble {
                    view.update(cx, |view, cx| view.track_mouse(None, cx));
                }
            }
        });
        window.on_mouse_event({
            let view = self.view.clone();
            move |event: &ScrollEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && hitbox.should_handle_scroll(window) {
                    view.update(cx, |view, cx| view.scroll(event, cx));
                }
            }
        });
    }
}

/// The window's lower corners, where a terminal reaches them.
fn lower_corners(bounds: Bounds<Pixels>, window: &Window) -> Corners<Pixels> {
    let frame = WindowFrame::of(window);
    let (margins, corners) = (frame.margins(), frame.corners());
    let edge = window.viewport_size();
    let near = |a: Pixels, b: Pixels| (a - b).abs() < px(1.0);
    let at_bottom = near(bounds.bottom(), edge.height - margins.bottom);
    let round = |at_side: bool, radius| {
        if at_bottom && at_side {
            radius
        } else {
            px(0.0)
        }
    };
    Corners {
        bottom_left: round(near(bounds.left(), margins.left), corners.bottom_left),
        bottom_right: round(
            near(bounds.right(), edge.width - margins.right),
            corners.bottom_right,
        ),
        ..Corners::default()
    }
}

fn text_run(len: usize, style: &TextStyle) -> TextRun {
    let mut font: Font = font(FONT_FAMILY);
    if style.bold {
        font = font.bold();
    }
    if style.italic {
        font = font.italic();
    }
    let color = Hsla::from(style.color);
    TextRun {
        len,
        font,
        color,
        background_color: None,
        underline: style.underline.map(|(kind, color)| UnderlineStyle {
            thickness: px(1.0),
            color: Some(color.into()),
            wavy: kind == Underline::Curly,
        }),
        strikethrough: style.strikeout.then_some(StrikethroughStyle {
            thickness: px(1.0),
            color: Some(color),
        }),
    }
}
