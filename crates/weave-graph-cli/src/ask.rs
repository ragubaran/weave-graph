//! `weave ask`: NL terminal routing.
//! Grounding invariant: router selects tools and parameters, but every symbol
//! is validated against the index pre-dispatch; hallucinated names are
//! reported as not found and never passed through as graph facts.

use std::path::Path;
use std::time::Instant;

use weave_graph_core::{Node, NodeId, Storage};

use crate::slm::{self, IntentRouter, RoutedCall, RouterError};
use crate::{config, query};

const DEFAULT_MODEL: &str = "qwen2.5-coder-0.5b";

/// `slm.model` comes from the repo's own `.weave/config.toml` — a fixed
/// location even under `[storage] home`/`WEAVE_HOME` relocation, so no
/// data-dir resolution is needed to read it.
pub(crate) fn configured_model(root: &Path) -> String {
    config::get_key(&root.join(".weave").join("config.toml"), "slm.model")
        .unwrap_or_else(|| DEFAULT_MODEL.to_string())
}

/// Grounds a routed symbol against the index: exact match first, then
/// case-insensitive, then a unique substring hit as the near-miss
/// correction. Ambiguous or missing names return the closest
/// candidates for the not-found message — never a silent pass-through.
fn ground_symbol(nodes: &[Node], name: &str) -> Result<NodeId, (String, Vec<String>)> {
    if let Some(node) = nodes.iter().find(|n| n.symbol == name) {
        return Ok(node.id);
    }
    if let Some(node) = nodes
        .iter()
        .find(|n| n.symbol.to_lowercase() == name.to_lowercase())
    {
        return Ok(node.id);
    }
    let lower = name.to_lowercase();
    let hits: Vec<&Node> = nodes
        .iter()
        .filter(|n| n.symbol.to_lowercase().contains(&lower))
        .collect();
    if hits.len() == 1 {
        return Ok(hits[0].id);
    }
    let closest: Vec<String> = nodes
        .iter()
        .filter(|n| n.symbol.to_lowercase().contains(&lower))
        .take(3)
        .map(|n| n.symbol.clone())
        .collect();
    Err((name.to_string(), closest))
}

/// Validates and corrects a routed call against the index, returning
/// the call that will actually execute (which may differ from the
/// routed one on a near-miss — always shown in the transparency line).
fn ground_call(nodes: &[Node], call: &RoutedCall) -> Result<RoutedCall, String> {
    let symbol = ground_symbol(nodes, &call.symbol)
        .map(|id| {
            nodes
                .iter()
                .find(|n| n.id == id)
                .map(|n| n.symbol.clone())
                .unwrap_or_else(|| call.symbol.clone())
        })
        .map_err(|(name, closest)| {
            if closest.is_empty() {
                format!("symbol not found in index: {name}")
            } else {
                format!(
                    "symbol not found in index: {name} (closest: {})",
                    closest.join(", ")
                )
            }
        })?;
    let second = match &call.second {
        Some(name) => Some(ground_symbol(nodes, name).map_err(|(name, closest)| {
            if closest.is_empty() {
                format!("symbol not found in index: {name}")
            } else {
                format!(
                    "symbol not found in index: {name} (closest: {})",
                    closest.join(", ")
                )
            }
        })?),
        None => None,
    };
    let second = second.map(|id| {
        nodes
            .iter()
            .find(|n| n.id == id)
            .map(|n| n.symbol.clone())
            .unwrap_or_default()
    });
    Ok(RoutedCall {
        tool: call.tool.clone(),
        symbol,
        second,
    })
}

pub(crate) fn cmd_ask(
    root: &Path,
    question: &str,
    dry_run: bool,
    json: bool,
    generate: bool,
    as_subject: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    if generate && dry_run {
        return Err("--generate needs an executed query; drop --dry-run".into());
    }
    let (storage, _db_path) = crate::open_storage_for_read(root)?;
    let nodes = storage.all_nodes().map_err(|e| e.to_string())?;

    // RBAC before prompt assembly (P5.1's business scope): the router and
    // the generative model must never see a symbol name the identity has
    // no visibility into at all. `RbacGuard::mask_node`'s per-field
    // redaction (what `query::run`'s own masking below uses) is right for
    // query *output*, but leaves a placeholder entry a prompt would still
    // see — excluding invisible nodes outright is the only way to keep
    // them out of candidate routing and generation input entirely.
    #[cfg(feature = "rbac")]
    let guard = as_subject.map(|s| crate::rbac::guard_for(root, Some(s)));
    #[cfg(feature = "rbac")]
    let routable_nodes: Vec<Node> = match &guard {
        Some(g) => nodes.iter().filter(|n| g.visible(n)).cloned().collect(),
        None => nodes.clone(),
    };
    #[cfg(not(feature = "rbac"))]
    let routable_nodes = nodes.clone();
    #[cfg(not(feature = "rbac"))]
    let _ = as_subject;

    let symbols: Vec<String> = routable_nodes.iter().map(|n| n.symbol.clone()).collect();

    let model = configured_model(root);
    let router = slm::select_router(&model);
    let started = Instant::now();
    // Graceful degradation: an unavailable *or* malformed model
    // answer falls back to the deterministic router, and the output
    // says so. Grounding failures (invented symbols) are not routing
    // failures — they surface after this point as not-found reports.
    let (routed, degraded) = match router.route(question, &symbols) {
        Ok(call) => (call, false),
        Err(RouterError::Unavailable(_) | RouterError::Malformed(_)) => (
            slm::FuzzyRouter
                .route(question, &symbols)
                .map_err(|e| e.to_string())?,
            true,
        ),
    };
    let route_ms = started.elapsed().as_secs_f64() * 1000.0;
    let grounded = ground_call(&routable_nodes, &routed)?;

    #[cfg(feature = "rbac")]
    let masker = guard.as_ref().map(|g| |n: &Node| g.mask_node(n));
    #[cfg(feature = "rbac")]
    let mask: Option<&dyn Fn(&Node) -> Node> = masker.as_ref().map(|c| c as &dyn Fn(&Node) -> Node);
    #[cfg(not(feature = "rbac"))]
    let mask: Option<&dyn Fn(&Node) -> Node> = None;

    finish(Args {
        root,
        storage: &storage,
        grounded: &grounded,
        routed: &routed,
        route_ms,
        model: &model,
        degraded,
        dry_run,
        json,
        generate,
        as_subject,
        mask,
    })
}

