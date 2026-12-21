use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Instant;

use rayon::{ThreadPool, ThreadPoolBuilder, prelude::*};

#[cfg(feature = "fts")]
use weave_graph_core::doc_comment::doc_comment_above;
#[cfg(any(feature = "vector", feature = "fts"))]
use weave_graph_core::doc_comment::line_starts as source_line_starts;
use weave_graph_core::{Edge, Node, NodeId, Storage, StorageError};
#[cfg(all(
    feature = "fts",
    any(
        feature = "lang-json",
        feature = "lang-yaml",
        feature = "lang-toml",
        feature = "lang-properties"
    )
))]
use weave_graph_parse::Language;
use weave_graph_parse::{
    EXTRACT_STACK_BYTES, ImportedSymbol, ParsedFile, ProjectIndex, RawCall, RawStructuralEdge,
    StructuralEdgeKind, parse_file,
};
use weave_graph_store_sqlite::SqliteStorage;

use crate::resource_budget;

pub(crate) struct IndexStats {
    pub(crate) files: usize,
    pub(crate) symbols: usize,
    pub(crate) edges: usize,
}

#[cfg(test)]
static FAIL_PROMOTION_FOR: Mutex<Option<PathBuf>> = Mutex::new(None);

#[cfg(test)]
fn fail_next_promotion(active_db: &Path) {
    if let Ok(mut failure) = FAIL_PROMOTION_FOR.lock() {
        *failure = Some(active_db.to_path_buf());
    }
}

/// `open_rebuild` runs with `synchronous = OFF` (P4a: the rebuild file is
/// disposable until promoted, so skipping `fsync` on every write is safe) —
/// which means SQLite itself never flushed these pages to stable storage.
/// This call forces that flush via a fresh file handle (`fsync` operates on
/// the inode, not the writer's own fd) before the rename makes the file
/// live. Plain `fsync`, not macOS's stronger `F_FULLFSYNC`: the same
/// trade-off every other non-SQLite-aware tool on this platform already
/// makes, and well short of worth an `unsafe` FFI call for.
fn promote_rebuild(rebuild_db: &Path, active_db: &Path) -> std::io::Result<()> {
    fs::File::open(rebuild_db)?.sync_all()?;
    #[cfg(test)]
    if let Ok(mut failure) = FAIL_PROMOTION_FOR.lock()
        && failure.as_ref().is_some_and(|path| path == active_db)
    {
        *failure = None;
        return Err(std::io::Error::other("injected rebuild promotion failure"));
    }
    fs::rename(rebuild_db, active_db)?;
    if let Some(parent) = active_db.parent() {
        // Best-effort: durably record the rename itself. Not every
        // filesystem supports fsync-ing a directory; failure here isn't
        // fatal since the rename already succeeded.
        let _ = fs::File::open(parent).and_then(|dir| dir.sync_all());
    }
    Ok(())
}

/// Distinct file paths already in `active_db` — the `total_indexed` input
/// `should_bail_out` needs to decide full-vs-incremental.
pub(crate) fn indexed_file_count(active_db: &Path) -> Result<usize, StorageError> {
    let storage = SqliteStorage::open(active_db)?;
    let mut paths = std::collections::HashSet::new();
    storage.for_each_node(&mut |n| {
        paths.insert(n.path);
    })?;
    Ok(paths.len())
}

pub(crate) fn rel_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .to_string()
}

/// Every extractor that records a file-level `IMPORTS`/structural edge uses
/// `format!("{path}#<module>")` (`moniker::build(path, "<module>")`) as that
/// edge's source, assuming a node exists there to resolve against. None
/// ever did: this anchor closes that gap (GRAPH-06). `line_start`/`line_end`
/// of 0 keep it outside every real line range, so hunk-based "touched"
/// detection and FTS/vector body extraction (`source_span`'s `start < end`
/// check) both skip it on their own.
fn module_node(rel: &str) -> Node {
    Node {
        id: 0,
        repo_id: "local".to_string(),
        path: rel.to_string(),
        symbol: "<module>".to_string(),
        kind: "module".to_string(),
        line_start: 0,
        line_end: 0,
        signature: String::new(),
    }
}

/// Parses every discoverable file under `root`. Shared by both reindex
/// paths — parsing is cheap (microseconds per file, per `parser_throughput`
/// benches); what `should_bail_out` guards against is SQL write volume on
/// the live database, not CPU time re-deriving `ProjectIndex`.
///
/// Parses under the file's **relative** path, not its absolute one: monikers
/// (`path#qualified.symbol`) are built from whatever path is passed here,
/// and `full_moniker_map` reconstructs those same monikers later from the
/// relative `Node.path` column — an absolute path here would never match.
pub(crate) fn build_project_index_from_storage(
    storage: &dyn weave_graph_core::Storage,
) -> Result<(ProjectIndex, HashMap<u32, NodeId>), weave_graph_core::StorageError> {
    let symbol_count = storage.node_count()?;
    let mut project_index = ProjectIndex::with_capacity(symbol_count);
    let mut moniker_to_node_id = HashMap::with_capacity(symbol_count);
    storage.for_each_node(&mut |node| {
        let moniker = weave_graph_parse::moniker::build(&node.path, &node.symbol);
        let short_name = node
            .symbol
            .rsplit("::")
            .next()
            .unwrap_or(&node.symbol)
            .to_string();
        let moniker_id = project_index.add_symbol(&moniker, &short_name);
        moniker_to_node_id.insert(moniker_id, node.id);
    })?;
    Ok((project_index, moniker_to_node_id))
}

