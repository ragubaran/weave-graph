use super::*;
use weave_graph_core::embedding::MockEmbeddingProvider;
use weave_graph_store_sqlite::SqliteStorage;

fn node(symbol: &str, path: &str) -> Node {
    Node {
        id: 0,
        repo_id: "r".into(),
        path: path.into(),
        symbol: symbol.into(),
        kind: "function".into(),
        line_start: 1,
        line_end: 5,
        signature: format!("fn {symbol}()"),
    }
}

#[test]
fn finds_the_closest_chunk_by_shared_vocabulary() {
    let mut storage = SqliteStorage::open_in_memory().unwrap();
    let embedder = MockEmbeddingProvider::new();
    let id_a = storage
        .upsert_node(&node("check_jwt_expiry", "auth.rs"))
        .unwrap();
    let id_b = storage
        .upsert_node(&node("render_page_layout", "view.rs"))
        .unwrap();
    storage
        .rebuild_vector_index(
            &embedder,
            &[
                (id_a, "verify auth token expiry".to_string()),
                (id_b, "render page layout".to_string()),
            ],
        )
        .unwrap();

    let hits = weave_search_semantic(
        &storage,
        SemanticSearchArgs {
            query: "verify auth token expiry",
            limit: 5,
        },
        None,
        None,
    )
    .unwrap();

    assert!(!hits.is_empty());
    assert_eq!(hits[0].node.symbol, "check_jwt_expiry");
    assert!(
        !hits[0].direct,
        "matched via shared vocabulary, not a literal substring"
    );
}

#[test]
fn a_literal_substring_query_is_labeled_direct() {
    let mut storage = SqliteStorage::open_in_memory().unwrap();
    let embedder = MockEmbeddingProvider::new();
    let id = storage
        .upsert_node(&node("check_jwt_expiry", "auth.rs"))
        .unwrap();
    storage
        .rebuild_vector_index(&embedder, &[(id, "verify auth token expiry".to_string())])
        .unwrap();

    let hits = weave_search_semantic(
        &storage,
        SemanticSearchArgs {
            query: "jwt_expiry",
            limit: 5,
        },
        None,
        None,
    )
    .unwrap();

    assert_eq!(hits[0].node.symbol, "check_jwt_expiry");
    assert!(hits[0].direct, "query is a literal substring of the symbol");
}

/// SEC-01 through the MCP layer: a masked top hit must not shrink a
/// `limit`-capped result set — same guarantee
/// `weave-graph-cli::search::run_semantic` already carries, exercised here
/// through this crate's own wrapper instead of the CLI's.
#[test]
fn a_masked_top_hit_does_not_starve_a_visible_runner_up() {
    let mut storage = SqliteStorage::open_in_memory().unwrap();
    let embedder = MockEmbeddingProvider::new();
    let id_private = storage
        .upsert_node(&node("check_jwt_expiry", "internal/auth.rs"))
        .unwrap();
    let id_public = storage
        .upsert_node(&node("render_page_layout", "view.rs"))
        .unwrap();
    storage
        .rebuild_vector_index(
            &embedder,
            &[
                (id_private, "verify auth token expiry".to_string()),
                (id_public, "render page layout".to_string()),
            ],
        )
        .unwrap();
    let visible: &dyn Fn(&Node) -> bool = &|n| n.path != "internal/auth.rs";

    let hits = weave_search_semantic(
        &storage,
        SemanticSearchArgs {
            query: "verify auth token expiry",
            limit: 1,
        },
        Some(visible),
        None,
    )
    .unwrap();

    assert_eq!(hits.len(), 1, "a visible match must still surface");
    assert_eq!(hits[0].node.symbol, "render_page_layout");
}

#[test]
fn with_a_config_path_but_no_vector_section_reports_a_clear_error() {
    let storage = SqliteStorage::open_in_memory().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    std::fs::write(&config_path, "mode = \"single\"\n").unwrap();

    let err = weave_search_semantic(
        &storage,
        SemanticSearchArgs {
            query: "anything",
            limit: 5,
        },
        None,
        Some(&config_path),
    )
    .unwrap_err();

    assert!(err.contains("allow_mock"), "{err}");
}

#[test]
fn with_a_config_path_and_allow_mock_uses_the_configured_provider() {
    let mut storage = SqliteStorage::open_in_memory().unwrap();
    let embedder = MockEmbeddingProvider::new();
    let id = storage
        .upsert_node(&node("check_jwt_expiry", "auth.rs"))
        .unwrap();
    storage
        .rebuild_vector_index(&embedder, &[(id, "verify auth token expiry".to_string())])
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let config_path = dir.path().join("config.toml");
    std::fs::write(&config_path, "[vector]\nallow_mock = true\n").unwrap();

    let hits = weave_search_semantic(
        &storage,
        SemanticSearchArgs {
            query: "jwt_expiry",
            limit: 5,
        },
        None,
        Some(&config_path),
    )
    .unwrap();

    assert_eq!(hits[0].node.symbol, "check_jwt_expiry");
}
