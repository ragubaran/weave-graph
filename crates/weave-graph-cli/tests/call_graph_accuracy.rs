//! Call-graph accuracy against compiler-precise edges.
//!
//! Ground truth comes from `rust-analyzer scip`, decoded independently of
//! weave's own edge-resolution logic (the SCIP wire decoder is a mechanical
//! deserializer, not the predictive code being measured). Only the
//! caller-side "which function contains this line" lookup reuses weave's
//! own indexed node spans, since symbol-boundary detection is a different
//! capability from the call-target resolution under test here.
//!
//! Needs `rust-analyzer` on `PATH` (`rustup component add rust-analyzer`).
//! Ignored by default: run with
//! `cargo test -p weave-graph-cli --features federation --test call_graph_accuracy -- --ignored --nocapture`

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use assert_cmd::Command as CargoCommand;
use weave_graph_core::{Node, Storage, edge_confidence};
use weave_graph_parse::contract::short_name;
use weave_graph_parse::scip::{extract_precise_edges, parse_scip_bytes};
use weave_graph_store_sqlite::SqliteStorage;

/// `(caller short name, callee short name)` edges.
type Pairs = HashSet<(String, String)>;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let dest = to.join(&name);
        if entry.file_type().unwrap().is_dir() {
            std::fs::create_dir_all(&dest).unwrap();
            copy_tree(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), dest).unwrap();
        }
    }
}

fn index(root: &Path) {
    for args in [&["init", "--mode", "single"][..], &["index"]] {
        CargoCommand::cargo_bin("weave")
            .unwrap()
            .current_dir(root)
            .args(args)
            .assert()
            .success();
    }
}

/// The node whose span most tightly contains `line`, matching the same
/// "innermost wins" rule blast and the SCIP importer both use.
fn enclosing_short_name(nodes: &[Node], path: &str, line: u32) -> Option<String> {
    nodes
        .iter()
        .filter(|n| n.path == path && n.line_start <= line && line <= n.line_end)
        .min_by_key(|n| n.line_end - n.line_start)
        .map(|n| short_name(&n.symbol).to_string())
}

#[test]
#[ignore = "needs rust-analyzer on PATH and ~1 min/1.6GB RAM; run with --ignored --nocapture"]
fn call_graph_accuracy_against_scip() {
    if Command::new("rust-analyzer")
        .arg("--version")
        .output()
        .is_err()
    {
        println!("SKIPPED: rust-analyzer not on PATH (rustup component add rust-analyzer)");
        return;
    }

    let root = workspace_root();
    let crate_rel = "crates/weave-graph-core";
    let scip_path = std::env::temp_dir().join("weave_eval_core.scip");
    let status = Command::new("rust-analyzer")
        .args(["scip", crate_rel, "--output"])
        .arg(&scip_path)
        .current_dir(&root)
        .status()
        .expect("spawn rust-analyzer");
    assert!(status.success(), "rust-analyzer scip failed");

    let scip_bytes = std::fs::read(&scip_path).unwrap();
    let scip_index = parse_scip_bytes(&scip_bytes).expect("decode .scip");
    // SCIP has no "this is a call" role bit, so `extract_precise_edges`'s
    // "CALLS_EXACT" also matches type/field/import references. `all_refs`
    // keeps that as-is; `callable_only` narrows it using weave's own node
    // *kind* — a different, simpler capability than the resolution under test.
    let (all_refs, callable_only): (Pairs, Pairs) = {
        let dir = tempfile::tempdir().unwrap();
        copy_tree(&root.join(crate_rel).join("src"), &dir.path().join("src"));
        index(dir.path());
        let storage = SqliteStorage::open_read_only(&dir.path().join(".weave/graph.db")).unwrap();
        let nodes = storage.all_nodes().unwrap();
        let callable_names: HashSet<String> = nodes
            .iter()
            .filter(|n| matches!(n.kind.as_str(), "function" | "method" | "fn"))
            .map(|n| short_name(&n.symbol).to_string())
            .collect();
        let all: Pairs = extract_precise_edges(&scip_index)
            .into_iter()
            .filter(|e| e.kind == "CALLS_EXACT")
            .filter_map(|e| {
                let caller = enclosing_short_name(&nodes, &e.source_path, e.source_line)?;
                Some((caller, e.target_symbol))
            })
            .collect();
        let narrow = all
            .iter()
            .filter(|(_, callee)| callable_names.contains(callee))
            .cloned()
            .collect();
        (all, narrow)
    };
    assert!(!all_refs.is_empty(), "no ground-truth edges extracted");

    let dir = tempfile::tempdir().unwrap();
    copy_tree(&root.join(crate_rel).join("src"), &dir.path().join("src"));
    index(dir.path());
    let storage = SqliteStorage::open_read_only(&dir.path().join(".weave/graph.db")).unwrap();
    let nodes = storage.all_nodes().unwrap();
    let by_id: std::collections::HashMap<_, _> = nodes.iter().map(|n| (n.id, n)).collect();

    let mut predicted_all = HashSet::new();
    let mut predicted_exact = HashSet::new();
    for edge in storage.all_edges().unwrap() {
        let (Some(src), Some(dst)) = (by_id.get(&edge.source_id), by_id.get(&edge.target_id))
        else {
            continue;
        };
        let pair = (
            short_name(&src.symbol).to_string(),
            short_name(&dst.symbol).to_string(),
        );
        if edge_confidence(&edge.kind, edge.resolution_kind.as_deref())
            == weave_graph_core::Confidence::Exact
        {
            predicted_exact.insert(pair.clone());
        }
        predicted_all.insert(pair);
    }

    let report = |label: &str, scope: &str, predicted: &Pairs, gt: &Pairs| {
        let hit = predicted.intersection(gt).count();
        let precision = hit as f64 / predicted.len().max(1) as f64;
        let recall = hit as f64 / gt.len() as f64;
        println!(
            "| {label} | {scope} | {} | {} | {hit} | {precision:.2} | {recall:.2} |",
            predicted.len(),
            gt.len()
        );
    };
    println!("\n### Call-graph accuracy vs SCIP (weave-graph-core)\n");
    println!(
        "| Edge set | Ground-truth scope | Predicted | Ground truth | Matched | Precision | Recall |"
    );
    println!("| :--- | :--- | ---: | ---: | ---: | ---: | ---: |");
    report(
        "All weave edges (exact + heuristic)",
        "all precise references",
        &predicted_all,
        &all_refs,
    );
    report(
        "All weave edges (exact + heuristic)",
        "callable targets only",
        &predicted_all,
        &callable_only,
    );
    report(
        "Exact-confidence weave edges only",
        "all precise references",
        &predicted_exact,
        &all_refs,
    );
    report(
        "Exact-confidence weave edges only",
        "callable targets only",
        &predicted_exact,
        &callable_only,
    );
    println!(
        "\nLimitations: (1) pairs compare short (unqualified) symbol names, so two methods of \
         the same name on different types are indistinguishable on both sides; (2) \
         \"all precise references\" includes type/field/import references, not only calls — \
         see the comment above `all_refs` for why; (3) single crate, single corpus."
    );
}
