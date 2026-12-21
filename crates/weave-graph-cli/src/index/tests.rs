use std::fs;

use weave_graph_core::Storage;
use weave_graph_store_sqlite::SqliteStorage;

use super::*;

struct Fixture {
    dir: tempfile::TempDir,
    weave_dir: PathBuf,
    active_db: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let weave_dir = dir.path().join(".weave");
        fs::create_dir_all(&weave_dir).unwrap();
        let active_db = weave_dir.join("graph.db");
        Self {
            dir,
            weave_dir,
            active_db,
        }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn write(&self, name: &str, source: &str) -> PathBuf {
        let path = self.root().join(name);
        fs::write(&path, source).unwrap();
        path
    }

    fn discovered_files(&self, names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(|n| self.root().join(n)).collect()
    }

    fn storage(&self) -> SqliteStorage {
        SqliteStorage::open(&self.active_db).unwrap()
    }
}

fn staged_node(path: &str, symbol: &str) -> Node {
    Node {
        id: 0,
        repo_id: "local".into(),
        path: path.into(),
        symbol: symbol.into(),
        kind: "function".into(),
        line_start: 1,
        line_end: 1,
        signature: format!("fn {symbol}()"),
    }
}

#[test]
fn full_reindex_indexes_symbols_and_cross_file_edges() {
    let fx = Fixture::new();
    fx.write("a.rs", "pub fn helper() {}\n");
    fx.write("b.rs", "fn caller() { helper(); }\n");
    let files = fx.discovered_files(&["a.rs", "b.rs"]);

    let stats = full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();

    assert_eq!(stats.files, 2);
    // +2 for each file's own `<module>` anchor node (GRAPH-06).
    assert_eq!(stats.symbols, 4);
    assert_eq!(stats.edges, 1);

    let storage = fx.storage();
    assert_eq!(storage.all_nodes().unwrap().len(), 4);
    assert_eq!(storage.all_edges().unwrap().len(), 1);
}

/// P10.5: a real indexing pass tags its edges with real provenance, not
/// just the pure resolver unit tests' in-memory `ProjectIndex` calls.
#[test]
fn full_reindex_tags_edges_with_extractor_and_resolution_kind() {
    let fx = Fixture::new();
    fx.write("a.rs", "pub fn helper() {}\n");
    fx.write("b.rs", "fn caller() { helper(); }\n");
    let files = fx.discovered_files(&["a.rs", "b.rs"]);
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();

    let storage = fx.storage();
    let edges = storage.all_edges().unwrap();
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].extractor.as_deref(), Some("rust"));
    assert_eq!(
        edges[0].resolution_kind.as_deref(),
        Some("UNIQUE_GLOBAL_EXACT")
    );
}

#[test]
fn bounded_parser_folds_files_in_order_across_parse_batches() {
    let fx = Fixture::new();
    let files: Vec<_> = (0..65)
        .map(|i| fx.write(&format!("f{i:03}.rs"), &format!("fn f{i}() {{}}\n")))
        .collect();
    let mut folded = Vec::new();
    parse_files_bounded(
        fx.root(),
        &files,
        PARSE_CHUNK,
        4,
        |rel, _parsed| rel.to_string(),
        |_rel, mapped: String| {
            folded.push(mapped);
            Ok(())
        },
    )
    .unwrap();

    assert_eq!(folded.len(), files.len());
    assert_eq!(folded.first().map(String::as_str), Some("f000.rs"));
    assert_eq!(folded.last().map(String::as_str), Some("f064.rs"));
}

/// Proposal P1: the `map` stage now runs CPU work *inside* `par_iter`,
/// across however many worker threads the pool has — this is the one test
/// that would catch a `map` closure that isn't actually safe to call from
/// multiple threads concurrently (a `Sync` bound violation shows up as a
/// compile error, not a runtime one, but a data race in shared state the
/// bound doesn't catch would only ever show up here).
#[test]
fn bounded_parser_runs_the_map_stage_across_real_worker_threads() {
    let fx = Fixture::new();
    let files: Vec<_> = (0..40)
        .map(|i| fx.write(&format!("f{i:03}.rs"), &format!("fn f{i}() {{}}\n")))
        .collect();
    let mut symbol_counts = Vec::new();
    parse_files_bounded(
        fx.root(),
        &files,
        8,
        4,
        |_rel, parsed| parsed.symbols.len(),
        |_rel, count: usize| {
            symbol_counts.push(count);
            Ok(())
        },
    )
    .unwrap();

    assert_eq!(symbol_counts.len(), 40);
    assert!(symbol_counts.iter().all(|&n| n == 1));
}

