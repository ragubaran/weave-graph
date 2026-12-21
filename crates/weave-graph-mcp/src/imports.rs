use std::collections::BTreeMap;

use weave_graph_core::{Node, Storage};

use crate::tools::{FileApiResult, SymbolEntry, WiringCard};

/// Arguments for `weave_imports`.
pub struct ImportsArgs<'a> {
    pub path: &'a str,
}

/// For one file, the exported signature of every symbol it imports — P19.12's
/// prevention step, where `weave_verify`'s phantom check is detection. A
/// resolved `IMPORTS` edge (GRAPH-06) points from the file's own `<module>`
/// anchor node at a real symbol in another file; each becomes one entry,
/// grouped by that file. Returns no cards for a file with no `<module>`
/// anchor (not indexed) or no resolved imports.
pub fn weave_imports(
    storage: &dyn Storage,
    args: ImportsArgs,
    mask: Option<&dyn Fn(&Node) -> Node>,
) -> Result<FileApiResult, weave_graph_core::StorageError> {
    let all_nodes = storage.all_nodes()?;
    let Some(anchor) = all_nodes
        .iter()
        .find(|n| n.path == args.path && n.symbol == "<module>")
    else {
        return Ok(FileApiResult { cards: vec![] });
    };
    // A hidden anchor means the queried file itself is out of this
    // viewer's scope: its import list is part of its own structure, not
    // the (separately masked) targets', so nothing is returned at all.
    if mask.is_some_and(|m| m(anchor).path != anchor.path) {
        return Ok(FileApiResult { cards: vec![] });
    }

    let mut by_path: BTreeMap<String, Vec<SymbolEntry>> = BTreeMap::new();
    for edge in storage.get_edges(anchor.id)? {
        if edge.kind != "IMPORTS" {
            continue;
        }
        let Some(target) = storage.get_node(edge.target_id)? else {
            continue;
        };
        let masked = mask.map(|m| m(&target));
        let node = masked.as_ref().unwrap_or(&target);
        by_path
            .entry(node.path.clone())
            .or_default()
            .push(SymbolEntry::from_node(node));
    }

    let cards = by_path
        .into_iter()
        .map(|(path, mut symbols)| {
            symbols.sort_by_key(|s| s.span.clone());
            symbols.dedup_by_key(|s| s.span.clone());
            WiringCard { path, symbols }
        })
        .collect();
    Ok(FileApiResult { cards })
}

#[cfg(test)]
mod tests;