/// Files parsed concurrently — the parallel-parse bound. Each in-flight
/// `ParsedFile` is KBs, so the worst-case working set stays orders of
/// magnitude under Invariant 4's 80 MB ceiling: a streaming property
/// kept by construction, not by hope.
const PARSE_CHUNK: usize = 32;
const STAGED_WRITE_ROWS: usize = 10_000;

/// Benchmark-only override for sweeping the worker-thread count (proposal
/// P0) — reads `WEAVE_INDEX_THREADS` once, the same one-time-env-read
/// convention every `WEAVE_HOME` call site in this crate already uses.
fn threads_override_env() -> Option<usize> {
    std::env::var("WEAVE_INDEX_THREADS")
        .ok()?
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|&n| n >= 1)
}

/// Detects the real environment once per pipeline run (P10.1/P10.9) and
/// scales `PARSE_CHUNK`/`STAGED_WRITE_ROWS`/the parser pool's thread count
/// down under a genuine cgroup/host-memory ceiling, or up with the thread
/// count (P3) — an ample or undetectable memory ceiling on an 8-or-fewer-
/// thread machine reproduces today's constants exactly. Prints one
/// explanatory line to stderr only when it actually reduced something.
fn admission_budget() -> resource_budget::AdmissionBudget {
    let budget = resource_budget::detect_admission_budget(
        PARSE_CHUNK,
        STAGED_WRITE_ROWS,
        threads_override_env(),
    );
    let baseline = resource_budget::thread_scaled_chunk(PARSE_CHUNK, budget.worker_threads);
    if let Some(explanation) = budget.explain(baseline) {
        eprintln!("{explanation}");
    }
    budget
}

fn rotate_staged_write(
    storage: &SqliteStorage,
    pending_rows: &mut usize,
    written_rows: usize,
    staged_write_rows: usize,
) -> Result<(), StorageError> {
    *pending_rows += written_rows;
    if *pending_rows < staged_write_rows {
        return Ok(());
    }
    storage.commit_bulk_write()?;
    storage.checkpoint_wal_if_needed()?;
    storage.begin_bulk_write()?;
    *pending_rows = 0;
    Ok(())
}

fn restart_staged_write(
    storage: &SqliteStorage,
    pending_rows: &mut usize,
) -> Result<(), StorageError> {
    storage.commit_bulk_write()?;
    storage.checkpoint_wal()?;
    storage.begin_bulk_write()?;
    *pending_rows = 0;
    Ok(())
}

fn bounded_parser_pool(worker_threads: usize) -> Result<ThreadPool, StorageError> {
    let builder = || ThreadPoolBuilder::new().num_threads(worker_threads.max(1));
    // A host that refuses the large stack reservation still gets a pool.
    builder()
        .stack_size(EXTRACT_STACK_BYTES)
        .build()
        .or_else(|_| builder().build())
        .map_err(|error| StorageError::Backend(format!("could not start parser pool: {error}")))
}

/// Parses one chunk of files on `parser_pool`: `map` turns each
/// `ParsedFile` into the caller's owned `T` inside the pool (proposal P1 —
/// this is the CPU work that used to run serially inside `fold`, safe to
/// parallelize now that `ProjectIndex` holds no `Rc` and is `Sync`). A
/// parse error or unparseable file is reported and skipped, exactly as the
/// original sequential loop always behaved.
fn parse_chunk_mapped<T: Send>(
    parser_pool: &ThreadPool,
    root: &Path,
    chunk: &[PathBuf],
    map: &(impl Fn(&str, &ParsedFile) -> T + Sync + Send),
) -> Vec<(String, Option<T>)> {
    parser_pool.install(|| {
        chunk
            .par_iter()
            .map(|file_path| {
                let rel = rel_path(root, file_path);
                let mapped = match fs::read_to_string(file_path) {
                    Ok(source) => match parse_file(Path::new(&rel), &source) {
                        Some(Ok(parsed)) => Some(map(&rel, &parsed)),
                        Some(Err(err)) => {
                            eprintln!("skipping {}: {err}", file_path.display());
                            None
                        }
                        None => None,
                    },
                    Err(_) => None,
                };
                (rel, mapped)
            })
            .collect::<Vec<_>>()
    })
}

/// The parse stage is the *only* parallel stage; node/edge *writes* stay
/// funnel-shaped through the one SQLite connection (L10's single-writer
/// constraint). Proposal P2: a producer thread (`std::thread::scope` — no
/// `unsafe`, no `'static`/`Arc` needed since the scope outlives it) keeps
/// parsing chunk *N+1* on the pool while this thread's `fold` writes chunk
/// *N*, instead of alternating parse-then-write-then-parse. The
/// `sync_channel(1)` buffer caps the overlap at exactly one chunk ahead —
/// bounded memory, same as the un-overlapped version. `parse_chunk`/
/// `worker_threads` come from the caller's
/// [`resource_budget::AdmissionBudget`] — file processing order never
/// changes, only batch size and overlap (P10.1's own "deterministic
/// ordering preserved" requirement): `sync_channel` is strictly FIFO, and
/// each chunk's own `par_iter().collect()` already preserves intra-chunk
/// order.
fn parse_files_bounded<T: Send>(
    root: &Path,
    files: &[PathBuf],
    parse_chunk: usize,
    worker_threads: usize,
    map: impl Fn(&str, &ParsedFile) -> T + Sync + Send,
    mut fold: impl FnMut(&str, T) -> Result<(), StorageError>,
) -> Result<(), StorageError> {
    let parser_pool = bounded_parser_pool(worker_threads)?;
    let (tx, rx) = mpsc::sync_channel::<Vec<(String, Option<T>)>>(1);
    std::thread::scope(|scope| {
        // `move`: `SyncSender::send` only needs `&self`, so without `move`
        // the closure would capture `tx` *by reference* and the real,
        // owning `tx` would still be alive back in this stack frame after
        // the thread finishes — the channel would never actually close,
        // and `for mapped in &rx` below would block forever. `move` makes
        // this thread the sole owner, so `tx` drops when it returns.
        scope.spawn(move || {
            for chunk in files.chunks(parse_chunk.max(1)) {
                let mapped = parse_chunk_mapped(&parser_pool, root, chunk, &map);
                if tx.send(mapped).is_err() {
                    // The receiving end below dropped `rx` after a `fold`
                    // error — stop parsing further chunks, same early-exit
                    // the pre-P2 version got by just not looping again.
                    break;
                }
            }
        });
        let mut failure = None;
        for mapped in &rx {
            for (rel, mapped) in mapped {
                if let Some(mapped) = mapped
                    && failure.is_none()
                    && let Err(err) = fold(&rel, mapped)
                {
                    failure = Some(err);
                }
            }
            if failure.is_some() {
                // Drop `rx` (by breaking out of its own iterator) so the
                // producer's next `send` fails fast instead of blocking on
                // a full channel forever.
                break;
            }
        }
        failure.map_or(Ok(()), Err)
    })
}