#[test]
fn staged_write_rotation_checkpoints_and_keeps_the_next_transaction_open() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("staged.db");
    let mut storage = SqliteStorage::open(&db).unwrap();
    storage.begin_bulk_write().unwrap();
    storage
        .insert_fresh_nodes(&[staged_node("a.rs", "a")])
        .unwrap();
    let mut pending_rows = STAGED_WRITE_ROWS - 1;
    rotate_staged_write(&storage, &mut pending_rows, 1, STAGED_WRITE_ROWS).unwrap();
    assert_eq!(pending_rows, 0);

    storage
        .insert_fresh_nodes(&[staged_node("b.rs", "b")])
        .unwrap();
    storage.commit_bulk_write().unwrap();
    storage.checkpoint_wal().unwrap();
    assert_eq!(storage.all_nodes().unwrap().len(), 2);
}

/// P10.1/P3: on this real host, `admission_budget()` must never exceed the
/// thread-scaled ceiling (`PARSE_CHUNK` on a machine with 8 or fewer
/// detected threads; wider on a machine with more, per
/// `resource_budget::thread_scaled_chunk`) — only an actually-detected,
/// tight memory ceiling scales it down from there — and it must always
/// admit real forward progress (a chunk and a worker count of at least one).
#[test]
fn admission_budget_never_exceeds_todays_static_defaults() {
    let budget = admission_budget();
    let baseline = resource_budget::thread_scaled_chunk(PARSE_CHUNK, budget.worker_threads);
    assert!(budget.parse_chunk >= 1 && budget.parse_chunk <= baseline);
    assert!(budget.staged_write_rows >= 1 && budget.staged_write_rows <= STAGED_WRITE_ROWS);
    assert!(budget.worker_threads >= 1);
}

#[test]
fn incremental_reindex_updates_only_the_changed_file() {
    let fx = Fixture::new();
    fx.write("a.rs", "pub fn helper() {}\n");
    fx.write("b.rs", "fn caller() { helper(); }\n");
    let files = fx.discovered_files(&["a.rs", "b.rs"]);
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();

    // Rename the symbol in a.rs — b.rs is untouched on disk.
    fx.write("a.rs", "pub fn helper_v2() {}\n");
    let changed = vec!["a.rs".to_string()];

    let stats =
        incremental_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files, &changed).unwrap();
    assert_eq!(stats.files, 2);

    let storage = fx.storage();
    let symbols: Vec<String> = storage
        .all_nodes()
        .unwrap()
        .into_iter()
        .map(|n| n.symbol)
        .collect();
    assert!(symbols.contains(&"helper_v2".to_string()));
    assert!(!symbols.contains(&"helper".to_string()));
}

#[test]
fn incremental_reindex_recreates_edge_from_unchanged_file_into_changed_file() {
    let fx = Fixture::new();
    fx.write("a.rs", "pub fn helper() {}\n");
    fx.write("b.rs", "fn caller() { helper(); }\n");
    let files = fx.discovered_files(&["a.rs", "b.rs"]);
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();

    // a.rs's line span shifts; b.rs (unchanged on disk) still calls helper().
    fx.write("a.rs", "\npub fn helper() {}\n");
    let changed = vec!["a.rs".to_string()];

    incremental_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files, &changed).unwrap();

    let storage = fx.storage();
    let nodes = storage.all_nodes().unwrap();
    let edges = storage.all_edges().unwrap();
    assert_eq!(
        edges.len(),
        1,
        "b.rs's call to helper() must still resolve after a.rs's purge/reinsert"
    );
    let helper = nodes.iter().find(|n| n.symbol == "helper").unwrap();
    assert_eq!(edges[0].target_id, helper.id);

    for e in &edges {
        assert!(nodes.iter().any(|n| n.id == e.source_id));
        assert!(nodes.iter().any(|n| n.id == e.target_id));
    }
}

