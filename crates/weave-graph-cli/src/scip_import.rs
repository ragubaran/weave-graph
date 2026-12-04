// 1. Standard library
use std::collections::HashMap;
use std::path::Path;

// 3. First-party workspace crates
use weave_graph_core::{Edge, Node, Storage};
use weave_graph_parse::contract::short_name;
use weave_graph_parse::scip::{ScipPreciseEdge, extract_precise_edges, parse_scip_bytes};

/// Summary returned after importing precise edges from a `.scip` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScipImportStats {
    pub(crate) documents: usize,
    pub(crate) extracted: usize,
    pub(crate) imported: usize,
    pub(crate) skipped: usize,
}

/// Explicitly imports a user-supplied `.scip` index into `.weave/graph.db`
/// without invoking a language server or modifying the default index flow.
pub(crate) fn cmd_import_scip(
    root: &Path,
    scip_path: &Path,
) -> Result<ScipImportStats, Box<dyn std::error::Error>> {
    let raw = std::fs::read(scip_path)
        .map_err(|e| format!("failed to read SCIP index {}: {e}", scip_path.display()))?;
    let scip_index = parse_scip_bytes(&raw)?;
    let (mut storage, _) = crate::open_storage_for_read(root)?;
    let stats = import_scip_into_storage(&scip_index, &mut storage)?;
    println!(
        "Imported {} precise edge(s) from {} ({} documents, {} skipped).",
        stats.imported,
        scip_path.display(),
        stats.documents,
        stats.skipped
    );
    Ok(stats)
}

pub(crate) fn import_scip_into_storage<S: Storage>(
    scip_index: &weave_graph_parse::scip::ScipIndex,
    storage: &mut S,
) -> Result<ScipImportStats, Box<dyn std::error::Error>> {
    let nodes = storage.all_nodes()?;
    let mut by_path: HashMap<&str, Vec<&Node>> = HashMap::new();
    let mut by_short_name: HashMap<&str, Vec<&Node>> = HashMap::new();
    for node in &nodes {
        by_path.entry(node.path.as_str()).or_default().push(node);
        by_short_name
            .entry(short_name(&node.symbol))
            .or_default()
            .push(node);
    }

    let extracted = extract_precise_edges(scip_index);
    let mut imported = 0usize;
    let mut skipped = 0usize;
    for item in &extracted {
        if let Some((src, dst)) = resolve_endpoints(item, &by_path, &by_short_name) {
            let edge = Edge {
                id: 0,
                source_id: src.id,
                target_id: dst.id,
                kind: item.kind.to_string(),
                weight: 1.0,
                extractor: Some("scip".to_string()),
                resolution_kind: Some("SCIP_PRECISE".to_string()),
            };
            storage.upsert_edge(&edge)?;
            imported += 1;
        } else {
            skipped += 1;
        }
    }

    Ok(ScipImportStats {
        documents: scip_index.documents.len(),
        extracted: extracted.len(),
        imported,
        skipped,
    })
}

fn find_enclosing_node<'a>(nodes: &[&'a Node], line: u32) -> Option<&'a Node> {
    nodes
        .iter()
        .copied()
        .filter(|n| n.line_start <= line && line <= n.line_end)
        .min_by_key(|n| n.line_end.saturating_sub(n.line_start))
}

fn resolve_endpoints<'a>(
    item: &ScipPreciseEdge,
    by_path: &HashMap<&str, Vec<&'a Node>>,
    by_short_name: &HashMap<&str, Vec<&'a Node>>,
) -> Option<(&'a Node, &'a Node)> {
    let src_nodes = by_path.get(item.source_path.as_str())?;
    let src = find_enclosing_node(src_nodes, item.source_line)?;
    let dst = by_path
        .get(item.target_path.as_str())
        .and_then(|nodes| find_enclosing_node(nodes, item.target_line))
        .or_else(|| {
            by_short_name
                .get(item.target_symbol.as_str())
                .filter(|cands| cands.len() == 1)
                .map(|cands| cands[0])
        })?;
    Some((src, dst))
}

#[cfg(test)]
mod tests {
    use super::*;
    use weave_graph_core::{Confidence, edge_confidence};
    use weave_graph_store_sqlite::SqliteStorage;

    fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    fn encode_bytes(field: u32, payload: &[u8], out: &mut Vec<u8>) {
        encode_varint((u64::from(field) << 3) | 2, out);
        encode_varint(payload.len() as u64, out);
        out.extend_from_slice(payload);
    }

    fn encode_occ(line: u64, sym: &str, def: bool) -> Vec<u8> {
        let mut range = Vec::new();
        encode_varint(line, &mut range);
        encode_varint(0, &mut range);
        encode_varint(5, &mut range);
        let mut occ = Vec::new();
        encode_bytes(1, &range, &mut occ);
        encode_bytes(2, sym.as_bytes(), &mut occ);
        if def {
            encode_varint(3 << 3, &mut occ);
            encode_varint(1, &mut occ);
        }
        occ
    }

    #[test]
    fn imports_scip_precise_edges_into_sqlite_storage() {
        let mut storage = SqliteStorage::open_in_memory().unwrap();
        let run_id = storage
            .upsert_node(&Node {
                id: 0,
                repo_id: "local".into(),
                path: "src/a.rs".into(),
                symbol: "run".into(),
                kind: "function".into(),
                line_start: 1,
                line_end: 5,
                signature: "fn run()".into(),
            })
            .unwrap();
        let helper_id = storage
            .upsert_node(&Node {
                id: 0,
                repo_id: "local".into(),
                path: "src/b.rs".into(),
                symbol: "helper".into(),
                kind: "function".into(),
                line_start: 10,
                line_end: 15,
                signature: "fn helper()".into(),
            })
            .unwrap();

        let mut doc_a = Vec::new();
        encode_bytes(1, b"src/a.rs", &mut doc_a);
        encode_bytes(
            2,
            &encode_occ(2, "cargo pkg b/helper().", false),
            &mut doc_a,
        );
        let mut doc_b = Vec::new();
        encode_bytes(1, b"src/b.rs", &mut doc_b);
        encode_bytes(2, &encode_occ(9, "cargo pkg b/helper().", true), &mut doc_b);
        let mut buf = Vec::new();
        encode_bytes(2, &doc_a, &mut buf);
        encode_bytes(2, &doc_b, &mut buf);

        let parsed = parse_scip_bytes(&buf).unwrap();
        let stats = import_scip_into_storage(&parsed, &mut storage).unwrap();
        assert_eq!(stats.imported, 1);
        assert_eq!(stats.skipped, 0);

        let edges = storage.get_edges(run_id).unwrap();
        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0].target_id, helper_id);
        assert_eq!(edges[0].extractor.as_deref(), Some("scip"));
        assert_eq!(edges[0].resolution_kind.as_deref(), Some("SCIP_PRECISE"));
        assert_eq!(
            edge_confidence(&edges[0].kind, edges[0].resolution_kind.as_deref()),
            Confidence::Exact
        );
    }

    #[test]
    fn cmd_import_scip_rejects_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let err = cmd_import_scip(dir.path(), &dir.path().join("missing.scip")).unwrap_err();
        assert!(
            err.to_string().contains("failed to read SCIP index"),
            "{err}"
        );
    }
}