// Parses all files in memory for contract hashing or federated queries
// where global cross-repo AST inspection is explicitly requested. Its only
// callers are the `federation`-feature modules, so the function is
// feature-gated to keep the default build's dead-code lint clean.
#[cfg(feature = "federation")]
pub(crate) fn parse_all(
    root: &Path,
    files: &[PathBuf],
) -> (ProjectIndex, Vec<(PathBuf, ParsedFile)>) {
    let mut project_index = ProjectIndex::new();
    let mut parsed_files = Vec::new();
    for file_path in files {
        if let Ok(source) = fs::read_to_string(file_path) {
            let rel = rel_path(root, file_path);
            match parse_file(Path::new(&rel), &source) {
                Some(Ok(parsed)) => {
                    project_index.add_file(&parsed);
                    parsed_files.push((file_path.clone(), parsed));
                }
                Some(Err(err)) => eprintln!("skipping {}: {err}", file_path.display()),
                None => {}
            }
        }
    }
    (project_index, parsed_files)
}

fn upsert_all_nodes(
    storage: &mut SqliteStorage,
    root: &Path,
    files: &[PathBuf],
    pending_rows: &mut usize,
    budget: &resource_budget::AdmissionBudget,
) -> Result<Vec<(String, NodeId)>, StorageError> {
    let mut ids = Vec::new();
    parse_files_bounded(
        root,
        files,
        budget.parse_chunk,
        budget.worker_threads,
        |rel, parsed| {
            let mut nodes = parsed
                .symbols
                .iter()
                .map(|symbol| Node {
                    id: 0,
                    repo_id: "local".to_string(),
                    path: rel.to_string(),
                    symbol: symbol.symbol.clone(),
                    kind: symbol.kind.as_str().to_string(),
                    line_start: symbol.line_start,
                    line_end: symbol.line_end,
                    signature: symbol.signature.clone(),
                })
                .collect::<Vec<_>>();
            nodes.push(module_node(rel));
            nodes
        },
        |rel, nodes: Vec<Node>| {
            let node_ids = storage.upsert_nodes(&nodes)?;
            let written_rows = node_ids.len();
            ids.extend(node_ids.into_iter().map(|id| (rel.to_string(), id)));
            rotate_staged_write(
                storage,
                pending_rows,
                written_rows,
                budget.staged_write_rows,
            )?;
            Ok(())
        },
    )?;
    Ok(ids)
}

/// Re-parse-based edge resolution: still used by `incremental_reindex`,
/// which already scopes `files` down to the small affected-file closure —
/// at that size, re-parsing is cheap and not worth the spill-file
/// machinery `full_reindex` below needs for its every-file pass.
fn upsert_all_edges(
    storage: &mut SqliteStorage,
    root: &Path,
    project_index: &ProjectIndex,
    files: &[PathBuf],
    moniker_id_to_node: &HashMap<u32, NodeId>,
    pending_rows: &mut usize,
    budget: &resource_budget::AdmissionBudget,
) -> Result<(), StorageError> {
    parse_files_bounded(
        root,
        files,
        budget.parse_chunk,
        budget.worker_threads,
        |_rel, parsed| {
            let (edges, unresolved) = project_index.resolve_ids(parsed);
            let resolved = edges
                .into_iter()
                .filter_map(|edge| {
                    let src_id = *moniker_id_to_node.get(&edge.source_id)?;
                    let tgt_id = *moniker_id_to_node.get(&edge.target_id)?;
                    Some(Edge {
                        id: 0,
                        source_id: src_id,
                        target_id: tgt_id,
                        kind: edge.kind,
                        weight: 1.0,
                        extractor: edge.extractor,
                        resolution_kind: Some(edge.resolution_kind.as_str().to_string()),
                    })
                })
                .collect::<Vec<_>>();
            (resolved, unresolved)
        },
        |rel, (resolved, unresolved): (Vec<Edge>, Vec<String>)| {
            let written_rows = resolved.len() + unresolved.len();
            storage.upsert_edges(&resolved)?;
            storage.purge_file_unresolved_refs("local", rel)?;
            storage.upsert_unresolved_refs("local", rel, &unresolved)?;
            rotate_staged_write(
                storage,
                pending_rows,
                written_rows,
                budget.staged_write_rows,
            )?;
            Ok(())
        },
    )?;
    Ok(())
}