#[test]
fn incremental_reindex_preserves_edges_into_unchanged_affected_callers() {
    let fx = Fixture::new();
    fx.write("a.rs", "pub fn helper() {}\n");
    fx.write("b.rs", "pub fn caller() { helper(); }\n");
    fx.write("c.rs", "fn upstream() { caller(); }\n");
    let files = fx.discovered_files(&["a.rs", "b.rs", "c.rs"]);
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();
    let helper_id = fx
        .storage()
        .all_nodes()
        .unwrap()
        .into_iter()
        .find(|node| node.symbol == "helper")
        .unwrap()
        .id;

    fx.write("a.rs", "\npub fn helper() {}\n");
    incremental_reindex(
        fx.root(),
        &fx.weave_dir,
        &fx.active_db,
        &files,
        &["a.rs".to_string()],
    )
    .unwrap();

    let storage = fx.storage();
    let nodes = storage.all_nodes().unwrap();
    assert_eq!(
        nodes
            .iter()
            .find(|node| node.symbol == "helper")
            .unwrap()
            .id,
        helper_id
    );
    let caller = nodes.iter().find(|node| node.symbol == "caller").unwrap();
    let upstream = nodes.iter().find(|node| node.symbol == "upstream").unwrap();
    assert!(
        storage
            .get_edges(upstream.id)
            .unwrap()
            .iter()
            .any(|edge| edge.target_id == caller.id)
    );
}

#[test]
fn incremental_reindex_resolves_a_reference_after_its_target_is_added() {
    let fx = Fixture::new();
    fx.write("a.rs", "fn caller() { helper(); }\n");
    fx.write("b.rs", "pub fn other() {}\n");
    let files = fx.discovered_files(&["a.rs", "b.rs"]);
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();

    fx.write("b.rs", "pub fn helper() {}\n");
    incremental_reindex(
        fx.root(),
        &fx.weave_dir,
        &fx.active_db,
        &files,
        &["b.rs".to_string()],
    )
    .unwrap();

    let storage = fx.storage();
    let nodes = storage.all_nodes().unwrap();
    let caller = nodes.iter().find(|node| node.symbol == "caller").unwrap();
    let helper = nodes.iter().find(|node| node.symbol == "helper").unwrap();
    assert!(
        storage
            .get_edges(caller.id)
            .unwrap()
            .iter()
            .any(|edge| edge.target_id == helper.id)
    );
}

#[test]
fn incremental_reindex_purges_a_deleted_file_without_reinserting_it() {
    let fx = Fixture::new();
    fx.write("a.rs", "pub fn helper() {}\n");
    fx.write("b.rs", "fn caller() { helper(); }\n");
    let files = fx.discovered_files(&["a.rs", "b.rs"]);
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();

    fs::remove_file(fx.root().join("a.rs")).unwrap();
    let remaining_files = fx.discovered_files(&["b.rs"]);
    let changed = vec!["a.rs".to_string()];

    incremental_reindex(
        fx.root(),
        &fx.weave_dir,
        &fx.active_db,
        &remaining_files,
        &changed,
    )
    .unwrap();

    let storage = fx.storage();
    let nodes = storage.all_nodes().unwrap();
    assert!(!nodes.iter().any(|n| n.path == "a.rs"));
    for e in storage.all_edges().unwrap() {
        assert!(nodes.iter().any(|n| n.id == e.source_id));
        assert!(nodes.iter().any(|n| n.id == e.target_id));
    }
}

#[test]
fn incremental_reindex_moves_a_file_without_leaving_old_nodes_or_edges() {
    let fx = Fixture::new();
    fx.write("a.rs", "pub fn helper() {}\n");
    fx.write("b.rs", "fn caller() { helper(); }\n");
    let initial_files = fx.discovered_files(&["a.rs", "b.rs"]);
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &initial_files).unwrap();

    fs::rename(fx.root().join("a.rs"), fx.root().join("renamed.rs")).unwrap();
    let files = fx.discovered_files(&["renamed.rs", "b.rs"]);
    incremental_reindex(
        fx.root(),
        &fx.weave_dir,
        &fx.active_db,
        &files,
        &["a.rs".to_string(), "renamed.rs".to_string()],
    )
    .unwrap();

    let storage = fx.storage();
    let nodes = storage.all_nodes().unwrap();
    assert!(!nodes.iter().any(|node| node.path == "a.rs"));
    let helper = nodes
        .iter()
        .find(|node| node.path == "renamed.rs" && node.symbol == "helper")
        .unwrap();
    let caller = nodes.iter().find(|node| node.symbol == "caller").unwrap();
    assert!(
        storage
            .get_edges(caller.id)
            .unwrap()
            .iter()
            .any(|edge| edge.target_id == helper.id)
    );
}

