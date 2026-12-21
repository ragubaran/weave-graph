//! `weave blast --base <ref>`: PR blast-radius comment mode. Touched
//! symbols are those overlapping a diff hunk when the index was built at
//! `head`, else every symbol in a changed file; per-symbol
//! `reachable_within` union, module-folded markdown at the 200-node
//! budget. Prints to stdout or a file; no GitHub networking — the CI step
//! pipes this into `gh pr comment`, `weave` never talks to GitHub itself
//! (Core Invariant 5).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use crate::git;
use weave_graph_core::changes::{Hunks, is_test_path, touched_by_ranges};
use weave_graph_core::modules::{Module, aggregate_file_edges, build_modules};
use weave_graph_core::{Node, NodeId, Storage};
use weave_graph_parse::{Language, contract};

/// At or below this many impacted symbols the markdown lists them
/// individually; above it, module folding keeps the output bounded — a
/// PR comment with thousands of bullet points is unreadable regardless
/// of how accurate it is.
const SYMBOL_BUDGET: usize = 200;

/// `(label, file count, impacted symbol count, member files)`: one module
/// that holds at least one impacted symbol, members most affected first.
pub(crate) type ModuleRow = (String, usize, usize, Vec<String>);

pub(crate) struct BlastReport {
    pub(crate) base: String,
    pub(crate) head: String,
    pub(crate) indexed_sha: Option<String>,
    pub(crate) changed_files: Vec<String>,
    /// `(symbol, path, line_start)` of every impacted symbol, sorted.
    pub(crate) impacted: Vec<(String, String, u32)>,
    /// `"hunk"` when every changed file holding indexed symbols mapped onto
    /// diff hunks; `"file"` when any of them fell back to file-level marking.
    pub(crate) precision: &'static str,
    /// Modules containing at least one impacted symbol, most impacted first.
    pub(crate) modules: Vec<ModuleRow>,
    /// Directly-edited exported symbols, sorted.
    pub(crate) exported_touched: Vec<(String, String, u32)>,
    /// `exported_touched` entries with no caller the graph can identify as
    /// a test (P19.13). Scoped to exported symbols, same as
    /// `exported_touched`: a changed private helper has no public contract
    /// at stake, so it stays out of this check.
    pub(crate) untested_touched: Vec<(String, String, u32)>,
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
    let hunks = hunk_precision(root, base, head);
    let (touched, precision) = touched_nodes(&nodes, &changed, hunks.as_ref());

    // One multi-seed traversal over every touched symbol: per-symbol
    // `callers_within` calls would transpose the whole CSR once per seed.
    let max_hops = parse_depth(depth);
    let seeds: Vec<NodeId> = touched.iter().map(|n| n.id).collect();
    let impacted = match direction {
        "callers" => csr.callers_within_many(&seeds, max_hops),
        "callees" => csr.reachable_within_many(&seeds, max_hops),
        "both" => {
            csr.callers_within_many(&seeds, max_hops) | csr.reachable_within_many(&seeds, max_hops)
        }
        other => {
            return Err(format!(
                "unknown direction `{other}` (expected callers, callees, or both)"
            )
            .into());
        }
    };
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
    let exported_touched_nodes: Vec<&Node> = touched
        .iter()
        .filter(|n| {
            Language::from_path(Path::new(&n.path)).is_some_and(|language| {
                contract::visibility_rule(language)(
                    n.signature.trim(),
                    contract::short_name(&n.symbol),
                )
            })
        })
        .copied()
        .collect();
    let mut exported_touched: Vec<(String, String, u32)> = exported_touched_nodes
        .iter()
        .map(|n| (n.symbol.clone(), n.path.clone(), n.line_start))
        .collect();
    exported_touched.sort();
    exported_touched.dedup();

    // No caller the graph can identify as a test reaches this exported,
    // directly-edited symbol — a change there has no regression net.
    let node_by_id: std::collections::HashMap<NodeId, &Node> =
        nodes.iter().map(|n| (n.id, n)).collect();
    let mut untested_touched: Vec<(String, String, u32)> = exported_touched_nodes
        .iter()
        .filter(|n| {
            !edges.iter().any(|e| {
                e.target_id == n.id
                    && (e.kind == "CALLS_EXACT" || e.kind == "CALLS_DYNAMIC")
                    && node_by_id
                        .get(&e.source_id)
                        .is_some_and(|src| is_runnable_test(src))
            })
        })
        .map(|n| (n.symbol.clone(), n.path.clone(), n.line_start))
        .collect();
    untested_touched.sort();
    untested_touched.dedup();

