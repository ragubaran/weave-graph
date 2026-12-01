//! `weave blast --base <ref>`: PR blast-radius comment mode. File-level
//! touched-symbol mapping (documented precision limit —
//! every symbol `all_nodes` reports in a changed file counts as touched),
//! per-symbol `reachable_within` union, module-folded markdown at the
//! 200-node budget. Prints to stdout or a file; no GitHub networking —
//! the CI step pipes this into `gh pr comment`, `weave` never talks to
//! GitHub itself (Core Invariant 5).

use std::collections::HashSet;
use std::path::Path;

use crate::git;
use weave_graph_core::modules::{aggregate_file_edges, build_modules};
use weave_graph_core::{NodeId, Storage};
use weave_graph_parse::{Language, contract};

/// At or below this many impacted symbols the markdown lists them
/// individually; above it, module folding keeps the output bounded — a
/// PR comment with thousands of bullet points is unreadable regardless
/// of how accurate it is.
const SYMBOL_BUDGET: usize = 200;

pub(crate) struct BlastReport {
    pub(crate) base: String,
    pub(crate) head: String,
    pub(crate) indexed_sha: Option<String>,
    pub(crate) changed_files: Vec<String>,
    /// `(symbol, path, line_start)` of every impacted symbol, sorted.
    pub(crate) impacted: Vec<(String, String, u32)>,
    /// True when the markdown output folded by module to stay in budget.
    pub(crate) folded: bool,
    /// `(label, file count, impacted symbol count, member files)` for
    /// modules containing at least one impacted symbol.
    pub(crate) modules: Vec<(String, usize, usize, Vec<String>)>,
    /// Directly-edited exported symbols, sorted.
    pub(crate) exported_touched: Vec<(String, String, u32)>,
    /// Deterministic candidate tests overlapping touched/impacted nodes.
    pub(crate) candidate_tests: Vec<(String, String, u32)>,
    pub(crate) dynamic_edges: usize,
    pub(crate) unresolved_refs: usize,
}

/// `weave blast`'s waiver inputs, bundled the same way
/// `contracts::CheckContractsWaiver` is — `main.rs` reads
/// `WEAVE_SKIP_BLAST` once and hands the value in. `Default` is the
/// no-waiver case every non-waiver call site wants.
#[derive(Default)]
pub(crate) struct BlastWaiver<'a> {
    pub(crate) skip: bool,
    pub(crate) reason: Option<&'a str>,
    pub(crate) as_subject: Option<&'a str>,
    pub(crate) skip_env: Option<&'a str>,
}

pub(crate) fn cmd_blast(
    root: &Path,
    base: &str,
    format: &str,
    out: Option<&Path>,
    depth: &str,
    direction: &str,
    waiver: BlastWaiver,
) -> Result<(), Box<dyn std::error::Error>> {
    let via_env = crate::waiver::is_truthy(waiver.skip_env);
    if waiver.skip || via_env {
        crate::waiver::authorize(root, waiver.as_subject)?;
        let reason = if waiver.skip {
            crate::waiver::require_reason(waiver.reason)?
        } else {
            "WEAVE_SKIP_BLAST is set".to_string()
        };
        let notice = crate::waiver::emit_banner("weave blast", &reason);
        let text = match format {
            "json" => serde_json::to_string_pretty(&serde_json::json!({
                "skipped": true,
                "reason": reason,
            }))?,
            _ => format!("{notice}\n_Blast radius computation skipped._\n"),
        };
        match out {
            Some(path) => {
                std::fs::write(path, text)?;
                println!("Blast report written to {} (skipped)", path.display());
            }
            None => print!("{text}"),
        }
        return Ok(());
    }

    let report = compute(root, base, depth, direction)?;
    let text = match format {
        "json" => render_json(&report)?,
        "md" | "markdown" => render_markdown(&report),
        other => return Err(format!("unknown format `{other}` (expected md or json)").into()),
    };
    match out {
        Some(path) => {
            std::fs::write(path, text)?;
            println!("Blast report written to {}", path.display());
        }
        None => print!("{text}"),
    }
    Ok(())
}

