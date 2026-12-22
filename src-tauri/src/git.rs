//! Reads the checked-out Git branch of a directory straight from `.git/HEAD`.
//!
//! The UI refreshes this every few seconds, so it must not start a `git` process per service.

use std::fs;
use std::path::{Path, PathBuf};

/// Branch checked out in the repository or worktree containing `dir`. A detached HEAD is reported
/// as `HEAD (1a2b3c4d)`, which cannot clash with a branch name because those have no spaces.
pub fn current_branch(dir: &Path) -> Option<String> {
    dir.ancestors()
        .filter_map(|dir| git_dir(&dir.join(".git")))
        .find_map(|git| fs::read_to_string(git.join("HEAD")).ok())
        .and_then(|head| parse_head(&head))
}

/// `.git` is a directory in a normal clone and a `gitdir: <path>` file in worktrees and submodules.
fn git_dir(dot_git: &Path) -> Option<PathBuf> {
    if !dot_git.is_file() {
        return Some(dot_git.to_path_buf());
    }
    let link = fs::read_to_string(dot_git).ok()?;
    let target = link.trim().strip_prefix("gitdir:")?.trim();
    Some(dot_git.parent()?.join(target))
}

fn parse_head(head: &str) -> Option<String> {
    let head = head.trim();
    if let Some(reference) = head.strip_prefix("ref:") {
        let reference = reference.trim();
        let name = reference.strip_prefix("refs/heads/").unwrap_or(reference);
        // Repositories using the reftable format keep this placeholder instead of the branch.
        return (!name.is_empty() && name != ".invalid").then(|| name.to_string());
    }
    let is_hash = head.len() >= 40 && head.bytes().all(|b| b.is_ascii_hexdigit());
    is_hash.then(|| format!("HEAD ({})", &head[..8]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: PathBuf, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn finds_the_branch_from_a_nested_module_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let module = tmp.path().join("services/api");
        fs::create_dir_all(&module).unwrap();
        write(
            tmp.path().join(".git/HEAD"),
            "ref: refs/heads/feature/订单\n",
        );
        assert_eq!(current_branch(&module).as_deref(), Some("feature/订单"));

        // A nested repository wins over the one around it.
        write(module.join(".git/HEAD"), "ref: refs/heads/main\n");
        assert_eq!(current_branch(&module).as_deref(), Some("main"));
    }

    #[test]
    fn follows_worktree_and_submodule_links() {
        let tmp = tempfile::tempdir().unwrap();
        let git = tmp.path().join("repo/.git");
        write(git.join("HEAD"), "ref: refs/heads/main\n");
        write(git.join("worktrees/fix/HEAD"), "ref: refs/heads/fix\n");
        write(git.join("modules/lib/HEAD"), "ref: refs/heads/lib-dev\n");
        let link = format!("gitdir: {}\n", git.join("worktrees/fix").display());
        write(tmp.path().join("fix/.git"), &link);
        write(
            tmp.path().join("repo/lib/.git"),
            "gitdir: ../.git/modules/lib\n",
        );

        let branch = |dir: &str| current_branch(&tmp.path().join(dir));
        assert_eq!(branch("fix").as_deref(), Some("fix"));
        assert_eq!(branch("repo/lib").as_deref(), Some("lib-dev"));
        assert_eq!(branch("repo").as_deref(), Some("main"));
    }

    #[test]
    fn reports_detached_heads_and_ignores_unreadable_ones() {
        let hash = "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d";
        assert_eq!(parse_head(hash).as_deref(), Some("HEAD (1a2b3c4d)"));
        assert_eq!(parse_head("ref: refs/heads/.invalid"), None);
        assert_eq!(parse_head("not a head"), None);
        assert_eq!(parse_head(""), None);
    }
}