/// One Pass-1-extracted file's raw, not-yet-resolved edge inputs — exactly
/// the `ParsedFile` fields `ProjectIndex::resolve_ids` reads (`calls`,
/// `structural_edges`, `imported_symbols`; never `symbols`) — spilled to
/// disk as one JSON line so edge resolution never re-invokes tree-sitter
/// to get them back (Core Invariant 4: holding this for every file of a
/// 500k-symbol repo in memory instead would blow the 80MB ceiling).
fn write_unresolved_record(
    writer: &mut impl Write,
    rel: &str,
    calls: &[RawCall],
    structural_edges: &[RawStructuralEdge],
    imported_symbols: &[ImportedSymbol],
) -> Result<(), StorageError> {
    let record = serde_json::json!({
        "rel": rel,
        "calls": calls.iter()
            .map(|c| serde_json::json!([c.caller_moniker, c.callee_name, c.is_member_call]))
            .collect::<Vec<_>>(),
        "structural_edges": structural_edges.iter()
            .map(|e| serde_json::json!([e.source_moniker, e.target_name, e.kind.as_str()]))
            .collect::<Vec<_>>(),
        "imported_symbols": imported_symbols.iter()
            .map(|i| serde_json::json!([i.local_name, i.module_path]))
            .collect::<Vec<_>>(),
    });
    writeln!(writer, "{record}").map_err(|e| StorageError::Backend(e.to_string()))
}

fn structural_edge_kind_from_str(s: &str) -> StructuralEdgeKind {
    match s {
        "INHERITS" => StructuralEdgeKind::Inherits,
        "IMPLEMENTS" => StructuralEdgeKind::Implements,
        "REFERENCES" => StructuralEdgeKind::References,
        #[cfg(feature = "framework-routes")]
        "ROUTES_TO" => StructuralEdgeKind::Handles,
        _ => StructuralEdgeKind::Imports,
    }
}

/// Reverses [`write_unresolved_record`]. `symbols` stays empty — Pass 2
/// never reads it, only `calls`/`structural_edges`/`imported_symbols`.
fn parsed_file_from_record(line: &str) -> Result<(String, ParsedFile), StorageError> {
    let v: serde_json::Value =
        serde_json::from_str(line).map_err(|e| StorageError::Backend(e.to_string()))?;
    let rel = v["rel"].as_str().unwrap_or_default().to_string();
    let calls = v["calls"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let c = c.as_array()?;
            Some(RawCall {
                caller_moniker: c.first()?.as_str()?.to_string(),
                callee_name: c.get(1)?.as_str()?.to_string(),
                is_member_call: c.get(2)?.as_bool()?,
            })
        })
        .collect();
    let structural_edges = v["structural_edges"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let e = e.as_array()?;
            Some(RawStructuralEdge {
                source_moniker: e.first()?.as_str()?.to_string(),
                target_name: e.get(1)?.as_str()?.to_string(),
                kind: structural_edge_kind_from_str(e.get(2)?.as_str()?),
            })
        })
        .collect();
    let imported_symbols = v["imported_symbols"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| {
            let i = i.as_array()?;
            Some(ImportedSymbol {
                local_name: i.first()?.as_str()?.to_string(),
                module_path: i.get(1)?.as_str()?.to_string(),
            })
        })
        .collect();
    Ok((
        rel,
        ParsedFile {
            symbols: Vec::new(),
            calls,
            structural_edges,
            imported_symbols,
        },
    ))
}

/// Pass 2, replayed from Pass 1's spill instead of re-parsing: resolves
/// every file's cached raw calls/structural edges against the now-complete
/// `project_index` and writes the resulting edges/unresolved refs.
fn resolve_all_edges_from_spill(
    storage: &mut SqliteStorage,
    spill_path: &Path,
    project_index: &ProjectIndex,
    moniker_id_to_node: &HashMap<u32, NodeId>,
    pending_rows: &mut usize,
    budget: &resource_budget::AdmissionBudget,
) -> Result<(), StorageError> {
    let file = fs::File::open(spill_path).map_err(|e| StorageError::Backend(e.to_string()))?;
    for line in BufReader::new(file).lines() {
        let line = line.map_err(|e| StorageError::Backend(e.to_string()))?;
        if line.is_empty() {
            continue;
        }
        let (rel, parsed) = parsed_file_from_record(&line)?;
        let (edges, unresolved) = project_index.resolve_ids(&parsed);
        let resolved: Vec<Edge> = edges
            .into_iter()
            .filter_map(|edge| {
                let src_id = *moniker_id_to_node.get(&edge.source_id)?;
                let tgt_id = *moniker_id_to_node.get(&edge.target_id)?;
                Some(Edge {
                    id: 0,
                    source_id: src_id,
                    target_id: tgt_id,
                    kind: edge.kind,
                    weight: 1.0,
                    extractor: edge.extractor,
                    resolution_kind: Some(edge.resolution_kind.as_str().to_string()),
                })
            })
            .collect();
        let written_rows = resolved.len() + unresolved.len();
        storage.upsert_edges(&resolved)?;
        storage.purge_file_unresolved_refs("local", &rel)?;
        storage.upsert_unresolved_refs("local", &rel, &unresolved)?;
        rotate_staged_write(
            storage,
            pending_rows,
            written_rows,
            budget.staged_write_rows,
        )?;
    }
    Ok(())
}

