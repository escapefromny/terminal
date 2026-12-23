//! Finds the points in a program's output where blocks begin, end or are cleared.
//!
//! The emulator sees every byte too. It ignores the shell's OSC 133 marks, and acts on clears
//! without saying so, which is why they have to be noticed here.

/// Commands longer than this keep their block but not their text.
const MAX_OSC: usize = 256 * 1024;

/// Where the shell was when it drew a prompt.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Whereabouts {
    pub folder: Option<String>,
    pub branch: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    /// The shell is about to draw its prompt.
    PromptStart(Whereabouts),
    /// The folder the shell is in, which it can say apart from its prompt.
    Folder(Option<String>),
    /// The prompt ends here, and what is typed at it begins.
    PromptEnd,
    /// The shell is about to run a command.
    CommandStart {
        command: Option<String>,
    },
    CommandEnd {
        exit: Option<i32>,
    },
    /// What follows is a note of ours, in a block of its own.
    Note,
    /// The visible screen was cleared.
    ScreenCleared,
    /// Everything was cleared, including what had scrolled away.
    HistoryCleared,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Text,
    Escape,
    Csi,
    Osc,
    /// After an escape inside an OSC, which a backslash turns into its end.
    OscEscape,
}

/// Keeps its place between reads, so a sequence can arrive in pieces.
#[derive(Debug, Default)]
pub struct Scanner {
    state: State,
    /// The sequence so far, without its introducer.
    sequence: Vec<u8>,
}

impl Scanner {
    /// Finds the first mark in `bytes` and the index just past it. Call again with the rest.
    pub fn next(&mut self, bytes: &[u8]) -> Option<(usize, Mark)> {
        let mut index = 0;
        while index < bytes.len() {
            if self.state == State::Text {
                index += bytes[index..].iter().position(|&byte| byte == 0x1b)?;
            }
            let mark = self.step(bytes[index]);
            index += 1;
            if let Some(mark) = mark {
                return Some((index, mark));
            }
        }
        None
    }

    fn step(&mut self, byte: u8) -> Option<Mark> {
        match (self.state, byte) {
            (State::Osc, 0x07) | (State::OscEscape, b'\\') => {
                self.state = State::Text;
                return shell_mark(&self.sequence);
            }
            (State::Osc, 0x1b) => self.state = State::OscEscape,
            (_, 0x1b) => self.state = State::Escape,
            (_, 0x18 | 0x1a) => self.state = State::Text,
            (State::Osc, _) => {
                if self.sequence.len() <= MAX_OSC {
                    self.sequence.push(byte);
                }
            }
            (State::Escape | State::OscEscape, b'[') => self.begin(State::Csi),
            (State::Escape | State::OscEscape, b']') => self.begin(State::Osc),
            (State::Escape | State::OscEscape, b'c') => {
                self.state = State::Text;
                return Some(Mark::HistoryCleared);
            }
            (State::Csi, 0x40..=0x7e) => {
                self.state = State::Text;
                return match (self.sequence.as_slice(), byte) {
                    (b"2", b'J') => Some(Mark::ScreenCleared),
                    (b"3", b'J') => Some(Mark::HistoryCleared),
                    _ => None,
                };
            }
            (State::Csi, _) => {
                // Nothing of interest is longer than this.
                if self.sequence.len() < 8 {
                    self.sequence.push(byte);
                }
            }
            (State::Text | State::Escape | State::OscEscape, _) => self.state = State::Text,
        }
        None
    }

    fn begin(&mut self, state: State) {
        self.state = state;
        self.sequence.clear();
    }
}

fn shell_mark(osc: &[u8]) -> Option<Mark> {
    if osc == b"7133;note" {
        return Some(Mark::Note);
    }
    if let Some(url) = osc.strip_prefix(b"7;") {
        return Some(Mark::Folder(local_folder(url)));
    }
    let mut fields = osc.strip_prefix(b"133;")?.split(|&byte| byte == b';');
    match fields.next()? {
        b"A" => {
            let mut whereabouts = Whereabouts::default();
            for field in fields {
                let value = |name: &[u8]| {
                    let value = field.strip_prefix(name)?;
                    (!value.is_empty()).then(|| percent_decode(value))
                };
                if let Some(folder) = value(b"cwd=") {
                    whereabouts.folder = Some(folder);
                } else if let Some(branch) = value(b"branch=") {
                    whereabouts.branch = Some(branch);
                }
            }
            Some(Mark::PromptStart(whereabouts))
        }
        b"B" => Some(Mark::PromptEnd),
        b"C" => {
            let command = fields
                .find_map(|field| field.strip_prefix(b"cmdline_url="))
                .filter(|_| osc.len() <= MAX_OSC)
                .map(percent_decode);
            Some(Mark::CommandStart { command })
        }
        b"D" => {
            let exit = fields.next().and_then(|field| {
                let field = std::str::from_utf8(field).ok()?;
                field.parse().ok()
            });
            Some(Mark::CommandEnd { exit })
        }
        _ => None,
    }
}

/// The folder in `file://host/folder`, unless that is on another computer.
fn local_folder(url: &[u8]) -> Option<String> {
    let rest = url.strip_prefix(b"file://")?;
    let (host, folder) = rest.split_at(rest.iter().position(|&byte| byte == b'/')?);
    let host = std::str::from_utf8(host).ok()?;
    // Either can be given with a domain or without.
    let first = |name: &str| name.split('.').next().unwrap_or_default().to_lowercase();
    let ours = rustix::system::uname();
    let ours = first(&ours.nodename().to_string_lossy());
    let is_local = ["", "localhost", &ours].contains(&first(host).as_str());
    is_local.then(|| percent_decode(folder))
}

