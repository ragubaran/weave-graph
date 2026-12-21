use std::fs;
use std::path::Path;
use std::process::Command;

use weave_graph_core::Edge;
use weave_graph_store_sqlite::SqliteStorage;

use super::*;

fn git_cmd(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

/// A repo whose HEAD holds `lib.rs` with three one-line functions
/// (`alpha` L1, `beta` L3, `gamma` L5) and a test file calling `alpha`.
struct Repo {
    dir: tempfile::TempDir,
    storage: SqliteStorage,
}

const LIB: &str = "fn alpha() {}\n\nfn beta() {}\n\nfn gamma() {}\n";
const TESTS: &str = "fn test_alpha() { alpha(); }\n";

fn node(path: &str, symbol: &str, line: u32, signature: &str) -> Node {
    Node {
        id: 0,
        repo_id: "r".into(),
        path: path.into(),
        symbol: symbol.into(),
        kind: "function".into(),
        line_start: line,
        line_end: line,
        signature: signature.into(),
    }
}

fn call(source_id: u32, target_id: u32) -> Edge {
    Edge {
        id: 0,
        source_id,
        target_id,
        kind: "CALLS_EXACT".into(),
        weight: 1.0,
        extractor: None,
        resolution_kind: None,
    }
}

impl Repo {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git_cmd(root, &["init", "-q"]);
        git_cmd(root, &["config", "user.email", "t@example.com"]);
        git_cmd(root, &["config", "user.name", "T"]);
        fs::write(root.join("lib.rs"), LIB).unwrap();
        fs::create_dir(root.join("tests")).unwrap();
        fs::write(root.join("tests/it.rs"), TESTS).unwrap();
        git_cmd(root, &["add", "-A"]);
        git_cmd(root, &["commit", "-q", "-m", "init"]);
        let head = git(root, &["rev-parse", "HEAD"]).unwrap();
        fs::create_dir(root.join(".weave")).unwrap();
        fs::write(root.join(".weave/last_indexed_sha"), head).unwrap();

        let mut storage = SqliteStorage::open_in_memory().unwrap();
        let alpha = storage
            .upsert_node(&node("lib.rs", "alpha", 1, "fn alpha()"))
            .unwrap();
        storage
            .upsert_node(&node("lib.rs", "beta", 3, "fn beta()"))
            .unwrap();
        storage
            .upsert_node(&node("lib.rs", "gamma", 5, "fn gamma()"))
            .unwrap();
        let test = storage
            .upsert_node(&node("tests/it.rs", "test_alpha", 1, "fn test_alpha()"))
            .unwrap();
        let caller = storage
            .upsert_node(&node("app.rs", "run_app", 1, "fn run_app()"))
            .unwrap();
        storage.upsert_edge(&call(test, alpha)).unwrap();
        storage.upsert_edge(&call(caller, alpha)).unwrap();
        Self { dir, storage }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn edit(&self, path: &str, text: &str) {
        fs::write(self.root().join(path), text).unwrap();
    }

    fn run(&self, direction: ImpactDirection, max_tokens: Option<usize>) -> String {
        self.run_masked(direction, max_tokens, None)
    }

    fn run_masked(
        &self,
        direction: ImpactDirection,
        max_tokens: Option<usize>,
        mask: Option<&dyn Fn(&Node) -> Node>,
    ) -> String {
        let csr = CsrGraph::load(&self.storage).unwrap();
        let args = WorkingTreeArgs {
            direction,
            max_tokens,
        };
        weave_working_tree_impact(&self.storage, &csr, &self.root().join(".weave"), args, mask).text
    }
}

#[test]
fn a_clean_tree_reports_no_changes() {
    let repo = Repo::new();
    assert_eq!(
        repo.run(ImpactDirection::Callers, None),
        "working_tree_impact: no uncommitted changes"
    );
}

#[test]
fn outside_a_git_repo_the_tool_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let storage = SqliteStorage::open_in_memory().unwrap();
    let csr = CsrGraph::load(&storage).unwrap();
    let args = WorkingTreeArgs {
        direction: ImpactDirection::Callers,
        max_tokens: None,
    };
    let text = weave_working_tree_impact(&storage, &csr, &dir.path().join(".weave"), args, None);
    assert!(text.text.contains("unavailable"), "{}", text.text);
}

