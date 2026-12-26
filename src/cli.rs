//! Command-line flags handled before opening a window.

pub const BINARY_NAME: &str = "efny-terminal";

/// What `main` should do after inspecting command-line arguments.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Run,
    Print(String),
}

pub fn parse<I, S>(args: I) -> Action
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    for arg in args {
        match arg.as_ref() {
            "-V" | "--version" => {
                return Action::Print(format!("{BINARY_NAME} {}", env!("CARGO_PKG_VERSION")));
            }
            "-h" | "--help" => {
                return Action::Print(format!(
                    "{BINARY_NAME} {}\n{}\n\nUsage: {BINARY_NAME} [OPTIONS]\n\nOptions:\n  -h, --help     Print help\n  -V, --version  Print version",
                    env!("CARGO_PKG_VERSION"),
                    env!("CARGO_PKG_DESCRIPTION"),
                ));
            }
            // Ignore macOS LaunchServices flags (e.g. -psn_0_...) and anything else.
            _ => {}
        }
    }
    Action::Run
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_args_runs_the_app() {
        assert_eq!(parse::<[&str; 0], &str>([]), Action::Run);
    }

    #[test]
    fn launch_services_flag_runs_the_app() {
        assert_eq!(parse(["-psn_0_123456"]), Action::Run);
    }

    #[test]
    fn version_flag_prints_binary_name_and_version() {
        let expected = format!("{BINARY_NAME} {}", env!("CARGO_PKG_VERSION"));
        assert_eq!(parse(["--version"]), Action::Print(expected.clone()));
        assert_eq!(parse(["-V"]), Action::Print(expected));
    }

    #[test]
    fn help_flag_prints_usage_and_options() {
        for flag in ["--help", "-h"] {
            match parse([flag]) {
                Action::Print(text) => {
                    assert!(text.contains(BINARY_NAME));
                    assert!(text.contains("--version"));
                    assert!(text.contains("--help"));
                }
                Action::Run => panic!("expected help output for {flag}"),
            }
        }
    }
}