struct Args<'a> {
    root: &'a Path,
    storage: &'a dyn Storage,
    grounded: &'a RoutedCall,
    routed: &'a RoutedCall,
    route_ms: f64,
    model: &'a str,
    degraded: bool,
    dry_run: bool,
    json: bool,
    generate: bool,
    as_subject: Option<&'a str>,
    mask: Option<&'a dyn Fn(&Node) -> Node>,
}

fn finish(args: Args<'_>) -> Result<(), Box<dyn std::error::Error>> {
    let Args {
        root,
        storage,
        grounded,
        routed,
        route_ms,
        model,
        degraded,
        dry_run,
        json,
        generate,
        as_subject,
        mask,
    } = args;
    let degraded_note = if degraded {
        " (model unavailable — deterministic fallback)"
    } else {
        ""
    };
    let corrected = if grounded == routed {
        ""
    } else {
        " (corrected)"
    };
    if json {
        let mut value = serde_json::json!({
            "routed": {
                "tool": grounded.tool,
                "symbol": grounded.symbol,
                "second": grounded.second,
                "expression": grounded.expression(),
                "router": model,
                "route_ms": route_ms,
            },
        });
        if !dry_run {
            let result = query::run(storage, &grounded.expression(), mask)
                .map_err(|e| format!("grounded call failed: {e}"))?;
            if generate {
                value["explanation"] =
                    serde_json::Value::String(explain(root, as_subject, model, grounded, &result)?);
            }
            value["result"] = serde_json::Value::String(result);
        }
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    println!(
        "routed: {} [route {route_ms:.1}ms]{degraded_note}",
        grounded.expression()
    );
    if !corrected.is_empty() {
        println!("corrected from: {}{corrected}", routed.expression());
    }
    if dry_run {
        return Ok(());
    }
    let result = query::run(storage, &grounded.expression(), mask)
        .map_err(|e| format!("grounded call failed: {e}"))?;
    println!("{result}");
    if generate {
        println!("\n{}", explain(root, as_subject, model, grounded, &result)?);
    }
    Ok(())
}

/// Generates a plain-English explanation of an already-masked, already-
/// executed result — the result text is the only fact source the model
/// is given, never the raw graph, so masking upstream is the whole
/// guarantee. Cached per `(identity, model, query, result)`, so the same
/// masked view never pays for inference twice and two identities never
/// share a cache entry even for the same question.
fn explain(
    root: &Path,
    as_subject: Option<&str>,
    model: &str,
    grounded: &RoutedCall,
    result: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let key = cache_key(as_subject, model, &grounded.expression(), result);
    let cache_path = root
        .join(".weave")
        .join("ask_cache")
        .join(format!("{key}.txt"));
    if let Ok(cached) = std::fs::read_to_string(&cache_path) {
        return Ok(cached);
    }
    let prompt = format!(
        "You explain code-graph query results in plain English, in 2-4 sentences. \
         Do not invent facts beyond what's given below.\n\n\
         Question's grounded query: {}\n\nResult:\n{result}\n\nExplanation:",
        grounded.expression()
    );
    let prose = slm::generate_prose(model, &prompt).map_err(|e| e.to_string())?;
    if let Some(dir) = cache_path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        // Best-effort: a cache write failure must never fail the command
        // that already has its real, generated answer in hand.
        let _ = std::fs::write(&cache_path, &prose);
    }
    Ok(prose)
}

fn cache_key(as_subject: Option<&str>, model: &str, expression: &str, result: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(as_subject.unwrap_or(""));
    hasher.update([0u8]);
    hasher.update(model);
    hasher.update([0u8]);
    hasher.update(expression);
    hasher.update([0u8]);
    hasher.update(result);
    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
mod tests;
