//! The gpui element that paints a terminal's grid.

use alacritty_terminal::vte::ansi::CursorShape;
use gpui::{
    App, BorderStyle, Bounds, ContentMask, CursorStyle, DispatchPhase, Element, ElementId, Entity,
    Font, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId, LayoutId,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, ShapedLine, Size,
    StrikethroughStyle, Style, TextAlign, TextRun, UnderlineStyle, Window, fill, font, outline,
    point, px, relative, size,
};

use crate::frame::{Cursor, Frame, TextStyle, Underline};
use crate::glyphs;
use crate::session::GridSize;
use crate::text_input::TerminalInput;
use crate::view::TerminalView;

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

/// Where the grid was last painted, for turning mouse positions into cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridLayout {
    pub origin: Point<Pixels>,
    pub cell: Size<Pixels>,
}

impl GridLayout {
    fn cells(&self, line: usize, column: usize, columns: usize) -> Bounds<Pixels> {
        Bounds::new(
            point(
                self.origin.x + self.cell.width * column as f32,
                self.origin.y + self.cell.height * line as f32,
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
    /// One per span, in order.
    lines: Vec<ShapedLine>,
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
            origin: window.pixel_snap_point(bounds.origin),
            cell: cell_size(window),
        };
        let (frame, composing) = self.view.update(cx, |view, _| {
            let frame = view.capture(layout, grid_size(bounds.size, layout.cell), window);
            (frame, view.composing().to_owned())
        });

        let shape = |text: String, style: &TextStyle| {
            let run = text_run(text.len(), style);
            window
                .text_system()
                .shape_line(text.into(), FONT_SIZE, &[run], Some(layout.cell.width))
        };
        let lines = frame
            .spans
            .iter()
            .map(|span| shape(span.text.clone(), &span.style))
            .collect();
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
        let cursor_bounds = prepared
            .frame
            .cursor
            .map(|cursor| layout.cells(cursor.line, cursor.column, cursor.columns));

        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            window.paint_quad(fill(bounds, Hsla::from(prepared.frame.background)));
            for area in &prepared.frame.fills {
                let cells = layout.cells(area.line, area.column, area.columns);
                window.paint_quad(fill(cells, Hsla::from(area.color)));
            }
            if let (Some(cursor), Some(cells)) = (prepared.frame.cursor, cursor_bounds) {
                paint_cursor(cursor, cells, window);
            }
            for (span, line) in prepared.frame.spans.iter().zip(&prepared.lines) {
                let cell = layout.cells(span.line, span.column, 1);
                let color = Hsla::from(span.style.color);
                let symbol = span.text.chars().next();
                if symbol.is_some_and(|symbol| glyphs::paint(symbol, cell, color, window)) {
                    continue;
                }
                paint_line(line, cell.origin, layout.cell.height, window, cx);
            }
            if let (Some(line), Some(cells)) = (&prepared.composing, cursor_bounds) {
                let area = Bounds::new(cells.origin, size(line.width(), layout.cell.height));
                window.paint_quad(fill(area, Hsla::from(prepared.frame.background)));
                paint_line(line, cells.origin, layout.cell.height, window, cx);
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
            move |event: &ScrollEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && hitbox.should_handle_scroll(window) {
                    view.update(cx, |view, cx| view.scroll(event, cx));
                }
            }
        });
    }
}

fn paint_line(
    line: &ShapedLine,
    origin: Point<Pixels>,
    height: Pixels,
    window: &mut Window,
    cx: &mut App,
) {
    if let Err(err) = line.paint(origin, height, TextAlign::Left, None, window, cx) {
        log::warn!("could not paint text: {err}");
    }
}

fn paint_cursor(cursor: Cursor, cells: Bounds<Pixels>, window: &mut Window) {
    let color = Hsla::from(cursor.color);
    let thickness = px(2.0);
    match cursor.shape {
        CursorShape::Block => window.paint_quad(fill(cells, color)),
        CursorShape::HollowBlock => {
            window.paint_quad(outline(cells, color, BorderStyle::default()));
        }
        CursorShape::Beam => {
            let bar = Bounds::new(cells.origin, size(thickness, cells.size.height));
            window.paint_quad(fill(bar, color));
        }
        CursorShape::Underline => {
            let origin = point(cells.left(), cells.bottom() - thickness);
            let bar = Bounds::new(origin, size(cells.size.width, thickness));
            window.paint_quad(fill(bar, color));
        }
        CursorShape::Hidden => {}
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
