//! zsh, which gets its marks from `shell/zshenv`.

use super::*;

fn start(name: &str, files: &[(&str, &str)]) -> Shell {
    let command = ("/bin/zsh".into(), vec!["-il".into()]);
    // The tests may themselves run inside something that sets this.
    Shell::start(name, command, files, &[("ZDOTDIR", "$HOME")], '%')
}

const PLAIN: &[(&str, &str)] = &[(".zshrc", "PS1='%1~ %% '\n")];

#[test]
fn commands_become_blocks() {
    let mut zsh = start("plain", PLAIN);
    assert_eq!(zsh.run("echo hello"), ("hello".into(), Some(0)));
    assert_eq!(zsh.run("(exit 3)"), (String::new(), Some(3)));
    assert_eq!(zsh.run("seq 40").0.lines().count(), 40);
}

#[test]
fn awkward_commands_arrive_intact() {
    let mut zsh = start("awkward", PLAIN);
    for (command, output) in [
        (
            "echo 'a;b%20c' \"q\" \\\\ $((1+1)) é漢",
            "a;b%20c q \\ 2 é漢",
        ),
        ("printf '%s\\n' '[x]' '{y}' '~' '*'", "[x]\n{y}\n~\n*"),
    ] {
        assert_eq!(zsh.run(command), (output.into(), Some(0)));
    }
}

#[test]
fn output_without_a_final_newline_stays_in_its_block() {
    let mut zsh = start("newline", PLAIN);
    let (output, _) = zsh.run("printf partial");
    assert_eq!(output, "partial");
    assert!(zsh.last().starts_with('/'), "{:?}", zsh.last());
}

#[test]
fn the_users_startup_files_all_run() {
    let files = [
        (".zshenv", "seen=env\n"),
        (".zprofile", "seen+=,profile\n"),
        (".zshrc", "seen+=,rc\nPS1='%% '\n"),
        (".zlogin", "seen+=,login\n"),
    ];
    let mut zsh = start("files", &files);
    assert_eq!(zsh.run("echo $seen").0, "env,profile,rc,login");
    assert_eq!(zsh.run("echo ${TERMINAL_ZDOTDIR-unset}").0, "unset");
    let home = zsh.home.display().to_string();
    assert_eq!(zsh.run("echo $ZDOTDIR").0.replace('\n', ""), home);
}

#[test]
fn startup_files_can_live_elsewhere() {
    let files = [
        (".zshenv", "ZDOTDIR=$HOME/config\n"),
        ("config/.zshrc", "PS1='moved %% '\n"),
    ];
    let mut zsh = start("elsewhere", &files);
    assert!(zsh.last().contains("moved"));
    assert_eq!(zsh.run("echo hi").0, "hi");
}

#[test]
fn other_hooks_keep_working() {
    let rc = r#"
        autoload -Uz add-zsh-hook
        early() { last=$? }
        add-zsh-hook precmd early
        show() { print "hook $last" }
        add-zsh-hook precmd show
        before() { print "before $1" }
        add-zsh-hook preexec before
        PS1='%% '
    "#;
    let mut zsh = start("hooks", &[(".zshrc", rc)]);
    // Hooks still see the command's own exit code, and print into the blocks they belong to.
    assert_eq!(zsh.run("(exit 4)"), ("before (exit 4)".into(), Some(4)));
    assert!(zsh.last().starts_with("hook 4\n"), "{:?}", zsh.last());
}

#[test]
fn an_abandoned_command_is_not_a_failure() {
    let mut zsh = start("abandoned", PLAIN);
    let before = zsh.blocks().len();
    zsh.write("never run\x03");
    zsh.wait("a new prompt", |zsh| zsh.blocks().len() > before);
    let (command, _, exit) = zsh.blocks().pop().unwrap();
    assert_eq!((command, exit), (None, None));
}

#[test]
fn clearing() {
    let mut zsh = start("clear", PLAIN);
    zsh.run("echo one");
    zsh.run("echo two");
    let kept = zsh.blocks().len();
    zsh.write("\x0c");
    zsh.write("echo three\r");
    zsh.wait("three", |zsh| zsh.blocks().len() > kept);
    assert_eq!(zsh.blocks().len(), kept + 1, "ctrl-L keeps earlier blocks");

    zsh.write("clear\r");
    zsh.wait("clear", |zsh| {
        !zsh.blocks().iter().any(|block| block.1 == "three") && zsh.last().ends_with('%')
    });
}

#[test]
fn full_screen_programs_come_and_go() {
    let mut zsh = start("fullscreen", PLAIN);
    let mut text = String::new();
    for line in 0..100 {
        text.push_str(&format!("line {line}\n"));
    }
    std::fs::write(zsh.home.join("long.txt"), text).unwrap();
    let before = zsh.blocks().len();
    zsh.write("less +G ~/long.txt\r");
    zsh.wait("less", |zsh| {
        zsh.session.screen.lock().is_full_screen() && zsh.last().contains("line 99")
    });
    zsh.write("q");
    zsh.wait("less to end", |zsh| zsh.blocks().len() > before);
    let (command, output, exit) = zsh.blocks().pop().unwrap();
    assert_eq!(command.as_deref(), Some("less +G ~/long.txt"));
    assert_eq!((output.as_str(), exit), ("", Some(0)));
}

