use std::path::{Component, Path};

use weave_graph_core::doc_comment::{doc_summary_above, line_starts};
use weave_graph_core::{Node, Storage};

use crate::tools::{FileApiArgs, FileApiResult, SymbolEntry, WiringCard};

/// Source text for `path` under `root`, only for a plain repo-relative
/// path. Callers reach this only for paths that matched an indexed node,
/// so an agent-supplied `../x` can never select a file to read.
fn read_source(root: &Path, path: &str) -> Option<String> {
    let relative = Path::new(path);
    if !relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return None;
    }
    std::fs::read_to_string(root.join(relative)).ok()
}

/// Per-file wiring cards — symbol signatures + exact line spans (~60 tokens/file).
/// AI agents use these to perform slice-edits on specific lines without
/// ingesting entire source files.
///
/// `mask` is the query-layer RBAC hook. Applied per-matching-node
/// *after* filtering by the caller's requested (real) path — masking the
/// whole node list first, as `weave_impact_radius` does, would break the
/// `n.path == path` match entirely (a masked node's path becomes
/// `<rbac: hidden>`, never equal to anything a caller could ask for),
/// silently emptying every masked file's card instead of rendering it as
/// redacted the same way `weave_trace_calls` does.
pub fn weave_file_api(
    storage: &dyn Storage,
    args: FileApiArgs<'_>,
    mask: Option<&dyn Fn(&Node) -> Node>,
) -> FileApiResult {
    let all_nodes = match storage.all_nodes() {
        Ok(n) => n,
        Err(_) => return FileApiResult { cards: vec![] },
    };

    let cards = args
        .paths
        .iter()
        .map(|&path| {
            let nodes: Vec<&Node> = all_nodes.iter().filter(|n| n.path == path).collect();
            // One hidden symbol bars the whole file: the comment run above a
            // visible symbol can sit inside a hidden symbol's span.
            let file_visible = mask.is_none_or(|m| nodes.iter().all(|n| m(n).path == n.path));
            let source = args
                .docs_root
                .filter(|_| file_visible && !nodes.is_empty())
                .and_then(|root| read_source(root, path));
            let starts = source.as_deref().map(line_starts);
            let mut symbols: Vec<SymbolEntry> = nodes
                .into_iter()
                .map(|n| {
                    let masked = mask.map(|m| m(n));
                    let mut entry = SymbolEntry::from_node(masked.as_ref().unwrap_or(n));
                    if let (Some(text), Some(starts)) = (&source, &starts) {
                        entry.doc = doc_summary_above(text, starts, n.line_start);
                    }
                    entry
                })
                .collect();
            symbols.sort_by_key(|s| s.span.clone());
            WiringCard {
                path: path.to_owned(),
                symbols,
            }
        })
        .collect();

    FileApiResult { cards }
}

/// Body-less declarations (structs, consts, type aliases) carry their
/// whole collapsed source as `signature`; capping keeps one wide node
/// from dominating a card.
const SIGNATURE_CHARS: usize = 160;

fn capped_signature(signature: &str) -> String {
    let mut chars = signature.chars();
    let head: String = chars.by_ref().take(SIGNATURE_CHARS).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

fn card_lines(cards: &[WiringCard], with_signature: bool, with_docs: bool) -> String {
    let mut out = String::new();
    for card in cards {
        out.push_str(&format!("{}:\n", card.path));
        for sym in &card.symbols {
            let line = format!("  {} [{}] {}", sym.symbol, sym.kind, sym.span);
            if with_signature && !sym.signature.is_empty() {
                out.push_str(&format!("{line}  {}\n", capped_signature(&sym.signature)));
            } else {
                out.push_str(&format!("{line}\n"));
            }
            if with_docs && !sym.doc.is_empty() {
                out.push_str(&format!("    {}\n", sym.doc));
            }
        }
    }
    out
}

/// Renders the cards as text under an optional token budget. Shedding
/// tiers on overflow: doc summaries → signatures → per-file symbol names →
/// per-file counts. Each tier only drops detail.
pub fn render_cards(cards: &[WiringCard], max_tokens: Option<usize>) -> String {
    let documented = card_lines(cards, true, true);
    let Some(max) = max_tokens else {
        return documented;
    };
    if crate::tools::estimate_tokens(&documented) <= max {
        return documented;
    }
    let signed = card_lines(cards, true, false);
    if crate::tools::estimate_tokens(&signed) <= max {
        return signed;
    }
    let spans = card_lines(cards, false, false);
    if crate::tools::estimate_tokens(&spans) <= max {
        return spans;
    }
    let names = |cards: &[WiringCard]| {
        cards
            .iter()
            .map(|c| {
                let names: Vec<&str> = c.symbols.iter().map(|s| s.symbol.as_str()).collect();
                format!("{}: {}\n", c.path, names.join(", "))
            })
            .collect::<String>()
    };
    let counts = |cards: &[WiringCard]| {
        cards
            .iter()
            .map(|c| format!("{}: {} symbols\n", c.path, c.symbols.len()))
            .collect::<String>()
    };

    if crate::tools::estimate_tokens(&names(cards)) <= max {
        return names(cards);
    }
    counts(cards)
}

#[cfg(test)]
mod tests;