#[test]
fn a_one_line_edit_touches_one_symbol_and_finds_its_dependents_and_tests() {
    let repo = Repo::new();
    repo.edit(
        "lib.rs",
        "fn alpha() { 1; }\n\nfn beta() {}\n\nfn gamma() {}\n",
    );
    let text = repo.run(ImpactDirection::Callers, None);

    assert!(
        text.contains("1 file(s) changed, 1 symbol(s) touched, 2 dependent(s)"),
        "{text}"
    );
    assert!(text.contains("precision: hunk"), "{text}");
    assert!(text.contains("  lib.rs: alpha:1"), "{text}");
    assert!(!text.contains("beta"), "untouched symbols stay out: {text}");
    assert!(text.contains("run_app:1"), "{text}");
    assert!(
        text.contains("candidate tests (1):\n  tests/it.rs: test_alpha:1"),
        "{text}"
    );
    assert!(!text.contains("note:"), "index is at HEAD: {text}");
}

#[test]
fn staged_edits_count_the_same_as_unstaged_ones() {
    let repo = Repo::new();
    repo.edit(
        "lib.rs",
        "fn alpha() {}\n\nfn beta() { 1; }\n\nfn gamma() {}\n",
    );
    git_cmd(repo.root(), &["add", "lib.rs"]);
    let text = repo.run(ImpactDirection::Callers, None);
    assert!(text.contains("  lib.rs: beta:3"), "{text}");
    assert!(
        text.contains("1 symbol(s) touched, 0 dependent(s)"),
        "{text}"
    );
}

#[test]
fn a_line_shifting_edit_is_matched_on_the_pre_edit_lines() {
    let repo = Repo::new();
    // Two lines inserted above `gamma`; the diff's old side still says L5.
    // The insertion also anchors on `beta` just above it (the safe side).
    repo.edit(
        "lib.rs",
        "fn alpha() {}\n\nfn beta() {}\n// a\n// b\n\nfn gamma() { 1; }\n",
    );
    let text = repo.run(ImpactDirection::Callers, None);
    assert!(text.contains("gamma:5"), "{text}");
    assert!(text.contains("precision: hunk"), "{text}");
    assert!(!text.contains("alpha"), "{text}");
}

#[test]
fn an_index_that_does_not_match_head_falls_back_to_file_level() {
    let mut repo = Repo::new();
    // Rebuild the index as if it had been taken after a line-shifting edit.
    repo.storage = SqliteStorage::open_in_memory().unwrap();
    for (symbol, line) in [("alpha", 1), ("beta", 5), ("gamma", 9)] {
        let signature = format!("fn {symbol}()");
        repo.storage
            .upsert_node(&node("lib.rs", symbol, line, &signature))
            .unwrap();
    }
    repo.edit(
        "lib.rs",
        "fn alpha() { 1; }\n\nfn beta() {}\n\nfn gamma() {}\n",
    );
    let text = repo.run(ImpactDirection::Callers, None);
    assert!(text.contains("3 symbol(s) touched"), "{text}");
    assert!(
        text.contains("precision: file-level for 1 of 1 file(s)"),
        "{text}"
    );
}

#[test]
fn deleted_new_and_unindexed_files_are_handled() {
    let repo = Repo::new();
    fs::remove_file(repo.root().join("lib.rs")).unwrap();
    repo.edit("brand_new.rs", "fn fresh() {}\n");
    let text = repo.run(ImpactDirection::Callers, None);
    assert!(
        text.contains("2 file(s) changed, 3 symbol(s) touched"),
        "deleted file touches all: {text}"
    );
    assert!(
        text.contains("1 more changed file(s) have no visible indexed symbols"),
        "{text}"
    );
}

#[test]
fn the_weave_directory_itself_is_never_a_change() {
    let repo = Repo::new();
    repo.edit(".weave/graph.db", "binary");
    assert_eq!(
        repo.run(ImpactDirection::Callers, None),
        "working_tree_impact: no uncommitted changes"
    );
}

#[test]
fn callees_direction_and_a_stale_index_are_reported() {
    let repo = Repo::new();
    repo.edit("tests/it.rs", "fn test_alpha() { alpha(); 1; }\n");
    fs::write(repo.root().join(".weave/last_indexed_sha"), "0000000").unwrap();
    let text = repo.run(ImpactDirection::Callees, None);
    assert!(text.contains("[callees]"), "{text}");
    assert!(
        text.contains("  lib.rs: alpha:1"),
        "callees of the touched test: {text}"
    );
    assert!(text.contains("note: index was built at 0000000"), "{text}");
}

#[test]
fn a_tight_budget_sheds_dependents_to_counts_then_to_a_total() {
    let repo = Repo::new();
    repo.edit(
        "lib.rs",
        "fn alpha() { 1; }\n\nfn beta() {}\n\nfn gamma() {}\n",
    );
    let full = repo.run(ImpactDirection::Callers, None);
    let full_size = crate::tools::estimate_tokens(&full);

    let counts = repo.run(ImpactDirection::Callers, Some(full_size - 1));
    assert!(counts.contains("  app.rs: 1 symbols"), "{counts}");
    assert!(!counts.contains("run_app:1"), "{counts}");

    let total_only = repo.run(ImpactDirection::Callers, Some(1));
    assert!(total_only.contains("dependents (2):"), "{total_only}");
    assert!(!total_only.contains("app.rs"), "{total_only}");
}

