//! Sessions against real shells on real PTYs.

use std::sync::Arc;
use std::time::{Duration, Instant};

use alacritty_terminal::term::TermMode;
use async_channel::{Receiver, TryRecvError};
use terminal::palette::Palette;
use terminal::screen::rows;
use terminal::session::{GridSize, Session, SessionEvent, SessionOptions};

const TIMEOUT: Duration = Duration::from_secs(10);

struct Harness {
    session: Session,
    events: Receiver<SessionEvent>,
    seen: Vec<SessionEvent>,
}

fn size(columns: usize, lines: usize) -> GridSize {
    GridSize {
        columns,
        lines,
        cell_width: 8,
        cell_height: 16,
    }
}

fn sh(script: &str) -> Harness {
    start(Some(("/bin/sh".into(), vec!["-c".into(), script.into()])))
}

fn start(command: Option<(String, Vec<String>)>) -> Harness {
    let options = SessionOptions {
        command,
        working_directory: Some("/".into()),
        ..SessionOptions::default()
    };
    let palette = Arc::new(Palette::solarized_dark());
    let (session, events) = Session::spawn(options, size(80, 24), palette).unwrap();
    Harness {
        session,
        events,
        seen: Vec::new(),
    }
}

impl Harness {
    fn screen(&self) -> String {
        let screen = self.session.screen.lock();
        let block = screen.block(screen.count() - 1);
        rows::text(block.grid, (0, 0), (block.rows - 1, usize::MAX))
            .trim_end()
            .to_owned()
    }