/// Shared chunk-streaming body for `rebuild_vector_index`/`update_vector_index`:
/// per-node AST-bounded source span (the node's own `line_start..=line_end`,
/// reusing spans the parser already computed), skipping excluded paths and
/// re-reading the source file only when the path changes. Falls back to the
/// bare symbol name if the source file can't be read or the span is empty —
/// never fails the reindex over a missing chunk.
#[cfg(feature = "vector")]
fn stream_vector_chunks(
    root: &Path,
    excluded_paths: &[String],
    insert: &mut dyn FnMut(NodeId, &str) -> Result<(), StorageError>,
    for_each_node: impl FnOnce(
        &mut dyn FnMut(Node) -> Result<(), StorageError>,
    ) -> Result<(), StorageError>,
) -> Result<(), StorageError> {
    let mut current_path = None;
    let mut source = String::new();
    let mut line_starts = Vec::new();
    for_each_node(&mut |node| {
        if excluded_paths
            .iter()
            .any(|prefix| path_is_excluded(&node.path, prefix))
        {
            return Ok(());
        }
        if current_path.as_deref() != Some(node.path.as_str()) {
            current_path = Some(node.path.clone());
            source = fs::read_to_string(root.join(&node.path)).unwrap_or_default();
            line_starts = source_line_starts(&source);
        }
        let text = source_span(&source, &line_starts, node.line_start, node.line_end)
            .unwrap_or(&node.symbol);
        insert(node.id, text)
    })
}

/// Selects the configured `EmbeddingProvider`, or `None` to skip
/// `vec_chunks` population entirely (the historical default: item 4 of
/// the §7 roadmap verification pass avoided paying real indexing cost
/// for placeholder FNV hashes nothing queries by default). `vector.provider
/// = "bge"` (feature `vector-bge`) selects the real offline BGE provider;
/// `vector.allow_mock = true` with no `provider` set keeps the old
/// `MockEmbeddingProvider` opt-in. See `config::read_vector_provider` /
/// `read_vector_allow_mock`.
#[cfg(feature = "vector")]
pub(crate) fn build_embedder(
    config_path: &Path,
) -> Result<Option<Box<dyn weave_graph_core::embedding::EmbeddingProvider>>, StorageError> {
    match crate::config::read_vector_provider(config_path).as_deref() {
        Some("bge") => {
            #[cfg(feature = "vector-bge")]
            {
                let dir = crate::vector_bge::bge_model_dir(crate::vector_bge::BGE_SMALL_EN_V1_5)
                    .map_err(StorageError::Backend)?;
                let embedder = weave_graph_store_sqlite::BgeEmbeddingProvider::load(
                    &dir.join("config.json"),
                    &dir.join("tokenizer.json"),
                    &dir.join("model.safetensors"),
                )
                .map_err(|e| StorageError::Backend(format!("loading bge provider: {e}")))?;
                Ok(Some(Box::new(embedder)))
            }
            #[cfg(not(feature = "vector-bge"))]
            {
                Err(StorageError::Backend(
                    "vector.provider = \"bge\" needs weave built with --features vector-bge"
                        .to_string(),
                ))
            }
        }
        Some(other) => Err(StorageError::Backend(format!(
            "unknown vector.provider {other:?} (expected \"bge\")"
        ))),
        None if crate::config::read_vector_allow_mock(config_path) => Ok(Some(Box::new(
            weave_graph_core::embedding::MockEmbeddingProvider::new(),
        ))),
        None => Ok(None),
    }
}

#[cfg(feature = "vector")]
fn rebuild_vector_index(root: &Path, storage: &SqliteStorage) -> Result<(), StorageError> {
    let config_path = root.join(".weave").join("config.toml");
    let Some(embedder) = build_embedder(&config_path)? else {
        return Ok(());
    };
    let excluded_paths = crate::config::read_vector_exclude(&config_path);
    storage.rebuild_vector_index_streaming(embedder.as_ref(), |insert| {
        stream_vector_chunks(root, &excluded_paths, insert, |f| {
            storage.for_each_node_by_path(f)
        })
    })
}

#[cfg(feature = "vector")]
fn update_vector_index(
    root: &Path,
    storage: &SqliteStorage,
    paths: &[String],
) -> Result<(), StorageError> {
    let config_path = root.join(".weave").join("config.toml");
    let Some(embedder) = build_embedder(&config_path)? else {
        return Ok(());
    };
    let excluded_paths = crate::config::read_vector_exclude(&config_path);
    storage.upsert_vector_index_streaming(embedder.as_ref(), |insert| {
        stream_vector_chunks(root, &excluded_paths, insert, |f| {
            storage.for_each_node_in_paths(paths, f)
        })
    })
}

/// Bounds how much of one node's source span becomes searchable FTS body
/// text — a secondary guard against a pathologically large single span,
/// now that data-file keys (the measured blow-up case) skip body text
/// entirely. Slices on a char boundary, never splitting a UTF-8 sequence.
#[cfg(feature = "fts")]
const MAX_FTS_BODY_CHARS: usize = 4000;

#[cfg(feature = "fts")]
fn cap_fts_body(body: &str) -> &str {
    match body.char_indices().nth(MAX_FTS_BODY_CHARS) {
        Some((byte_idx, _)) => &body[..byte_idx],
        None => body,
    }
}

/// A data file's "symbol" is a JSON/YAML/TOML/properties key, whose span
/// runs to its value's end — indexing that whole subtree as searchable
/// body text is what let one 3 MB JSON file blow up a real index from
/// 6.55 MiB to 41.77 MiB (measured, Phase 19). Each of those four
/// `Language` variants now has its own feature (P19.9), so each check
/// below is gated on its own rather than all four moving together.
#[cfg(all(
    feature = "fts",
    any(
        feature = "lang-json",
        feature = "lang-yaml",
        feature = "lang-toml",
        feature = "lang-properties"
    )
))]
fn is_data_file(path: &str) -> bool {
    let lang = Language::from_path(Path::new(path));
    #[cfg(feature = "lang-json")]
    if matches!(lang, Some(Language::Json)) {
        return true;
    }
    #[cfg(feature = "lang-yaml")]
    if matches!(lang, Some(Language::Yaml)) {
        return true;
    }
    #[cfg(feature = "lang-toml")]
    if matches!(lang, Some(Language::Toml)) {
        return true;
    }
    #[cfg(feature = "lang-properties")]
    if matches!(lang, Some(Language::Properties)) {
        return true;
    }
    false
}

