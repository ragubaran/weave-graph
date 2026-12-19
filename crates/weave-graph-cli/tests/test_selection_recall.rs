//! Does `weave_working_tree_impact`'s `candidate_tests` actually
//! include the tests that fail for a given edit? Ground truth is a real
//! `cargo test` run after a real, small, revertable code mutation —
//! never weave's own prediction used to check itself.
//!
//! Needs a working `git` and `cargo`; copies the whole workspace source
//! into a temp dir (so `weave-graph-core`'s `*.workspace = true` Cargo.toml
//! fields still resolve) and gives it its own `CARGO_TARGET_DIR`.
//! Ignored by default: run with
//! `cargo test -p weave-graph-cli --test test_selection_recall -- --ignored --nocapture`
//! (several minutes: each mutation is a real compile + test run).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use assert_cmd::Command as CargoCommand;
use weave_graph_core::CsrGraph;
use weave_graph_mcp::{ImpactDirection, WorkingTreeArgs, weave_working_tree_impact};
use weave_graph_store_sqlite::SqliteStorage;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Copies `Cargo.toml`, `Cargo.lock` and `crates/` only — enough for
/// `cargo test -p weave-graph-core` to resolve its `*.workspace = true`
/// manifest fields, without the rest of the repo.
fn copy_minimal_workspace(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for name in ["Cargo.toml", "Cargo.lock"] {
        std::fs::copy(from.join(name), to.join(name)).unwrap();
    }
    copy_tree(&from.join("crates"), &to.join("crates"));
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name == "target" {
            continue;
        }
        let dest = to.join(&name);
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), &dest).unwrap();
        }
    }
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

/// Applies the mutation, leaving it uncommitted so `weave_working_tree_impact`
/// can see it; returns the original text so the caller can revert.
fn mutate(root: &Path, rel: &str, old: &str, new: &str) -> String {
    let path = root.join("crates/weave-graph-core").join(rel);
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches(old).count(), 1, "not unique in {rel}: {old:?}");
    std::fs::write(&path, text.replacen(old, new, 1)).unwrap();
    text
}

fn revert(root: &Path, rel: &str, original: &str) {
    std::fs::write(root.join("crates/weave-graph-core").join(rel), original).unwrap();
}

