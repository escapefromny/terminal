//! bash, both a current one and the 3.2 that comes with macOS.

use super::*;

const PLAIN: &str = "PS1='\\W \\$ '\n";

/// Runs a test with every bash there is.
fn with_each(name: &str, test: impl Fn(&str, &str)) {
    let programs = ["/bin/bash", "/opt/homebrew/bin/bash", "/usr/local/bin/bash"];
    for (index, program) in programs.into_iter().enumerate() {
        if Path::new(program).exists() {
            test(program, &format!("bash-{name}-{index}"));
        }
    }
}

fn start(program: &str, name: &str, bashrc: &str) -> Shell {
    let command = terminal::shell_integration::bash(program, false).unwrap();
    Shell::start(name, command, &[(".bashrc", bashrc)], &[], '$')
}

/// Whether bash can say what is about to run other than by a trap, which subshells don't set off.
fn is_current(program: &str) -> bool {
    let mut bash = std::process::Command::new(program);
    let version = bash.args(["-c", "echo $BASH_VERSINFO"]).output().unwrap();
    version.stdout != b"3\n"
}

#[test]
fn commands_become_blocks() {
    with_each("plain", |program, name| {
        let mut bash = start(program, name, PLAIN);
        assert_eq!(bash.run("echo hello"), ("hello".into(), Some(0)));
        assert_eq!(bash.run("false"), (String::new(), Some(1)));
        assert_eq!(bash.run("seq 40").0.lines().count(), 40);
        assert_eq!(bash.run("printf partial").0, "partial");
        assert_eq!(bash.run("true && echo a | cat; echo b").0, "a\nb");
        if is_current(program) {
            assert_eq!(bash.run("(exit 3)"), (String::new(), Some(3)));
        }
    });
}

#[test]
fn awkward_commands_arrive_intact() {
    with_each("awkward", |program, name| {
        let mut bash = start(program, name, PLAIN);
        for (command, output) in [
            (
                "echo 'a;b%20c' \"q\" \\\\ $((1+1)) é漢",
                "a;b%20c q \\ 2 é漢",
            ),
            ("printf '%s\\n' '[x]' '{y}' '~' '*'", "[x]\n{y}\n~\n*"),
            ("echo '5*' '  two  spaces'", "5*   two  spaces"),
        ] {
            assert_eq!(bash.run(command), (output.into(), Some(0)), "{program}");
        }
    });
}

#[test]
fn commands_that_the_history_leaves_out_are_known_too() {
    let bashrc = format!("{PLAIN}HISTCONTROL=ignoreboth\nHISTTIMEFORMAT='%F %T '\n");
    with_each("history", |program, name| {
        let mut bash = start(program, name, &bashrc);
        // Spaces and all, as that is what keeps one out of our own history.
        let commands = ["echo one", "echo one", " echo secret", "echo two"];
        for command in commands {
            bash.run(command);
        }
        assert_eq!(bash.started(), commands, "{program}");
        bash.run("set +o history");
        bash.run("echo three");
        bash.run("echo four");
    });
}

#[test]
fn the_users_hooks_keep_working() {
    for (kind, hooks) in [
        ("text", "PROMPT_COMMAND='show; '"),
        ("array", "PROMPT_COMMAND=(show true)"),
    ] {
        let bashrc = format!(
            "show() {{ echo \"hook $?\"; PS1='\\W \\$ '; }}\n{hooks}\n\
             trap 'last=$BASH_COMMAND' DEBUG\n"
        );
        with_each(&format!("hooks-{kind}"), |program, name| {
            if kind == "array" && !is_current(program) {
                return;
            }
            let mut bash = start(program, name, &bashrc);
            // They see the command's own exit code, and print into the block they belong to.
            assert_eq!(bash.run("false"), (String::new(), Some(1)), "{program}");
            assert!(bash.last().starts_with("hook 1\n"), "{:?}", bash.last());
            assert_eq!(bash.run("echo \"$last\"").0, "echo \"$last\"", "{program}");
            // The prompt they build still says where it ends.
            bash.type_at("abc", "$ abc");
            let typed = bash.session.screen.lock().typed();
            assert_eq!(typed.as_deref(), Some("abc"), "{program}");
        });
    }
}