#[cfg(all(
    feature = "fts",
    not(any(
        feature = "lang-json",
        feature = "lang-yaml",
        feature = "lang-toml",
        feature = "lang-properties"
    ))
))]
fn is_data_file(path: &str) -> bool {
    let _ = path;
    false
}

/// Backfills `body`/`doc_comment` FTS text for every node in `for_each_node`,
/// re-reading a file's source only when the path changes — same shape as
/// `stream_vector_chunks`, kept separate rather than generalized because
/// this one yields two texts per node instead of one.
#[cfg(feature = "fts")]
fn stream_fts_text(
    root: &Path,
    excluded_paths: &[String],
    storage: &SqliteStorage,
    for_each_node: impl FnOnce(
        &mut dyn FnMut(Node) -> Result<(), StorageError>,
    ) -> Result<(), StorageError>,
) -> Result<(), StorageError> {
    let mut current_path = None;
    let mut source = String::new();
    let mut line_starts = Vec::new();
    for_each_node(&mut |node| {
        if excluded_paths
            .iter()
            .any(|prefix| path_is_excluded(&node.path, prefix))
        {
            return Ok(());
        }
        if current_path.as_deref() != Some(node.path.as_str()) {
            current_path = Some(node.path.clone());
            source = fs::read_to_string(root.join(&node.path)).unwrap_or_default();
            line_starts = source_line_starts(&source);
        }
        let body = if is_data_file(&node.path) {
            ""
        } else {
            cap_fts_body(
                source_span(&source, &line_starts, node.line_start, node.line_end)
                    .unwrap_or(&node.symbol),
            )
        };
        let doc_comment = doc_comment_above(&source, &line_starts, node.line_start);
        storage.upsert_fts_text(node.id, &node.symbol, &node.signature, body, &doc_comment)
    })
}

#[cfg(feature = "fts")]
fn rebuild_fts_text(root: &Path, storage: &SqliteStorage) -> Result<(), StorageError> {
    let config_path = root.join(".weave").join("config.toml");
    let excluded_paths = crate::config::read_vector_exclude(&config_path);
    stream_fts_text(root, &excluded_paths, storage, |f| {
        storage.for_each_node_by_path(f)
    })
}

#[cfg(feature = "fts")]
fn update_fts_text(
    root: &Path,
    storage: &SqliteStorage,
    paths: &[String],
) -> Result<(), StorageError> {
    let config_path = root.join(".weave").join("config.toml");
    let excluded_paths = crate::config::read_vector_exclude(&config_path);
    stream_fts_text(root, &excluded_paths, storage, |f| {
        storage.for_each_node_in_paths(paths, f)
    })
}

#[cfg(any(feature = "vector", feature = "fts"))]
fn source_span<'a>(
    source: &'a str,
    line_starts: &[usize],
    line_start: u32,
    line_end: u32,
) -> Option<&'a str> {
    let start_line = line_start.saturating_sub(1) as usize;
    let end_line = line_end as usize;
    let start = *line_starts.get(start_line)?;
    let end = line_starts.get(end_line).copied().unwrap_or(source.len());
    (start < end).then_some(&source[start..end])
}

#[cfg(any(feature = "vector", feature = "fts"))]
fn path_is_excluded(path: &str, prefix: &str) -> bool {
    prefix.is_empty()
        || path == prefix
        || path
            .strip_prefix(prefix)
            .is_some_and(|suffix| suffix.starts_with('/'))
}

