use alacritty_terminal::event::VoidListener;

use super::*;
use crate::feed::Feed;
use crate::screen::BLOCK_PADDING;
use crate::screen::selection::{Spot, Unit};
use crate::session::GridSize;

const ROW: f32 = 16.0;

fn screen(output: &str) -> Screen<VoidListener> {
    let size = GridSize {
        columns: 20,
        lines: 4,
        cell_width: 8,
        cell_height: 16,
    };
    let mut screen = Screen::new(&size, VoidListener);
    Feed::default().write(&mut screen, output.as_bytes());
    screen
}

fn capture_all(screen: &mut Screen<VoidListener>, focused: bool) -> Frame {
    let viewing = Viewing {
        palette: &Palette::solarized_dark(),
        focused,
        cursor_shows: true,
        height: 4.0 * ROW + 2.0 * BLOCK_PADDING,
        row_height: ROW,
        pins_prompt: false,
        colors_input: true,
    };
    Frame::capture(screen, viewing)
}

/// Captures output that makes a single block.
fn capture(output: &str) -> BlockFrame {
    let mut frame = capture_all(&mut screen(output), true);
    assert_eq!(frame.blocks.len(), 1);
    frame.blocks.remove(0)
}

fn text(frame: &BlockFrame) -> Vec<(usize, usize, &str)> {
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
    assert_eq!(
        frame.spans[0].style.color,
        Palette::solarized_dark().background
    );
}

#[test]
fn the_cursor_covers_wide_characters() {
    assert_eq!(capture("漢\r").cursor.unwrap().columns, 2);
}

#[test]
fn an_unfocused_cursor_is_hollow() {
    let frame = capture_all(&mut screen("ab\r"), false).blocks.remove(0);
    assert_eq!(frame.cursor.unwrap().shape, CursorShape::HollowBlock);
    assert_eq!(text(&frame), [(0, 0, "ab")]);
}

#[test]
fn programs_can_hide_the_cursor() {
    assert_eq!(capture("\x1b[?25l").cursor, None);
}

#[test]
fn only_rows_in_view_are_captured() {
    let mut screen = screen("1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\n9");
    let bottom = capture_all(&mut screen, true).blocks.remove(0);
    assert_eq!(bottom.top, -5.0 * ROW);
    assert_eq!(text(&bottom).last(), Some(&(8, 0, "9")));
    assert_eq!(text(&bottom)[0].0, 4, "the row under the padding shows too");
    assert!(bottom.cursor.is_some());

    screen.scroll_to_top();
    let top = capture_all(&mut screen, true).blocks.remove(0);
    assert_eq!(top.top, 0.0);
    assert_eq!(text(&top)[0], (0, 0, "1"));
    assert_eq!(text(&top).len(), 5);
}

#[test]
fn blocks_are_stacked_and_divided() {
    let output = "\x1b]133;A\x07$ no\r\n\x1b]133;C\x07\x1b]133;D;1\x07\x1b]133;A\x07$ ";
    let mut screen = screen(output);
    screen.toggle_block(0);
    let blocks = capture_all(&mut screen, true).blocks;
    assert_eq!(blocks.len(), 2);
    let (first, second) = (&blocks[0], &blocks[1]);
    assert_eq!(first.height, ROW + 2.0 * BLOCK_PADDING);
    assert_eq!((first.top, second.top), (0.0, first.height));
    assert_eq!((first.divided, second.divided), (false, true));
    assert_eq!((first.failed, second.failed), (true, false));
    assert_eq!((first.selected, second.selected), (true, false));
    assert!(first.cursor.is_none() && second.cursor.is_some());
}

