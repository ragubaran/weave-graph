//! Markdown sections shared by `weave blast` and `weave pr-review`. Each
//! takes `collapse`: GitHub renders `<details>`, but a plain-text target
//! (the HTML report's `<pre>`) would show the tags, so it gets flat lists.

use std::collections::BTreeMap;

use super::{BlastReport, ModuleRow, SYMBOL_BUDGET, is_support_path, run_hint, test_files};

type Entry = (String, String, u32);

/// Changed-file names shown before "and N more".
const LIST_BUDGET: usize = 20;
/// Module rows shown before the rest fold away.
const MODULE_ROWS: usize = 8;
/// A list longer than this many rows collapses behind a toggle.
const INLINE_ROWS: usize = 10;
/// Files named on each module row.
const TOP_FILES: usize = 3;
/// Test files listed before "and N more".
const TEST_FILE_ROWS: usize = 15;

pub(crate) fn plural(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

/// Joins at most `LIST_BUDGET` items, naming how many were left out.
fn capped_list(items: &[String]) -> String {
    let shown: Vec<&str> = items.iter().take(LIST_BUDGET).map(String::as_str).collect();
    match items.len().saturating_sub(LIST_BUDGET) {
        0 => shown.join(", "),
        more => format!("{}, and {more} more", shown.join(", ")),
    }
}

pub(crate) fn details(summary: &str, body: &str) -> String {
    format!("<details>\n<summary>{summary}</summary>\n\n{body}\n</details>\n\n")
}

/// `body` behind a toggle when it is long and the target can render one.
fn foldable(toggle: &str, body: &str, rows: usize, collapse: bool) -> String {
    if collapse && rows > INLINE_ROWS {
        details(toggle, body)
    } else {
        format!("{body}\n\n")
    }
}

fn section(heading: &str, intro: &str, toggle: &str, body: &str, rows: usize, c: bool) -> String {
    format!(
        "### {heading}\n\n{intro}{}",
        foldable(toggle, body, rows, c)
    )
}

/// One line of counts a reviewer wants before reading anything else.
/// `weave blast`'s own report keeps its older, differently-worded header;
/// only `weave pr-review` uses this one.
#[cfg(feature = "pr-review")]
pub(crate) fn facts_line(report: &BlastReport) -> String {
    let precision = match report.precision {
        "hunk" => "hunk-level precision",
        _ => "file-level precision",
    };
    let mut parts = vec![
        format!("{} changed", plural(report.changed_files.len(), "file")),
        precision.to_string(),
    ];
    if let Some(sha) = &report.indexed_sha {
        parts.push(format!("indexed `{}`", sha.get(..7).unwrap_or(sha)));
    }
    parts.join(" · ")
}

/// Only `weave pr-review` uses this collapsible form; `weave blast`'s own
/// report keeps its always-flat inline list.
#[cfg(feature = "pr-review")]
pub(crate) fn changed_files_block(report: &BlastReport, collapse: bool) -> String {
    if report.changed_files.is_empty() {
        return String::new();
    }
    let list = capped_list(&report.changed_files);
    if collapse && report.changed_files.len() > INLINE_ROWS {
        details("Changed files", &list)
    } else {
        format!("Changed files: {list}\n\n")
    }
}

pub(crate) fn impact_section(report: &BlastReport, collapse: bool) -> String {
    match report.impacted.len() {
        0 => String::new(),
        n if n <= SYMBOL_BUDGET => symbols_section(report, collapse),
        _ => modules_section(report, collapse),
    }
}

fn symbols_section(report: &BlastReport, collapse: bool) -> String {
    let mut by_file: BTreeMap<&str, Vec<&Entry>> = BTreeMap::new();
    for entry in &report.impacted {
        by_file.entry(entry.1.as_str()).or_default().push(entry);
    }
    let body = by_file
        .iter()
        .map(|(path, symbols)| {
            let names: Vec<String> = symbols
                .iter()
                .map(|(symbol, _, line)| format!("`{symbol}` (L{line})"))
                .collect();
            format!("- `{path}`: {}", names.join(", "))
        })
        .collect::<Vec<_>>()
        .join("\n");
    let files = plural(by_file.len(), "file");
    let heading = format!("Impacted symbols ({} in {files})", report.impacted.len());
    section(
        &heading,
        "",
        &format!("Show {files}"),
        &body,
        by_file.len(),
        collapse,
    )
}

fn modules_section(report: &BlastReport, collapse: bool) -> String {
    let heading = format!(
        "Impacted modules ({} holding {})",
        plural(report.modules.len(), "module"),
        plural(report.impacted.len(), "symbol")
    );
    let (shown, rest) = report
        .modules
        .split_at(report.modules.len().min(MODULE_ROWS));
    let mut out = format!("### {heading}\n\n{}\n\n", module_table(shown));
    if !rest.is_empty() {
        let label = plural(rest.len(), "more module");
        out.push_str(&if collapse {
            details(&label, &module_table(rest))
        } else {
            format!("_...and {label}; `--format json` lists all._\n\n")
        });
    }
    out
}

fn module_table(rows: &[ModuleRow]) -> String {
    let mut out = String::from(
        "| Module | Symbols | Files | Most affected files |\n| :--- | ---: | ---: | :--- |\n",
    );
    for (label, files, symbols, members) in rows {
        let top = top_files(label, members);
        out.push_str(&format!("| `{label}` | {symbols} | {files} | {top} |\n"));
    }
    out.trim_end().to_string()
}

/// The label minus a ` (2)` disambiguator: the directory it names.
fn label_dir(label: &str) -> &str {
    match label.rsplit_once(" (") {
        Some((dir, tail))
            if tail
                .strip_suffix(')')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) =>
        {
            dir
        }
        _ => label,
    }
}