/// Full rebuild: parse everything, write into a fresh `.rebuild` file, then
/// atomically swap it in when no existing index or incremental bail-out applies.
pub(crate) fn full_reindex(
    root: &Path,
    weave_dir: &Path,
    active_db: &Path,
    files: &[PathBuf],
) -> Result<IndexStats, Box<dyn std::error::Error>> {
    let report_timings = std::env::var_os("WEAVE_INDEX_TIMINGS").is_some_and(|v| v == "1");
    let total_start = Instant::now();
    let rebuild_db = weave_dir.join("graph.db.rebuild");
    if rebuild_db.exists() {
        fs::remove_file(&rebuild_db)?;
    }
    // Pass 1's raw calls/structural-edges/imports, one JSON line per file —
    // Pass 2 replays this instead of re-running tree-sitter over every file
    // a second time (the roadmap's "double-parse" finding).
    let spill_path = weave_dir.join("edges.spill");
    // `symlink_metadata` (not `exists`) so a symlink left at this path is
    // removed rather than followed into an attacker-chosen target.
    match fs::symlink_metadata(&spill_path) {
        Ok(_) => fs::remove_file(&spill_path)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    // `open_rebuild` disables per-commit fsync while staging into the
    // disposable `.rebuild` file before `promote_rebuild` renames it live.
    let mut storage = SqliteStorage::open_rebuild(&rebuild_db)?;
    storage.begin_bulk_write()?;
    let budget = admission_budget();
    let deferred_indexes = storage.drop_non_unique_indexes(&["nodes", "edges"])?;

    // Pass 1 writes nodes and spills each file's raw edge inputs; it never
    // keeps a `ParsedFile` once its chunk is folded. `build_project_index_
    // from_storage` then builds the resolver from SQLite once every file's
    // symbols are in.
    let mut total_symbols = 0usize;
    let mut pending_rows = 0usize;
    let nodes_start = Instant::now();
    // `create_new` (O_CREAT|O_EXCL) refuses to open through an existing
    // symlink, so a TOCTOU-planted link at this path is never followed.
    let mut spill_writer = BufWriter::new(
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&spill_path)?,
    );
    parse_files_bounded(
        root,
        files,
        budget.parse_chunk,
        budget.worker_threads,
        |rel, parsed| {
            let mut nodes = parsed
                .symbols
                .iter()
                .map(|symbol| Node {
                    id: 0,
                    repo_id: "local".to_string(),
                    path: rel.to_string(),
                    symbol: symbol.symbol.clone(),
                    kind: symbol.kind.as_str().to_string(),
                    line_start: symbol.line_start,
                    line_end: symbol.line_end,
                    signature: symbol.signature.clone(),
                })
                .collect::<Vec<_>>();
            nodes.push(module_node(rel));
            (
                nodes,
                parsed.calls.clone(),
                parsed.structural_edges.clone(),
                parsed.imported_symbols.clone(),
            )
        },
        |rel,
         (nodes, calls, structural_edges, imported_symbols): (
            Vec<Node>,
            Vec<RawCall>,
            Vec<RawStructuralEdge>,
            Vec<ImportedSymbol>,
        )| {
            let written_rows = storage.insert_fresh_nodes(&nodes)?.len();
            total_symbols += written_rows;
            write_unresolved_record(
                &mut spill_writer,
                rel,
                &calls,
                &structural_edges,
                &imported_symbols,
            )?;
            rotate_staged_write(
                &storage,
                &mut pending_rows,
                written_rows,
                budget.staged_write_rows,
            )?;
            Ok(())
        },
    )?;
    spill_writer
        .flush()
        .map_err(|e| StorageError::Backend(e.to_string()))?;
    drop(spill_writer);
    restart_staged_write(&storage, &mut pending_rows)?;
    let nodes_ms = nodes_start.elapsed().as_millis();

    let project_index_start = Instant::now();
    let (project_index, moniker_id_to_node) = build_project_index_from_storage(&storage)?;
    let project_index_ms = project_index_start.elapsed().as_millis();

    let edges_start = Instant::now();
    resolve_all_edges_from_spill(
        &mut storage,
        &spill_path,
        &project_index,
        &moniker_id_to_node,
        &mut pending_rows,
        &budget,
    )?;
    fs::remove_file(&spill_path)?;
    let total_edges = storage.edge_count()?;
    let edges_ms = edges_start.elapsed().as_millis();

    // Recreate deferred secondary indexes in one pass over populated tables
    // before optional features query symbols or paths.
    let indexes_start = Instant::now();
    storage.recreate_indexes(&deferred_indexes)?;
    let recreate_indexes_ms = indexes_start.elapsed().as_millis();

    let optional_start = Instant::now();
    #[cfg(feature = "docs")]
    {
        let parsed_md = crate::docs::parse_markdown_files(files);
        crate::docs::upsert_doc_nodes(&mut storage, root, &parsed_md)?;
        crate::docs::upsert_doc_edges(&mut storage, root, &parsed_md)?;
        crate::docs::gc_orphaned_doc_topics(&storage)?;
    }
    #[cfg(feature = "notes")]
    {
        // Carry notes over from the old database the rebuild is replacing.
        crate::notes::carry_over_and_prune(
            &storage,
            active_db,
            root,
            files,
            &project_index,
            &moniker_id_to_node,
        )?;
    }
    #[cfg(feature = "otel")]
    {
        // Carry imported trace spans over too — they match nodes
        // by symbol at query time, so a plain row copy suffices. A first
        // index has no previous database to copy from.
        if active_db.exists() {
            crate::traces::carry_over(active_db, &storage)?;
        }
    }
    #[cfg(feature = "vector")]
    {
        rebuild_vector_index(root, &storage)?;
    }
    #[cfg(feature = "fts")]
    {
        rebuild_fts_text(root, &storage)?;
    }
    let optional_ms = optional_start.elapsed().as_millis();

    let promote_start = Instant::now();
    storage.commit_bulk_write()?;
    storage.checkpoint_wal()?;
    let compact_ms = if std::env::var_os("WEAVE_COMPACT_REBUILD").is_some_and(|v| v == "1") {
        let compact_start = Instant::now();
        storage.compact()?;
        compact_start.elapsed().as_millis()
    } else {
        0
    };
    drop(storage);
    promote_rebuild(&rebuild_db, active_db)?;
    let promote_ms = promote_start.elapsed().as_millis();

    if report_timings {
        let total_ms = total_start.elapsed().as_millis();
        eprintln!(
            "timings files={} symbols={total_symbols} edges={total_edges} threads={} \
             nodes_ms={nodes_ms} project_index_ms={project_index_ms} edges_ms={edges_ms} \
             recreate_indexes_ms={recreate_indexes_ms} optional_ms={optional_ms} \
             compact_ms={compact_ms} promote_ms={promote_ms} total_ms={total_ms}",
            files.len(),
            budget.worker_threads,
        );
    }

    Ok(IndexStats {
        files: files.len(),
        symbols: total_symbols,
        edges: total_edges,
    })
}

