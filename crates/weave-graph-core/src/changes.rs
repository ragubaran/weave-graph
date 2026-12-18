//! Maps a `git diff -U0` onto indexed symbols. Pure text and span logic,
//! shared by `weave blast` and the MCP working-tree impact tool.

use std::collections::HashMap;

use crate::Node;

/// `(first, last)` line ranges per file path.
pub type Hunks = HashMap<String, Vec<(u32, u32)>>;

/// Which side of the diff the ranges describe. The index holds the
/// pre-edit text, so uncommitted edits are matched on the `Old` side;
/// a committed PR is matched on the `New` side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Old,
    New,
}

/// Parses `git diff -U0 --src-prefix=a/ --dst-prefix=b/` output. Hunk
/// bodies are skipped by their line counts, so added text that starts
/// with `+++ ` or `@@ ` is never taken for a header. A pure insertion or
/// deletion anchors on the lines either side of the gap.
pub fn parse_hunks(diff: &str, side: Side) -> Hunks {
    let (file_marker, dir_prefix) = match side {
        Side::Old => ("--- ", "a/"),
        Side::New => ("+++ ", "b/"),
    };
    let mut hunks = Hunks::new();
    let mut current: Option<String> = None;
    let mut body_left = 0u32;
    for line in diff.lines() {
        if body_left > 0 {
            // "\ No newline at end of file" markers aren't counted in headers.
            if !line.starts_with('\\') {
                body_left -= 1;
            }
            continue;
        }
        if let Some(path) = line.strip_prefix(file_marker) {
            current = path.strip_prefix(dir_prefix).map(str::to_string);
        } else if let Some((old, new)) = line.strip_prefix("@@ ").and_then(hunk_header) {
            body_left = old.1.saturating_add(new.1);
            let (start, count) = if side == Side::Old { old } else { new };
            if let Some(path) = &current {
                let range = match count {
                    0 => (start.max(1), start.saturating_add(1)),
                    n => (start, start.saturating_add(n - 1)),
                };
                hunks.entry(path.clone()).or_default().push(range);
            }
        }
    }
    hunks
}

type Span = (u32, u32);

/// `-a[,b] +c[,d] @@ ...` into `((a, b), (c, d))`; an omitted count is 1.
fn hunk_header(rest: &str) -> Option<(Span, Span)> {
    let mut tokens = rest.split_whitespace();
    let old = start_and_count(tokens.next()?.strip_prefix('-')?)?;
    let new = start_and_count(tokens.next()?.strip_prefix('+')?)?;
    Some((old, new))
}

fn start_and_count(spec: &str) -> Option<Span> {
    match spec.split_once(',') {
        Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
        None => Some((spec.parse().ok()?, 1)),
    }
}

fn strictly_contains(outer: &Node, inner: &Node) -> bool {
    outer.line_start <= inner.line_start
        && inner.line_end <= outer.line_end
        && (outer.line_start, outer.line_end) != (inner.line_start, inner.line_end)
}

/// Symbols overlapping `(lo, hi)`, minus any that strictly contains another
/// hit: editing a method touches the method, not its whole class or impl.
pub fn innermost_overlapping<'a>(file_nodes: &[&'a Node], (lo, hi): (u32, u32)) -> Vec<&'a Node> {
    let hits: Vec<&Node> = file_nodes
        .iter()
        .copied()
        .filter(|n| n.line_start <= hi && n.line_end >= lo)
        .collect();
    hits.iter()
        .copied()
        .filter(|outer| !hits.iter().any(|inner| strictly_contains(outer, inner)))
        .collect()
}

/// Innermost symbols across every range of one file, each listed once.
pub fn touched_by_ranges<'a>(file_nodes: &[&'a Node], ranges: &[(u32, u32)]) -> Vec<&'a Node> {
    let mut touched: Vec<&Node> = ranges
        .iter()
        .flat_map(|&range| innermost_overlapping(file_nodes, range))
        .collect();
    touched.sort_by_key(|n| n.id);
    touched.dedup_by_key(|n| n.id);
    touched
}

/// Whether `path` looks like test code: a `tests`/`test`/`__tests__`
/// directory, a Rust `tests.rs`/`test.rs`, or a `test_*`, `*_test.*`,
/// `*.test.*`, `*.spec.*`, `*_spec.*` file name.
pub fn is_test_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let mut segments = lower.split('/');
    let file_name = segments.next_back().unwrap_or_default();
    segments.any(|dir| matches!(dir, "tests" | "test" | "__tests__"))
        || matches!(file_name, "tests.rs" | "test.rs")
        || file_name.starts_with("test_")
        || ["_test.", ".test.", ".spec.", "_spec."]
            .iter()
            .any(|marker| file_name.contains(marker))
}

#[cfg(test)]
mod tests;