#[test]
fn rbac_hidden_files_are_not_listed_and_their_symbols_do_not_seed() {
    let repo = Repo::new();
    repo.edit(
        "lib.rs",
        "fn alpha() { 1; }\n\nfn beta() {}\n\nfn gamma() {}\n",
    );
    let mask = |n: &Node| {
        if n.path == "lib.rs" {
            Node {
                path: "<rbac: hidden>".into(),
                symbol: "<rbac: hidden>".into(),
                ..n.clone()
            }
        } else {
            n.clone()
        }
    };
    let text = repo.run_masked(ImpactDirection::Callers, None, Some(&mask));
    assert!(
        text.contains("0 symbol(s) touched, 0 dependent(s)"),
        "{text}"
    );
    assert!(
        text.contains("1 more changed file(s) have no visible indexed symbols"),
        "{text}"
    );
    assert!(
        !text.contains("lib.rs") && !text.contains("alpha"),
        "{text}"
    );
}

#[test]
fn a_long_dependents_list_is_capped() {
    let mut repo = Repo::new();
    let alpha = repo
        .storage
        .get_node_by_symbol("alpha")
        .unwrap()
        .unwrap()
        .id;
    for i in 0..60 {
        let id = repo
            .storage
            .upsert_node(&node("many.rs", &format!("user_{i}"), i + 1, "fn user()"))
            .unwrap();
        repo.storage.upsert_edge(&call(id, alpha)).unwrap();
    }
    repo.edit(
        "lib.rs",
        "fn alpha() { 1; }\n\nfn beta() {}\n\nfn gamma() {}\n",
    );
    let text = repo.run(ImpactDirection::Callers, None);
    assert!(text.contains("... and 22 more"), "{text}");
}

#[test]
fn a_weave_root_below_the_git_root_matches_repo_relative_diff_paths() {
    let repo = Repo::new();
    let sub = repo.root().join("service");
    fs::create_dir_all(sub.join(".weave")).unwrap();
    fs::write(sub.join("lib.rs"), LIB).unwrap();
    git_cmd(repo.root(), &["add", "-A"]);
    git_cmd(repo.root(), &["commit", "-q", "-m", "service"]);
    let head = git(repo.root(), &["rev-parse", "HEAD"]).unwrap();
    fs::write(sub.join(".weave/last_indexed_sha"), head).unwrap();
    fs::write(
        sub.join("lib.rs"),
        "fn alpha() { 1; }\n\nfn beta() {}\n\nfn gamma() {}\n",
    )
    .unwrap();
    // An edit outside the weave root must not show up at all.
    repo.edit(
        "lib.rs",
        "fn alpha() { 2; }\n\nfn beta() {}\n\nfn gamma() {}\n",
    );

    let mut storage = SqliteStorage::open_in_memory().unwrap();
    storage
        .upsert_node(&node("lib.rs", "alpha", 1, "fn alpha()"))
        .unwrap();
    storage
        .upsert_node(&node("lib.rs", "beta", 3, "fn beta()"))
        .unwrap();
    let csr = CsrGraph::load(&storage).unwrap();
    let args = WorkingTreeArgs {
        direction: ImpactDirection::Callers,
        max_tokens: None,
    };
    let text = weave_working_tree_impact(&storage, &csr, &sub.join(".weave"), args, None).text;
    assert!(
        text.contains("1 file(s) changed, 1 symbol(s) touched"),
        "{text}"
    );
    assert!(text.contains("precision: hunk"), "{text}");
}

#[test]
fn hidden_tests_are_not_listed_as_candidate_tests() {
    let repo = Repo::new();
    repo.edit(
        "lib.rs",
        "fn alpha() { 1; }\n\nfn beta() {}\n\nfn gamma() {}\n",
    );
    let mask = |n: &Node| {
        if n.path.starts_with("tests/") {
            Node {
                path: "<rbac: hidden>".into(),
                symbol: "<rbac: hidden>".into(),
                ..n.clone()
            }
        } else {
            n.clone()
        }
    };
    let text = repo.run_masked(ImpactDirection::Callers, None, Some(&mask));
    assert!(!text.contains("candidate tests"), "{text}");
    assert!(
        text.contains("run_app:1"),
        "visible dependents remain: {text}"
    );
}
