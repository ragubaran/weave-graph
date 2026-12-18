use weave_graph_core::{CsrGraph, Node, NodeId, Storage};

use crate::tools::{TraceCallsArgs, TraceCallsResult, resolve_symbol};

/// Call chain traversal — both outgoing (calls) and incoming (callers).
/// Visited sets on both BFS walks prevent infinite loops on cyclic graphs.
///
/// `mask` is the query-layer RBAC hook (`weave_graph_core::rbac`). When
/// active, this takes the original path: materialize every node, mask
/// the whole list once, then resolve and render against that — masking
/// must happen *before* resolution (Core Invariant 7), or resolving a
/// hidden symbol by its exact real name and masking the result only
/// afterward would let a successful resolution alone leak that the
/// symbol exists. Without a mask there's no such ordering constraint, so
/// the unmasked path resolves via `get_node_by_symbol` and renders via
/// per-id `storage.get_node` lookups instead (PERF-G16): no
/// `all_nodes()` call at all for the common case.
pub fn weave_trace_calls(
    storage: &dyn Storage,
    csr: &CsrGraph,
    args: TraceCallsArgs<'_>,
    mask: Option<&dyn Fn(&Node) -> Node>,
) -> TraceCallsResult {
    match mask {
        Some(m) => weave_trace_calls_masked(storage, csr, args, m),
        None => weave_trace_calls_unmasked(storage, csr, args),
    }
}

fn weave_trace_calls_masked(
    storage: &dyn Storage,
    csr: &CsrGraph,
    args: TraceCallsArgs<'_>,
    mask: &dyn Fn(&Node) -> Node,
) -> TraceCallsResult {
    let nodes = match storage.all_nodes() {
        Ok(n) => n,
        Err(e) => {
            return TraceCallsResult {
                text: format!("error: {e}"),
            };
        }
    };
    let nodes: Vec<Node> = nodes.iter().map(mask).collect();

    let root_id = match resolve_symbol(&nodes, args.symbol) {
        Ok(id) => id,
        Err(suggestions) => {
            return TraceCallsResult {
                text: weave_graph_core::resolve::format_not_found(args.symbol, &suggestions),
            };
        }
    };

    let lookup = |id: NodeId| nodes.iter().find(|n| n.id == id).cloned();
    let outgoing = outgoing_chain(csr, &lookup, root_id, args.depth);
    let incoming = incoming_chain(storage, &lookup, root_id, args.depth, args.precise_only);
    render_result(args, outgoing, incoming)
}

fn weave_trace_calls_unmasked(
    storage: &dyn Storage,
    csr: &CsrGraph,
    args: TraceCallsArgs<'_>,
) -> TraceCallsResult {
    let root_id = match storage.get_node_by_symbol(args.symbol) {
        Ok(Some(node)) => node.id,
        _ => {
            let nodes = match storage.all_nodes() {
                Ok(n) => n,
                Err(e) => {
                    return TraceCallsResult {
                        text: format!("error: {e}"),
                    };
                }
            };
            match resolve_symbol(&nodes, args.symbol) {
                Ok(id) => id,
                Err(suggestions) => {
                    return TraceCallsResult {
                        text: weave_graph_core::resolve::format_not_found(
                            args.symbol,
                            &suggestions,
                        ),
                    };
                }
            }
        }
    };

    let lookup = |id: NodeId| storage.get_node(id).ok().flatten();
    let outgoing = outgoing_chain(csr, &lookup, root_id, args.depth);
    let incoming = incoming_chain(storage, &lookup, root_id, args.depth, args.precise_only);
    render_result(args, outgoing, incoming)
}

/// One rendered hop of a call chain.
struct Hop {
    symbol: String,
    path: String,
    line: u32,
    suffix: &'static str,
}

impl Hop {
    fn from_node(node: &Node, suffix: &'static str) -> Self {
        Self {
            symbol: node.symbol.clone(),
            path: node.path.clone(),
            line: node.line_start,
            suffix,
        }
    }
}

/// Prints each path once, then its `symbol:line` hops, in first-seen
/// order so the hops closest to the root still lead.
fn grouped_lines(hops: &[Hop]) -> Vec<String> {
    let mut index: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let mut groups: Vec<(&str, Vec<String>)> = Vec::new();
    for hop in hops {
        let entry = format!("{}:{}{}", hop.symbol, hop.line, hop.suffix);
        match index.get(hop.path.as_str()) {
            Some(&at) => groups[at].1.push(entry),
            None => {
                index.insert(hop.path.as_str(), groups.len());
                groups.push((hop.path.as_str(), vec![entry]));
            }
        }
    }
    groups
        .into_iter()
        .map(|(path, entries)| format!("    {path}: {}", entries.join(", ")))
        .collect()
}