/// `"all"`/`"max"` means unbounded; anything else parses as a hop count,
/// falling back to the default (`2`) on garbage input rather than erroring
/// — a PR-comment tool shouldn't hard-fail CI over a typo'd flag.
fn parse_depth(arg: &str) -> u32 {
    match arg {
        "all" | "max" => u32::MAX,
        other => other.parse::<u32>().unwrap_or(2),
    }
}

/// One `Storage` + one `CsrGraph`, loaded once and reused across every
/// touched symbol's traversal — never a per-symbol reopen, which would
/// scale open/parse cost with the number of touched symbols instead of
/// staying constant.
pub(crate) fn compute(
    root: &Path,
    base: &str,
    depth: &str,
    direction: &str,
) -> Result<BlastReport, Box<dyn std::error::Error>> {
    compute_against(root, base, "HEAD", depth, direction)
}

/// Same as `compute`, diffing `base...<head>` instead of always
/// `base...HEAD` — backs stacked-branch scoring (`--stack-base`, a
/// non-`HEAD` `base`) and per-lane scoring (`--lane <ref>`, a non-`HEAD`
/// `head`).
pub(crate) fn compute_against(
    root: &Path,
    base: &str,
    head: &str,
    depth: &str,
    direction: &str,
) -> Result<BlastReport, Box<dyn std::error::Error>> {
    let changed_files = git::blast_between(root, base, head)?;

    let (storage, _db_path) = crate::open_storage_for_read(root)?;
    let nodes = storage.all_nodes()?;
    let edges = storage.all_edges()?;
    let csr = weave_graph_core::CsrGraph::load(&storage)?;

    let changed: HashSet<&str> = changed_files.iter().map(String::as_str).collect();
    let touched: Vec<&weave_graph_core::Node> = nodes
        .iter()
        .filter(|n| changed.contains(n.path.as_str()))
        .collect();

    // File-level precision (v1 limit, documented): every symbol in a
    // changed file counts as touched; line-level hunk ranges are
    // follow-on scope.
    //
    // Unioned as `RoaringBitmap`s, not collected into a `HashSet<u32>`:
    // `reachable_within` already returns a compressed bitmap per touched
    // node, and a large PR (hundreds of touched files, each with its own
    // transitive reachability set) previously paid a per-element hash
    // insertion for every node on every union instead of one compressed
    // bitwise OR.
    let max_hops = parse_depth(depth);
    let mut impacted = roaring::RoaringBitmap::new();
    for node in &touched {
        impacted |= match direction {
            "callers" => csr.callers_within(node.id, max_hops),
            "callees" => csr.reachable_within(node.id, max_hops),
            "both" => {
                csr.callers_within(node.id, max_hops) | csr.reachable_within(node.id, max_hops)
            }
            other => {
                return Err(format!(
                    "unknown direction `{other}` (expected callers, callees, or both)"
                )
                .into());
            }
        };
    }
    let mut impacted_list: Vec<(String, String, u32)> = impacted
        .iter()
        .filter_map(|idx| nodes.get(idx as usize))
        .map(|n| (n.symbol.clone(), n.path.clone(), n.line_start))
        .collect();
    impacted_list.sort();
    impacted_list.dedup();

    // Boundary check: of the *directly edited* symbols (not the wider
    // transitive `impacted` set), which are exported? A private helper's
    // internals changing doesn't move `check-contracts`' hash at all; an
    // exported signature changing does, on the consumer's next check.
    let mut exported_touched: Vec<(String, String, u32)> = touched
        .iter()
        .filter(|n| {
            Language::from_path(Path::new(&n.path)).is_some_and(|language| {
                contract::visibility_rule(language)(
                    n.signature.trim(),
                    contract::short_name(&n.symbol),
                )
            })
        })
        .map(|n| (n.symbol.clone(), n.path.clone(), n.line_start))
        .collect();
    exported_touched.sort();
    exported_touched.dedup();

    // Module folding for the markdown budget: fold only the modules that
    // actually contain impacted symbols.
    let file_of: std::collections::HashMap<NodeId, String> =
        nodes.iter().map(|n| (n.id, n.path.clone())).collect();
    let file_edges = aggregate_file_edges(&edges, &file_of);
    let modules = build_modules(&nodes, &file_edges);
    let impacted_paths: HashSet<&str> = impacted_list.iter().map(|(_, p, _)| p.as_str()).collect();
    let impacted_symbols_per_path: std::collections::HashMap<&str, usize> = {
        let mut m = std::collections::HashMap::new();
        for (_, path, _) in &impacted_list {
            *m.entry(path.as_str()).or_insert(0) += 1;
        }
        m
    };
    let folded_modules: Vec<(String, usize, usize, Vec<String>)> = modules
        .iter()
        .filter_map(|module| {
            let hit: Vec<&String> = module
                .files
                .iter()
                .filter(|f| impacted_paths.contains(f.as_str()))
                .collect();
            if hit.is_empty() {
                return None;
            }
            let symbols: usize = hit
                .iter()
                .map(|f| impacted_symbols_per_path[f.as_str()])
                .sum();
            let files: Vec<String> = hit.iter().map(|f| (*f).clone()).collect();
            Some((module.label.clone(), hit.len(), symbols, files))
        })
        .collect();

    let impacted_ids: HashSet<NodeId> = impacted
        .iter()
        .filter_map(|idx| csr.id_of_index(idx))
        .collect();
    let candidate_tests = collect_candidate_tests(&nodes, &impacted_ids);
    let touched_or_impacted: HashSet<NodeId> = touched
        .iter()
        .map(|n| n.id)
        .chain(impacted_ids.iter().copied())
        .collect();
    let dynamic_edges = edges
        .iter()
        .filter(|e| {
            (touched_or_impacted.contains(&e.source_id)
                || touched_or_impacted.contains(&e.target_id))
                && (e.kind == "CALLS_DYNAMIC"
                    || e.resolution_kind.as_deref() == Some("AMBIGUOUS_HEURISTIC"))
        })
        .count();
    let mut unresolved_refs = 0usize;
    for path in &changed_files {
        unresolved_refs += storage.get_unresolved_refs_for_path("local", path)?.len();
    }
    let indexed_sha = crate::cache::read_last_indexed_sha(&root.join(".weave"));

    Ok(BlastReport {
        base: base.to_string(),
        head: head.to_string(),
        indexed_sha,
        changed_files,
        impacted: impacted_list,
        folded: false,
        modules: folded_modules,
        exported_touched,
        candidate_tests,
        dynamic_edges,
        unresolved_refs,
    })
}