#[test]
fn hooks_can_be_added_later() {
    with_each("later", |program, name| {
        let mut bash = start(program, name, PLAIN);
        bash.run("PROMPT_COMMAND=\"$PROMPT_COMMAND; echo added\"");
        // The old one loses track of the command after that.
        let before = bash.blocks().len();
        bash.write("false\r");
        bash.wait("false", |bash| {
            bash.blocks().len() > before && bash.is_at_prompt()
        });
        assert_eq!(bash.run("echo hi"), ("hi".into(), Some(0)));
        assert!(bash.last().starts_with("added\n"), "{:?}", bash.last());
        // Reading the startup file again does no harm.
        bash.run("source ~/.bashrc");
        assert_eq!(bash.run("echo hi"), ("hi".into(), Some(0)));
        bash.check_editing();
    });
}

#[test]
fn it_leaves_the_users_variables_alone() {
    with_each("variables", |program, name| {
        let mut bash = start(program, name, PLAIN);
        bash.run("REPLY=mine; number=5; command=x");
        assert_eq!(bash.run("echo $REPLY $number $command").0, "mine 5 x");
        bash.run("false");
        assert_eq!(bash.run("echo $?").0, "1", "{program}");
        assert_eq!(bash.run("true one two; echo $_").0, "two", "{program}");
        bash.run("set -u");
        assert_eq!(bash.run("echo fine"), ("fine".into(), Some(0)));
        assert_eq!(bash.run("echo ${TERMINAL_LOGIN-unset}").0, "unset");
    });
}

#[test]
fn a_login_shell_reads_what_one_would() {
    with_each("login", |program, name| {
        let command = terminal::shell_integration::bash(program, true).unwrap();
        let profile = format!("seen=profile\n{PLAIN}");
        let files = [
            (".bash_profile", profile.as_str()),
            (".profile", "seen=wrong\n"),
            (".bashrc", "seen=wrong\n"),
        ];
        let mut bash = Shell::start(name, command, &files, &[], '$');
        assert_eq!(bash.run("echo $seen").0, "profile", "{program}");
        assert_eq!(bash.run("echo ${TERMINAL_LOGIN-unset}").0, "unset");
    });
}

#[test]
fn an_abandoned_or_empty_line_is_not_a_command() {
    with_each("abandoned", |program, name| {
        let mut bash = start(program, name, PLAIN);
        for keys in ["never run\x03", "\r"] {
            let before = bash.blocks().len();
            bash.write(keys);
            bash.wait("a new prompt", |bash| {
                bash.blocks().len() > before && bash.is_at_prompt()
            });
            let (command, _, exit) = bash.blocks().pop().unwrap();
            assert_eq!((command, exit), (None, None), "{program}");
        }
        assert_eq!(bash.run("echo hi"), ("hi".into(), Some(0)));
    });
}

#[test]
fn a_shell_inside_the_shell_is_one_block() {
    with_each("nested", |program, name| {
        let mut bash = start(program, name, PLAIN);
        bash.run("export INNER=1");
        let before = bash.blocks().len();
        bash.write(format!("PS1='inner \\$ ' {program} --norc\r"));
        bash.wait("inner prompt", |bash| {
            bash.last().matches("inner").count() > 1 || bash.last().contains("bash-")
        });
        bash.write("echo from-inside\r");
        bash.wait("inner output", |bash| bash.last().contains("\nfrom-inside"));
        assert!(!bash.last().contains("not found"), "{}", bash.last());
        assert_eq!(bash.blocks().len(), before);
        bash.write("exit\r");
        bash.wait("the outer prompt", |bash| bash.blocks().len() > before);
    });
}

#[test]
fn prompts_say_where_they_are() {
    with_each("whereabouts", |program, name| {
        start(program, name, PLAIN).check_whereabouts();
    });
}

#[test]
fn the_line_can_be_edited_with_the_mouse() {
    with_each("mouse", |program, name| {
        start(program, name, PLAIN).check_editing();
    });
}

#[test]
fn completing_a_word_is_not_running_a_command() {
    let bashrc = format!("{PLAIN}_c() {{ COMPREPLY=(chosen); }}\ncomplete -F _c pick\n");
    with_each("complete", |program, name| {
        let mut bash = start(program, name, &bashrc);
        bash.type_at("pick ch\t", "pick chosen");
        assert!(bash.session.screen.lock().running_command().is_none());
        assert_eq!(bash.started(), [""; 0]);
    });
}
