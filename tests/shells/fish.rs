//! fish, which has marks of its own, so nothing is added to it.

use super::*;

const CONFIG: &str = "function fish_prompt; echo -n (prompt_pwd)' > '; end\n\
                      function fish_greeting; end\n";

/// `None` where there is no fish to test with.
fn start(name: &str, config: &str) -> Option<Shell> {
    let programs = [
        "/opt/homebrew/bin/fish",
        "/usr/local/bin/fish",
        "/usr/bin/fish",
    ];
    let Some(program) = programs.into_iter().find(|it| Path::new(it).exists()) else {
        eprintln!("skipped, as fish isn't installed");
        return None;
    };
    // Not where whoever runs the tests keeps theirs.
    let env = [
        ("XDG_CONFIG_HOME", "$HOME/.config"),
        ("XDG_DATA_HOME", "$HOME/.local/share"),
        ("XDG_CACHE_HOME", "$HOME/.cache"),
    ];
    let files = [(".config/fish/config.fish", config)];
    let command = (program.into(), vec!["-il".into()]);
    let name = format!("fish-{name}");
    Some(Shell::start(&name, command, &files, &env, '>'))
}

/// Older ones don't say where their prompt ends, which is what editing the line goes by.
fn says_where_prompts_end(fish: &Shell) -> bool {
    let says = fish.session.screen.lock().typed().is_some();
    if !says {
        eprintln!("skipped, as this fish doesn't say where its prompt ends");
    }
    says
}

#[test]
fn commands_become_blocks() {
    let Some(mut fish) = start("plain", CONFIG) else {
        return;
    };
    assert_eq!(fish.blocks(), [], "nothing before the first prompt");
    assert_eq!(fish.run("echo hello"), ("hello".into(), Some(0)));
    assert_eq!(fish.run("false"), (String::new(), Some(1)));
    assert_eq!(fish.run("seq 40").0.lines().count(), 40);
    assert_eq!(fish.run("echo 'a;b%20c' é漢").0, "a;b%20c é漢");
}

#[test]
fn prompts_say_where_they_are() {
    if let Some(mut fish) = start("whereabouts", CONFIG) {
        fish.check_whereabouts();
    }
}

#[test]
fn a_prompt_that_is_drawn_again_is_still_one() {
    // As prompts do that find out about the repository in the background.
    let config = format!("{CONFIG}bind \\cg 'commandline -f repaint'\n");
    let Some(mut fish) = start("repaint", &config) else {
        return;
    };
    fish.run("echo hello");
    fish.type_at("echo zq", "> echo zq");
    fish.type_at("\x07\x07\x07x", "> echo zqx");
    assert_eq!(fish.blocks().len(), 1);
    assert_eq!(fish.last(), "/ > echo zqx");
}

#[test]
fn an_abandoned_line_is_not_a_command() {
    let Some(mut fish) = start("abandoned", CONFIG) else {
        return;
    };
    fish.type_at("never run", "never run");
    fish.write("\x03");
    fish.wait("a new prompt", Shell::is_at_prompt);
    assert_eq!(fish.started(), [""; 0]);
    assert_eq!(fish.run("echo hi"), ("hi".into(), Some(0)));
}

#[test]
fn the_line_can_be_edited_with_the_mouse() {
    if let Some(mut fish) = start("mouse", CONFIG)
        && says_where_prompts_end(&fish)
    {
        fish.check_editing();
    }
}

#[test]
fn suggestions_are_not_part_of_the_line() {
    let Some(mut fish) = start("suggestion", CONFIG) else {
        return;
    };
    if !says_where_prompts_end(&fish) {
        return;
    }
    fish.run("echo one two three");
    fish.type_at("echo o", "> echo one two three");
    let screen = fish.session.screen.lock();
    assert_eq!(screen.typed().as_deref(), Some("echo o"));
    // Going any further would accept it.
    assert_eq!(screen.move_to_end(), Some(Vec::new()));
}

#[test]
fn a_line_can_be_replaced() {
    let Some(mut fish) = start("replace", CONFIG) else {
        return;
    };
    fish.type_at("echo é漢", "echo é漢");
    let mode = *fish.session.screen.lock().term.mode();
    assert!(mode.contains(TermMode::BRACKETED_PASTE));
    let keys = terminal::keys::replace_line("echo é漢", "echo 'hi!  there'", mode);
    fish.type_at(keys, "> echo 'hi!  there'");
    fish.write("\r");
    fish.wait("output", |fish| fish.blocks().len() == 1);
    assert_eq!(fish.blocks()[0].1, "hi!  there");
}
