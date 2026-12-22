//! The gpui element that paints a terminal's grid.

use gpui::{
    App, Bounds, ContentMask, Corners, CursorStyle, DispatchPhase, Element, ElementId, Entity,
    Font, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId, LayoutId,
    MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollEvent, ShapedLine,
    Size, StrikethroughStyle, Style, TextRun, UnderlineStyle, Window, fill, point, px, relative,
    size,
};

use crate::frame::{BlockFrame, Frame, TextStyle, Underline};
use crate::screen::BLOCK_PADDING;
use crate::session::GridSize;
use crate::settings;
use crate::text_input::TerminalInput;
use crate::view::{PADDING, TerminalView};
use crate::window_frame::WindowFrame;

mod layout;
mod paint;

pub use layout::GridLayout;

/// The size of one character cell.
pub fn cell_size(cx: &App) -> Size<Pixels> {
    let text = cx.text_system();
    let (font_id, font_size) = (
        text.resolve_font(&settings::font(cx)),
        settings::font_size(cx),
    );
    let height = text.ascent(font_id, font_size) + text.descent(font_id, font_size).abs();
    size(
        text.layout_width(font_id, font_size, 'm').max(px(1.0)),
        (height * settings::current(cx).line_height)
            .ceil()
            .max(px(1.0)),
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

/// The size of a view that this grid just fits.
pub fn view_size(columns: f32, rows: f32, cell: Size<Pixels>) -> Size<Pixels> {
    // A little over, so that rounding doesn't cost the last column or row.
    let slack = px(0.5);
    size(
        cell.width * columns + PADDING * 2.0 + slack,
        cell.height * rows + px(BLOCK_PADDING * 2.0) + slack,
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
    prompt_lines: Vec<ShapedLine>,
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
            cell: cell_size(cx),
            scale: window.scale_factor(),
        };
        let (mut frame, composing) = self.view.update(cx, |view, cx| {
            let frame = view.capture(layout, window, cx);
            (frame, view.composing().to_owned())
        });
        // Scrolling can leave blocks partway through a pixel, which would blur the lines between.
        for block in frame
            .blocks
            .iter_mut()
            .chain(&mut frame.pinned)
            .chain(&mut frame.prompt)
        {
            block.top = window.pixel_snap(px(block.top)).into();
        }

        let (font, font_size) = (settings::font(cx), settings::font_size(cx));
        let shape = |text: String, style: &TextStyle| {
            let run = text_run(text.len(), font.clone(), style);
            window
                .text_system()
                .shape_line(text.into(), font_size, &[run], Some(layout.cell.width))
        };
        let shape_block = |block: &BlockFrame| {
            let spans = block.spans.iter();
            spans
                .map(|span| shape(span.text.clone(), &span.style))
                .collect::<Vec<_>>()
        };
        let lines = frame.blocks.iter().map(shape_block).collect();
        let pinned_lines = frame.pinned.as_ref().map(shape_block).unwrap_or_default();
        let prompt_lines = frame.prompt.as_ref().map(shape_block).unwrap_or_default();
        let composing = (!composing.is_empty()).then(|| {
            let color: Hsla = self.view.read(cx).palette().foreground.into();
            let run = TextRun {
                len: composing.len(),
                font: font.clone(),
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
                .shape_line(composing.into(), font_size, &[run], None)
        });

        Prepared {
            layout,
            frame,
            lines,
            pinned_lines,
            prompt_lines,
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
            let see_through = background.opacity(settings::opacity(cx));
            window.paint_quad(fill(bounds, see_through).corner_radii(corners));
            // Blocks stop at a pinned command and at the prompt. Those can't cover them, as it may
            // be possible to see through them.
            let mut below = bounds;
            if let Some(pinned) = &prepared.frame.pinned {
                let top = bounds.top() + px(pinned.top + pinned.height);
                below = Bounds::from_corners(point(bounds.left(), top), bounds.bottom_right());
            }
            if let Some(prompt) = &prepared.frame.prompt {
                let end = (bounds.top() + px(prompt.top)).max(below.top());
                below = Bounds::from_corners(below.origin, point(bounds.right(), end));
            }
            window.with_content_mask(Some(ContentMask { bounds: below }), |window| {
                for (block, lines) in prepared.frame.blocks.iter().zip(&prepared.lines) {
                    paint::surroundings(block, layout, corners, &palette, window);
                    let cursor = paint::contents(block, lines, layout, window, cx);
                    cursor_bounds = cursor.or(cursor_bounds);
                }
            });
            if let Some(block) = &prepared.frame.prompt {
                paint::surroundings(block, layout, corners, &palette, window);
                cursor_bounds = paint::contents(block, &prepared.prompt_lines, layout, window, cx);
            }
            if let (Some(line), Some(cells)) = (&prepared.composing, cursor_bounds) {
                let area = Bounds::new(cells.origin, size(line.width(), layout.cell.height));
                window.paint_quad(fill(area, background));
                paint::line(line, cells.origin, layout.cell.height, window, cx);
            }
            if let Some(block) = &prepared.frame.pinned {
                paint::behind_pinned(block, layout, &palette, window);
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

fn text_run(len: usize, mut font: Font, style: &TextStyle) -> TextRun {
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