#[test]
fn failed_incremental_promotion_preserves_the_active_graph() {
    let fx = Fixture::new();
    fx.write("a.rs", "pub fn helper() {}\n");
    let files = fx.discovered_files(&["a.rs"]);
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();

    fx.write("a.rs", "pub fn replacement() {}\n");
    fail_next_promotion(&fx.active_db);
    let result = incremental_reindex(
        fx.root(),
        &fx.weave_dir,
        &fx.active_db,
        &files,
        &["a.rs".to_string()],
    );

    assert!(matches!(
        result,
        Err(ref error) if error.to_string().contains("injected rebuild promotion failure")
    ));
    let symbols: Vec<_> = fx
        .storage()
        .all_nodes()
        .unwrap()
        .into_iter()
        .map(|node| node.symbol)
        .collect();
    // "<module>" is the file's own anchor node every structural edge
    // resolves against (GRAPH-06); one is written alongside "helper".
    assert_eq!(symbols, ["helper", "<module>"]);
}

#[test]
fn indexed_file_count_counts_distinct_paths() {
    let fx = Fixture::new();
    fx.write("a.rs", "pub fn helper() {}\npub fn helper2() {}\n");
    fx.write("b.rs", "fn caller() { helper(); }\n");
    let files = fx.discovered_files(&["a.rs", "b.rs"]);
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();

    assert_eq!(indexed_file_count(&fx.active_db).unwrap(), 2);
}

/// The skip branches of the parse loop: an unparseable source (`Some(Err)`)
/// and an unsupported extension (`None`) are reported or skipped without
/// aborting the whole index; an unreadable file (listed but vanished)
/// exercises the read-failure arm of both upsert passes.
#[test]
fn unparseable_unsupported_and_unreadable_files_are_skipped_not_fatal() {
    let fx = Fixture::new();
    let bad_rs = fx.write("broken.rs", "pub fn oops( {}\n");
    let unsupported = fx.write("blob.bin", "\x00\x01\x02 not source\n");
    let good = fx.write("good.rs", "pub fn fine() {}\n");
    let vanished = fx.root().join("ghost.rs");
    // A call whose target is indexed nowhere: the edge pass must skip it
    // (never fabricate a dangling edge) and still count the rest.
    let dangling = fx.write(
        "dangling.rs",
        "pub fn dangling_caller() { nowhere_fn(); }\n",
    );

    let files = vec![bad_rs, unsupported, good, vanished, dangling];
    let stats = full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();

    assert_eq!(stats.files, 5, "every listed file is attempted");
    assert_eq!(stats.edges, 0, "the dangling call produces no edge");
    let storage = fx.storage();
    let symbols: Vec<String> = storage
        .all_nodes()
        .unwrap()
        .into_iter()
        .map(|n| n.symbol)
        .collect();
    // good.rs parses; broken.rs error-recovers a symbol (tree-sitter is
    // tolerant); blob.bin and the vanished file contribute nothing. Each
    // parsed file also writes its own "<module>" anchor node (GRAPH-06).
    assert!(symbols.contains(&"fine".to_string()), "{symbols:?}");
    assert_eq!(symbols.len(), 6, "{symbols:?}");
}

/// A leftover `.rebuild` file from a crashed previous run is replaced, not
/// appended to — both the full and the incremental paths start clean.
#[test]
fn stale_rebuild_files_are_removed_before_both_reindex_paths() {
    let fx = Fixture::new();
    fx.write("a.rs", "pub fn helper() {}\n");
    let files = fx.discovered_files(&["a.rs"]);

    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();
    fs::copy(&fx.active_db, fx.weave_dir.join("graph.db.rebuild")).unwrap();
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();
    assert!(!fx.weave_dir.join("graph.db.rebuild").exists());

    let changed: Vec<String> = Vec::new();
    fs::copy(&fx.active_db, fx.weave_dir.join("graph.db.rebuild")).unwrap();
    incremental_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files, &changed).unwrap();
    assert!(!fx.weave_dir.join("graph.db.rebuild").exists());
}

#[cfg(feature = "vector")]
#[test]
fn vector_spans_borrow_from_one_source_buffer() {
    let source = "first\nsecond\nthird\n";
    let starts = source_line_starts(source);

    assert_eq!(source_span(source, &starts, 2, 3), Some("second\nthird\n"));
    assert_eq!(source_span(source, &starts, 4, 4), None);
}