    let file_of: std::collections::HashMap<NodeId, String> =
        nodes.iter().map(|n| (n.id, n.path.clone())).collect();
    let file_edges = aggregate_file_edges(&edges, &file_of);
    let folded_modules = fold_modules(&build_modules(&nodes, &file_edges), &impacted_list);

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
        precision,
        modules: folded_modules,
        exported_touched,
        untested_touched,
        candidate_tests,
        dynamic_edges,
        unresolved_refs,
    })
}

/// Diff hunks only line up with indexed spans when the index was built at
/// `head`. A file with uncommitted edits may have been indexed from the
/// working tree, so it's dropped from the map and falls back to file-level.
fn hunk_precision(root: &Path, base: &str, head: &str) -> Option<Hunks> {
    let indexed = crate::cache::read_last_indexed_sha(&root.join(".weave"))?;
    if git::resolve_sha(root, head)? != indexed {
        return None;
    }
    let mut hunks = git::new_side_hunks(root, base, head)?;
    for dirty in git::changed_since(root, "HEAD")? {
        hunks.remove(&dirty);
    }
    Some(hunks)
}

/// The directly edited symbols plus the precision achieved. A changed file
/// absent from `hunks` (binary, pure rename, dirty, or no usable index)
/// keeps every one of its symbols, and the report then says `"file"`.
fn touched_nodes<'a>(
    nodes: &'a [Node],
    changed: &HashSet<&str>,
    hunks: Option<&Hunks>,
) -> (Vec<&'a Node>, &'static str) {
    let mut by_file: HashMap<&str, Vec<&'a Node>> = HashMap::new();
    for node in nodes.iter().filter(|n| changed.contains(n.path.as_str())) {
        by_file.entry(node.path.as_str()).or_default().push(node);
    }
    let mut precision = if hunks.is_some() { "hunk" } else { "file" };
    let mut touched = Vec::new();
    for (path, file_nodes) in by_file {
        match hunks.and_then(|h| h.get(path)) {
            Some(ranges) => touched.extend(touched_by_ranges(&file_nodes, ranges)),
            None => {
                precision = "file";
                touched.extend(file_nodes);
            }
        }
    }
    touched.sort_by_key(|n| n.id);
    touched.dedup_by_key(|n| n.id);
    (touched, precision)
}

/// A directory name for each module row: where most of its impacted
/// symbols live. Ties go to the alphabetically first directory.
fn dominant_dir(hit: &[(&String, usize)]) -> String {
    let mut by_dir: BTreeMap<&str, usize> = BTreeMap::new();
    for (file, symbols) in hit {
        let dir = file.rsplit_once('/').map_or("(root)", |(dir, _)| dir);
        *by_dir.entry(dir).or_insert(0) += symbols;
    }
    by_dir
        .into_iter()
        .fold(
            ("(root)", 0),
            |best, cur| if cur.1 > best.1 { cur } else { best },
        )
        .0
        .to_string()
}

/// Suffixes ` (1)`, ` (2)`... onto labels that more than one row shares,
/// in row order, so every row is addressable by name.
fn number_duplicate_labels(rows: &mut [ModuleRow]) {
    let mut totals: HashMap<String, usize> = HashMap::new();
    for row in rows.iter() {
        *totals.entry(row.0.clone()).or_insert(0) += 1;
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    for row in rows.iter_mut() {
        if totals.get(&row.0).copied().unwrap_or(1) > 1 {
            let ordinal = seen.entry(row.0.clone()).or_insert(0);
            *ordinal += 1;
            row.0 = format!("{} ({})", row.0, ordinal);
        }
    }
}

/// Reduces the clustered modules to those holding impacted symbols. Rows
/// are ranked by impact and members by impact within the row, so output
/// never depends on hash order or cluster ids.
fn fold_modules(modules: &[Module], impacted: &[(String, String, u32)]) -> Vec<ModuleRow> {
    let mut per_path: HashMap<&str, usize> = HashMap::new();
    for (_, path, _) in impacted {
        *per_path.entry(path.as_str()).or_insert(0) += 1;
    }
    let mut rows: Vec<ModuleRow> = modules
        .iter()
        .filter_map(|module| {
            let mut hit: Vec<(&String, usize)> = module
                .files
                .iter()
                .filter_map(|f| per_path.get(f.as_str()).map(|n| (f, *n)))
                .collect();
            hit.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
            let symbols = hit.iter().map(|(_, n)| n).sum();
            (!hit.is_empty()).then(|| {
                let label = dominant_dir(&hit);
                let members = hit.iter().map(|(f, _)| (*f).clone()).collect();
                (label, hit.len(), symbols, members)
            })
        })
        .collect();
    rows.sort_by(|a, b| {
        (b.2.cmp(&a.2))
            .then_with(|| a.0.cmp(&b.0))
            .then_with(|| a.3.cmp(&b.3))
    });
    number_duplicate_labels(&mut rows);
    rows
}

/// Files whose symbols count as "exported" only because every top-level
/// name in them is public: config, data and shell files, and helper
/// scripts. They still feed the contract hash, so they are reported, but
/// apart from library API.
pub(crate) fn is_support_path(path: &str) -> bool {
    const EXTENSIONS: [&str; 11] = [
        "toml",
        "yaml",
        "yml",
        "json",
        "properties",
        "sh",
        "bash",
        "ps1",
        "html",
        "css",
        "sql",
    ];
    const DIRS: [&str; 3] = ["scripts", "examples", "benches"];
    let in_support_dir = path.split('/').any(|segment| DIRS.contains(&segment));
    let ext = path
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase());
    in_support_dir || ext.is_some_and(|ext| EXTENSIONS.contains(&ext.as_str()))
}

