//! Tab labels.

/// Shortens a title for a tab. Shells usually title themselves `user@host:folder`, which in a
/// narrow tab leaves room for everything except the folder. Our own user and host go without
/// saying; anyone else's, such as over ssh, are worth the space.
pub fn label<'a>(title: &'a str, user: &str, host: &str) -> &'a str {
    match without_place(title, user, host) {
        // By itself it is too small to notice.
        "~" => "~/",
        label => label,
    }
}

fn without_place<'a>(title: &'a str, user: &str, host: &str) -> &'a str {
    let Some((place, folder)) = title.split_once(':') else {
        return title;
    };
    let is_here = place
        .split_once('@')
        .is_some_and(|(who, at)| who == user && short(at).eq_ignore_ascii_case(short(host)));
    let folder = folder.trim();
    if is_here && !folder.is_empty() {
        folder
    } else {
        title
    }
}

/// A host name without its domain, as prompts show it.
fn short(host: &str) -> &str {
    host.split('.').next().unwrap_or(host)
}

/// This computer's name.
pub fn host() -> String {
    let system = rustix::system::uname();
    system.nodename().to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(title: &str) -> &str {
        label(title, "bsneed", "blackbook.local")
    }

    #[test]
    fn our_own_user_and_host_are_dropped() {
        assert_eq!(shown("bsneed@blackbook:~/work/rust"), "~/work/rust");
        assert_eq!(shown("bsneed@blackbook.local: ~"), "~/");
        assert_eq!(shown("bsneed@Blackbook:~"), "~/");
    }

    #[test]
    fn home_is_large_enough_to_notice() {
        // Some shells leave out the user and host to begin with.
        assert_eq!(shown("~"), "~/");
        assert_eq!(shown("~/work"), "~/work");
    }

    #[test]
    fn other_users_and_hosts_are_kept() {
        for title in ["bsneed@slate:~", "root@blackbook:/etc"] {
            assert_eq!(shown(title), title);
        }
    }

    #[test]
    fn other_titles_are_untouched() {
        for title in [
            "vim",
            "make: all",
            "git log a:b",
            "bsneed@blackbook:",
            ":",
            "",
        ] {
            assert_eq!(shown(title), title);
        }
    }

    #[test]
    fn this_computer_has_a_name() {
        assert!(!host().is_empty());
    }
}
