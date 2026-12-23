//! Closing things, after asking if that would stop a command.

use gpui::{App, Context, PromptButton, PromptLevel, Window};

use super::Workspace;
use super::tab::TabId;
use crate::panes::PaneId;

/// Most commands to name before just counting the rest.
const NAMED: usize = 5;

/// Most of one command to show.
const LENGTH: usize = 60;

/// Something the user asked to close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Pane(TabId, PaneId),
    Tab(TabId),
    Window,
    /// The whole app.
    App,
}

impl Target {
    fn question(self) -> &'static str {
        match self {
            Self::Pane(..) => "Close this pane?",
            Self::Tab(_) => "Close this tab?",
            Self::Window => "Close this window?",
            Self::App => "Quit?",
        }
    }

    fn answer(self) -> &'static str {
        match self {
            Self::App => "Quit",
            _ => "Close",
        }
    }
}

impl Workspace {
    /// Closes something, first asking if a command is running in it.
    pub(super) fn ask_to_close(
        &mut self,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.may_close(target, window, cx) {
            self.close(target, window, cx);
        }
    }

    /// Whether something can be closed right away. Otherwise this asks, and closes it later if the
    /// answer is yes.
    pub(super) fn may_close(
        &mut self,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.asking {
            return false;
        }
        let running = self.running_in(target, cx);
        if running.is_empty() {
            return true;
        }

        let buttons = [
            PromptButton::ok(target.answer()),
            PromptButton::cancel("Cancel"),
        ];
        let detail = describe(&running);
        let question = target.question();
        let answer = window.prompt(PromptLevel::Warning, question, Some(&detail), &buttons, cx);
        self.asking = true;
        cx.spawn_in(window, async move |workspace, cx| {
            // Without an answer, as when the dialog went with the window, nothing is closed.
            let confirmed = answer.await == Ok(0);
            // Fails only if the window has closed in the meantime.
            let _ = workspace.update_in(cx, |workspace, window, cx| {
                workspace.asking = false;
                if confirmed {
                    workspace.close(target, window, cx);
                }
            });
        })
        .detach();
        false
    }

    pub(super) fn ask_to_close_tab(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.tabs.iter().nth(index).map(|tab| tab.id) {
            self.ask_to_close(Target::Tab(id), window, cx);
        }
    }

    pub(super) fn ask_to_close_active_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.active()
            && let Some(terminals) = tab.terminals()
        {
            let target = Target::Pane(tab.id, terminals.panes.active());
            self.ask_to_close(target, window, cx);
        }
    }

    /// The commands that closing something would stop.
    fn running_in(&self, target: Target, cx: &App) -> Vec<String> {
        let tabs = self.tabs.iter().filter(|tab| match target {
            Target::Pane(id, _) | Target::Tab(id) => tab.id == id,
            Target::Window | Target::App => true,
        });
        let mut running: Vec<_> = tabs
            .flat_map(|tab| tab.views())
            .filter(|(id, _)| !matches!(target, Target::Pane(_, pane) if pane != *id))
            .filter_map(|(_, view)| view.read(cx).running_command())
            .collect();
        if target == Target::App {
            let windows = cx.windows().into_iter();
            for other in windows.filter_map(|window| window.downcast::<Self>()) {
                // This window is in use, so it can't be read here, and is counted already.
                if let Ok(other) = other.read(cx) {
                    running.extend(other.running_in(Target::Window, cx));
                }
            }
        }
        running
    }

    /// Quits, first asking if a command is running in any window.
    pub fn ask_to_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_to_close(Target::App, window, cx);
    }

    fn close(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let position = |id| self.tabs.position(|tab| tab.id == id);
        match target {
            Target::Pane(tab, pane) => {
                if let Some(index) = position(tab) {
                    self.close_pane(index, pane, window, cx);
                }
            }
            Target::Tab(tab) => {
                if let Some(index) = position(tab) {
                    self.close_tab(index, window, cx);
                }
            }
            Target::Window => {
                self.save(window, cx);
                window.remove_window();
            }
            Target::App => cx.quit(),
        }
    }
}

fn describe(running: &[String]) -> String {
    let shorten = |command: &String| {
        let line = command.trim().lines().next().unwrap_or_default();
        let mut short: String = line.chars().take(LENGTH).collect();
        if short.len() < command.trim().len() {
            short.push('…');
        }
        short
    };
    if let [command] = running {
        return format!("“{}” is still running.", shorten(command));
    }
    let mut lines = vec!["These are still running:".to_owned()];
    lines.extend(running.iter().take(NAMED).map(shorten));
    if let Some(rest) = running.len().checked_sub(NAMED).filter(|rest| *rest > 0) {
        lines.push(format!("and {rest} more"));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn described(commands: &[&str]) -> String {
        let commands: Vec<_> = commands.iter().map(|&it| it.to_owned()).collect();
        describe(&commands)
    }

    #[test]
    fn commands_are_named() {
        assert_eq!(described(&["make"]), "“make” is still running.");
        assert_eq!(
            described(&["make", "ssh slate"]),
            "These are still running:\nmake\nssh slate"
        );
        let many = described(&["a", "b", "c", "d", "e", "f", "g"]);
        assert!(many.ends_with("\ne\nand 2 more"), "{many}");
        assert!(described(&["a", "b", "c", "d", "e"]).ends_with("\ne"));
    }

    #[test]
    fn long_commands_are_cut() {
        let long = "é".repeat(100);
        assert_eq!(
            described(&[&long]),
            format!("“{}…” is still running.", "é".repeat(LENGTH))
        );
        assert_eq!(
            described(&["for i in 1 2\ndo sleep 1; done\n"]),
            "“for i in 1 2…” is still running."
        );
    }
}
