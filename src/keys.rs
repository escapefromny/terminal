//! Turns key presses into the bytes a program expects.
//!
//! Plain text is not handled here: it arrives through the platform's text input, which is what
//! makes dead keys, accents and input methods work.

use alacritty_terminal::term::TermMode;
use gpui::{Keystroke, Modifiers};

/// Conventions that differ between the Mac and everywhere else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyStyle {
    /// Option types special characters, and Cmd or Option edits the prompt.
    Mac,
    /// Alt sends an escape prefix.
    Pc,
}

impl KeyStyle {
    pub const NATIVE: Self = if cfg!(target_os = "macos") {
        Self::Mac
    } else {
        Self::Pc
    };
}

/// Returns the bytes for a key, or `None` if it should be left to bindings or text input.
pub fn encode(keystroke: &Keystroke, mode: TermMode, style: KeyStyle) -> Option<Vec<u8>> {
    let key = keystroke.key.as_str();
    let modifiers = keystroke.modifiers;

    if style == KeyStyle::Mac
        && !mode.contains(TermMode::ALT_SCREEN)
        && let Some(bytes) = mac_line_editing(key, modifiers)
    {
        return Some(bytes.to_vec());
    }
    if modifiers.platform {
        return None;
    }

    simple(key, modifiers)
        .or_else(|| navigation(key, modifiers, mode))
        .or_else(|| character(key, modifiers, style))
}

/// The usual Mac editing shortcuts, as the control characters zsh and readline bind.
fn mac_line_editing(key: &str, modifiers: Modifiers) -> Option<&'static [u8]> {
    if modifiers.control || modifiers.shift {
        return None;
    }
    match (modifiers.platform, modifiers.alt, key) {
        (true, false, "left") => Some(b"\x01"),
        (true, false, "right") => Some(b"\x05"),
        (true, false, "backspace") => Some(b"\x15"),
        (false, true, "left") => Some(b"\x1bb"),
        (false, true, "right") => Some(b"\x1bf"),
        _ => None,
    }
}

fn simple(key: &str, modifiers: Modifiers) -> Option<Vec<u8>> {
    let bytes: &[u8] = match key {
        "enter" => b"\r",
        "tab" if modifiers.shift => b"\x1b[Z",
        "tab" => b"\t",
        "escape" => b"\x1b",
        "backspace" if modifiers.control => b"\x08",
        "backspace" => b"\x7f",
        _ => return None,
    };
    Some(with_alt_prefix(bytes, modifiers.alt))
}

fn navigation(key: &str, modifiers: Modifiers, mode: TermMode) -> Option<Vec<u8>> {
    enum Form {
        /// Ends in a letter; cursor keys change prefix in application mode.
        Letter {
            suffix: char,
            cursor: bool,
        },
        Tilde(u8),
    }
    use Form::{Letter, Tilde};

    let cursor = |suffix| Letter {
        suffix,
        cursor: true,
    };
    let function = |suffix| Letter {
        suffix,
        cursor: false,
    };
    let form = match key {
        "up" => cursor('A'),
        "down" => cursor('B'),
        "right" => cursor('C'),
        "left" => cursor('D'),
        "home" => cursor('H'),
        "end" => cursor('F'),
        "insert" => Tilde(2),
        "delete" => Tilde(3),
        "pageup" => Tilde(5),
        "pagedown" => Tilde(6),
        "f1" => function('P'),
        "f2" => function('Q'),
        "f3" => function('R'),
        "f4" => function('S'),
        "f5" => Tilde(15),
        "f6" => Tilde(17),
        "f7" => Tilde(18),
        "f8" => Tilde(19),
        "f9" => Tilde(20),
        "f10" => Tilde(21),
        "f11" => Tilde(23),
        "f12" => Tilde(24),
        _ => return None,
    };

    let modifier = 1
        + u8::from(modifiers.shift)
        + 2 * u8::from(modifiers.alt)
        + 4 * u8::from(modifiers.control);
    let sequence = match (form, modifier) {
        (Letter { suffix, cursor }, 1) => {
            let application = !cursor || mode.contains(TermMode::APP_CURSOR);
            format!("\x1b{}{suffix}", if application { 'O' } else { '[' })
        }
        (Letter { suffix, .. }, _) => format!("\x1b[1;{modifier}{suffix}"),
        (Tilde(number), 1) => format!("\x1b[{number}~"),
        (Tilde(number), _) => format!("\x1b[{number};{modifier}~"),
    };
    Some(sequence.into_bytes())
}