#[cfg(feature = "vector")]
#[test]
fn incremental_reindex_removes_vectors_for_replaced_nodes() {
    let fx = Fixture::new();
    fs::write(
        fx.weave_dir.join("config.toml"),
        "[vector]\nallow_mock = true\n",
    )
    .unwrap();
    fx.write("a.rs", "pub fn old_auth_handler() {}\n");
    fx.write("b.rs", "pub fn stable_helper() {}\n");
    let files = fx.discovered_files(&["a.rs", "b.rs"]);
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();
    let old_id = fx
        .storage()
        .all_nodes()
        .unwrap()
        .into_iter()
        .next()
        .unwrap()
        .id;

    fx.write("a.rs", "pub fn new_layout_handler() {}\n");
    incremental_reindex(
        fx.root(),
        &fx.weave_dir,
        &fx.active_db,
        &files,
        &["a.rs".to_string()],
    )
    .unwrap();

    let storage = fx.storage();
    let embedder = weave_graph_core::embedding::MockEmbeddingProvider::new();
    let hits = storage
        .search_vector(&embedder, "old auth handler", 10, 4, None)
        .unwrap();
    assert!(!hits.contains(&old_id));
}

#[cfg(feature = "vector")]
#[test]
fn full_reindex_skips_vec_chunks_without_the_vector_allow_mock_opt_in() {
    let fx = Fixture::new();
    fx.write("a.rs", "pub fn old_auth_handler() {}\n");
    let files = fx.discovered_files(&["a.rs"]);
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();

    let storage = fx.storage();
    let embedder = weave_graph_core::embedding::MockEmbeddingProvider::new();
    let hits = storage
        .search_vector(&embedder, "old auth handler", 10, 4, None)
        .unwrap();
    assert!(
        hits.is_empty(),
        "no EmbeddingProvider is configured, so vec_chunks must stay unpopulated by default"
    );
}

#[cfg(feature = "fts")]
#[test]
fn full_reindex_makes_body_and_doc_comment_findable() {
    let fx = Fixture::new();
    fx.write(
        "a.rs",
        "/// Reads application settings from disk on startup.\n\
         pub fn load_config() { read_file_from_disk(); }\n",
    );
    let files = fx.discovered_files(&["a.rs"]);
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();

    let storage = fx.storage();
    let body_hits = storage
        .search_symbols("\"read_file_from_disk\"", 10, None)
        .unwrap();
    assert_eq!(body_hits.len(), 1);
    let doc_hits = storage.search_symbols("\"startup\"", 10, None).unwrap();
    assert_eq!(doc_hits, body_hits, "same node, found via either column");
}

#[cfg(feature = "fts")]
#[test]
fn full_reindex_does_not_leak_a_doc_comment_onto_the_next_symbol() {
    let fx = Fixture::new();
    fx.write(
        "a.rs",
        "/// Reads application settings from disk on startup.\n\
         pub fn load_config() {}\n\
         pub fn unrelated_helper() {}\n",
    );
    let files = fx.discovered_files(&["a.rs"]);
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();

    let storage = fx.storage();
    let hits = storage.search_symbols("\"startup\"", 10, None).unwrap();
    let matched = storage.get_node(hits[0]).unwrap().unwrap();
    assert_eq!(hits.len(), 1, "only the documented symbol may match");
    assert_eq!(matched.symbol, "load_config");
}

// JSON extraction itself (`extract_json`) needs `lang-extended`; without
// it `coverage.json` is not recognized as indexable at all, which this
// test's own second assertion would otherwise wrongly read as a failure.
#[cfg(all(feature = "fts", feature = "lang-extended"))]
#[test]
fn full_reindex_does_not_index_a_large_data_file_value_as_fts_text() {
    let fx = Fixture::new();
    // A JSON key's node spans its whole value — indexing that whole span
    // as FTS body text, on top of an uncapped signature, is what let one
    // real coverage.json blow a 6.55 MiB index up to 41.77 MiB (Phase 19,
    // PERF-G18). A marker placed well past the signature cap must not be
    // searchable: body text is suppressed for data files, and the
    // (legitimately value-carrying) signature column is itself capped.
    let filler = "x".repeat(3_000);
    fx.write(
        "coverage.json",
        &format!("{{\"data\": \"{filler}unique_marker_past_the_cap\"}}"),
    );
    let files = fx.discovered_files(&["coverage.json"]);
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();

    let storage = fx.storage();
    assert!(
        storage
            .search_symbols("\"unique_marker_past_the_cap\"", 10, None)
            .unwrap()
            .is_empty(),
        "a data-file value past the cap must not be searchable"
    );
    assert!(
        !storage
            .search_symbols("\"data\"", 10, None)
            .unwrap()
            .is_empty(),
        "the key itself must still be indexed as a symbol"
    );
}