pub fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"_./ -".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn percent_decode(text: &[u8]) -> String {
    let digit = |byte: Option<&u8>| byte.and_then(|&byte| char::from(byte).to_digit(16));
    let mut decoded = Vec::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        if text[index] == b'%'
            && let (Some(high), Some(low)) =
                (digit(text.get(index + 1)), digit(text.get(index + 2)))
        {
            decoded.push((high * 16 + low) as u8);
            index += 3;
        } else {
            decoded.push(text[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every mark in `text`, with what came before each.
    fn scan_chunks<'a>(chunks: impl Iterator<Item = &'a [u8]>) -> Vec<Mark> {
        let mut scanner = Scanner::default();
        let mut marks = Vec::new();
        for mut chunk in chunks {
            while let Some((end, mark)) = scanner.next(chunk) {
                marks.push(mark);
                chunk = &chunk[end..];
            }
        }
        marks
    }

    fn scan(text: &str) -> Vec<Mark> {
        let whole = scan_chunks(std::iter::once(text.as_bytes()));
        let split = scan_chunks(text.as_bytes().chunks(1));
        assert_eq!(whole, split, "the result depends on how output was split");
        whole
    }

    const PROMPT: Mark = Mark::PromptStart(Whereabouts {
        folder: None,
        branch: None,
    });

    fn started(command: &str) -> Mark {
        Mark::CommandStart {
            command: Some(command.into()),
        }
    }

    #[test]
    fn shell_marks() {
        assert_eq!(scan("\x1b]133;A\x07"), [PROMPT]);
        assert_eq!(scan("\x1b]133;A;k=i\x1b\\"), [PROMPT]);
        assert_eq!(
            scan("\x1b]133;C;cmdline_url=ls%20-la%0Aecho %C3%A9\x07"),
            [started("ls -la\necho é")]
        );
        assert_eq!(
            scan("\x1b]133;C\x07"),
            [Mark::CommandStart { command: None }]
        );
        assert_eq!(
            scan("\x1b]133;D;127\x07\x1b]133;D\x07"),
            [
                Mark::CommandEnd { exit: Some(127) },
                Mark::CommandEnd { exit: None }
            ]
        );
    }

    #[test]
    fn a_prompt_says_where_it_is() {
        let at = |folder: Option<&str>, branch: Option<&str>| {
            Mark::PromptStart(Whereabouts {
                folder: folder.map(str::to_owned),
                branch: branch.map(str::to_owned),
            })
        };
        assert_eq!(
            scan("\x1b]133;A;cwd=/a%3Bb/%C3%A9;branch=me/fix\x07"),
            [at(Some("/a;b/é"), Some("me/fix"))]
        );
        assert_eq!(
            scan("\x1b]133;A;cwd=/tmp;branch=\x07"),
            [at(Some("/tmp"), None)]
        );
    }

    #[test]
    fn a_folder_can_come_by_itself() {
        let ours = rustix::system::uname();
        let ours = ours.nodename().to_string_lossy();
        for host in [
            "",
            "localhost",
            &ours,
            &format!("{}.lan", ours.to_uppercase()),
        ] {
            assert_eq!(
                scan(&format!("\x1b]7;file://{host}/a%20b/%C3%A9\x07")),
                [Mark::Folder(Some("/a b/é".into()))],
                "{host}"
            );
        }
        for other in ["file://some-other-computer/usr", "file://", "/usr", ""] {
            let marks = scan(&format!("\x1b]7;{other}\x07"));
            assert_eq!(marks, [Mark::Folder(None)], "{other}");
        }
    }

    #[test]
    fn a_mark_ends_where_its_sequence_does() {
        let mut scanner = Scanner::default();
        let text = b"before\x1b]133;A\x07after";
        let (end, _) = scanner.next(text).unwrap();
        assert_eq!(&text[end..], b"after");
        assert_eq!(scanner.next(&text[end..]), None);
    }

    #[test]
    fn clears() {
        // What `clear` sends.
        assert_eq!(
            scan("\x1b[3J\x1b[H\x1b[2J"),
            [Mark::HistoryCleared, Mark::ScreenCleared]
        );
        assert_eq!(scan("\x1bc"), [Mark::HistoryCleared]);
        assert!(scan("\x1b[J\x1b[0J\x1b[1J\x1b[?2J\x1b[22J\x1b[2K2J").is_empty());
    }

    #[test]
    fn everything_else_is_ignored() {
        for text in [
            "plain text",
            "\x1b]0;133;A\x07",
            "\x1b]133;P\x07",
            "\x1b]1337;A\x07",
            "\x1b]133\x07",
            "133;A\x07",
        ] {
            assert!(scan(text).is_empty(), "{text:?}");
        }
    }

    #[test]
    fn an_interrupted_sequence_does_not_hide_the_next() {
        assert_eq!(scan("\x1b]0;title\x1b]133;A\x07"), [PROMPT]);
        assert_eq!(scan("\x1b]0;title\x18\x1b]133;A\x07"), [PROMPT]);
        assert_eq!(scan("\x1b[3\x1b]133;A\x07"), [PROMPT]);
        assert_eq!(scan("\x1b\x1b\x1b[2J"), [Mark::ScreenCleared]);
    }

    #[test]
    fn a_broken_escape_in_a_command_is_kept() {
        assert_eq!(
            scan("\x1b]133;C;cmdline_url=100%%zz%4\x07"),
            [started("100%%zz%4")]
        );
    }

    #[test]
    fn a_huge_command_still_starts_a_block() {
        let text = format!("\x1b]133;C;cmdline_url={}\x07", "x".repeat(MAX_OSC));
        assert_eq!(scan(&text), [Mark::CommandStart { command: None }]);
    }
}
