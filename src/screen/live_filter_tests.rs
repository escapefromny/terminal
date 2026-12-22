//! Filtering a command that is still running.

use super::super::filter::Filter;
use super::super::search::Query;
use super::*;

fn matching(text: &str) -> Filter {
    Filter {
        query: Query {
            text: text.into(),
            ..Query::default()
        },
        ..Filter::default()
    }
}

/// Starts a command and filters it.
fn filtered(filter: Filter) -> Shell {
    let mut shell = Shell::new();
    shell.start("tail");
    shell.screen.set_filter(0, Some(filter));
    shell
}

/// What is left of the block at an index.
fn left(shell: &mut Shell, index: usize) -> Vec<String> {
    shell.screen.update_filter();
    let block = shell.screen.block(index);
    let row = |shown| {
        let row = block.row_at(shown);
        rows::text(block.grid, (row, 0), (row, usize::MAX))
    };
    (0..block.shown_rows()).map(row).collect()
}

#[test]
fn output_is_filtered_as_it_arrives() {
    let mut shell = filtered(matching("err"));
    shell.write("ok 1\r\nerr 1\r\nok 2\r\n");
    // The empty line at the end is where the cursor is.
    assert_eq!(left(&mut shell, 0), ["$ tail", "err 1", ""]);
    for row in 0..40 {
        shell.write(&format!("ok {row}\r\n"));
        if row % 20 == 0 {
            shell.write(&format!("err {row}\r\n"));
        }
    }
    let expected = ["$ tail", "err 1", "err 0", "err 20", ""];
    assert_eq!(left(&mut shell, 0), expected);
    assert_eq!(shell.screen.filter_count(0), Some(3));
}

#[test]
fn looking_now_and_then_gives_the_same_as_looking_all_the_time() {
    let mut filter = matching("[37]");
    filter.query.is_regex = true;
    for (context, invert) in [(0, false), (2, false), (1, true)] {
        filter.context = context;
        filter.invert = invert;
        let mut often = filtered(filter.clone());
        let mut once = filtered(filter.clone());
        for row in 0..200 {
            // Some wrap, and some are rewritten while they can be.
            let line = format!("{row} {}\r\n", "x".repeat(row % 45));
            let rewrite = format!("\x1b[2A{row}!\x1b[2B\r");
            for text in [&line, &rewrite] {
                often.write(text);
                once.write(text);
            }
            often.screen.update_filter();
        }
        assert_eq!(left(&mut often, 0), left(&mut once, 0), "{filter:?}");
        let matches = |shell: &Shell| shell.screen.block(0).filter_matches().to_vec();
        assert_eq!(matches(&often), matches(&once));
    }
}

#[test]
fn a_line_that_changes_is_looked_at_again() {
    let mut shell = filtered(matching("done"));
    shell.write("working 10%\r\nother\r\n");
    assert_eq!(left(&mut shell, 0), ["$ tail", ""]);
    shell.write("\x1b[2A\rdone       \x1b[2B\r");
    assert_eq!(left(&mut shell, 0), ["$ tail", "done", ""]);
    shell.write("\x1b[2A\rwork\x1b[2B\r");
    assert_eq!(left(&mut shell, 0), ["$ tail", ""]);
}

#[test]
fn a_question_is_never_hidden() {
    let mut shell = filtered(matching("err"));
    shell.write("ok\r\nReplace it? [y/N] ");
    assert_eq!(left(&mut shell, 0), ["$ tail", "Replace it? [y/N]"]);
    // Nor does it count as something the filter found.
    assert_eq!(shell.screen.filter_count(0), Some(0));
}

#[test]
fn the_filter_stays_when_the_command_ends() {
    let mut shell = filtered(matching("err"));
    shell.write("ok\r\nerr\r\n");
    shell.write(&format!("\x1b]133;D;0\x07{PROMPT}"));
    assert_eq!(left(&mut shell, 0), ["$ tail", "err"]);
    assert_eq!(shell.screen.filter(0), Some(&matching("err")));
    // The next command starts without one.
    assert_eq!(shell.screen.filter(1), None);
    shell.run("ls", "ok\r\n", 0);
    assert_eq!(left(&mut shell, 1), ["$ ls", "ok"]);
}

