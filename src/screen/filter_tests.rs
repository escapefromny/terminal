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

/// A block of numbered rows, then the prompt.
fn counted(rows: usize) -> Shell {
    let mut shell = Shell::new();
    shell.count(rows);
    shell
}

/// The rows of the first block that are left after a filter.
fn left(shell: &mut Shell, filter: Filter) -> Vec<String> {
    shell.screen.set_filter(0, Some(filter));
    let block = shell.screen.block(0);
    let row = |shown| {
        let row = block.row_at(shown);
        rows::text(block.grid, (row, 0), (row, usize::MAX))
    };
    (0..block.shown_rows()).map(row).collect()
}

#[test]
fn only_matching_lines_and_the_command_are_left() {
    let mut shell = counted(30);
    let all = shell.screen.height(0);
    assert_eq!(
        left(&mut shell, matching("3")),
        ["$ seq", "3", "13", "23", "30"]
    );
    assert_eq!(shell.screen.height(0), 5.0 * ROW + 2.0 * BLOCK_PADDING);
    assert_eq!(shell.screen.filter_count(0), Some(4));
    assert_eq!(left(&mut shell, matching("nothing")), ["$ seq"]);
    assert_eq!(shell.screen.filter_count(0), Some(0));
    // The command itself isn't output, so it doesn't count as a match.
    assert_eq!(left(&mut shell, matching("seq")), ["$ seq"]);
    shell.screen.set_filter(0, None);
    assert_eq!(shell.screen.height(0), all);
}

#[test]
fn context_and_inversion() {
    let mut shell = counted(9);
    let mut filter = matching("[36]");
    filter.query.is_regex = true;
    filter.context = 1;
    // Lines wanted twice are shown once.
    assert_eq!(
        left(&mut shell, filter.clone()),
        ["$ seq", "2", "3", "4", "5", "6", "7"]
    );
    // The lines around them aren't counted.
    assert_eq!(shell.screen.filter_count(0), Some(2));
    filter.context = 0;
    filter.invert = true;
    assert_eq!(
        left(&mut shell, filter.clone()),
        ["$ seq", "1", "2", "4", "5", "7", "8", "9"]
    );
    filter.context = 100;
    assert_eq!(left(&mut shell, filter).len(), 10);
}

#[test]
fn case_and_expressions() {
    let mut shell = Shell::new();
    shell.run("x", "Error a.b\r\nerror axb\r\n", 0);
    assert_eq!(left(&mut shell, matching("ERROR")).len(), 3);
    let mut filter = matching("error");
    filter.query.match_case = true;
    assert_eq!(left(&mut shell, filter), ["$ x", "error axb"]);
    // Taken literally unless it is an expression.
    let mut filter = matching("a.b");
    assert_eq!(left(&mut shell, filter.clone()), ["$ x", "Error a.b"]);
    filter.query.is_regex = true;
    assert_eq!(left(&mut shell, filter).len(), 3);
}

#[test]
fn an_unfinished_query_hides_nothing() {
    let mut shell = counted(5);
    assert_eq!(left(&mut shell, Filter::default()).len(), 6);
    assert_eq!(shell.screen.filter_count(0), None);
    let mut filter = matching("(");
    filter.query.is_regex = true;
    assert!(filter.query.is_invalid());
    assert_eq!(left(&mut shell, filter.clone()).len(), 6);
    assert_eq!(shell.screen.filter(0), Some(&filter));
}

#[test]
fn wrapped_lines_are_matched_and_shown_whole() {
    let mut shell = Shell::new();
    let line = "0123456789012345678needle";
    shell.run("x", &format!("{line}\r\nother\r\n"), 0);
    let shown = left(&mut shell, matching("8needle"));
    assert_eq!(shown, ["$ x", "0123456789012345678n", "eedle"]);
    // Still right once it no longer wraps.
    shell.screen.resize(size(40, 6));
    shell.screen.height(0);
    assert_eq!(shell.screen.block(0).output(), line);
}

#[test]
fn copying_takes_only_what_is_shown() {
    let mut shell = counted(30);
    shell.screen.set_filter(0, Some(matching("3")));
    let block = shell.screen.block(0);
    assert_eq!(block.output(), "3\n13\n23\n30");
    assert_eq!(block.text(), "seq\n3\n13\n23\n30");

    shell.drag(Unit::Character, (0, 3, 0), (0, 23, 1));
    assert_eq!(shell.screen.selected_text().as_deref(), Some("3\n13\n2"));
    // Changing what is shown lets go of it.
    shell.screen.set_filter(0, None);
    assert_eq!(shell.screen.selected(), None);
}

#[test]
fn filtering_shows_the_block_from_its_command() {
    let mut shell = counted(200);
    shell.count(30);
    shell.screen.scroll = Scroll::At {
        block: 0,
        offset: 1500.0,
    };
    shell.screen.set_filter(0, Some(matching("1")));
    let top = shell.screen.top();
    assert_eq!((top.index, top.offset), (0, 0.0));
}

#[test]
fn a_block_in_progress_cannot_be_filtered() {
    let mut shell = Shell::new();
    shell.start("x");
    shell.write("one\r\n");
    shell.screen.set_filter(0, Some(matching("two")));
    assert_eq!(shell.screen.filter(0), None);
    assert_eq!(shell.screen.block(0).shown_rows(), 3);
}
