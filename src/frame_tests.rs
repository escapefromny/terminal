use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::Config;
use alacritty_terminal::vte::ansi::Processor;

use super::*;
use crate::session::GridSize;

fn term(output: &str) -> Term<VoidListener> {
    let size = GridSize {
        columns: 20,
        lines: 4,
        cell_width: 8,
        cell_height: 16,
    };
    let mut term = Term::new(Config::default(), &size, VoidListener);
    let mut parser: Processor = Processor::new();
    parser.advance(&mut term, output.as_bytes());
    term
}

fn capture(output: &str) -> Frame {
    Frame::capture(&term(output), &Palette::solarized_dark(), true)
}

fn text(frame: &Frame) -> Vec<(usize, usize, &str)> {
    let spans = frame.spans.iter();
    spans
        .map(|span| (span.line, span.column, span.text.as_str()))
        .collect()
}

#[test]
fn an_empty_grid_draws_only_the_cursor() {
    let frame = capture("");
    assert!(frame.fills.is_empty());
    assert!(frame.spans.is_empty());
    let cursor = frame.cursor.unwrap();
    assert_eq!((cursor.line, cursor.column, cursor.columns), (0, 0, 1));
    assert_eq!(cursor.shape, CursorShape::Block);
}

#[test]
fn text_is_grouped_by_line_with_blanks_trimmed() {
    let frame = capture("ls -la   \r\n  two");
    assert_eq!(text(&frame), [(0, 0, "ls -la"), (1, 2, "two")]);
}

#[test]
fn a_style_change_starts_a_new_span() {
    let frame = capture("ab\x1b[1;31mcd\x1b[0mef");
    assert_eq!(text(&frame), [(0, 0, "ab"), (0, 2, "cd"), (0, 4, "ef")]);
    let red = frame.spans[1].style;
    assert_eq!(red.color, Palette::solarized_dark().ansi[1]);
    assert!(red.bold && !red.italic);
}

#[test]
fn other_characters_stand_alone_on_the_grid() {
    let frame = capture("a─b漢c");
    assert_eq!(
        text(&frame),
        [
            (0, 0, "a"),
            (0, 1, "─"),
            (0, 2, "b"),
            (0, 3, "漢"),
            (0, 5, "c")
        ]
    );
}

#[test]
fn combining_marks_stay_with_their_letter() {
    let frame = capture("xe\u{301}y");
    assert_eq!(text(&frame), [(0, 0, "x"), (0, 1, "e\u{301}"), (0, 2, "y")]);
}

#[test]
fn tabs_are_blank() {
    let frame = capture("a\tb");
    let shown: String = text(&frame).iter().map(|(_, _, text)| *text).collect();
    assert_eq!(shown, "a       b");
}

#[test]
fn hidden_text_is_not_drawn() {
    assert_eq!(text(&capture("\x1b[8msecret\x1b[0mok")), [(0, 6, "ok")]);
}

#[test]
fn backgrounds_merge_per_line() {
    let frame = capture("\x1b[44m   \x1b[0m \x1b[41mx\x1b[0m");
    let palette = Palette::solarized_dark();
    let fill = |column, columns, color| Fill {
        line: 0,
        column,
        columns,
        color,
    };
    assert_eq!(
        frame.fills,
        [fill(0, 3, palette.ansi[4]), fill(4, 1, palette.ansi[1])]
    );
}

#[test]
fn inverse_swaps_colors() {
    let frame = capture("\x1b[7mx");
    let palette = Palette::solarized_dark();
    assert_eq!(frame.fills[0].color, palette.foreground);
    assert_eq!(frame.spans[0].style.color, palette.background);
}

#[test]
fn underlined_blanks_are_kept() {
    let frame = capture("\x1b[4ma  \x1b[0m");
    assert_eq!(text(&frame), [(0, 0, "a  ")]);
    let underline = frame.spans[0].style.underline.unwrap();
    assert_eq!(underline.0, Underline::Straight);
}

#[test]
fn curly_underlines_keep_their_color() {
    let frame = capture("\x1b[4:3;58:2::255:0:0mx");
    let underline = frame.spans[0].style.underline.unwrap();
    assert_eq!(underline, (Underline::Curly, Rgb::hex(0xff0000)));
}

#[test]
fn text_under_the_cursor_contrasts_with_it() {
    let frame = capture("ab\r");
    assert_eq!(text(&frame), [(0, 0, "a"), (0, 1, "b")]);
    assert_eq!(frame.spans[0].style.color, frame.background);
}

#[test]
fn the_cursor_covers_wide_characters() {
    assert_eq!(capture("漢\r").cursor.unwrap().columns, 2);
}

#[test]
fn an_unfocused_cursor_is_hollow() {
    let frame = Frame::capture(&term("ab\r"), &Palette::solarized_dark(), false);
    assert_eq!(frame.cursor.unwrap().shape, CursorShape::HollowBlock);
    assert_eq!(text(&frame), [(0, 0, "ab")]);
}

#[test]
fn programs_can_hide_the_cursor() {
    assert_eq!(capture("\x1b[?25l").cursor, None);
}

#[test]
fn scrolling_back_shows_history_and_moves_the_cursor_away() {
    let mut term = term("1\r\n2\r\n3\r\n4\r\n5\r\n6");
    let palette = Palette::solarized_dark();
    let bottom = Frame::capture(&term, &palette, true);
    assert_eq!(text(&bottom)[0], (0, 0, "3"));

    term.scroll_display(Scroll::Top);
    let top = Frame::capture(&term, &palette, true);
    assert_eq!(
        text(&top),
        [(0, 0, "1"), (1, 0, "2"), (2, 0, "3"), (3, 0, "4")]
    );
    assert_eq!(top.cursor, None);
}

#[test]
fn selected_cells_are_highlighted() {
    let mut term = term("hello");
    let start = Point::new(Line(0), Column(1));
    let mut selection = Selection::new(SelectionType::Simple, start, Side::Left);
    selection.update(Point::new(Line(0), Column(3)), Side::Right);
    term.selection = Some(selection);

    let palette = Palette::solarized_dark();
    let frame = Frame::capture(&term, &palette, true);
    let fill = Fill {
        line: 0,
        column: 1,
        columns: 3,
        color: palette.selection,
    };
    assert_eq!(frame.fills, [fill]);
}

#[test]
fn a_program_can_change_the_background() {
    let frame = capture("\x1b]11;#102030\x07x");
    assert_eq!(frame.background, Rgb::hex(0x102030));
    assert!(frame.fills.is_empty());
}