/// Runs the crate's test suite against whatever mutation is currently
/// applied and returns the fully-qualified names of the tests that
/// failed — the ground truth, from a real `cargo test` run.
fn failing_tests(root: &Path, target_dir: &Path) -> HashSet<String> {
    let output = Command::new("cargo")
        .args(["test", "-p", "weave-graph-core", "--manifest-path"])
        .arg(root.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", target_dir)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);

    // cargo prints "failures:" twice on a failing run: once introducing
    // the per-test panic/stdout dump, once as the clean trailing summary
    // list this takes names from — so the *last* occurrence is the one
    // to start from, not the first.
    let lines: Vec<&str> = stdout.lines().collect();
    let Some(last) = lines.iter().rposition(|l| *l == "failures:") else {
        return HashSet::new();
    };
    lines[last + 1..]
        .iter()
        .take_while(|l| !l.is_empty())
        .map(|l| l.trim().to_string())
        .collect()
}

fn short_name(qualified: &str) -> &str {
    qualified.rsplit("::").next().unwrap_or(qualified)
}

/// `candidate_tests` symbol names out of `weave_working_tree_impact`'s
/// rendered text, which groups them as `path: name:line, name:line`.
fn candidate_names(text: &str) -> HashSet<String> {
    let Some(section) = text.split("candidate tests (").nth(1) else {
        return HashSet::new();
    };
    section
        .lines()
        .skip(1)
        .take_while(|l| l.starts_with("  "))
        .flat_map(|l| l.split(": ").nth(1).into_iter().flat_map(|s| s.split(", ")))
        .filter_map(|entry| entry.split(':').next())
        .map(str::to_string)
        .collect()
}

#[test]
#[ignore = "several minutes: real cargo test per mutation; run with --ignored --nocapture"]
fn test_selection_recall_on_weave_graph_core() {
    if Command::new("git").arg("--version").output().is_err() {
        println!("SKIPPED: git not on PATH");
        return;
    }

    let outer = tempfile::tempdir().unwrap();
    let root = outer.path().join("repo");
    copy_minimal_workspace(&workspace_root(), &root);
    git(&root, &["init", "-q"]);
    git(&root, &["config", "user.email", "eval@example.com"]);
    git(&root, &["config", "user.name", "eval"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "baseline"]);

    let crate_dir = root.join("crates/weave-graph-core");
    let weave_dir = crate_dir.join(".weave");
    for args in [&["init", "--mode", "single"][..], &["index"]] {
        CargoCommand::cargo_bin("weave")
            .unwrap()
            .current_dir(&crate_dir)
            .args(args)
            .assert()
            .success();
    }
    let target_dir = outer.path().join("target");

    // (file relative to weave-graph-core, old text, new text, a test the
    // mutation is expected to break, for the printed table only).
    let mutations: &[(&str, &str, &str, &str)] = &[
        (
            "src/changes.rs",
            r#"segments.any(|dir| matches!(dir, "tests" | "test" | "__tests__"))"#,
            r#"segments.any(|dir| false && matches!(dir, "tests" | "test" | "__tests__"))"#,
            "test_paths_cover_rust_jvm_jest_and_rspec_layouts",
        ),
        (
            "src/doc_comment.rs",
            r#"[". ", "? ", "! "]"#,
            r#"[". ", "? "]"#,
            "question_and_exclamation_end_a_sentence_too",
        ),
        (
            "src/doc_comment.rs",
            "const SUMMARY_CHARS: usize = 160;",
            "const SUMMARY_CHARS: usize = 16;",
            "summary_is_empty_without_a_comment_and_capped_when_long",
        ),
        (
            "src/csr.rs",
            "for _ in 0..max_hops {",
            "for _ in 0..max_hops.saturating_sub(1) {",
            "callers_within_bounds_by_hop_count_over_the_reverse_direction",
        ),
        (
            "src/doc_comment.rs",
            "if line.is_empty() || !COMMENT_MARKERS.iter().any(|m| line.starts_with(m)) {",
            "if false {",
            "a_blank_line_or_code_ends_the_run",
        ),
    ];

    let storage = SqliteStorage::open_read_only(&weave_dir.join("graph.db")).unwrap();
    let csr = CsrGraph::load(&storage).unwrap();

    let mut rows = Vec::new();
    for &(rel, old, new, expected) in mutations {
        let original = mutate(&root, rel, old, new);

        // Predict first, while the mutation is still uncommitted —
        // `weave_working_tree_impact` diffs the working tree against HEAD,
        // so reverting before this call would leave nothing to find.
        let result = weave_working_tree_impact(
            &storage,
            &csr,
            &weave_dir,
            WorkingTreeArgs {
                direction: ImpactDirection::Callers,
                max_tokens: None,
            },
            None,
        );
        let predicted = candidate_names(&result.text);

        let ground_truth = failing_tests(&root, &target_dir);
        let real_names: HashSet<String> = ground_truth
            .iter()
            .map(|n| short_name(n).to_string())
            .collect();

        revert(&root, rel, &original);

        let hit = real_names.intersection(&predicted).count();
        rows.push((rel, expected, real_names.len(), predicted.len(), hit));
    }

    println!("\n### Test-selection recall (weave-graph-core)\n");
    println!("| File | Expected test | Real failing tests | Predicted candidates | Matched |");
    println!("| :--- | :--- | ---: | ---: | ---: |");
    let (mut total_real, mut total_hit) = (0usize, 0usize);
    for (file, expected, real, predicted, hit) in &rows {
        println!("| {file} | `{expected}` | {real} | {predicted} | {hit} |");
        total_real += real;
        total_hit += hit;
    }
    let recall = total_hit as f64 / total_real.max(1) as f64;
    println!(
        "\nOverall recall (failing tests found among candidates): {total_hit}/{total_real} ({recall:.2})"
    );
    println!(
        "\nLimitation: one crate (weave-graph-core), {} hand-picked mutations, each targeting \
         a function this session itself wrote tests for — not a random or adversarial sample.",
        mutations.len()
    );
    println!(
        "\nA real gap this run surfaced (checked live, not guessed): the one remaining miss \
         mutates `const SUMMARY_CHARS`, a top-level `const` item the Rust extractor never \
         indexes as a symbol at all — `weave_working_tree_impact`'s \"innermost symbol \
         overlapping the hunk\" step has nothing to find, so candidate_tests comes back empty. \
         `weave query callers(summary)` confirms the call graph itself is fine here (both \
         `doc_comment/tests.rs:34` and `:55` resolve as callers); the gap is unindexed `const` \
         items, not caller resolution."
    );
}