#[cfg(feature = "fts")]
#[test]
fn incremental_reindex_updates_body_text_for_a_changed_node() {
    let fx = Fixture::new();
    fx.write("a.rs", "pub fn handler() { old_marker_text(); }\n");
    let files = fx.discovered_files(&["a.rs"]);
    full_reindex(fx.root(), &fx.weave_dir, &fx.active_db, &files).unwrap();
    assert_eq!(
        fx.storage()
            .search_symbols("\"old_marker_text\"", 10, None)
            .unwrap()
            .len(),
        1
    );

    fx.write("a.rs", "pub fn handler() { new_marker_text(); }\n");
    incremental_reindex(
        fx.root(),
        &fx.weave_dir,
        &fx.active_db,
        &files,
        &["a.rs".to_string()],
    )
    .unwrap();

    let storage = fx.storage();
    assert!(
        storage
            .search_symbols("\"old_marker_text\"", 10, None)
            .unwrap()
            .is_empty(),
        "stale body text must not survive an incremental reindex"
    );
    assert_eq!(
        storage
            .search_symbols("\"new_marker_text\"", 10, None)
            .unwrap()
            .len(),
        1
    );
}

/// Closes the exact gap `docs/issues.md`/the progress audit flagged: the
/// `framework-routes` pilot existed in `weave-graph-parse` but no shipped
/// CLI profile could reach it. This forwards the feature as a standalone
/// opt-in (never `team`/`custom`/`default`) and proves `weave index` itself
/// — not just the parse crate's own unit tests — produces a route node.
#[cfg(feature = "framework-routes")]
#[test]
fn framework_routes_feature_forwarding_reaches_weave_index() {
    let dir = tempfile::tempdir().unwrap();
    let weave_dir = dir.path().join(".weave");
    fs::create_dir_all(&weave_dir).unwrap();
    let active_db = weave_dir.join("graph.db");
    let source = dir.path().join("app.py");
    fs::write(
        &source,
        "app = Flask(__name__)\n@app.route(\"/ping\")\ndef ping():\n    pass\n",
    )
    .unwrap();

    full_reindex(dir.path(), &weave_dir, &active_db, &[source]).unwrap();

    let storage = SqliteStorage::open(&active_db).unwrap();
    let nodes = storage.all_nodes().unwrap();
    assert!(
        nodes.iter().any(|n| n.kind == "route"),
        "expected a route-kind node once framework-routes is forwarded into the CLI: {nodes:?}"
    );
}

#[cfg(any(feature = "vector", feature = "fts"))]
#[test]
fn path_is_excluded_matches_exact_and_directory_prefixes_only() {
    // An empty prefix is treated as "exclude everything" — a defensive
    // reading of a misconfigured (blank) entry, not a silent no-op.
    assert!(path_is_excluded("src/lib.rs", ""));
    assert!(path_is_excluded("vendor", "vendor"), "exact match");
    assert!(
        path_is_excluded("vendor/lib.rs", "vendor"),
        "directory prefix"
    );
    assert!(
        !path_is_excluded("vendor_extra/lib.rs", "vendor"),
        "a sibling directory sharing the prefix string must not match"
    );
    assert!(!path_is_excluded("src/lib.rs", "vendor"));
}

#[test]
fn parser_pool_survives_a_deeply_nested_source_file() {
    let fixture = Fixture::new();
    let depth = 20_000;
    let source = format!(
        "fn main() {{ let x = {}Z{}; }}",
        "S(".repeat(depth),
        ")".repeat(depth)
    );
    fixture.write("deep.rs", &source);
    let files = fixture.discovered_files(&["deep.rs"]);

    let pool = bounded_parser_pool(2).unwrap();
    let parsed = parse_chunk_mapped(&pool, fixture.root(), &files, &|_, file| file.calls.len());

    assert_eq!(parsed.len(), 1);
    assert!(parsed[0].1.is_some_and(|calls| calls >= depth));
}