#[test]
fn only_commands_can_be_filtered() {
    let mut shell = Shell::new();
    assert!(!shell.screen.can_filter(0));
    shell.screen.set_filter(0, Some(matching("x")));
    assert_eq!(shell.screen.filter(0), None);
    shell.start("vim");
    assert!(shell.screen.can_filter(0));
    shell.write("\x1b[?1049h");
    assert!(!shell.screen.can_filter(0));
    assert!(!shell.screen.can_filter(9));
}

#[test]
fn a_full_screen_program_is_shown_whole() {
    let mut shell = filtered(matching("err"));
    shell.write("ok\r\nerr\r\n\x1b[?1049hok");
    shell.screen.update_filter();
    let block = shell.screen.block(0);
    assert_eq!(block.shown_rows(), block.rows);
    shell.write("\x1b[?1049l");
    assert_eq!(left(&mut shell, 0), ["$ tail", "err", ""]);
}

#[test]
fn clearing_and_rewrapping_start_over() {
    let mut shell = filtered(matching("needle"));
    shell.write("0123456789012345678needle\r\nno\r\n");
    assert_eq!(left(&mut shell, 0).len(), 4);
    shell.screen.resize(size(40, 6));
    let expected = ["$ tail", "0123456789012345678needle", ""];
    assert_eq!(left(&mut shell, 0), expected);

    // Without waiting to be drawn, since the rows that were showing no longer exist.
    shell.write(&"no\r\n".repeat(50));
    shell.write("\x1b[H\x1b[2J\x1b[3Jneedle\r\nno\r\n");
    let block = shell.screen.block(0);
    assert!((0..block.shown_rows()).all(|it| block.row_at(it) < block.rows));
    assert_eq!(left(&mut shell, 0), ["needle", ""]);
}

#[test]
fn it_keeps_up_with_more_output_than_is_kept() {
    let mut filter = matching("00$");
    filter.query.is_regex = true;
    let mut shell = filtered(filter);
    for row in 0..(HISTORY + SLACK) * 2 {
        shell.write(&format!("{row}\r\n"));
        let history = shell.screen.term.grid().history_size();
        assert!(history < HISTORY + SLACK);
    }
    let shown = left(&mut shell, 0);
    let last = (HISTORY + SLACK) * 2 - 100;
    assert_eq!(shown[shown.len() - 2], last.to_string());
    let numbers: Vec<usize> = shown.iter().filter_map(|row| row.parse().ok()).collect();
    assert!(numbers.is_sorted() && numbers.len() >= HISTORY / 100);
    assert!(numbers.iter().all(|row| row % 100 == 0));
}

#[test]
fn a_filtered_command_is_pinned_while_it_is_followed() {
    let mut shell = Shell::new();
    shell.screen.set_view(150.0, ROW);
    shell.start("tail");
    shell.write(&"ok\r\n".repeat(30));
    assert_eq!(shell.screen.pinned(), None);
    shell.screen.set_filter(0, Some(matching("ok")));
    assert_eq!(shell.screen.pinned().unwrap().rows, 0..1);
    // With little enough left, the command itself is in view.
    shell.screen.set_filter(0, Some(matching("err")));
    assert_eq!(shell.screen.pinned(), None);
}

/// Run with `cargo test --release -- --ignored --nocapture frame_cost`.
#[test]
#[ignore = "prints timings"]
fn frame_cost() {
    use std::time::Instant;
    let mut shell = Shell::new();
    shell.screen.resize(size(120, 50));
    shell.start("tail");
    let line = |row: usize| format!("{row} GET /some/path/{row}/index.html 200 {}\r\n", row * 7);
    for row in 0..HISTORY + SLACK - 200 {
        shell.write(&line(row));
    }
    shell.screen.set_filter(0, Some(matching("99")));
    let (mut worst, start) = (0.0_f64, Instant::now());
    const FRAMES: usize = 1000;
    for frame in 0..FRAMES {
        for row in 0..20 {
            shell.write(&line(frame * 20 + row));
        }
        let update = Instant::now();
        shell.screen.update_filter();
        worst = worst.max(update.elapsed().as_secs_f64());
    }
    let average = start.elapsed().as_secs_f64() / FRAMES as f64;
    println!(
        "average {:.3} ms with output, worst update {:.3} ms",
        average * 1e3,
        worst * 1e3
    );
}