#[test]
fn a_full_screen_program_hides_the_blocks() {
    let mut screen = screen("\x1b]133;A\x07a\r\n\x1b]133;A\x07b\x1b[?1049h\x1b[Hx");
    let blocks = capture_all(&mut screen, true).blocks;
    assert_eq!(blocks.len(), 1);
    assert_eq!((blocks[0].top, blocks[0].spacing.rows), (0.0, 4));
    assert!(!blocks[0].divided);
    assert_eq!(text(&blocks[0])[0], (0, 0, "x"));
}

#[test]
fn selected_cells_are_highlighted() {
    let mut screen = screen("hello");
    let spot = |column| Spot {
        block: 0,
        row: 0,
        column,
        right_half: false,
    };
    screen.select(Unit::Character, spot(1));
    screen.extend_selection(spot(4));
    let frame = capture_all(&mut screen, true).blocks.remove(0);
    let fill = Fill {
        line: 0,
        column: 1,
        columns: 3,
        color: Palette::solarized_dark().selection,
    };
    assert_eq!(frame.fills, [fill]);
}

#[test]
fn a_program_can_change_the_background() {
    let frame = capture_all(&mut screen("\x1b]11;#102030\x07x"), true);
    assert_eq!(frame.background, Rgb::hex(0x102030));
    assert!(frame.blocks[0].fills.is_empty());
}

#[test]
fn a_pinned_command_is_captured_as_it_was_shown() {
    let rows: String = (0..30).map(|row| format!("{row}\r\n")).collect();
    // A blank line, then the prompt, as many are drawn.
    let output = format!(
        "\x1b]133;A\x07\r\n\x1b[31m$\x1b[0m seq\r\n\x1b]133;C;cmdline_url=seq\x07{rows}\x1b]133;D;1\x07\x1b]133;A\x07$ "
    );
    let mut screen = screen(&output);
    let viewing = Viewing {
        palette: &Palette::solarized_dark(),
        focused: true,
        cursor_shows: true,
        height: 10.0 * ROW,
        row_height: ROW,
        pins_prompt: false,
        colors_input: true,
    };
    let frame = Frame::capture(&mut screen, viewing);
    let pinned = frame.pinned.unwrap();
    assert_eq!(text(&pinned), [(0, 0, "$"), (0, 2, "seq")]);
    assert_eq!(pinned.spans[0].style.color, viewing.palette.ansi[1]);
    assert_eq!((pinned.first_row, pinned.spacing.rows), (1, 1));
    assert_eq!(
        (pinned.top, pinned.height),
        (0.0, ROW + 2.0 * BLOCK_PADDING)
    );
    assert!(pinned.failed && !pinned.selected && pinned.cursor.is_none());

    screen.toggle_block(0);
    assert!(
        Frame::capture(&mut screen, viewing)
            .pinned
            .unwrap()
            .selected
    );
    screen.scroll_to_top();
    assert_eq!(Frame::capture(&mut screen, viewing).pinned, None);
}

#[test]
fn what_was_searched_for_stands_out() {
    use crate::screen::filter::Filter;
    use crate::screen::search::Query;

    let output =
        "\x1b]133;A\x07$ x\r\n\x1b]133;C\x07one\r\ntwo\r\none\r\n\x1b]133;D\x07\x1b]133;A\x07";
    let mut screen = screen(output);
    let palette = Palette::solarized_dark();
    let query = Query {
        text: "ne".into(),
        ..Query::default()
    };
    screen.set_filter(
        0,
        Some(Filter {
            query: query.clone(),
            ..Filter::default()
        }),
    );
    screen.scroll_to_top();
    let frame = capture_all(&mut screen, true).blocks.remove(0);
    assert!(frame.filtered);
    // The hidden line leaves no gap.
    let shown = [
        (0, 0, "$ x"),
        (1, 0, "o"),
        (1, 1, "ne"),
        (2, 0, "o"),
        (2, 1, "ne"),
    ];
    assert_eq!(text(&frame), shown);
    assert_eq!(frame.spans[2].style.color, palette.ansi[3]);
    assert!(frame.fills.is_empty());

    screen.find(&query, None);
    let frame = capture_all(&mut screen, true).blocks.remove(0);
    let fills: Vec<_> = frame
        .fills
        .iter()
        .map(|it| (it.line, it.column, it.color))
        .collect();
    assert_eq!(fills, [(1, 1, palette.ansi[9]), (2, 1, palette.ansi[3])]);
    assert_eq!(frame.spans[2].style.color, palette.background);
}

