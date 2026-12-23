//! Finds out which branch a folder is on.
//!
//! This reads git's own files, since running git at every prompt would be felt.

use std::fs;
use std::path::Path;

pub fn branch(folder: &Path) -> Option<String> {
    let git = folder
        .ancestors()
        .map(|folder| folder.join(".git"))
        .find(|git| git.exists())?;
    let git = if git.is_file() {
        // A worktree or submodule, whose .git is a file saying where the real one is.
        let text = fs::read_to_string(&git).ok()?;
        let place = text.lines().next()?.strip_prefix("gitdir: ")?;
        git.parent()?.join(place)
    } else {
        git
    };
    let head = fs::read_to_string(git.join("HEAD")).ok()?;
    let branch = head.lines().next()?.strip_prefix("ref: refs/heads/")?;
    // What repositories that keep their branches elsewhere have there.
    (branch != ".invalid").then(|| branch.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branches_are_found_from_anywhere_inside() {
        let root = std::env::temp_dir().join(format!("terminal-git-{}", std::process::id()));
        for (file, text) in [
            ("repo/.git/HEAD", "ref: refs/heads/me/fix\n"),
            ("repo/a/b/file", ""),
            ("repo/.git/worktrees/tree/HEAD", "ref: refs/heads/tree\n"),
            ("tree/.git", "gitdir: ../repo/.git/worktrees/tree\n"),
            ("detached/.git/HEAD", "0123456789abcdef\n"),
            ("reftable/.git/HEAD", "ref: refs/heads/.invalid\n"),
            ("broken/.git", "what\n"),
            ("empty/.git/HEAD", ""),
        ] {
            let file = root.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        for (folder, expected) in [
            ("repo", Some("me/fix")),
            ("repo/a/b", Some("me/fix")),
            ("tree", Some("tree")),
            ("detached", None),
            ("reftable", None),
            ("broken", None),
            ("empty", None),
            ("gone", None),
        ] {
            assert_eq!(branch(&root.join(folder)).as_deref(), expected, "{folder}");
        }
        fs::remove_dir_all(&root).unwrap();
    }
}