fn top_files(label: &str, members: &[String]) -> String {
    let dir = label_dir(label);
    let names: Vec<&str> = members
        .iter()
        .take(TOP_FILES)
        .map(|file| match file.rsplit_once('/') {
            Some((parent, name)) if parent == dir => name,
            _ => file.as_str(),
        })
        .collect();
    match members.len().saturating_sub(TOP_FILES) {
        0 => names.join(", "),
        more => format!("{}, and {more} more", names.join(", ")),
    }
}

/// `(library API, scripts and config)` among the directly edited exports.
pub(crate) fn split_exports(report: &BlastReport) -> (Vec<&Entry>, Vec<&Entry>) {
    report
        .exported_touched
        .iter()
        .partition(|(_, path, _)| !is_support_path(path))
}

/// `- `path`: `Symbol` (L12), ...` per file, plus the file count.
fn grouped_by_file(entries: &[&Entry]) -> (String, usize) {
    let mut by_file: BTreeMap<&str, Vec<(u32, &str)>> = BTreeMap::new();
    for (symbol, path, line) in entries {
        by_file
            .entry(path.as_str())
            .or_default()
            .push((*line, symbol.as_str()));
    }
    let lines: Vec<String> = by_file
        .iter_mut()
        .map(|(path, symbols)| {
            symbols.sort();
            let names: Vec<String> = symbols
                .iter()
                .map(|(line, symbol)| format!("`{symbol}` (L{line})"))
                .collect();
            format!("- `{path}`: {}", names.join(", "))
        })
        .collect();
    (lines.join("\n"), by_file.len())
}

pub(crate) fn exports_section(report: &BlastReport, collapse: bool) -> String {
    if report.exported_touched.is_empty() {
        return "_No exported/public symbols touched by this diff — linked consumers' recorded \
                contract expectations can't have gone stale from this change._\n\n"
            .to_string();
    }
    let (api, support) = split_exports(report);
    let mut out = String::new();
    if !api.is_empty() {
        let (body, files) = grouped_by_file(&api);
        let intro = "Edited directly, not just impacted: a linked consumer's next \
                     `weave check-contracts` may report drift because of this.\n\n";
        let heading = format!("Exported API touched ({})", api.len());
        out.push_str(&section(
            &heading,
            intro,
            "Show files",
            &body,
            files,
            collapse,
        ));
    }
    if !support.is_empty() {
        let (list, _) = grouped_by_file(&support);
        let title = format!("Scripts and config keys ({})", support.len());
        let body = format!("Every indexed file feeds the contract hash, these included.\n\n{list}");
        out.push_str(&if collapse {
            details(&title, &body)
        } else {
            format!("#### {title}\n\n{body}\n\n")
        });
    }
    out
}

pub(crate) fn tests_section(report: &BlastReport, collapse: bool) -> String {
    let files = test_files(report);
    if files.is_empty() {
        return String::new();
    }
    let mut rows: Vec<String> = files
        .iter()
        .take(TEST_FILE_ROWS)
        .map(|(path, count)| test_row(path, *count))
        .collect();
    let listed = rows.len();
    if files.len() > TEST_FILE_ROWS {
        let more = files.len() - TEST_FILE_ROWS;
        rows.push(format!(
            "- _...and {more} more; `--format json` lists all._"
        ));
    }
    let heading = format!(
        "Tests to run ({}, {} impacted)",
        plural(files.len(), "file"),
        plural(report.candidate_tests.len(), "symbol")
    );
    section(
        &heading,
        "",
        "Show files",
        &rows.join("\n"),
        listed,
        collapse,
    )
}

fn test_row(path: &str, count: usize) -> String {
    let symbols = plural(count, "symbol");
    match run_hint(path) {
        Some(command) => format!("- `{path}`: {symbols} · `{command}`"),
        None => format!("- `{path}`: {symbols}"),
    }
}

/// What the numbers above cannot promise, and how precise they are.
pub(crate) fn footer_notes(report: &BlastReport) -> String {
    let mut out = String::new();
    if report.dynamic_edges > 0 || report.unresolved_refs > 0 {
        out.push_str(&format!(
            "_Uncertainty: {} dynamic/heuristic edge(s), {} unresolved reference(s) in changed files._\n\n",
            report.dynamic_edges, report.unresolved_refs
        ));
    }
    out.push_str(match report.precision {
        "hunk" => {
            "_Hunk-level precision: only symbols overlapping a changed diff hunk count as \
             touched. Generated by `weave blast`; no GitHub networking._\n"
        }
        _ => {
            "_File-level precision: every symbol in a changed file counts as touched; \
             hunk-level needs an index built at this head with no uncommitted edits to \
             the changed files. Generated by `weave blast`; no GitHub networking._\n"
        }
    });
    out
}

/// `weave blast`'s own report.
pub(crate) fn render_markdown(report: &BlastReport) -> String {
    let mut out = format!(
        "## Weave blast radius: `{}`...`{}`\n",
        report.base, report.head
    );
    if let Some(sha) = &report.indexed_sha {
        out.push_str(&format!("Indexed revision: `{sha}`\n"));
    }
    let changed = report.changed_files.len();
    out.push_str(&format!(
        "{changed} file(s) changed: {}\n",
        capped_list(&report.changed_files)
    ));
    if changed == 0 {
        out.push_str("_No file changes on the PR side of this range._");
        return out;
    }
    out.push_str(&format!("{} symbols impacted.\n\n", report.impacted.len()));
    out.push_str(&impact_section(report, true));
    out.push_str(&exports_section(report, true));
    out.push_str(&tests_section(report, true));
    out.push_str(&footer_notes(report));
    out
}

#[cfg(test)]
mod tests;
