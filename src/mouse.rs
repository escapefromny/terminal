//! Mouse reports, for programs that ask for the mouse.

use alacritty_terminal::term::TermMode;
use gpui::{Modifiers, MouseButton};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseAction {
    Press(MouseButton),
    Release(MouseButton),
    /// Movement, with whichever button is held.
    Move(Option<MouseButton>),
    WheelUp,
    WheelDown,
}

/// Encodes a mouse action at a zero-based cell, or `None` if the program didn't ask for it.
pub fn encode(
    action: MouseAction,
    column: usize,
    line: usize,
    modifiers: Modifiers,
    mode: TermMode,
) -> Option<Vec<u8>> {
    let wanted = match action {
        MouseAction::Move(None) => mode.contains(TermMode::MOUSE_MOTION),
        MouseAction::Move(Some(_)) => {
            mode.intersects(TermMode::MOUSE_MOTION | TermMode::MOUSE_DRAG)
        }
        _ => mode.intersects(TermMode::MOUSE_MODE),
    };
    if !wanted {
        return None;
    }

    let sgr = mode.contains(TermMode::SGR_MOUSE);
    let mut code = match action {
        MouseAction::Press(button) => button_code(button)?,
        // Only SGR reports say which button was released.
        MouseAction::Release(button) if sgr => button_code(button)?,
        MouseAction::Release(button) => button_code(button).map(|_| 3)?,
        MouseAction::Move(Some(button)) => 32 + button_code(button)?,
        MouseAction::Move(None) => 32 + 3,
        MouseAction::WheelUp => 64,
        MouseAction::WheelDown => 65,
    };
    code += 4 * u8::from(modifiers.shift)
        + 8 * u8::from(modifiers.alt)
        + 16 * u8::from(modifiers.control);

    if sgr {
        let suffix = if matches!(action, MouseAction::Release(_)) {
            'm'
        } else {
            'M'
        };
        let report = format!("\x1b[<{code};{};{}{suffix}", column + 1, line + 1);
        return Some(report.into_bytes());
    }

    // The original protocol sends coordinates as single bytes and can't reach past cell 222.
    let coordinate = |cell: usize| u8::try_from(cell + 33).ok();
    Some(vec![
        0x1b,
        b'[',
        b'M',
        32 + code,
        coordinate(column)?,
        coordinate(line)?,
    ])
}

fn button_code(button: MouseButton) -> Option<u8> {
    match button {
        MouseButton::Left => Some(0),
        MouseButton::Middle => Some(1),
        MouseButton::Right => Some(2),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: MouseButton = MouseButton::Left;

    fn sgr(action: MouseAction, mode: TermMode) -> Option<String> {
        encode(
            action,
            4,
            9,
            Modifiers::default(),
            mode | TermMode::SGR_MOUSE,
        )
        .map(|bytes| String::from_utf8(bytes).unwrap())
    }

    #[test]
    fn nothing_is_sent_unless_asked_for() {
        for action in [
            MouseAction::Press(LEFT),
            MouseAction::Release(LEFT),
            MouseAction::Move(Some(LEFT)),
            MouseAction::WheelUp,
        ] {
            assert_eq!(sgr(action, TermMode::NONE), None);
        }
    }

    #[test]
    fn sgr_reports() {
        let mode = TermMode::MOUSE_REPORT_CLICK;
        for (action, expected) in [
            (MouseAction::Press(LEFT), "\x1b[<0;5;10M"),
            (MouseAction::Release(LEFT), "\x1b[<0;5;10m"),
            (MouseAction::Press(MouseButton::Right), "\x1b[<2;5;10M"),
            (MouseAction::WheelUp, "\x1b[<64;5;10M"),
            (MouseAction::WheelDown, "\x1b[<65;5;10M"),
        ] {
            assert_eq!(sgr(action, mode).as_deref(), Some(expected));
        }
    }

    #[test]
    fn movement_depends_on_the_mode() {
        let drag = MouseAction::Move(Some(LEFT));
        let hover = MouseAction::Move(None);
        assert_eq!(sgr(drag, TermMode::MOUSE_REPORT_CLICK), None);
        assert_eq!(sgr(hover, TermMode::MOUSE_DRAG), None);
        assert_eq!(
            sgr(drag, TermMode::MOUSE_DRAG).as_deref(),
            Some("\x1b[<32;5;10M")
        );
        assert_eq!(
            sgr(hover, TermMode::MOUSE_MOTION).as_deref(),
            Some("\x1b[<35;5;10M")
        );
    }

    #[test]
    fn modifiers_are_included() {
        let modifiers = Modifiers {
            control: true,
            alt: true,
            ..Modifiers::default()
        };
        let mode = TermMode::MOUSE_REPORT_CLICK | TermMode::SGR_MOUSE;
        let report = encode(MouseAction::Press(LEFT), 0, 0, modifiers, mode).unwrap();
        assert_eq!(report, b"\x1b[<24;1;1M");
    }

    #[test]
    fn original_protocol() {
        let mode = TermMode::MOUSE_REPORT_CLICK;
        let at = |action, column| encode(action, column, 0, Modifiers::default(), mode);
        assert_eq!(
            at(MouseAction::Press(LEFT), 0).unwrap(),
            [0x1b, b'[', b'M', 32, 33, 33]
        );
        assert_eq!(
            at(MouseAction::Release(LEFT), 0).unwrap(),
            [0x1b, b'[', b'M', 35, 33, 33]
        );
        assert!(at(MouseAction::Press(LEFT), 222).is_some());
        assert!(at(MouseAction::Press(LEFT), 223).is_none());
    }
}