#[test]
fn commands_are_bold_and_prompts_are_not() {
    let output = "\x1b]133;A\x07$ ls\r\n\x1b]133;C;cmdline_url=ls\x07out";
    let frame = capture(output);
    assert_eq!(text(&frame), [(0, 0, "$"), (0, 2, "ls"), (1, 0, "out")]);
    let bold: Vec<_> = frame.spans.iter().map(|span| span.style.bold).collect();
    assert_eq!(bold, [false, true, false]);
}

#[test]
fn theme_colors_that_cannot_be_read_are_changed() {
    let palette = Palette::solarized_dark();
    let color = |text: &str| capture(text).spans[0].style.color;
    // Bright black is the background's own color.
    assert_ne!(color("\x1b[90mx"), palette.ansi[8]);
    assert_ne!(color("\x1b[38;5;8mx"), palette.ansi[8]);
    assert_eq!(color("\x1b[34mx"), palette.ansi[4]);
    // A program that names an exact color means it.
    assert_eq!(color("\x1b[38;2;0;43;54mx"), palette.background);
    // On something else it may be fine as it is.
    assert_eq!(color("\x1b[90;47mx"), palette.ansi[8]);
    assert_ne!(color("\x1b[7;100;30mx"), palette.ansi[8]);
}

#[test]
fn the_arrows_of_a_prompt_keep_the_color_they_continue() {
    let palette = Palette::solarized_dark();
    let frame = capture("\x1b[30m\u{e0b0}");
    assert_eq!(frame.spans[0].style.color, palette.ansi[0]);
}

#[test]
fn a_blinking_cursor_keeps_its_place_while_it_is_out_of_sight() {
    let mut screen = screen("ab");
    let palette = Palette::solarized_dark();
    let mut cursor = |focused, cursor_shows| {
        let viewing = Viewing {
            palette: &palette,
            focused,
            cursor_shows,
            height: 100.0,
            row_height: ROW,
            pins_prompt: false,
            colors_input: true,
        };
        let frame = Frame::capture(&mut screen, viewing);
        frame.blocks[0].cursor.unwrap()
    };
    let (shown, hidden) = (cursor(true, true), cursor(true, false));
    assert_eq!(shown.shape, CursorShape::Block);
    assert_eq!(hidden.shape, CursorShape::Hidden);
    assert_eq!(hidden.column, shown.column);
    assert_eq!(cursor(false, false).shape, CursorShape::HollowBlock);
}

#[test]
fn what_is_typed_is_colored_until_it_runs() {
    let palette = Palette::solarized_dark();
    let mut screen = screen("\x1b]133;A\x07$ \x1b]133;B\x07ls -l a");
    let mut colors = |more: &str| {
        Feed::default().write(&mut screen, more.as_bytes());
        let frame = capture_all(&mut screen, true).blocks.remove(0);
        let spans = frame.spans.into_iter();
        spans
            .map(|span| (span.text, span.style.color))
            .collect::<Vec<_>>()
    };
    let expected = [
        ("$", palette.foreground),
        ("ls", palette.ansi[2]),
        ("-l", palette.ansi[3]),
        ("a", palette.ansi[6]),
    ];
    let expected = expected.map(|(text, color)| (text.to_owned(), color));
    assert_eq!(colors(""), expected);
    let ran = colors("\r\n\x1b]133;C;cmdline_url=ls%20-l%20a\x07");
    assert!(
        ran.iter().all(|(_, color)| *color == palette.foreground),
        "{ran:?}"
    );
}
