use super::super::filter::Filter;
use super::super::find::{Direction, MAX_MATCHES};
use super::super::search::Query;
use super::*;

fn query(text: &str) -> Query {
    Query {
        text: text.into(),
        ..Query::default()
    }
}

/// The current match and how many there are.
fn progress(shell: &Shell) -> (usize, usize) {
    let progress = shell.screen.find_progress();
    (progress.current, progress.total)
}

/// The block and row of the current match.
fn current(shell: &Shell) -> Option<(BlockId, usize)> {
    (0..shell.screen.count()).find_map(|index| {
        let id = shell.screen.block(index).id;
        let mut found = shell.screen.found_in(id);
        found.find(|it| it.1).map(|(found, _)| (id, found.start.0))
    })
}

/// Whether a row is inside the view.
fn in_view(shell: &mut Shell, index: usize, row: usize) -> bool {
    let top = shell.screen.top();
    let above: f32 = (top.index..index).map(|it| shell.screen.height(it)).sum();
    let y = above - top.offset + BLOCK_PADDING + row as f32 * ROW;
    index >= top.index && y >= 0.0 && y + ROW <= shell.screen.view
}

#[test]
fn stepping_goes_round_in_both_directions() {
    let mut shell = Shell::new();
    shell.count(30);
    shell.screen.scroll_to_top();
    shell.screen.find(&query("3"), None);
    assert_eq!(progress(&shell), (1, 4));
    for (direction, expected) in [
        (Direction::Down, 13),
        (Direction::Down, 23),
        (Direction::Down, 30),
        (Direction::Down, 3),
        (Direction::Up, 30),
        (Direction::Up, 23),
    ] {
        shell.screen.step_find(direction);
        assert_eq!(current(&shell), Some((0, expected)));
        assert!(in_view(&mut shell, 0, expected), "{expected}");
    }
}

#[test]
fn it_starts_from_what_is_in_view() {
    let mut shell = Shell::new();
    shell.count(100);
    shell.screen.scroll = Scroll::At {
        block: 0,
        offset: 500.0,
    };
    let top = shell.screen.top();
    shell.screen.find(&query("5"), None);
    let (_, row) = current(&shell).unwrap();
    assert!((50..60).contains(&row), "{row}");
    assert_eq!(shell.screen.top().index, top.index);
    // With nothing further down, it is the last one above.
    shell.screen.scroll_to_bottom();
    shell.screen.find(&query("12"), None);
    assert_eq!(current(&shell), Some((0, 12)));
    assert!(in_view(&mut shell, 0, 12));
}

#[test]
fn one_block_or_all_of_them() {
    let mut shell = Shell::new();
    shell.run("a", "needle\r\n", 0);
    shell.run("b", "needle\r\nneedle\r\n", 0);
    shell.screen.find(&query("NEEDLE"), None);
    assert_eq!(progress(&shell).1, 3);
    shell.screen.find(&query("needle"), Some(1));
    assert_eq!(progress(&shell), (1, 2));
    shell.screen.find(&query(""), None);
    assert_eq!(progress(&shell), (0, 0));
    shell.screen.step_find(Direction::Down);
    assert_eq!(progress(&shell), (0, 0));
    shell.screen.stop_finding();
    assert_eq!(shell.screen.found_in(1).count(), 0);
}

#[test]
fn new_output_is_searched_as_it_arrives() {
    let mut shell = Shell::new();
    shell.run("a", "needle\r\n", 0);
    shell.screen.find(&query("needle"), None);
    let first = current(&shell);
    shell.start("b");
    shell.write("needle\r\n");
    shell.screen.update_find();
    assert_eq!(progress(&shell), (1, 2));
    shell.write("needle\r\n\x1b]133;D;0\x07");
    shell.write(PROMPT);
    shell.screen.update_find();
    assert_eq!(progress(&shell).1, 3);
    assert_eq!(current(&shell), first);
    // Blocks that go take their matches along.
    shell.screen.clear_blocks();
    shell.screen.update_find();
    assert_eq!(progress(&shell), (0, 0));
}

#[test]
fn matches_follow_their_text_when_rewrapped() {
    let mut shell = Shell::new();
    shell.run("x", "0123456789012345678needle\r\n", 0);
    shell.screen.find(&query("needle"), None);
    let found = |shell: &Shell| shell.screen.found_in(0).next().unwrap().0;
    assert_eq!((found(&shell).start, found(&shell).end), ((1, 19), (2, 5)));
    assert_eq!(found(&shell).columns(1, 20), 19..20);
    assert_eq!(found(&shell).columns(2, 20), 0..5);
    shell.screen.resize(size(40, 6));
    shell.screen.update_find();
    assert_eq!((found(&shell).start, found(&shell).end), ((1, 19), (1, 25)));
}

#[test]
fn wide_characters_tabs_and_marks_keep_their_places() {
    let mut shell = Shell::new();
    shell.run("x", "漢字\tb e\u{301}f\r\n", 0);
    let mut place = |text: &str| {
        shell.screen.find(&query(text), None);
        let found = shell.screen.found_in(0).next().unwrap().0;
        (found.start.1, found.end.1)
    };
    assert_eq!(place("字"), (2, 4));
    assert_eq!(place("b"), (8, 9));
    assert_eq!(place("e\u{301}f"), (10, 12));
}

#[test]
fn what_a_filter_hides_is_not_found() {
    let mut shell = Shell::new();
    shell.run("x", "needle one\r\nneedle two\r\n", 0);
    shell.screen.find(&query("needle"), None);
    let filter = Filter {
        query: query("two"),
        ..Filter::default()
    };
    shell.screen.set_filter(0, Some(filter));
    shell.screen.update_find();
    assert_eq!(progress(&shell).1, 1);
    shell.screen.set_filter(0, None);
    shell.screen.update_find();
    assert_eq!(progress(&shell).1, 2);
}

#[test]
fn an_expression_that_matches_everything_is_bounded() {
    let mut shell = Shell::new();
    for _ in 0..3 {
        shell.run("x", &"abcdefghij\r\n".repeat(500), 0);
    }
    let mut everything = query(".");
    everything.is_regex = true;
    shell.screen.find(&everything, None);
    assert_eq!(progress(&shell).1, MAX_MATCHES);
    // Matching nothing at all doesn't count.
    everything.text = "z*".into();
    shell.screen.find(&everything, None);
    assert_eq!(progress(&shell).1, 0);
}

#[test]
fn full_screen_programs_are_left_alone() {
    let mut shell = Shell::new();
    shell.run("x", "needle\r\n", 0);
    shell.screen.find(&query("needle"), None);
    shell.start("vim");
    shell.write("\x1b[?1049hneedle");
    shell.screen.update_find();
    assert_eq!(shell.screen.found_in(1).count(), 0);
    shell.write("\x1b[?1049l");
    shell.screen.update_find();
    assert_eq!(progress(&shell), (1, 1));
}