fn is_test_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let file_name = lower.rsplit('/').next().unwrap_or(&lower);
    lower.starts_with("tests/")
        || lower.contains("/tests/")
        || file_name.starts_with("test_")
        || file_name.contains("_test.")
        || file_name.contains(".test.")
        || file_name.contains(".spec.")
}

pub(crate) fn collect_candidate_tests(
    visible_nodes: &[weave_graph_core::Node],
    impacted_ids: &HashSet<NodeId>,
) -> Vec<(String, String, u32)> {
    let mut tests: Vec<(String, String, u32)> = visible_nodes
        .iter()
        .filter(|n| impacted_ids.contains(&n.id))
        .filter(|n| {
            let short = contract::short_name(&n.symbol);
            short.starts_with("test_") || is_test_path(&n.path)
        })
        .map(|n| (n.symbol.clone(), n.path.clone(), n.line_start))
        .collect();
    tests.sort();
    tests.dedup();
    tests
}

pub(crate) fn render_markdown(report: &BlastReport) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "## Weave blast radius: `{}`...`{}`",
        report.base, report.head
    ));
    if let Some(ref sha) = report.indexed_sha {
        lines.push(format!("Indexed revision: `{sha}`"));
    }
    lines.push(format!(
        "{} file(s) changed: {}",
        report.changed_files.len(),
        report.changed_files.join(", ")
    ));
    if report.changed_files.is_empty() {
        lines.push("_No file changes on the PR side of this range._".to_string());
        return lines.join("\n");
    }
    lines.push(format!("{} symbols impacted.", report.impacted.len()));

    if report.impacted.len() <= SYMBOL_BUDGET {
        // Per-symbol, grouped by file.
        let mut by_file: std::collections::BTreeMap<&str, Vec<&(String, String, u32)>> =
            std::collections::BTreeMap::new();
        for entry in &report.impacted {
            by_file.entry(entry.1.as_str()).or_default().push(entry);
        }
        lines.push("\n### Impacted symbols".to_string());
        for (path, symbols) in &by_file {
            lines.push(format!(
                "- `{path}`: {}",
                symbols
                    .iter()
                    .map(|(s, _, l)| format!("`{s}` (L{l})"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        let _ = report.folded;
    } else {
        // Module-folded: one line per impacted module stays inside the
        // 200-node budget regardless of repo size.
        lines.push(format!(
            "\n### Impacted modules (folded: {} symbols > {} budget)",
            report.impacted.len(),
            SYMBOL_BUDGET
        ));
        for (label, files, symbols, members) in &report.modules {
            lines.push(format!(
                "- **{label}** [{files} files, {symbols} impacted symbols]: {}",
                members.join(", ")
            ));
        }
    }
    if report.exported_touched.is_empty() {
        lines.push(
            "\n_No exported/public symbols touched by this diff — linked \
                     consumers' recorded contract expectations can't have gone \
                     stale from this change._"
                .to_string(),
        );
    } else {
        lines.push(format!(
            "\n### ⚠️ Exported contract surface touched ({})",
            report.exported_touched.len()
        ));
        lines.push(
            "Directly edited, not just impacted — a linked consumer's next \
             `weave check-contracts` may report drift because of this:"
                .to_string(),
        );
        for (symbol, path, line) in &report.exported_touched {
            lines.push(format!("- `{symbol}` (`{path}`:L{line})"));
        }
    }
    if !report.candidate_tests.is_empty() {
        lines.push(format!(
            "\n### Candidate tests ({})",
            report.candidate_tests.len()
        ));
        for (symbol, path, line) in report.candidate_tests.iter().take(25) {
            lines.push(format!("- `{symbol}` (`{path}`:L{line})"));
        }
    }
    if report.dynamic_edges > 0 || report.unresolved_refs > 0 {
        lines.push(format!(
            "\n_Uncertainty: {} dynamic/heuristic edge(s), {} unresolved reference(s) in changed files._",
            report.dynamic_edges, report.unresolved_refs
        ));
    }
    lines.push(String::new());
    lines.push(
        "_File-level precision: every symbol in a changed file counts as touched \
         (v1 limit). Generated by `weave blast`; no GitHub networking._"
            .to_string(),
    );
    lines.join("\n")
}

/// The `serde_json::Value` `render_json` serializes — split out so a
/// caller wanting to add its own top-level fields (e.g. `pr_review`'s
/// risk score) can do so without a stringify-then-reparse round trip.
pub(crate) fn report_to_json(report: &BlastReport) -> serde_json::Value {
    serde_json::json!({
        "base": report.base,
        "head": report.head,
        "indexed_sha": report.indexed_sha,
        "changed_files": report.changed_files,
        "impacted_symbols": report.impacted.iter()
            .map(|(s, p, l)| serde_json::json!({"symbol": s, "path": p, "line_start": l}))
            .collect::<Vec<_>>(),
        "impacted_count": report.impacted.len(),
        "folded_by_module": report.impacted.len() > SYMBOL_BUDGET,
        "modules": report.modules.iter()
            .map(|(label, files, symbols, members)| serde_json::json!({
                "label": label, "files": files, "impacted_symbols": symbols, "members": members
            }))
            .collect::<Vec<_>>(),
        "exported_touched": report.exported_touched.iter()
            .map(|(s, p, l)| serde_json::json!({"symbol": s, "path": p, "line_start": l}))
            .collect::<Vec<_>>(),
        "candidate_tests": report.candidate_tests.iter()
            .map(|(s, p, l)| serde_json::json!({"symbol": s, "path": p, "line_start": l}))
            .collect::<Vec<_>>(),
        "dynamic_edges": report.dynamic_edges,
        "unresolved_refs": report.unresolved_refs,
    })
}

pub(crate) fn render_json(report: &BlastReport) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&report_to_json(report))
}
#[cfg(test)]
mod tests;