/// Targeted update: purge only `changed` files' nodes/edges — bidirectional,
/// Core Invariant 3 — then re-resolve *every* file's edges, so an edge from
/// an unchanged file into a changed one (dropped by the purge, since it
/// touches the changed file's node ids) gets correctly recreated. Still
/// stages into a copy of `active_db` under `.rebuild` and atomically swaps
/// it in, so a crash mid-update can never corrupt the active database.
pub(crate) fn incremental_reindex(
    root: &Path,
    weave_dir: &Path,
    active_db: &Path,
    files: &[PathBuf],
    changed: &[String],
) -> Result<IndexStats, Box<dyn std::error::Error>> {
    let rebuild_db = weave_dir.join("graph.db.rebuild");
    if rebuild_db.exists() {
        fs::remove_file(&rebuild_db)?;
    }
    if changed.is_empty() {
        let storage = SqliteStorage::open(active_db)?;
        use weave_graph_core::Storage;
        return Ok(IndexStats {
            files: files.len(),
            symbols: storage.all_nodes()?.len(),
            edges: storage.edge_count()?,
        });
    }
    // Stage via SQLite's online backup, not a raw file copy: the backup
    // includes un-checkpointed WAL content a byte copy would miss, and it
    // streams page-by-page instead of one O(database) sequential write.
    {
        let source = SqliteStorage::open(active_db)?;
        source.backup_to(&rebuild_db)?;
    }
    let mut storage = SqliteStorage::open(&rebuild_db)?;
    let budget = admission_budget();

    use weave_graph_core::Storage;

    // --- 1. Compute Affected File Closure BEFORE Deletion ---
    let mut affected_files = changed.to_vec();
    let mut short_names = storage.short_symbol_names_for_paths("local", changed)?;
    affected_files.extend(storage.source_paths_for_target_paths("local", changed)?);

    // 1b. Collect short names of NEW symbols
    let changed_pathbufs: Vec<PathBuf> = files
        .iter()
        .filter(|path| changed.iter().any(|c| c == &rel_path(root, path)))
        .cloned()
        .collect();

    let _ = parse_files_bounded(
        root,
        &changed_pathbufs,
        budget.parse_chunk,
        budget.worker_threads,
        |_rel, parsed| {
            parsed
                .symbols
                .iter()
                .map(|symbol| {
                    symbol
                        .symbol
                        .rsplit("::")
                        .next()
                        .unwrap_or(&symbol.symbol)
                        .to_string()
                })
                .collect::<Vec<_>>()
        },
        |_rel, names: Vec<String>| {
            short_names.extend(names);
            Ok(())
        },
    );

    // 1c. Find files with unresolved refs to any of these short names
    for short_name in short_names {
        if let Ok(paths) = storage.get_files_with_unresolved_refs("local", &short_name) {
            affected_files.extend(paths);
        }
    }

    affected_files.sort();
    affected_files.dedup();

    let affected_pathbufs: Vec<PathBuf> = files
        .iter()
        .filter(|path| affected_files.iter().any(|a| a == &rel_path(root, path)))
        .cloned()
        .collect();

    // --- 2. Purge Changed Edges and Resolver Inputs ---
    storage.begin_bulk_write()?;
    let mut pending_rows = 0usize;
    for rel in changed {
        storage.purge_file_edges("local", rel)?;
        #[cfg(feature = "vector")]
        storage.purge_vector_paths(std::slice::from_ref(rel))?;
        storage.purge_file_unresolved_refs("local", rel)?;
    }

    // --- 3. Upsert New Nodes for Changed Files ---
    let changed_nodes = upsert_all_nodes(
        &mut storage,
        root,
        &changed_pathbufs,
        &mut pending_rows,
        &budget,
    )?;
    for rel in changed {
        let retained = changed_nodes
            .iter()
            .filter(|(path, _)| path == rel)
            .map(|(_, id)| *id)
            .collect::<Vec<_>>();
        storage.purge_file_nodes_except("local", rel, &retained)?;
    }
    #[cfg(feature = "vector")]
    update_vector_index(root, &storage, changed)?;
    #[cfg(feature = "fts")]
    update_fts_text(root, &storage, changed)?;

    // Core Invariant 3/4: We rebuild the project index from the database AFTER
    // upserting the changed nodes. This avoids parsing the entire repository just
    // to build the resolver.
    let (project_index, moniker_id_to_node) = build_project_index_from_storage(&storage)?;

    // --- 4. Re-resolve Edges ONLY for Affected Files ---
    // Changed-file purging already removed every stale endpoint. Purging an
    // unchanged affected file would also delete its unrelated inbound edges.
    upsert_all_edges(
        &mut storage,
        root,
        &project_index,
        &affected_pathbufs,
        &moniker_id_to_node,
        &mut pending_rows,
        &budget,
    )?;
    let total_edges = storage.edge_count()?;
    #[cfg(feature = "docs")]
    {
        let all_parsed_md = crate::docs::parse_markdown_files(files);
        let changed_md: Vec<_> = all_parsed_md
            .iter()
            .filter(|(path, _)| changed.iter().any(|c| c == &rel_path(root, path)))
            .cloned()
            .collect();
        crate::docs::upsert_doc_nodes(&mut storage, root, &changed_md)?;
        crate::docs::upsert_doc_edges(&mut storage, root, &all_parsed_md)?;
        crate::docs::gc_orphaned_doc_topics(&storage)?;
    }
    #[cfg(feature = "notes")]
    {
        // Notes ride inside the copied database — the purge leaves their
        // target_node_id dangling (no FK enforcement is enabled on this
        // connection); reattach_and_prune re-resolves by moniker below,
        // explicitly nulling out anything that no longer resolves.
        crate::notes::reattach_and_prune(
            &storage,
            root,
            files,
            &project_index,
            &moniker_id_to_node,
        )?;
    }
    storage.commit_bulk_write()?;
    storage.checkpoint_wal()?;
    let total_symbols = storage.all_nodes()?.len();
    drop(storage);
    promote_rebuild(&rebuild_db, active_db)?;

    Ok(IndexStats {
        files: files.len(),
        symbols: total_symbols,
        edges: total_edges,
    })
}

#[cfg(test)]
mod tests;