    #[track_caller]
    fn wait(&mut self, what: &str, mut done: impl FnMut(&Self) -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            self.session.begin_frame();
            while let Ok(event) = self.events.try_recv() {
                self.seen.push(event);
            }
            if done(self) {
                return;
            }
            let screen = self.screen();
            assert!(Instant::now() < deadline, "no {what}; screen:\n{screen}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[track_caller]
    fn wait_for_text(&mut self, text: &str) {
        self.wait(text, |harness| harness.screen().contains(text));
    }

    #[track_caller]
    fn wait_for_exit(&mut self) {
        self.wait("exit", |harness| {
            harness.seen.contains(&SessionEvent::Exited)
        });
    }
}

fn is_running(pid: &str) -> bool {
    let status = std::process::Command::new("/bin/ps")
        .args(["-p", pid])
        .output()
        .unwrap();
    status.status.success()
}

#[test]
fn output_reaches_the_screen_before_exit() {
    let mut harness = sh("printf 'hello from sh'");
    harness.wait_for_exit();
    assert_eq!(harness.screen(), "hello from sh");
    assert_eq!(harness.seen.last(), Some(&SessionEvent::Exited));
}

#[test]
fn input_reaches_the_program() {
    let mut harness = sh("read line; echo \"got <$line>\"");
    harness.session.write(b"some input\r".to_vec());
    harness.wait_for_text("got <some input>");
    harness.wait_for_exit();
}

#[test]
fn input_larger_than_the_pty_buffer_arrives_whole() {
    let mut harness = sh("stty raw -echo; echo ready; head -c 300000 | wc -c");
    harness.wait_for_text("ready");
    harness.session.write(vec![b'x'; 300_000]);
    harness.wait_for_text("300000");
}

#[test]
fn a_flood_of_output_ends_on_the_last_line() {
    let mut harness = sh("i=0; while [ $i -lt 50000 ]; do echo line $i; i=$((i+1)); done");
    harness.wait_for_exit();
    assert!(harness.screen().contains("line 49999"));
}

#[test]
fn ctrl_c_interrupts() {
    let mut harness = sh("trap 'echo caught; exit' INT; echo ready; while :; do sleep 0.05; done");
    harness.wait_for_text("ready");
    harness.session.write(b"\x03".to_vec());
    harness.wait_for_text("caught");
    harness.wait_for_exit();
}

#[test]
fn resizing_reaches_the_program() {
    let mut harness = sh("stty size; trap 'stty size; exit' WINCH; while :; do sleep 0.05; done");
    harness.wait_for_text("24 80");
    harness.session.resize(size(100, 30));
    harness.wait_for_text("30 100");
    assert_eq!(harness.session.size(), size(100, 30));
}

#[test]
fn the_environment_is_set() {
    let mut harness = sh("echo $TERM/$COLORTERM/$TERM_PROGRAM; pwd");
    harness.wait_for_exit();
    assert_eq!(harness.screen(), "xterm-256color/truecolor/terminal\n/");
}

#[test]
fn titles_bells_and_copies_are_announced() {
    let mut harness = sh(r"printf '\033]0;my title\007\007\033]52;c;aGVsbG8=\007\033[?2004h'");
    harness.wait_for_exit();
    for expected in [
        SessionEvent::Title(Some("my title".into())),
        SessionEvent::Bell,
        SessionEvent::Copy("hello".into()),
    ] {
        assert!(harness.seen.contains(&expected), "missing {expected:?}");
    }
    let mode = *harness.session.screen.lock().term.mode();
    assert!(mode.contains(TermMode::BRACKETED_PASTE));
}

#[test]
fn queries_are_answered() {
    // Cursor position, background color, and text area size in pixels.
    for (query, reply) in [
        (r"\033[6n", "[1;1R"),
        (r"\033]11;?\007", "]11;rgb:0000/2b2b/3636"),
        (r"\033[14t", "[4;384;640t"),
    ] {
        let script = format!(
            "stty raw -echo; printf '{query}'; dd bs=1 count={} 2>/dev/null | tr -d '\\033'",
            reply.len() + 1
        );
        sh(&script).wait_for_text(reply);
    }
}

#[test]
fn an_unfinished_synchronized_update_still_appears() {
    let mut harness = sh(r"printf '\033[?2026hstuck'; sleep 5");
    harness.wait_for_text("stuck");
}

#[test]
fn changes_are_announced_once_per_frame() {
    let session = sh("echo one; sleep 0.2; echo two; sleep 0.2; echo three; sleep 5");
    std::thread::sleep(Duration::from_millis(900));
    assert_eq!(session.events.try_recv(), Ok(SessionEvent::Changed));
    assert_eq!(session.events.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn a_shell_that_leaves_a_background_job_still_exits() {
    let mut harness = sh("(trap '' HUP; sleep 3) & echo done");
    harness.wait_for_exit();
    assert!(harness.screen().contains("done"));
}

/// Closing a tab must not leave the shell behind. The default command matters here: on the Mac it
/// goes through `login`, which runs as root.
#[test]
fn dropping_a_session_ends_its_login_shell() {
    let mut harness = start(None);
    harness.session.write(b"echo pid=$$=\r".to_vec());
    let pid = |screen: &str| {
        let after = screen.split("pid=").skip(1);
        after
            .filter_map(|rest| rest.split('=').next())
            .find(|pid| !pid.is_empty() && pid.bytes().all(|byte| byte.is_ascii_digit()))
            .map(str::to_owned)
    };
    let all = |harness: &Harness| {
        let screen = harness.session.screen.lock();
        let blocks = (0..screen.count()).map(|index| screen.block(index).output());
        blocks.collect::<Vec<_>>().join("\n")
    };
    harness.wait("shell pid", |harness| pid(&all(harness)).is_some());
    let pid = pid(&all(&harness)).unwrap();
    assert!(is_running(&pid));

    let events = harness.events.clone();
    drop(harness.session);
    let deadline = Instant::now() + TIMEOUT;
    while is_running(&pid) {
        assert!(Instant::now() < deadline, "shell {pid} is still running");
        std::thread::sleep(Duration::from_millis(20));
    }
    // The PTY thread has let go of everything once the channel closes.
    while !events.is_closed() {
        assert!(Instant::now() < deadline, "the pty thread is stuck");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_missing_program_is_an_error() {
    let options = SessionOptions {
        command: Some(("/no/such/shell".into(), Vec::new())),
        working_directory: None,
        ..SessionOptions::default()
    };
    let palette = Arc::new(Palette::solarized_dark());
    assert!(Session::spawn(options, size(80, 24), palette).is_err());
}

#[test]
fn shells_started_together_do_not_wait_for_each_other() {
    let started = Instant::now();
    let threads: Vec<_> = (0..8)
        .map(|_| std::thread::spawn(|| (0..12).map(|_| sh("sleep 20")).collect::<Vec<_>>()))
        .collect();
    // Every shell is kept until all have started: one held up by another waits for it to exit.
    let sessions: Vec<_> = threads.into_iter().map(|it| it.join().unwrap()).collect();
    assert!(started.elapsed() < Duration::from_secs(15));
    drop(sessions);
}
