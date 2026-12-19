use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use weave_graph_core::changes::{Hunks, Side, is_test_path, parse_hunks, touched_by_ranges};
use weave_graph_core::{CsrGraph, Node, NodeId, Storage};

use crate::freshness::{Freshness, check_freshness, git, git_raw};
use crate::tools::{ImpactDirection, WorkingTreeArgs, WorkingTreeResult, under_budget};

/// Most symbols listed per section before "and N more".
const LIST_CAP: usize = 40;

fn result(text: impl Into<String>) -> WorkingTreeResult {
    WorkingTreeResult { text: text.into() }
}

/// Files with uncommitted changes (tracked edits, staged edits, and new
/// untracked files), minus `.weave/` itself.
fn changed_files(root: &Path) -> Vec<String> {
    let tracked = git(
        root,
        &[
            "-c",
            "core.quotepath=false",
            "diff",
            "--relative",
            "--name-only",
            "HEAD",
        ],
    )
    .unwrap_or_default();
    let untracked = git(
        root,
        &[
            "-c",
            "core.quotepath=false",
            "ls-files",
            "--others",
            "--exclude-standard",
        ],
    )
    .unwrap_or_default();
    let mut files: Vec<String> = tracked
        .lines()
        .chain(untracked.lines())
        .filter(|path| !path.is_empty() && !path.starts_with(".weave/"))
        .map(str::to_string)
        .collect();
    files.sort();
    files.dedup();
    files
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether every indexed symbol of `path` starts where the `HEAD` text says
/// it does. Only then do `HEAD` line numbers, which is what an uncommitted
/// diff reports on its old side, mean the same lines as the index's spans.
fn spans_match_head(root: &Path, path: &str, nodes: &[&Node]) -> bool {
    let Some(head_text) = git_raw(root, &["show", &format!("HEAD:./{path}")]) else {
        return false;
    };
    let lines: Vec<&str> = head_text.lines().collect();
    let mut checked = 0;
    for node in nodes.iter().filter(|n| !n.signature.is_empty()) {
        let Some(line) = lines.get((node.line_start as usize).wrapping_sub(1)) else {
            return false;
        };
        let (line, signature) = (collapse(line), collapse(&node.signature));
        if line.is_empty() || !(line.starts_with(&signature) || signature.starts_with(&line)) {
            return false;
        }
        checked += 1;
    }
    checked > 0
}

struct Touched<'a> {
    symbols: Vec<&'a Node>,
    /// Changed files that had indexed symbols.
    files: usize,
    /// Of those, files where every symbol was marked (no usable hunks).
    file_level: usize,
    /// Changed files with no indexed symbols, or hidden from the caller.
    unlisted: usize,
}

fn touched_symbols<'a>(
    root: &Path,
    changed: &[String],
    nodes: &'a [Node],
    old_hunks: &Hunks,
    mask: Option<&dyn Fn(&Node) -> Node>,
) -> Touched<'a> {
    let wanted: HashSet<&str> = changed.iter().map(String::as_str).collect();
    let mut by_file: HashMap<&str, Vec<&Node>> = HashMap::new();
    for node in nodes.iter().filter(|n| wanted.contains(n.path.as_str())) {
        by_file.entry(node.path.as_str()).or_default().push(node);
    }
    let mut touched = Touched {
        symbols: Vec::new(),
        files: 0,
        file_level: 0,
        unlisted: 0,
    };
    for path in changed {
        let Some(file_nodes) = by_file.get(path.as_str()) else {
            touched.unlisted += 1;
            continue;
        };
        let hidden = mask.is_some_and(|m| file_nodes.iter().any(|n| m(n).path != n.path));
        if hidden {
            touched.unlisted += 1;
            continue;
        }
        touched.files += 1;
        match old_hunks.get(path) {
            Some(ranges) if spans_match_head(root, path, file_nodes) => {
                touched
                    .symbols
                    .extend(touched_by_ranges(file_nodes, ranges));
            }
            _ => {
                touched.file_level += 1;
                touched.symbols.extend(file_nodes.iter().copied());
            }
        }
    }
    touched
}

fn impacted_ids(csr: &CsrGraph, seeds: &[NodeId], direction: ImpactDirection) -> Vec<NodeId> {
    let callers = || csr.callers_within_many(seeds, u32::MAX);
    let callees = || csr.reachable_within_many(seeds, u32::MAX);
    let reached = match direction {
        ImpactDirection::Callers => callers(),
        ImpactDirection::Callees => callees(),
        ImpactDirection::Both => callers() | callees(),
    };
    reached
        .iter()
        .filter_map(|idx| csr.id_of_index(idx))
        .collect()
}

fn group_by_file(nodes: &[Node], cap: usize) -> Vec<String> {
    let mut groups: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for node in nodes.iter().take(cap) {
        groups
            .entry(node.path.as_str())
            .or_default()
            .push(format!("{}:{}", node.symbol, node.line_start));
    }
    let mut lines: Vec<String> = groups
        .into_iter()
        .map(|(path, entries)| format!("  {path}: {}", entries.join(", ")))
        .collect();
    if nodes.len() > cap {
        lines.push(format!("  ... and {} more", nodes.len() - cap));
    }
    lines
}

fn file_counts(nodes: &[Node]) -> Vec<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for node in nodes {
        *counts.entry(node.path.as_str()).or_default() += 1;
    }
    counts
        .into_iter()
        .map(|(path, symbols)| format!("  {path}: {symbols} symbols"))
        .collect()
}

struct Report {
    header: String,
    precision: String,
    note: Option<String>,
    touched: Vec<Node>,
    dependents: Vec<Node>,
    tests: Vec<Node>,
}