/// Symbols a developer can run: free functions in test code, and methods
/// only when named like a test. Constants, types and helper methods on
/// fixtures are impacted too, but they are not what `cargo test` or
/// `pytest` selects.
pub(crate) fn collect_candidate_tests(
    visible_nodes: &[weave_graph_core::Node],
    impacted_ids: &HashSet<NodeId>,
) -> Vec<(String, String, u32)> {
    let mut tests: Vec<(String, String, u32)> = visible_nodes
        .iter()
        .filter(|n| impacted_ids.contains(&n.id))
        .filter(|n| is_runnable_test(n))
        .map(|n| (n.symbol.clone(), n.path.clone(), n.line_start))
        .collect();
    tests.sort();
    tests.dedup();
    tests
}

fn is_runnable_test(node: &Node) -> bool {
    let short = contract::short_name(&node.symbol);
    let named_like_a_test = short.starts_with("test_");
    match node.kind.as_str() {
        "function" => named_like_a_test || is_test_path(&node.path),
        "method" => named_like_a_test || (is_test_path(&node.path) && short.starts_with("test")),
        _ => false,
    }
}

/// `(test file, impacted test symbols in it)`, most affected first. The
/// file is the unit a developer runs; the count says where to look first.
pub(crate) fn test_files(report: &BlastReport) -> Vec<(String, usize)> {
    let mut per_file: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, path, _) in &report.candidate_tests {
        *per_file.entry(path.as_str()).or_insert(0) += 1;
    }
    let mut files: Vec<(String, usize)> = per_file
        .into_iter()
        .map(|(path, count)| (path.to_string(), count))
        .collect();
    files.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    files
}

/// Rust integration tests sit directly under `tests/` and cargo selects
/// each by file stem, so the command needs no manifest lookup. Other
/// layouts get no hint rather than a guessed one.
pub(crate) fn run_hint(path: &str) -> Option<String> {
    let (dir, file) = path.rsplit_once('/')?;
    let stem = file.strip_suffix(".rs")?;
    (dir.rsplit('/').next() == Some("tests")).then(|| format!("cargo test --test {stem}"))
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
        "precision": report.precision,
        "folded_by_module": report.impacted.len() > SYMBOL_BUDGET,
        "modules": report.modules.iter()
            .map(|(label, files, symbols, members)| serde_json::json!({
                "label": label, "files": files, "impacted_symbols": symbols, "members": members
            }))
            .collect::<Vec<_>>(),
        "exported_touched": report.exported_touched.iter()
            .map(|(s, p, l)| serde_json::json!({
                "symbol": s,
                "path": p,
                "line_start": l,
                "kind": if is_support_path(p) { "support" } else { "api" },
            }))
            .collect::<Vec<_>>(),
        "untested_touched": report.untested_touched.iter()
            .map(|(s, p, l)| serde_json::json!({"symbol": s, "path": p, "line_start": l}))
            .collect::<Vec<_>>(),
        "candidate_tests": report.candidate_tests.iter()
            .map(|(s, p, l)| serde_json::json!({"symbol": s, "path": p, "line_start": l}))
            .collect::<Vec<_>>(),
        "test_files": test_files(report).into_iter()
            .map(|(path, symbols)| serde_json::json!({
                "path": path,
                "impacted_symbols": symbols,
                "run": run_hint(&path),
            }))
            .collect::<Vec<_>>(),
        "dynamic_edges": report.dynamic_edges,
        "unresolved_refs": report.unresolved_refs,
    })
}

pub(crate) fn render_json(report: &BlastReport) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&report_to_json(report))
}
mod render;
pub(crate) use render::render_markdown;
/// `weave pr-review`'s own report reuses these sections; nothing in a
/// default build (without `pr-review`) ever calls them.
#[cfg(feature = "pr-review")]
pub(crate) use render::{
    changed_files_block, details, exports_section, facts_line, footer_notes, impact_section,
    plural, split_exports, tests_section,
};

#[cfg(test)]
mod tests;
