//! Tells the parts of a command line apart, for coloring it.
//!
//! This goes by where things are and not by what they mean, so it is the same for any shell and
//! never says whether a command exists. Only the shell knows that.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Command,
    Flag,
    Argument,
}

/// Words that have another command after them.
const PREFIXES: [&str; 15] = [
    "sudo", "env", "exec", "command", "nohup", "time", "if", "then", "elif", "else", "while",
    "until", "do", "!", "{",
];

/// Each character's part. Blanks, pipes and the like have none.
pub fn parts(line: &[char]) -> Vec<Option<Part>> {
    let mut parts = vec![None; line.len()];
    // Whether the next word is a command, or where a redirection goes.
    let (mut is_command, mut is_target) = (true, false);
    let mut at = 0;
    while at < line.len() {
        let previous = at.checked_sub(1).map(|before| line[before]);
        match line[at] {
            // As in "2>&1", ">|" and "&>".
            '&' | '|' if matches!(previous, Some('<' | '>')) => {}
            '&' if line.get(at + 1) == Some(&'>') => {}
            '\n' | ';' | '|' | '&' | '(' => (is_command, is_target) = (true, false),
            ')' => is_command = false,
            '<' | '>' => is_target = true,
            blank if blank.is_whitespace() => {}
            _ => {
                let end = word_end(line, at);
                let word = &line[at..end];
                let part = if is_target {
                    is_target = false;
                    Some(Part::Argument)
                } else if word[0] == '-' {
                    is_command = false;
                    Some(Part::Flag)
                } else if !is_command {
                    (word != ['}']).then_some(Part::Argument)
                } else if is_assignment(word) {
                    Some(Part::Argument)
                } else {
                    let text: String = word.iter().collect();
                    is_command = PREFIXES.contains(&text.as_str());
                    (!matches!(text.as_str(), "!" | "{" | "}")).then_some(Part::Command)
                };
                parts[at..end].fill(part);
                at = end;
                continue;
            }
        }
        at += 1;
    }
    parts
}

/// Where a word ends, with whatever is in quotes. A quote that is still open goes on to the end.
fn word_end(line: &[char], start: usize) -> usize {
    let mut quote = None;
    let mut at = start;
    while at < line.len() {
        match (quote, line[at]) {
            // It goes with the next character, whatever that is.
            (None | Some('"' | '`'), '\\') => at += 1,
            (None, mark @ ('\'' | '"' | '`')) => quote = Some(mark),
            (Some(open), mark) if mark == open => quote = None,
            (None, '|' | '&' | ';' | '(' | ')' | '<' | '>') => return at,
            (None, blank) if blank.is_whitespace() => return at,
            _ => {}
        }
        at += 1;
    }
    line.len()
}

/// Whether a word sets a variable for the command after it.
fn is_assignment(word: &[char]) -> bool {
    let name = word.iter().position(|&character| character == '=');
    name.is_some_and(|end| {
        let name = &word[..end];
        let is_named = name
            .iter()
            .all(|&character| character == '_' || character.is_ascii_alphanumeric());
        is_named && name.first().is_some_and(|first| !first.is_ascii_digit())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A letter for each character's part: command, flag, argument or none.
    fn shown(line: &str) -> String {
        let line: Vec<_> = line.chars().collect();
        let letter = |part| match part {
            Some(Part::Command) => 'c',
            Some(Part::Flag) => 'f',
            Some(Part::Argument) => 'a',
            None => '.',
        };
        parts(&line).into_iter().map(letter).collect()
    }

    #[track_caller]
    fn check(cases: &[(&str, &str)]) {
        for (line, expected) in cases {
            assert_eq!(shown(line), *expected, "{line}");
        }
    }

    #[test]
    fn a_command_has_flags_and_arguments() {
        check(&[
            ("", ""),
            ("ls", "cc"),
            ("ls -l a.pdf", "cc.ff.aaaaa"),
            ("  ls --all -", "..cc.fffff.f"),
            ("é 漢", "c.a"),
        ]);
    }

    #[test]
    fn another_can_follow() {
        check(&[
            ("a b | c -d", "c.a...c.ff"),
            ("a&&b||c;d&e", "c..c..c.c.c"),
            ("a\nb", "c.c"),
            ("a $(b c) d", "c.a.c.a..a"),
            ("(a b)", ".c.a."),
        ]);
    }

    #[test]
    fn quotes_hold_a_word_together() {
        check(&[
            ("a 'b | c' d", "c.aaaaaaa.a"),
            (r#"a "b \" c" d"#, "c.aaaaaaaa.a"),
            (r"a b\ c", "c.aaaa"),
            (r"a 'b\' c", "c.aaaa.a"),
            // Until it is closed, everything is in it.
            ("a 'b | c", "c.aaaaaa"),
            (r"a \", "c.a"),
        ]);
    }

    #[test]
    fn a_redirection_goes_somewhere() {
        check(&[
            ("a > b c", "c...a.a"),
            ("a 2>&1 | b", "c.a..a...c"),
            ("a &> b", "c....a"),
            ("a >| b", "c....a"),
            ("> b a", "..a.c"),
            ("a > -b", "c...aa"),
            ("a <(b)", "c...c."),
        ]);
    }

    #[test]
    fn some_words_come_before_a_command() {
        check(&[
            ("sudo ls a", "cccc.cc.a"),
            ("sudo -u me", "cccc.ff.aa"),
            ("A=1 b c=2", "aaa.c.aaa"),
            ("1=2 b", "ccc.a"),
            ("if a; then b", "cc.c..cccc.c"),
            ("! { a; }", "....c..."),
        ]);
    }
}