fn render_result(
    args: TraceCallsArgs<'_>,
    outgoing: Vec<Hop>,
    incoming: Vec<Hop>,
) -> TraceCallsResult {
    let render =
        |per_chain: usize, grouped: bool| -> String {
            let mut out = vec![format!("trace_calls: {}", args.symbol)];
            for (label, chain) in [("outgoing", &outgoing), ("incoming", &incoming)] {
                out.push(format!("  {} ({}):", label, chain.len()));
                let shown = &chain[..per_chain.min(chain.len())];
                if grouped {
                    out.extend(grouped_lines(shown));
                } else {
                    out.extend(shown.iter().map(|h| {
                        format!("    → {} ({}:{}){}", h.symbol, h.path, h.line, h.suffix)
                    }));
                }
                let hidden = chain.len().saturating_sub(per_chain);
                if hidden > 0 {
                    out.push(format!("    … and {hidden} more"));
                }
            }
            out.join("\n")
        };

    let full = render(usize::MAX, false);
    // No budget → unchanged line format. Over budget → group by file
    // first (lossless), then truncate with explicit "and N more" markers
    // so the totals never go silent.
    if crate::tools::under_budget(&full, args.max_tokens) {
        return TraceCallsResult { text: full };
    }
    let fits = |text: &str| crate::tools::under_budget(text, args.max_tokens);
    let (mut lo, mut hi) = (0, outgoing.len().max(incoming.len()));
    if fits(&render(hi, true)) {
        return TraceCallsResult {
            text: render(hi, true),
        };
    }
    // ponytail: binary search assumes size grows with the hop count; the
    // vanishing "and N more" marker breaks that only at a chain's very end.
    while lo + 1 < hi {
        let mid = lo + (hi - lo) / 2;
        if fits(&render(mid, true)) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    TraceCallsResult {
        text: render(lo, true),
    }
}

/// BFS outgoing hops up to `depth` via CSR (RoaringBitmap visited set).
/// `lookup` resolves a `NodeId` to its display `Node`, either a per-id
/// storage read (unmasked) or a linear scan of an already-masked list.
fn outgoing_chain(
    csr: &CsrGraph,
    lookup: &dyn Fn(NodeId) -> Option<Node>,
    from: NodeId,
    depth: u32,
) -> Vec<Hop> {
    csr.reachable_within(from, depth)
        .iter()
        .filter_map(|idx| csr.id_of_index(idx))
        .filter(|&id| id != from)
        .filter_map(lookup)
        .map(|n| Hop::from_node(&n, ""))
        .collect()
}

/// BFS incoming hops via SQL get_callers (uses idx_edges_target index).
/// Tracks visited NodeIds to prevent cycles.
fn incoming_chain(
    storage: &dyn Storage,
    lookup: &dyn Fn(NodeId) -> Option<Node>,
    root: NodeId,
    depth: u32,
    precise_only: bool,
) -> Vec<Hop> {
    use std::collections::{HashSet, VecDeque};

    let mut visited: HashSet<NodeId> = HashSet::from([root]);
    let mut queue: VecDeque<(NodeId, u32)> = VecDeque::from([(root, 0)]);
    let mut result = Vec::new();

    while let Some((current, hop)) = queue.pop_front() {
        if hop >= depth {
            continue;
        }
        let callers = match storage.get_callers(current) {
            Ok(edges) => edges,
            Err(_) => continue,
        };
        for edge in callers {
            if !visited.insert(edge.source_id) {
                continue;
            }
            if let Some(node) = lookup(edge.source_id) {
                // P10.5: only the caller (incoming) side has a real edge
                // to classify — `outgoing_chain`/`weave_impact_radius`
                // walk the CSR's compact adjacency, which never carries
                // per-edge kind, so confidence can't be shown there
                // without a CSR redesign (the same documented limitation
                // `weave query`'s own `edge:`/`precise:` filters carry).
                let confidence =
                    weave_graph_core::edge_confidence(&edge.kind, edge.resolution_kind.as_deref());
                queue.push_back((edge.source_id, hop + 1));
                if precise_only && confidence == weave_graph_core::Confidence::Heuristic {
                    continue;
                }
                let suffix = match confidence {
                    weave_graph_core::Confidence::Heuristic => " [heuristic]",
                    weave_graph_core::Confidence::Exact => "",
                };
                result.push(Hop::from_node(&node, suffix));
            }
        }
    }
    result
}

#[cfg(test)]
mod tests;
