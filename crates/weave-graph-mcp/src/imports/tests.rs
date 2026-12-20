use weave_graph_core::{Edge, Node};
use weave_graph_store_sqlite::SqliteStorage;

use super::*;

fn node(path: &str, symbol: &str, kind: &str) -> Node {
    Node {
        id: 0,
        repo_id: "local".into(),
        path: path.into(),
        symbol: symbol.into(),
        kind: kind.into(),
        line_start: 1,
        line_end: 3,
        signature: format!("pub fn {symbol}()"),
    }
}

fn edge(source_id: u32, target_id: u32, kind: &str) -> Edge {
    Edge {
        id: 0,
        source_id,
        target_id,
        kind: kind.to_string(),
        weight: 1.0,
        extractor: Some("test".to_string()),
        resolution_kind: None,
    }
}

#[test]
fn lists_the_signature_of_every_resolved_import_grouped_by_file() {
    let mut storage = SqliteStorage::open_in_memory().unwrap();
    let anchor = storage
        .upsert_node(&node("a.rs", "<module>", "module"))
        .unwrap();
    let target = storage
        .upsert_node(&node("b.rs", "helper", "function"))
        .unwrap();
    storage
        .upsert_edge(&edge(anchor, target, "IMPORTS"))
        .unwrap();

    let result = weave_imports(&storage, ImportsArgs { path: "a.rs" }, None).unwrap();

    assert_eq!(result.cards.len(), 1);
    assert_eq!(result.cards[0].path, "b.rs");
    assert_eq!(result.cards[0].symbols.len(), 1);
    assert_eq!(result.cards[0].symbols[0].symbol, "helper");
    assert_eq!(result.cards[0].symbols[0].signature, "pub fn helper()");
}

#[test]
fn ignores_a_non_imports_edge_from_the_same_anchor() {
    let mut storage = SqliteStorage::open_in_memory().unwrap();
    let anchor = storage
        .upsert_node(&node("a.rs", "<module>", "module"))
        .unwrap();
    let target = storage
        .upsert_node(&node("a.rs", "local_call", "function"))
        .unwrap();
    storage
        .upsert_edge(&edge(anchor, target, "CALLS_EXACT"))
        .unwrap();

    let result = weave_imports(&storage, ImportsArgs { path: "a.rs" }, None).unwrap();

    assert!(result.cards.is_empty());
}

#[test]
fn an_unindexed_file_returns_no_cards() {
    let storage = SqliteStorage::open_in_memory().unwrap();
    let result = weave_imports(&storage, ImportsArgs { path: "missing.rs" }, None).unwrap();
    assert!(result.cards.is_empty());
}

#[test]
fn a_masked_target_is_hidden_from_the_listing() {
    let mut storage = SqliteStorage::open_in_memory().unwrap();
    let anchor = storage
        .upsert_node(&node("a.rs", "<module>", "module"))
        .unwrap();
    let target = storage
        .upsert_node(&node("secret.rs", "hidden_fn", "function"))
        .unwrap();
    storage
        .upsert_edge(&edge(anchor, target, "IMPORTS"))
        .unwrap();

    let mask = |n: &Node| {
        if n.path != "secret.rs" {
            return n.clone();
        }
        Node {
            id: n.id,
            repo_id: n.repo_id.clone(),
            path: "<rbac: hidden>".to_string(),
            symbol: "<rbac: hidden>".to_string(),
            kind: "<rbac: hidden>".to_string(),
            line_start: 0,
            line_end: 0,
            signature: String::new(),
        }
    };
    let result = weave_imports(&storage, ImportsArgs { path: "a.rs" }, Some(&mask)).unwrap();

    assert_eq!(result.cards.len(), 1);
    assert_eq!(result.cards[0].path, "<rbac: hidden>");
    assert_eq!(result.cards[0].symbols[0].symbol, "<rbac: hidden>");
}

#[test]
fn a_hidden_anchor_file_returns_no_cards_even_for_a_visible_target() {
    let mut storage = SqliteStorage::open_in_memory().unwrap();
    let anchor = storage
        .upsert_node(&node("secret.rs", "<module>", "module"))
        .unwrap();
    let target = storage
        .upsert_node(&node("b.rs", "helper", "function"))
        .unwrap();
    storage
        .upsert_edge(&edge(anchor, target, "IMPORTS"))
        .unwrap();

    let mask = |n: &Node| {
        if n.path != "secret.rs" {
            return n.clone();
        }
        Node {
            id: n.id,
            repo_id: n.repo_id.clone(),
            path: "<rbac: hidden>".to_string(),
            symbol: "<rbac: hidden>".to_string(),
            kind: "<rbac: hidden>".to_string(),
            line_start: 0,
            line_end: 0,
            signature: String::new(),
        }
    };
    let result = weave_imports(&storage, ImportsArgs { path: "secret.rs" }, Some(&mask)).unwrap();

    assert!(result.cards.is_empty());
}
