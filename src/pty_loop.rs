//! The thread that owns a PTY: reads its output into the emulator and writes input to it.
//!
//! alacritty_terminal ships an equivalent `EventLoop`, but it owns the parser and exposes no way
//! to see the byte stream. Command blocks need to see it, so this loop is ours.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::Instant;

use alacritty_terminal::event::{Event, EventListener, OnResize, WindowSize};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;
use alacritty_terminal::tty::{ChildEvent, EventedPty, EventedReadWrite, Pty};
use alacritty_terminal::vte::ansi;
use polling::{Event as PollEvent, Events, PollMode, Poller};

const READ_BUFFER_SIZE: usize = 64 * 1024;

/// Most bytes to parse before going back to the poller, so input and resizes stay responsive
/// while a command floods the terminal.
const MAX_READ_PER_WAKE: usize = 1024 * 1024;

enum Msg {
    Input(Cow<'static, [u8]>),
    Resize(WindowSize),
    Shutdown,
}

/// Sends work to a PTY loop. Sends after the loop has ended are ignored.
#[derive(Clone)]
pub struct PtySender {
    tx: Sender<Msg>,
    poller: Arc<Poller>,
}

impl PtySender {
    pub fn input(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let bytes = bytes.into();
        if !bytes.is_empty() {
            self.send(Msg::Input(bytes));
        }
    }

    pub fn resize(&self, size: WindowSize) {
        self.send(Msg::Resize(size));
    }

    pub fn shutdown(&self) {
        self.send(Msg::Shutdown);
    }

    fn send(&self, msg: Msg) {
        if self.tx.send(msg).is_ok()
            && let Err(err) = self.poller.notify()
        {
            log::error!("could not wake the pty loop: {err}");
        }
    }
}

/// The receiving half of a [`PtySender`], consumed by [`spawn`].
pub struct PtyReceiver {
    rx: Receiver<Msg>,
    poller: Arc<Poller>,
}

/// Creates the channel before the loop, because the emulator's event listener needs the sender
/// and the loop needs the emulator.
pub fn channel() -> io::Result<(PtySender, PtyReceiver)> {
    let poller = Arc::new(Poller::new()?);
    let (tx, rx) = mpsc::channel();
    Ok((
        PtySender {
            tx,
            poller: poller.clone(),
        },
        PtyReceiver { rx, poller },
    ))
}

/// Runs the loop on its own thread until the child exits or [`PtySender::shutdown`] is called.
///
/// The listener gets `Wakeup` after output changes the emulator, and `Exit` exactly once, last.
pub fn spawn<L>(
    receiver: PtyReceiver,
    pty: Pty,
    term: Arc<FairMutex<Term<L>>>,
    listener: L,
) -> io::Result<JoinHandle<()>>
where
    L: EventListener + Send + 'static,
{
    std::thread::Builder::new()
        .name("pty".into())
        .spawn(move || {
            let mut pty_loop = PtyLoop {
                pty,
                rx: receiver.rx,
                poller: receiver.poller,
                term,
                listener,
                parser: ansi::Processor::new(),
                pending: VecDeque::new(),
            };
            if let Err(err) = pty_loop.run() {
                log::error!("pty loop failed: {err}");
            }
            pty_loop.listener.send_event(Event::Exit);
        })
}

struct PtyLoop<L: EventListener> {
    pty: Pty,
    rx: Receiver<Msg>,
    poller: Arc<Poller>,
    term: Arc<FairMutex<Term<L>>>,
    listener: L,
    parser: ansi::Processor,
    pending: VecDeque<u8>,
}

impl<L: EventListener> PtyLoop<L> {
    fn run(&mut self) -> io::Result<()> {
        // SAFETY: `self` owns the PTY, and it is deregistered below before it can be dropped.
        unsafe {
            self.pty
                .register(&self.poller, PollEvent::readable(0), PollMode::Level)?;
        }
        let result = self.poll_until_done();
        if let Err(err) = self.pty.deregister(&self.poller) {
            log::debug!("could not deregister the pty: {err}");
        }
        result
    }

    fn poll_until_done(&mut self) -> io::Result<()> {
        let mut events = Events::new();
        let mut buf = vec![0; READ_BUFFER_SIZE];
        let mut wants_write = false;

        loop {
            let sync_deadline = self.parser.sync_timeout().sync_timeout();
            let timeout = sync_deadline.map(|at| at.saturating_duration_since(Instant::now()));

            events.clear();
            if let Err(err) = self.poller.wait(&mut events, timeout) {
                if err.kind() == ErrorKind::Interrupted {
                    continue;
                }
                return Err(err);
            }

            // An app that began a synchronized update and never ended it must not freeze the view.
            if sync_deadline.is_some_and(|at| Instant::now() >= at) {
                self.parser.stop_sync(&mut *self.term.lock());
                self.listener.send_event(Event::Wakeup);
            }

            while let Ok(msg) = self.rx.try_recv() {
                match msg {
                    Msg::Input(bytes) => self.pending.extend(bytes.iter()),
                    Msg::Resize(size) => self.pty.on_resize(size),
                    Msg::Shutdown => return Ok(()),
                }
            }

            if events.iter().any(|event| event.readable) {
                self.read(&mut buf)?;
            }

            // The child is checked on every wake, not only on its own event: the check is one
            // non-blocking read, and it keeps us off alacritty's private poll keys.
            if let Some(ChildEvent::Exited(status)) = self.pty.next_child_event() {
                log::debug!("shell exited: {status:?}");
                self.read(&mut buf)?;
                return Ok(());
            }

            self.write()?;

            if wants_write == self.pending.is_empty() {
                wants_write = !wants_write;
                let interest = PollEvent::new(0, true, wants_write);
                self.pty
                    .reregister(&self.poller, interest, PollMode::Level)?;
            }
        }
    }

    /// Parses whatever output is ready.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<()> {
        let mut total = 0;
        while total < MAX_READ_PER_WAKE {
            match self.pty.reader().read(buf) {
                Ok(0) => break,
                Ok(len) => {
                    self.parser.advance(&mut *self.term.lock(), &buf[..len]);
                    total += len;
                }
                Err(err) if err.kind() == ErrorKind::Interrupted => {}
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                // Linux reports a hung-up child this way; the exit event follows.
                #[cfg(target_os = "linux")]
                Err(err) if err.raw_os_error() == Some(5) => break,
                Err(err) => return Err(err),
            }
        }

        // Bytes held back by a synchronized update haven't changed anything visible yet.
        if total > self.parser.sync_bytes_count() {
            self.listener.send_event(Event::Wakeup);
        }
        Ok(())
    }

    /// Writes as much pending input as the PTY will take.
    fn write(&mut self) -> io::Result<()> {
        while !self.pending.is_empty() {
            let (chunk, _) = self.pending.as_slices();
            match self.pty.writer().write(chunk) {
                Ok(0) => break,
                Ok(len) => drop(self.pending.drain(..len)),
                Err(err) if err.kind() == ErrorKind::Interrupted => {}
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(err) => return Err(err),
            }
        }
        Ok(())
    }
}
