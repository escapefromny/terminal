//! A one-line text field.

use std::ops::Range;
use std::sync::Arc;

use gpui::{
    Bounds, ClipboardItem, Context, EntityInputHandler, EventEmitter, FocusHandle, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    Point, Render, ShapedLine, SharedString, Styled, UTF16Selection, Window, div, point,
    prelude::*, px,
};

use crate::palette::Palette;
use crate::view::{Copy, Paste};

mod element;
mod text;

use element::FieldElement;
use text::{EditText, Motion};

/// The text changed.
pub struct FieldEvent;

pub struct Field {
    focus_handle: FocusHandle,
    edit: EditText,
    placeholder: SharedString,
    palette: Arc<Palette>,
    /// Text an input method is still composing.
    composing: Option<Range<usize>>,
    dragging: bool,
    /// How far long text is scrolled to keep the cursor in view.
    scrolled: Pixels,
    /// The text as last drawn and where, for finding what the mouse is over.
    drawn: Option<(ShapedLine, Bounds<Pixels>)>,
}

impl EventEmitter<FieldEvent> for Field {}

impl Field {
    pub fn new(
        text: String,
        placeholder: &'static str,
        palette: Arc<Palette>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            edit: EditText::new(text),
            placeholder: placeholder.into(),
            palette,
            composing: None,
            dragging: false,
            scrolled: px(0.0),
            drawn: None,
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Replaces the text without saying that it changed.
    pub fn set_text(&mut self, text: String) {
        self.edit = EditText::new(text);
    }

    pub fn set_palette(&mut self, palette: Arc<Palette>, cx: &mut Context<Self>) {
        self.palette = palette;
        cx.notify();
    }

    pub fn text(&self) -> &str {
        self.edit.as_str()
    }

    /// Takes the keyboard, with everything selected so that typing starts over.
    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.edit.select_all();
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn change(&mut self, change: impl FnOnce(&mut EditText), cx: &mut Context<Self>) {
        let before = self.edit.as_str().to_owned();
        change(&mut self.edit);
        if self.edit.as_str() != before {
            cx.emit(FieldEvent);
        }
        cx.notify();
    }

    fn copy(&self, cx: &mut Context<Self>) -> bool {
        let text = self.edit.selected_text();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        }
        !text.is_empty()
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.change(|edit| edit.insert(&text), cx);
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        // Until it is done, an input method has the arrow and delete keys.
        if self.composing.is_some() {
            return;
        }
        let mac = cfg!(target_os = "macos");
        let modifiers = event.keystroke.modifiers;
        let shift = modifiers.shift;
        let (command, word) = if mac {
            (modifiers.platform, modifiers.alt)
        } else {
            (modifiers.control, modifiers.control)
        };
        let to_edge = mac && command;
        let sideways = |by_one, by_word, to_the_edge| {
            if to_edge {
                to_the_edge
            } else if word {
                by_word
            } else {
                by_one
            }
        };
        let left = sideways(Motion::Left, Motion::WordLeft, Motion::Start);
        let right = sideways(Motion::Right, Motion::WordRight, Motion::End);
        match event.keystroke.key.as_str() {
            "left" => self.change(|edit| edit.go(left, shift), cx),
            "right" => self.change(|edit| edit.go(right, shift), cx),
            "home" => self.change(|edit| edit.go(Motion::Start, shift), cx),
            "end" => self.change(|edit| edit.go(Motion::End, shift), cx),
            "backspace" => self.change(|edit| edit.delete(left), cx),
            "delete" => self.change(|edit| edit.delete(right), cx),
            "a" if command => self.change(EditText::select_all, cx),
            "x" if command => {
                if self.copy(cx) {
                    self.change(|edit| edit.insert(""), cx);
                }
            }
            // On the Mac these are shortcuts, which arrive as actions.
            "c" if command && !mac => {
                self.copy(cx);
            }
            "v" if command && !mac => self.paste(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn position_at(&self, point: Point<Pixels>) -> usize {
        self.drawn.as_ref().map_or(0, |(line, bounds)| {
            line.closest_index_for_x(point.x - bounds.left() + self.scrolled)
        })
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        window.prevent_default();
        cx.stop_propagation();
        let position = self.position_at(event.position);
        self.dragging = event.click_count < 2;
        self.edit.move_to(position, event.modifiers.shift);
        match event.click_count {
            0 | 1 => {}
            2 => {
                self.edit.go(Motion::WordLeft, false);
                self.edit.go(Motion::WordRight, true);
            }
            _ => self.edit.select_all(),
        }
        cx.notify();
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.dragging && event.pressed_button == Some(MouseButton::Left) {
            let position = self.position_at(event.position);
            self.edit.move_to(position, true);
            cx.notify();
        }
    }

    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.dragging = false;
    }
}

impl Render for Field {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("field")
            .key_context("Field")
            .debug_selector(|| "field".into())
            .track_focus(&self.focus_handle)
            .cursor_text()
            .w_full()
            .on_action(cx.listener(|field, _: &Copy, _, cx| {
                field.copy(cx);
            }))
            .on_action(cx.listener(|field, _: &Paste, _, cx| field.paste(cx)))
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .child(FieldElement::new(cx.entity()))
    }
}

impl EntityInputHandler for Field {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.edit.bytes_at(range);
        *adjusted = Some(self.edit.to_utf16(range.clone()));
        self.edit.as_str().get(range).map(str::to_owned)
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.edit.to_utf16(self.edit.selected()),
            reversed: self.edit.is_reversed(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        Some(self.edit.to_utf16(self.composing.clone()?))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.composing = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.edit.bytes_at(range));
        let range = range
            .or(self.composing.take())
            .unwrap_or(self.edit.selected());
        self.change(|edit| edit.replace(range, text), cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.edit.bytes_at(range));
        let range = range
            .or(self.composing.take())
            .unwrap_or(self.edit.selected());
        let start = range.start;
        self.change(|edit| edit.replace(range, text), cx);
        let end = self.edit.cursor();
        self.composing = (end > start).then_some(start..end);
        if let Some(selected) = selected {
            // Counted from the start of the new text.
            let before = self.edit.to_utf16(0..start).end;
            let selected = self
                .edit
                .bytes_at(before + selected.start..before + selected.end);
            self.edit.select(selected);
        }
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (line, _) = self.drawn.as_ref()?;
        let range = self.edit.bytes_at(range);
        let at = |index| bounds.left() + line.x_for_index(index) - self.scrolled;
        Some(Bounds::from_corners(
            point(at(range.start), bounds.top()),
            point(at(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let position = self.position_at(point);
        Some(self.edit.to_utf16(position..position).start)
    }
}