fn render(report: &Report, dependents_tier: u8) -> String {
    let mut lines = vec![report.header.clone(), report.precision.clone()];
    lines.push(format!("touched ({}):", report.touched.len()));
    lines.extend(group_by_file(&report.touched, LIST_CAP));
    lines.push(format!("dependents ({}):", report.dependents.len()));
    match dependents_tier {
        0 => lines.extend(group_by_file(&report.dependents, LIST_CAP)),
        1 => lines.extend(file_counts(&report.dependents)),
        _ => {}
    }
    if !report.tests.is_empty() {
        lines.push(format!("candidate tests ({}):", report.tests.len()));
        lines.extend(group_by_file(&report.tests, LIST_CAP));
    }
    lines.extend(report.note.clone());
    lines.join("\n")
}

fn is_test(node: &Node) -> bool {
    let short = node
        .symbol
        .rsplit([':', '.'])
        .next()
        .unwrap_or(&node.symbol);
    short.starts_with("test_") || is_test_path(&node.path)
}

fn precision_line(touched: &Touched<'_>) -> String {
    if touched.file_level == 0 {
        "precision: hunk (only symbols overlapping an edited line)".to_string()
    } else {
        format!(
            "precision: file-level for {} of {} file(s) (indexed lines don't match HEAD, or no usable diff)",
            touched.file_level, touched.files
        )
    }
}

fn freshness_note(weave_dir: &Path) -> Option<String> {
    match check_freshness(weave_dir) {
        Freshness::Behind {
            indexed_sha,
            head_sha,
        } => Some(format!(
            "note: index was built at {} but HEAD is {head_sha}; run `weave index` for complete dependents",
            indexed_sha.as_deref().unwrap_or("no commit")
        )),
        _ => None,
    }
}

/// Blast radius of uncommitted edits: touched symbols (matched on the
/// pre-edit lines the index holds), their dependents, and the tests among
/// those. Files with a hidden symbol under `mask` are left out and counted;
/// every listed symbol passes through it.
pub fn weave_working_tree_impact(
    storage: &dyn Storage,
    csr: &CsrGraph,
    weave_dir: &Path,
    args: WorkingTreeArgs,
    mask: Option<&dyn Fn(&Node) -> Node>,
) -> WorkingTreeResult {
    let root = weave_dir.parent().unwrap_or(weave_dir);
    if git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_none() {
        return result("working_tree_impact unavailable: not a git repository with a commit");
    }
    let changed = changed_files(root);
    if changed.is_empty() {
        return result("working_tree_impact: no uncommitted changes");
    }
    let nodes = match storage.all_nodes() {
        Ok(nodes) => nodes,
        Err(e) => return result(format!("error: {e}")),
    };
    let diff = git_raw(
        root,
        &[
            "-c",
            "core.quotepath=false",
            "diff",
            "--relative",
            "-U0",
            "--no-color",
            "--no-ext-diff",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "HEAD",
        ],
    )
    .unwrap_or_default();
    let old_hunks = parse_hunks(&diff, Side::Old);
    let touched = touched_symbols(root, &changed, &nodes, &old_hunks, mask);
    let precision = precision_line(&touched);

    let seeds: Vec<NodeId> = touched.symbols.iter().map(|n| n.id).collect();
    let seed_set: HashSet<NodeId> = seeds.iter().copied().collect();
    let by_id: HashMap<NodeId, &Node> = nodes.iter().map(|n| (n.id, n)).collect();
    let dependents: Vec<&Node> = impacted_ids(csr, &seeds, args.direction)
        .into_iter()
        .filter(|id| !seed_set.contains(id))
        .filter_map(|id| by_id.get(&id).copied())
        .collect();
    let show = |n: &Node| mask.map_or_else(|| n.clone(), |m| m(n));
    let tests: Vec<&Node> = touched
        .symbols
        .iter()
        .copied()
        .chain(dependents.iter().copied())
        .filter(|n| is_test(n) && mask.is_none_or(|m| m(n).path == n.path))
        .collect();

    let direction = match args.direction {
        ImpactDirection::Callers => "",
        ImpactDirection::Callees => " [callees]",
        ImpactDirection::Both => " [callers+callees]",
    };
    let mut touched_nodes: Vec<Node> = touched.symbols.iter().map(|n| show(n)).collect();
    touched_nodes.sort_by(|a, b| (&a.path, a.line_start).cmp(&(&b.path, b.line_start)));
    let mut dependent_nodes: Vec<Node> = dependents.iter().map(|n| show(n)).collect();
    dependent_nodes.sort_by(|a, b| (&a.path, a.line_start).cmp(&(&b.path, b.line_start)));
    let mut test_nodes: Vec<Node> = tests.iter().map(|n| show(n)).collect();
    test_nodes.sort_by(|a, b| (&a.path, a.line_start).cmp(&(&b.path, b.line_start)));
    test_nodes.dedup_by_key(|n| n.id);

    let unlisted = if touched.unlisted > 0 {
        format!(
            "{} more changed file(s) have no visible indexed symbols",
            touched.unlisted
        )
    } else {
        String::new()
    };
    let report = Report {
        header: format!(
            "working_tree_impact: {} file(s) changed, {} symbol(s) touched, {} dependent(s){direction}{}",
            changed.len(),
            touched_nodes.len(),
            dependent_nodes.len(),
            if unlisted.is_empty() {
                String::new()
            } else {
                format!("; {unlisted}")
            },
        ),
        precision,
        note: freshness_note(weave_dir),
        touched: touched_nodes,
        dependents: dependent_nodes,
        tests: test_nodes,
    };
    let tier = (0..=2)
        .find(|&tier| under_budget(&render(&report, tier), args.max_tokens))
        .unwrap_or(2);
    result(render(&report, tier))
}

#[cfg(test)]
mod tests;
