//! Draws a field's text, selection and cursor.

use gpui::{
    App, Bounds, ContentMask, Element, ElementId, ElementInputHandler, Entity, GlobalElementId,
    Hsla, InspectorElementId, LayoutId, PaintQuad, Pixels, ShapedLine, SharedString, Style,
    TextAlign, TextRun, UnderlineStyle, Window, fill, point, px, relative, size,
};

use super::Field;

const HEIGHT: Pixels = px(20.0);
const CURSOR: Pixels = px(1.5);

pub struct FieldElement {
    field: Entity<Field>,
}

impl FieldElement {
    pub fn new(field: Entity<Field>) -> Self {
        Self { field }
    }
}

pub struct Prepared {
    line: ShapedLine,
    selection: Option<PaintQuad>,
    cursor: Option<PaintQuad>,
    scrolled: Pixels,
}

impl Element for FieldElement {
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
        style.size.height = HEIGHT.into();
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
        let field = self.field.read(cx);
        let palette = &field.palette;
        let empty = field.text().is_empty();
        let (text, color): (SharedString, Hsla) = if empty {
            (field.placeholder.clone(), palette.ansi[10].into())
        } else {
            (field.text().to_owned().into(), palette.ansi[7].into())
        };
        let style = window.text_style();
        let run = |len: usize, composing: bool| TextRun {
            len,
            font: style.font(),
            color,
            background_color: None,
            underline: composing.then_some(UnderlineStyle {
                thickness: px(1.0),
                color: Some(color),
                wavy: false,
            }),
            strikethrough: None,
        };
        let composing = field.composing.clone().unwrap_or_default();
        let runs: Vec<_> = [
            run(composing.start, false),
            run(composing.len(), true),
            run(text.len() - composing.end, false),
        ]
        .into_iter()
        .filter(|run| run.len > 0)
        .collect();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(text, font_size, &runs, None);

        let x = |index: usize| {
            if empty {
                px(0.0)
            } else {
                line.x_for_index(index)
            }
        };
        let cursor = x(field.edit.cursor());
        // Scroll no further than it takes to show the cursor.
        let furthest = (x(field.text().len()) + CURSOR - bounds.size.width).max(px(0.0));
        let scrolled = field
            .scrolled
            .min(cursor)
            .max(cursor + CURSOR - bounds.size.width)
            .clamp(px(0.0), furthest);

        let focused = field.focus_handle.is_focused(window);
        let selected = field.edit.selected();
        let left = bounds.left() - scrolled;
        let selection = (focused && !selected.is_empty()).then(|| {
            let area = Bounds::from_corners(
                point(left + x(selected.start), bounds.top()),
                point(left + x(selected.end), bounds.bottom()),
            );
            fill(area, Hsla::from(palette.ansi[4]).opacity(0.5))
        });
        let cursor = (focused && selected.is_empty()).then(|| {
            let origin = point(left + cursor, bounds.top() + px(2.0));
            let area = Bounds::new(origin, size(CURSOR, bounds.size.height - px(4.0)));
            fill(area, Hsla::from(palette.cursor))
        });
        Prepared {
            line,
            selection,
            cursor,
            scrolled,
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
        let focus_handle = self.field.read(cx).focus_handle.clone();
        let handler = ElementInputHandler::new(bounds, self.field.clone());
        window.handle_input(&focus_handle, handler, cx);

        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if let Some(selection) = prepared.selection.take() {
                window.paint_quad(selection);
            }
            let origin = point(bounds.left() - prepared.scrolled, bounds.top());
            let height = bounds.size.height;
            let painted = prepared
                .line
                .paint(origin, height, TextAlign::Left, None, window, cx);
            if let Err(err) = painted {
                log::warn!("could not paint text: {err}");
            }
            if let Some(cursor) = prepared.cursor.take() {
                window.paint_quad(cursor);
            }
        });
        self.field.update(cx, |field, _| {
            field.scrolled = prepared.scrolled;
            field.drawn = Some((prepared.line.clone(), bounds));
        });
    }
}