fn character(key: &str, modifiers: Modifiers, style: KeyStyle) -> Option<Vec<u8>> {
    if modifiers.control {
        let byte = control_byte(key)?;
        return Some(with_alt_prefix(&[byte], modifiers.alt));
    }
    if !modifiers.alt || style == KeyStyle::Mac {
        return None;
    }
    let text = match key {
        "space" => " ".to_owned(),
        _ if key.chars().count() != 1 => return None,
        _ if modifiers.shift => key.to_uppercase(),
        _ => key.to_owned(),
    };
    Some(with_alt_prefix(text.as_bytes(), true))
}

fn control_byte(key: &str) -> Option<u8> {
    if key == "space" {
        return Some(0);
    }
    let &[byte] = key.as_bytes() else {
        return None;
    };
    match byte.to_ascii_uppercase() {
        byte @ b'@'..=b'_' => Some(byte & 0x1f),
        b'/' | b'-' => Some(0x1f),
        b'?' => Some(0x7f),
        _ => None,
    }
}

fn with_alt_prefix(bytes: &[u8], alt: bool) -> Vec<u8> {
    let mut result = Vec::with_capacity(bytes.len() + 1);
    if alt {
        result.push(0x1b);
    }
    result.extend_from_slice(bytes);
    result
}

/// Whether a key is Ctrl and one letter, with nothing else held.
fn is_control(keystroke: &Keystroke, letter: &str) -> bool {
    keystroke.key == letter && keystroke.modifiers == Modifiers::control()
}

pub fn is_control_c(keystroke: &Keystroke) -> bool {
    is_control(keystroke, "c")
}

/// Whether a key is Ctrl-V meaning paste. The Mac has Cmd-V for that, and full-screen programs
/// have their own uses for Ctrl-V, such as selecting columns in vim.
pub fn is_paste(keystroke: &Keystroke, full_screen: bool, style: KeyStyle) -> bool {
    style == KeyStyle::Pc && !full_screen && is_control(keystroke, "v")
}

/// Whether a key is Ctrl and a letter that edits text on a PC. The Mac has Cmd for that.
pub fn is_edit(keystroke: &Keystroke, letter: &str, style: KeyStyle) -> bool {
    style == KeyStyle::Pc && is_control(keystroke, letter)
}

/// Prepares pasted text for the program that will receive it.
pub fn encode_paste(text: &str, mode: TermMode) -> Vec<u8> {
    if mode.contains(TermMode::BRACKETED_PASTE) {
        // Without escapes, the text can't contain the marker that ends the paste early and have
        // the rest treated as typing.
        format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', "")).into_bytes()
    } else {
        text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }
}

/// Puts other text in a shell's line, whose cursor is at the end of what is there.
pub fn replace_line(line: &str, text: &str, mode: TermMode) -> Vec<u8> {
    // More than it takes does no harm, as when the shell removes an accent along with its letter.
    let mut keys = vec![0x7f; line.chars().count()];
    if !text.is_empty() {
        keys.extend(encode_paste(text, mode));
        // zsh highlights what was pasted until the cursor moves.
        let introducer = if mode.contains(TermMode::APP_CURSOR) {
            b'O'
        } else {
            b'['
        };
        keys.extend([0x1b, introducer, b'D', 0x1b, introducer, b'C']);
    }
    keys
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
