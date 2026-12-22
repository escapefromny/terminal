//! Text that appears when the mouse rests on something, and how shortcuts are written in it.

use gpui::{
    Action, AnyView, App, Context, FocusHandle, Hsla, IntoElement, Modifiers, ParentElement,
    Render, SharedString, Styled, Window, div, prelude::*, px,
};

use crate::palette::Palette;

struct Tip {
    text: SharedString,
    colors: [Hsla; 3],
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let [text, background, border] = self.colors;
        div()
            .px_2()
            .py_1()
            .rounded_sm()
            .border_1()
            .border_color(border)
            .bg(background)
            .text_size(px(12.0))
            .text_color(text)
            .child(self.text.clone())
    }
}

/// What to give an element's `tooltip`.
pub fn tip(
    text: impl Into<SharedString>,
    palette: &Palette,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    let colors = [palette.ansi[14], palette.bar, palette.ansi[10]].map(Hsla::from);
    move |_, cx| {
        let text = text.clone();
        cx.new(|_| Tip { text, colors }).into()
    }
}

/// How the shortcut for an action is written, if it has one.
pub fn shortcut(action: &dyn Action, focus: &FocusHandle, window: &Window) -> Option<String> {
    let binding = window.highest_precedence_binding_for_action_in(action, focus)?;
    let keys = binding.keystrokes().iter();
    let keys = keys.map(|keys| write_keys(keys.modifiers(), keys.key(), cfg!(target_os = "macos")));
    Some(keys.collect::<Vec<_>>().join(" "))
}

fn write_keys(modifiers: &Modifiers, key: &str, mac: bool) -> String {
    // In the order each system lists them.
    let names = if mac {
        ["⌃", "⌥", "⇧", "⌘"]
    } else {
        ["Ctrl+", "Alt+", "Shift+", "Super+"]
    };
    let held = [
        modifiers.control,
        modifiers.alt,
        modifiers.shift,
        modifiers.platform,
    ];
    let mut text: String = names
        .into_iter()
        .zip(held)
        .filter_map(|(name, held)| held.then_some(name))
        .collect();
    let mut characters = key.chars();
    text.extend(characters.next().into_iter().flat_map(char::to_uppercase));
    text.push_str(characters.as_str());
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_written_as_each_system_does() {
        let modifiers = Modifiers {
            alt: true,
            shift: true,
            platform: true,
            ..Modifiers::default()
        };
        assert_eq!(write_keys(&modifiers, "c", true), "⌥⇧⌘C");
        let modifiers = Modifiers {
            control: true,
            shift: true,
            ..Modifiers::default()
        };
        assert_eq!(write_keys(&modifiers, "f", false), "Ctrl+Shift+F");
        assert_eq!(write_keys(&Modifiers::default(), "pageup", false), "Pageup");
    }
}