#[test]
fn modes_set_by_zsh_are_there_at_every_prompt() {
    let mut zsh = start("modes", PLAIN);
    zsh.run("true");
    zsh.wait("bracketed paste", |zsh| {
        let screen = zsh.session.screen.lock();
        screen.term.mode().contains(TermMode::BRACKETED_PASTE)
    });
}

#[test]
fn a_shell_inside_the_shell_is_one_block() {
    let mut zsh = start("nested", PLAIN);
    let before = zsh.blocks().len();
    zsh.write("zsh -f\r");
    zsh.wait("inner prompt", |zsh| zsh.last().matches('%').count() == 2);
    zsh.write("echo inner\r");
    zsh.wait("inner", |zsh| zsh.last().contains("\ninner"));
    assert_eq!(zsh.blocks().len(), before);
    zsh.write("exit\r");
    zsh.wait("the outer prompt", |zsh| zsh.blocks().len() > before);
    assert!(zsh.blocks().pop().unwrap().1.contains("inner"));
}

#[test]
fn prompts_say_where_they_are() {
    let mut zsh = start(
        "whereabouts",
        &[
            (".zshrc", "PS1='%% '\n"),
            ("repo/.git/HEAD", "ref: refs/heads/me/fix-%41\n"),
            ("repo/a b;c/file", ""),
            ("repo/.git/worktrees/tree/HEAD", "ref: refs/heads/tree\n"),
            ("tree/.git", "gitdir: ../repo/.git/worktrees/tree\n"),
            ("detached/.git/HEAD", "0123456789abcdef\n"),
            ("reftable/.git/HEAD", "ref: refs/heads/.invalid\n"),
            ("plain/file", ""),
        ],
    );
    let home = zsh.home.canonicalize().unwrap().display().to_string();
    for (folder, branch) in [
        ("repo", Some("me/fix-%41")),
        ("repo/a b;c", Some("me/fix-%41")),
        ("tree", Some("tree")),
        ("detached", None),
        ("reftable", None),
        ("plain", None),
    ] {
        assert_eq!(zsh.run(&format!("cd -P '{home}/{folder}'")).1, Some(0));
        let screen = zsh.session.screen.lock();
        let whereabouts = &screen.block(screen.count() - 1).info.whereabouts;
        assert_eq!(whereabouts.folder, Some(format!("{home}/{folder}")));
        assert_eq!(whereabouts.branch.as_deref(), branch, "{folder}");
    }
}

#[test]
fn the_line_can_be_edited_with_the_mouse() {
    // One that builds its prompt again each time, after our hook.
    let theme = "build() { PS1='%1~ %% ' }\nautoload -Uz add-zsh-hook\nadd-zsh-hook precmd build\n";
    for (name, zshrc) in [("mouse", PLAIN[0].1), ("mouse-theme", theme)] {
        let mut zsh = start(name, &[(".zshrc", zshrc)]);
        // The first prompt is drawn before our hook has gone last.
        zsh.run("true");
        zsh.check_editing();
    }
}

#[test]
fn a_line_that_wraps_can_be_edited_too() {
    let mut zsh = start("mouse-wrap", PLAIN);
    let long = format!("echo {} end", "word ".repeat(20).trim());
    zsh.type_at(long.as_str(), &long);
    let at = zsh.find("echo");
    let keys = zsh.session.screen.lock().move_cursor(at);
    zsh.type_at([&keys.unwrap()[..], b"X"].concat(), &format!("X{long}"));
}

#[test]
fn a_line_can_be_replaced_without_a_trace() {
    use alacritty_terminal::term::cell::Flags;

    let mut zsh = start("replace", PLAIN);
    zsh.type_at("echo é漢", "echo é漢");
    let replace = |zsh: &mut Shell, line: &str, text: &str| {
        let mode = *zsh.session.screen.lock().term.mode();
        let keys = terminal::keys::replace_line(line, text, mode);
        zsh.write(keys);
    };
    let two_lines = "for i in 1 2\ndo echo $i; done";
    replace(&mut zsh, "echo é漢", two_lines);
    replace(&mut zsh, two_lines, "echo 'hi!  there'");
    zsh.wait("the new line", |zsh| {
        zsh.last().ends_with("% echo 'hi!  there'")
    });
    zsh.wait("no highlight", |zsh| {
        let screen = zsh.session.screen.lock();
        let grid = screen.block(screen.count() - 1).grid;
        let mut cells = grid.display_iter();
        !cells.any(|cell| cell.flags.contains(Flags::INVERSE))
    });
    let typed = zsh.session.screen.lock().typed();
    assert_eq!(typed.as_deref(), Some("echo 'hi!  there'"));
}

#[test]
fn commands_are_noted_with_their_folder() {
    let mut zsh = start("noted", PLAIN);
    zsh.run("cd /usr");
    zsh.write(" secret=1\r");
    zsh.wait("the second", |zsh| zsh.blocks().len() == 2);
    zsh.run("true");
    let started = zsh.session.screen.lock().take_started();
    let noted: Vec<_> = started
        .iter()
        .map(|entry| (entry.command.as_str(), entry.folder.as_deref().unwrap()))
        .collect();
    // The history leaves out the one with a space, which has to still be there for that.
    assert_eq!(
        noted,
        [("cd /usr", "/"), (" secret=1", "/usr"), ("true", "/usr")]
    );
}
