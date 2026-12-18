use std::fs;
use std::process::Command;

use super::*;

fn init_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?} failed");
    };
    run(&["init", "-q"]);
    run(&["config", "user.email", "test@example.com"]);
    run(&["config", "user.name", "Test"]);
    dir
}

fn commit_all(dir: &std::path::Path, message: &str) {
    let run = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .status()
            .unwrap()
    };
    run(&["add", "-A"]);
    run(&["commit", "-q", "-m", message]);
}

#[test]
fn current_sha_returns_a_40_char_hex_commit_id() {
    let dir = init_repo();
    fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
    commit_all(dir.path(), "first");

    let sha = current_sha(dir.path()).unwrap();
    assert_eq!(sha.len(), 40);
    assert!(sha.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn current_sha_is_none_outside_a_git_repo() {
    let dir = tempfile::tempdir().unwrap();
    assert!(current_sha(dir.path()).is_none());
}

#[test]
fn is_working_tree_clean_reflects_uncommitted_changes() {
    let dir = init_repo();
    fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
    commit_all(dir.path(), "first");
    assert!(is_working_tree_clean(dir.path()));

    fs::write(dir.path().join("a.rs"), "fn a() { 1 }\n").unwrap();
    assert!(!is_working_tree_clean(dir.path()));
}

#[test]
fn changed_since_reports_modified_and_untracked_files() {
    let dir = init_repo();
    fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
    fs::write(dir.path().join("b.rs"), "fn b() {}\n").unwrap();
    commit_all(dir.path(), "first");
    let sha = current_sha(dir.path()).unwrap();

    fs::write(dir.path().join("a.rs"), "fn a() { 1 }\n").unwrap();
    fs::write(dir.path().join("c.rs"), "fn c() {}\n").unwrap();

    let changed = changed_since(dir.path(), &sha).unwrap();
    assert_eq!(changed, vec!["a.rs".to_string(), "c.rs".to_string()]);
}

#[test]
fn changed_since_is_empty_when_nothing_changed() {
    let dir = init_repo();
    fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
    commit_all(dir.path(), "first");
    let sha = current_sha(dir.path()).unwrap();

    assert!(changed_since(dir.path(), &sha).unwrap().is_empty());
}

#[test]
fn current_branch_returns_the_checked_out_branch_name() {
    let dir = init_repo();
    fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
    commit_all(dir.path(), "first");
    Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args(["checkout", "-q", "-b", "feature-x"])
        .status()
        .unwrap();

    assert_eq!(current_branch(dir.path()), Some("feature-x".to_string()));
}

#[test]
fn current_branch_is_none_outside_a_git_repo() {
    let dir = tempfile::tempdir().unwrap();
    assert!(current_branch(dir.path()).is_none());
}

#[cfg(feature = "federation")]
fn add_submodule(outer: &std::path::Path, inner: &std::path::Path, at: &str) {
    let status = Command::new("git")
        .arg("-C")
        .arg(outer)
        .args([
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            inner.to_str().unwrap(),
            at,
        ])
        .status()
        .unwrap();
    assert!(status.success(), "git submodule add failed");
}

#[test]
#[cfg(feature = "federation")]
fn discover_submodules_parses_gitmodules() {
    let dir = init_repo();
    fs::write(
        dir.path().join(".gitmodules"),
        "[submodule \"vendor/lib\"]\n\tpath = vendor/lib\n\turl = https://example.test/lib.git\n",
    )
    .unwrap();

    let submodules = discover_submodules(dir.path());
    assert_eq!(submodules.len(), 1);
    assert_eq!(submodules[0].name, "vendor/lib");
    assert_eq!(submodules[0].path, "vendor/lib");
}

#[test]
#[cfg(feature = "federation")]
fn discover_submodules_is_empty_without_a_gitmodules_file() {
    let dir = tempfile::tempdir().unwrap();
    assert!(discover_submodules(dir.path()).is_empty());
}

#[test]
#[cfg(feature = "federation")]
fn submodule_state_is_clean_right_after_a_committed_add() {
    let inner = init_repo();
    fs::write(inner.path().join("a.rs"), "fn a() {}\n").unwrap();
    commit_all(inner.path(), "inner first");

    let outer = init_repo();
    add_submodule(outer.path(), inner.path(), "sub");
    commit_all(outer.path(), "add submodule");

    let submodules = discover_submodules(outer.path());
    assert_eq!(submodules.len(), 1);
    assert_eq!(
        submodule_state(outer.path(), &submodules[0]),
        SubmoduleState::Clean
    );
}

#[test]
#[cfg(feature = "federation")]
fn submodule_state_is_bumped_after_checking_out_a_newer_inner_commit() {
    let inner = init_repo();
    fs::write(inner.path().join("a.rs"), "fn a() {}\n").unwrap();
    commit_all(inner.path(), "inner first");

    let outer = init_repo();
    add_submodule(outer.path(), inner.path(), "sub");
    commit_all(outer.path(), "add submodule");

    fs::write(inner.path().join("a.rs"), "fn a() { 1 }\n").unwrap();
    commit_all(inner.path(), "inner second");
    let sha = current_sha(inner.path()).unwrap();
    Command::new("git")
        .arg("-C")
        .arg(outer.path().join("sub"))
        .args(["fetch", "-q", "origin", &sha])
        .status()
        .unwrap();
    let status = Command::new("git")
        .arg("-C")
        .arg(outer.path().join("sub"))
        .args(["checkout", "-q", &sha])
        .status()
        .unwrap();
    assert!(status.success(), "git checkout of the fetched sha failed");

    let submodules = discover_submodules(outer.path());
    assert_eq!(
        submodule_state(outer.path(), &submodules[0]),
        SubmoduleState::Bumped
    );
}

#[test]
#[cfg(feature = "federation")]
fn submodule_state_is_dirty_with_uncommitted_inner_edits() {
    let inner = init_repo();
    fs::write(inner.path().join("a.rs"), "fn a() {}\n").unwrap();
    commit_all(inner.path(), "inner first");

    let outer = init_repo();
    add_submodule(outer.path(), inner.path(), "sub");
    commit_all(outer.path(), "add submodule");

    fs::write(outer.path().join("sub").join("a.rs"), "fn a() { 2 }\n").unwrap();

    let submodules = discover_submodules(outer.path());
    assert_eq!(
        submodule_state(outer.path(), &submodules[0]),
        SubmoduleState::Dirty
    );
}

#[test]
#[cfg(feature = "federation")]
fn submodule_state_is_uninitialized_before_checkout() {
    let inner = init_repo();
    fs::write(inner.path().join("a.rs"), "fn a() {}\n").unwrap();
    commit_all(inner.path(), "inner first");

    let outer = init_repo();
    add_submodule(outer.path(), inner.path(), "sub");
    commit_all(outer.path(), "add submodule");
    Command::new("git")
        .arg("-C")
        .arg(outer.path())
        .args(["submodule", "deinit", "-q", "-f", "sub"])
        .status()
        .unwrap();

    let submodules = discover_submodules(outer.path());
    assert_eq!(
        submodule_state(outer.path(), &submodules[0]),
        SubmoduleState::Uninitialized
    );
}

#[test]
fn hooks_dir_points_at_the_real_git_hooks_directory() {
    let dir = init_repo();
    let hooks = hooks_dir(dir.path()).unwrap();
    assert!(hooks.is_absolute(), "{hooks:?}");
    // Compare canonicalized paths, not raw ones — `dir.path()` may itself
    // resolve through a symlinked temp directory (e.g. macOS `/tmp` ->
    // `/private/tmp`), which `git`'s own absolute-path output already
    // resolves through.
    let expected = dir.path().join(".git").join("hooks");
    assert_eq!(
        hooks.canonicalize().unwrap_or(hooks),
        expected.canonicalize().unwrap_or(expected)
    );
}

#[test]
fn hooks_dir_is_none_outside_a_git_repo() {
    let dir = tempfile::tempdir().unwrap();
    assert!(hooks_dir(dir.path()).is_none());
}

#[test]
fn default_branch_falls_back_to_a_local_main_or_master_with_no_remote() {
    let dir = init_repo();
    fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
    commit_all(dir.path(), "first");

    // A fresh `git init` may name its initial branch `main` or `master`
    // depending on the local/CI `init.defaultBranch` setting — either is
    // a correct answer here, since there's no `origin` to prefer.
    let branch = default_branch(dir.path()).unwrap();
    assert!(branch == "main" || branch == "master", "{branch}");
    assert_eq!(Some(branch), current_branch(dir.path()));
}

#[test]
fn default_branch_prefers_origin_head_over_a_same_named_local_branch() {
    let upstream = init_repo();
    fs::write(upstream.path().join("a.rs"), "fn a() {}\n").unwrap();
    commit_all(upstream.path(), "first");
    let upstream_branch = current_branch(upstream.path()).unwrap();

    let dir = init_repo();
    fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
    commit_all(dir.path(), "first");
    // Give the local repo its own differently-named branch too, so a
    // correct implementation must be reading `origin/HEAD`, not just
    // "the first of main/master that exists locally".
    Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args(["branch", "-m", "trunk"])
        .status()
        .unwrap();
    Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args(["remote", "add", "origin", upstream.path().to_str().unwrap()])
        .status()
        .unwrap();
    Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args(["fetch", "-q", "origin"])
        .status()
        .unwrap();
    Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args(["remote", "set-head", "origin", &upstream_branch])
        .status()
        .unwrap();

    assert_eq!(default_branch(dir.path()), Some(upstream_branch));
}

#[test]
fn default_branch_is_none_with_no_remote_and_no_main_or_master() {
    let dir = init_repo();
    fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
    commit_all(dir.path(), "first");
    Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args(["branch", "-m", "trunk"])
        .status()
        .unwrap();

    assert_eq!(default_branch(dir.path()), None);
}

#[cfg(feature = "pr-review")]
fn checkout_branch(dir: &std::path::Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

/// A 3-branch stack (`main` -> `branch-a` -> `branch-b` == HEAD): from
/// HEAD, `branch-a` is the closest ancestor, not `main` — `main` is also
/// an ancestor, but further back. `--stack-base auto` relies on exactly
/// this choice.
#[cfg(feature = "pr-review")]
#[test]
fn closest_ancestor_branch_picks_the_nearest_stack_parent_not_a_further_ancestor() {
    let dir = init_repo();
    fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
    checkout_branch(dir.path(), &["checkout", "-q", "-b", "main"]);
    commit_all(dir.path(), "base");
    checkout_branch(dir.path(), &["checkout", "-q", "-b", "branch-a"]);
    fs::write(dir.path().join("b.rs"), "fn b() {}\n").unwrap();
    commit_all(dir.path(), "branch-a work");
    checkout_branch(dir.path(), &["checkout", "-q", "-b", "branch-b"]);
    fs::write(dir.path().join("c.rs"), "fn c() {}\n").unwrap();
    commit_all(dir.path(), "branch-b work");

    assert_eq!(
        closest_ancestor_branch(dir.path(), "branch-b"),
        Some("branch-a".to_string())
    );
}

#[cfg(feature = "pr-review")]
#[test]
fn closest_ancestor_branch_is_none_with_no_other_local_branches() {
    let dir = init_repo();
    fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
    checkout_branch(dir.path(), &["checkout", "-q", "-b", "solo"]);
    commit_all(dir.path(), "first");

    assert_eq!(closest_ancestor_branch(dir.path(), "solo"), None);
}

/// Three of `closest_ancestor_branch`'s own disqualifying checks in one
/// repo: the excluded branch itself (`branch-a`, which `for-each-ref`
/// still lists), a branch that shares HEAD's exact commit (`head-alias`),
/// and a branch that diverged rather than descended from HEAD
/// (`unrelated`) — only `main`, a real ancestor, must survive all three.
#[cfg(feature = "pr-review")]
#[test]
fn closest_ancestor_branch_skips_the_excluded_a_head_alias_and_a_non_ancestor() {
    let dir = init_repo();
    fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
    checkout_branch(dir.path(), &["checkout", "-q", "-b", "main"]);
    commit_all(dir.path(), "base");

    checkout_branch(dir.path(), &["checkout", "-q", "-b", "unrelated"]);
    fs::write(dir.path().join("u.rs"), "fn u() {}\n").unwrap();
    commit_all(dir.path(), "unrelated work");

    checkout_branch(dir.path(), &["checkout", "-q", "main"]);
    checkout_branch(dir.path(), &["checkout", "-q", "-b", "branch-a"]);
    fs::write(dir.path().join("b.rs"), "fn b() {}\n").unwrap();
    commit_all(dir.path(), "branch-a work");
    // Points at the exact same commit as HEAD (branch-a) — the
    // `tip == head` disqualifier, not the "not an ancestor" one.
    checkout_branch(dir.path(), &["branch", "head-alias"]);

    assert_eq!(
        closest_ancestor_branch(dir.path(), "branch-a"),
        Some("main".to_string())
    );
}

/// A real local-path `origin` (a plain `git clone`, no network) one commit
/// ahead of the clone — `--check-remote`'s exact target scenario: a local
/// `--base` ref that's gone stale since the last fetch.
#[cfg(feature = "pr-review")]
fn clone_with_stale_origin(
    extra_upstream_commits: usize,
) -> (tempfile::TempDir, tempfile::TempDir, String) {
    let upstream = init_repo();
    fs::write(upstream.path().join("a.rs"), "fn a() {}\n").unwrap();
    commit_all(upstream.path(), "first");
    let branch = current_branch(upstream.path()).unwrap();

    let dir = tempfile::tempdir().unwrap();
    let status = Command::new("git")
        .args([
            "clone",
            "-q",
            upstream.path().to_str().unwrap(),
            dir.path().to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success(), "git clone failed");
    Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args(["config", "user.email", "test@example.com"])
        .status()
        .unwrap();
    Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args(["config", "user.name", "Test"])
        .status()
        .unwrap();

    for i in 0..extra_upstream_commits {
        fs::write(upstream.path().join(format!("b{i}.rs")), "fn b() {}\n").unwrap();
        commit_all(upstream.path(), &format!("upstream commit {i}"));
    }
    (upstream, dir, branch)
}

#[cfg(feature = "pr-review")]
#[test]
fn commits_behind_remote_counts_new_commits_on_the_remote_only() {
    let (_upstream, dir, branch) = clone_with_stale_origin(2);
    assert_eq!(
        commits_behind_remote(dir.path(), "origin", &branch),
        Some(2)
    );
}

#[cfg(feature = "pr-review")]
#[test]
fn commits_behind_remote_is_zero_when_already_up_to_date() {
    let (_upstream, dir, branch) = clone_with_stale_origin(0);
    assert_eq!(
        commits_behind_remote(dir.path(), "origin", &branch),
        Some(0)
    );
}

#[cfg(feature = "pr-review")]
#[test]
fn commits_behind_remote_is_none_without_a_configured_remote() {
    let dir = init_repo();
    fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
    checkout_branch(dir.path(), &["checkout", "-q", "-b", "main"]);
    commit_all(dir.path(), "first");

    assert_eq!(commits_behind_remote(dir.path(), "origin", "main"), None);
}

#[test]
fn parse_new_side_hunks_reads_counts_deletions_and_multiple_files() {
    let diff = "\
diff --git a/a.rs b/a.rs
--- a/a.rs
+++ b/a.rs
@@ -3 +3 @@ fn a()
-old
+new
@@ -10,2 +9,0 @@
-gone
-gone too
@@ -20,0 +19,3 @@
+one
+++ not a header
+@@ -1 +1 @@ not a header either
diff --git a/b.rs b/b.rs
--- a/b.rs
+++ b/b.rs
@@ -1,0 +1 @@
+first
\\ No newline at end of file
";
    let hunks = parse_new_side_hunks(diff);
    assert_eq!(hunks["a.rs"], vec![(3, 3), (9, 10), (19, 21)]);
    assert_eq!(hunks["b.rs"], vec![(1, 1)]);
    assert_eq!(hunks.len(), 2);
}

#[test]
fn parse_new_side_hunks_skips_deleted_files_and_pure_renames() {
    let diff = "\
diff --git a/old.rs b/new.rs
similarity index 100%
rename from old.rs
rename to new.rs
diff --git a/dead.rs b/dead.rs
deleted file mode 100644
--- a/dead.rs
+++ /dev/null
@@ -1,2 +0,0 @@
-fn dead() {}
-fn dead2() {}
diff --git a/moved.rs b/moved2.rs
similarity index 90%
rename from moved.rs
rename to moved2.rs
--- a/moved.rs
+++ b/moved2.rs
@@ -1 +1 @@
-fn m() {}
+fn m() { 1 }
";
    let hunks = parse_new_side_hunks(diff);
    assert!(!hunks.contains_key("new.rs"), "{hunks:?}");
    assert!(!hunks.contains_key("dead.rs"), "{hunks:?}");
    assert_eq!(hunks["moved2.rs"], vec![(1, 1)]);
}
