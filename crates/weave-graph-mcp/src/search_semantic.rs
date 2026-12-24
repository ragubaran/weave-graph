//! Deterministic or BGE-backed vector retrieval for MCP, config-driven the
//! same way `weave-graph-cli::search::run_semantic` is — duplicated here
//! (not shared via a cli -> mcp dependency, same direction rule as this
//! crate's YAML policy-lint parsing) because `weave-graph-cli` depends on
//! `weave-graph-mcp`, never the reverse.

use std::path::Path;

use weave_graph_core::embedding::{EmbeddingProvider, MockEmbeddingProvider};
use weave_graph_core::synonym::expand_query;
use weave_graph_core::{MAX_SEARCH_LIMIT, Node, Storage, ranking::reciprocal_rank_fusion};

use crate::tools::SemanticSearchArgs;

const OVERSAMPLE: usize = 4;

#[cfg(feature = "vector-bge")]
fn bge_model_dir(model_name: &str) -> Result<std::path::PathBuf, String> {
    let base = std::env::var("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|_| std::env::var("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))
        .map_err(|_| {
            "cannot resolve a per-user cache directory: set XDG_CACHE_HOME or HOME".to_string()
        })?;
    Ok(base.join("weave").join("bge").join(model_name))
}

fn get_dotted<'a>(table: &'a toml::Table, key: &str) -> Option<&'a toml::Value> {
    let mut parts = key.splitn(2, '.');
    let head = parts.next()?;
    let value = table.get(head)?;
    match parts.next() {
        None => Some(value),
        Some(rest) => value.as_table().and_then(|t| get_dotted(t, rest)),
    }
}

fn read_config_table(config_path: &Path) -> Option<toml::Table> {
    std::fs::read_to_string(config_path).ok()?.parse().ok()
}

/// Mirrors `weave-graph-cli::index::build_embedder`: `None` means vector
/// search isn't configured at all, as opposed to configured-but-failed.
fn resolve_embedder(config_path: &Path) -> Result<Option<Box<dyn EmbeddingProvider>>, String> {
    let table = read_config_table(config_path).unwrap_or_default();
    let provider = get_dotted(&table, "vector.provider").and_then(|v| v.as_str());
    match provider {
        Some("bge") => {
            #[cfg(feature = "vector-bge")]
            {
                let dir = bge_model_dir("bge-small-en-v1.5")?;
                let embedder = weave_graph_store_sqlite::BgeEmbeddingProvider::load(
                    &dir.join("config.json"),
                    &dir.join("tokenizer.json"),
                    &dir.join("model.safetensors"),
                )
                .map_err(|e| format!("loading bge provider: {e}"))?;
                Ok(Some(Box::new(embedder)))
            }
            #[cfg(not(feature = "vector-bge"))]
            {
                Err(
                    "vector.provider = \"bge\" needs weave built with --features vector-bge"
                        .to_string(),
                )
            }
        }
        Some(other) => Err(format!(
            "unknown vector.provider {other:?} (expected \"bge\")"
        )),
        None if get_dotted(&table, "vector.allow_mock").and_then(|v| v.as_bool()) == Some(true) => {
            Ok(Some(Box::new(MockEmbeddingProvider::new())))
        }
        None => Ok(None),
    }
}

/// A `weave_search_semantic` result plus an evidence-authority label:
/// `direct` is true when the query is a literal (case-insensitive)
/// substring of the node's own symbol name or path — never true merely
/// because the hit scored well on lexical/vector proximity. Purely
/// additive: never changes ranking, only labels it.
#[derive(Debug)]
pub struct SemanticHit {
    pub node: Node,
    pub direct: bool,
}

fn is_direct_match(query: &str, node: &Node) -> bool {
    let query = query.to_ascii_lowercase();
    node.symbol.to_ascii_lowercase().contains(&query)
        || node.path.to_ascii_lowercase().contains(&query)
}

pub fn weave_search_semantic(
    storage: &dyn Storage,
    args: SemanticSearchArgs<'_>,
    visible: Option<&dyn Fn(&Node) -> bool>,
    config_path: Option<&Path>,
) -> Result<Vec<SemanticHit>, String> {
    // `None` config_path (no repo root attached to this handler, e.g. an
    // in-memory/test server) keeps the old always-mock behavior; `Some`
    // honors the repo's real `[vector]` config like the CLI does.
    let embedder: Box<dyn EmbeddingProvider> = match config_path {
        Some(path) => resolve_embedder(path)?.ok_or_else(|| {
            "semantic search needs [vector] allow_mock = true or provider set in \
             .weave/config.toml (see `weave index` docs)"
                .to_string()
        })?,
        None => Box::new(MockEmbeddingProvider::new()),
    };
    let limit = args.limit.min(MAX_SEARCH_LIMIT);
    let candidate_limit = limit.saturating_mul(OVERSAMPLE).max(limit);
    let vector_ids = storage
        .search_vector(&*embedder, args.query, candidate_limit, OVERSAMPLE, visible)
        .map_err(|e| e.to_string())?;
    let expanded_query = expand_query(args.query);
    let lexical_ids = storage
        .search_symbols(&expanded_query, candidate_limit, visible)
        .map_err(|e| e.to_string())?;
    let ids = reciprocal_rank_fusion(&[&vector_ids, &lexical_ids], limit);
    let mut hits = Vec::new();
    for id in ids {
        let Some(node) = storage.get_node(id).map_err(|e| e.to_string())? else {
            continue;
        };
        if visible.is_none_or(|v| v(&node)) {
            let direct = is_direct_match(args.query, &node);
            hits.push(SemanticHit { node, direct });
        }
    }
    Ok(hits)
}

#[cfg(test)]
mod tests;
