use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use weave_graph_core::{
    Edge, EdgeId, Node, NodeId, Note, NoteTier, Storage, StorageError, TraceSpan,
};

use crate::schema::{ensure_not_newer_than_supported, migrate, schema_version};

/// Threshold for `checkpoint_wal_if_needed`'s escalation from a
/// non-blocking `PASSIVE` checkpoint to a blocking `TRUNCATE` — SQLite's
/// own default autocheckpoint fires at 1,000 pages, so this is set well
/// above that to only catch sustained growth `PASSIVE` alone can't keep
/// up with, not routine autocheckpoint activity.
const WAL_HARD_CHECKPOINT_FRAMES: i64 = 4_000;

/// Default `Storage` implementation, backed by `rusqlite`.
/// The SQL store is authoritative; nothing here depends on the CSR graph
/// built later in `weave-graph-core` from this data.
pub struct SqliteStorage {
    conn: Connection,
}

fn backend_err(e: rusqlite::Error) -> StorageError {
    StorageError::Backend(e.to_string())
}

/// One past `weave pr-review` run, as recorded by `record_pr_review_run`
/// and read back by `list_pr_review_runs`. `findings_json`/`waived_ids_json`
/// are opaque JSON text — the caller decodes them, this crate doesn't know
/// their shape.
#[derive(Debug, Clone)]
pub struct PrReviewRunRecord {
    pub base: String,
    pub head: String,
    pub risk: String,
    pub findings_json: String,
    pub waived_ids_json: String,
    pub reason: Option<String>,
    pub created_at: i64,
}

impl SqliteStorage {
    /// Opens (creating if absent) the database at `path` and migrates it
    /// to the latest schema. WAL mode lets a reader hold the file open
    /// while `weave index` writes, matching the single-writer/read-heavy
    /// profile this crate is built for.
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        #[cfg(feature = "vector")]
        crate::vector::ensure_vector_extension();
        let conn = Connection::open(path).map_err(backend_err)?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(backend_err)?;
        conn.pragma_update(None, "mmap_size", 0)
            .map_err(backend_err)?;
        migrate(&conn)?;
        #[cfg(feature = "fts")]
        crate::fts::ensure_fts_table(&conn)?;
        #[cfg(feature = "vector")]
        crate::vector::ensure_vector_table(&conn)?;
        Ok(Self { conn })
    }

    /// Opens an in-memory SQLite database migrated to latest schema.
    pub fn open_in_memory() -> Result<Self, StorageError> {
        #[cfg(feature = "vector")]
        crate::vector::ensure_vector_extension();
        let conn = Connection::open_in_memory().map_err(backend_err)?;
        conn.pragma_update(None, "mmap_size", 0)
            .map_err(backend_err)?;
        migrate(&conn)?;
        #[cfg(feature = "fts")]
        crate::fts::ensure_fts_table(&conn)?;
        #[cfg(feature = "vector")]
        crate::vector::ensure_vector_table(&conn)?;
        Ok(Self { conn })
    }

    /// Opens a fresh database at `rebuild_path` for a bulk rebuild.
    /// Caller atomically renames it over the live path on success; a crash
    /// orphans the temp file and leaves the live index intact — so unlike
    /// `open`, this connection runs with `synchronous = OFF`: a crash before
    /// this file is ever promoted just means the next rebuild discards and
    /// recreates it (`index.rs`'s own `fail_next_promotion`/stale-rebuild
    /// cleanup already assumes that). The caller must still call
    /// `sync_rebuild_file` after the final commit/checkpoint and before
    /// promoting, since `OFF` means SQLite itself never calls `fsync`.
    pub fn open_rebuild(rebuild_path: &Path) -> Result<Self, StorageError> {
        #[cfg(feature = "vector")]
        crate::vector::ensure_vector_extension();
        let conn = Connection::open(rebuild_path).map_err(backend_err)?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(backend_err)?;
        conn.pragma_update(None, "synchronous", "OFF")
            .map_err(backend_err)?;
        conn.pragma_update(None, "mmap_size", 0)
            .map_err(backend_err)?;
        migrate(&conn)?;
        #[cfg(feature = "fts")]
        crate::fts::ensure_fts_table(&conn)?;
        #[cfg(feature = "vector")]
        crate::vector::ensure_vector_table(&conn)?;
        Ok(Self { conn })
    }

    /// Opens `path` read-only — the shared-snapshot mode:
    /// callers use it on a network-mounted `.weave/`, so it never touches
    /// `journal_mode` (a read-only connection can't rewrite the file header
    /// anyway; the file is expected to already be non-WAL, via
    /// `export_read_only_snapshot`). Never migrates — a read-only connection
    /// can't write a schema upgrade — it only refuses a too-new schema, same
    /// rule `migrate` applies, just without the ability to fix an old one.
    pub fn open_read_only(path: &Path) -> Result<Self, StorageError> {
        #[cfg(feature = "vector")]
        crate::vector::ensure_vector_extension();
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(backend_err)?;
        conn.pragma_update(None, "mmap_size", 0)
            .map_err(backend_err)?;
        ensure_not_newer_than_supported(&conn)?;
        Ok(Self { conn })
    }

    /// Writes a compacted copy of this database to `dest_path` in SQLite's
    /// default (non-WAL, `DELETE`) journal mode regardless of this
    /// connection's own mode — `VACUUM INTO` always starts the destination
    /// fresh, it never carries WAL over. This is the artifact
    /// `open_read_only` expects: safe to serve from a network filesystem
    /// without the `-wal`/`-shm` sidecar files WAL would need shared memory
    /// for.
    pub fn export_read_only_snapshot(&self, dest_path: &Path) -> Result<(), StorageError> {
        self.conn
            .execute("VACUUM INTO ?1", params![dest_path.to_string_lossy()])
            .map_err(backend_err)?;
        Ok(())
    }

    /// Deletes every node of `kind` with zero inbound edges (the
    /// orphan-`doc_topic` sweep). Inbound-only: an outbound edge is not a
    /// reason to keep a derived node alive.
    pub fn purge_orphaned_nodes_by_kind(&self, kind: &str) -> Result<u64, StorageError> {
        let rows = self
            .conn
            .execute(
                "DELETE FROM nodes \
                 WHERE kind = ?1 AND id NOT IN (SELECT target_id FROM edges)",
                params![kind],
            )
            .map_err(backend_err)?;
        #[cfg(feature = "fts")]
        crate::fts::purge_missing_nodes(&self.conn)?;
        Ok(rows as u64)
    }

    pub fn source_paths_for_target_paths(
        &self,
        repo_id: &str,
        paths: &[String],
    ) -> Result<HashSet<String>, StorageError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT DISTINCT source.path
                 FROM edges
                 JOIN nodes AS source ON source.id = edges.source_id
                 JOIN nodes AS target ON target.id = edges.target_id
                 WHERE target.repo_id = ?1 AND target.path = ?2",
            )
            .map_err(backend_err)?;
        let mut source_paths = HashSet::new();
        for path in paths {
            let rows = stmt
                .query_map(params![repo_id, path], |row| row.get::<_, String>(0))
                .map_err(backend_err)?;
            for row in rows {
                source_paths.insert(row.map_err(backend_err)?);
            }
        }
        Ok(source_paths)
    }

    pub fn short_symbol_names_for_paths(
        &self,
        repo_id: &str,
        paths: &[String],
    ) -> Result<HashSet<String>, StorageError> {
        let mut stmt = self
            .conn
            .prepare("SELECT symbol FROM nodes WHERE repo_id = ?1 AND path = ?2")
            .map_err(backend_err)?;
        let mut names = HashSet::new();
        for path in paths {
            let rows = stmt
                .query_map(params![repo_id, path], |row| row.get::<_, String>(0))
                .map_err(backend_err)?;
            for row in rows {
                let symbol = row.map_err(backend_err)?;
                names.insert(
                    symbol
                        .rsplit("::")
                        .next()
                        .unwrap_or(symbol.as_str())
                        .to_string(),
                );
            }
        }
        Ok(names)
    }

    /// Opens an explicit transaction around a bulk sequence of
    /// `upsert_node`/`upsert_edge` calls. SQLite autocommits every
    /// statement by default — one fsync per row is what capped the
    /// measured insert throughput at ~1,700-3,700 rows/sec and drove the
    /// Core Invariant 4 RAM/wall-clock violation at 500k symbols. Caller
    /// must pair this with `commit_bulk_write`; an error in between leaves
    /// the transaction open, rolled back automatically when `self` drops.
    pub fn begin_bulk_write(&self) -> Result<(), StorageError> {
        self.conn.execute_batch("BEGIN").map_err(backend_err)
    }

    /// Proposal P4b: drops every non-unique index on `tables` and returns
    /// their own original `CREATE INDEX` SQL (read from `sqlite_master`,
    /// not a second, hand-maintained copy that could drift from
    /// `weave-graph-core`'s migrations), so a bulk rebuild's row inserts
    /// don't pay to maintain them one row at a time — `recreate_indexes`
    /// rebuilds them in one pass instead, after the table is already full.
    /// Unique indexes are never touched: this crate's own `ON CONFLICT`
    /// targets (natural-key dedup on `nodes`/`edges`) depend on them
    /// staying in place for the very same bulk load.
    pub fn drop_non_unique_indexes(&self, tables: &[&str]) -> Result<Vec<String>, StorageError> {
        let mut select = self
            .conn
            .prepare(
                "SELECT name, sql FROM sqlite_master \
                 WHERE type = 'index' AND tbl_name = ?1 \
                 AND sql NOT LIKE 'CREATE UNIQUE INDEX%'",
            )
            .map_err(backend_err)?;
        let mut definitions = Vec::new();
        for table in tables {
            let rows: Vec<(String, String)> = select
                .query_map(params![table], |row| Ok((row.get(0)?, row.get(1)?)))
                .map_err(backend_err)?
                .collect::<Result<_, _>>()
                .map_err(backend_err)?;
            for (name, sql) in rows {
                self.conn
                    .execute_batch(&format!("DROP INDEX \"{name}\""))
                    .map_err(backend_err)?;
                definitions.push(sql);
            }
        }
        Ok(definitions)
    }

    /// Recreates indexes previously dropped by `drop_non_unique_indexes`,
    /// from their own saved `CREATE INDEX` SQL.
    pub fn recreate_indexes(&self, index_sql: &[String]) -> Result<(), StorageError> {
        for sql in index_sql {
            self.conn.execute_batch(sql).map_err(backend_err)?;
        }
        Ok(())
    }

    /// Inserts a batch into a fresh staged database without identity lookups.
    /// Full rebuilds assign new IDs, so semantic preservation adds no value.
    pub fn insert_fresh_nodes(&mut self, nodes: &[Node]) -> Result<Vec<NodeId>, StorageError> {
        let mut insert = self
            .conn
            .prepare_cached(
                "INSERT INTO nodes (repo_id, path, symbol, kind, line_start, line_end, signature)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(repo_id, path, symbol, line_start) DO UPDATE SET
                    kind = excluded.kind,
                    line_end = excluded.line_end,
                    signature = excluded.signature
                 RETURNING id",
            )
            .map_err(backend_err)?;
        let ids = nodes
            .iter()
            .map(|node| {
                insert
                    .query_row(
                        params![
                            node.repo_id,
                            node.path,
                            node.symbol,
                            node.kind,
                            node.line_start,
                            node.line_end,
                            node.signature
                        ],
                        |row| row.get::<_, i64>(0),
                    )
                    .map(|id| id as NodeId)
                    .map_err(backend_err)
            })
            .collect::<Result<Vec<_>, _>>()?;

        #[cfg(feature = "fts")]
        for (node, id) in nodes.iter().zip(&ids) {
            crate::fts::replace_row(&self.conn, i64::from(*id), &node.symbol, &node.signature)?;
        }
        Ok(ids)
    }

    /// Upserts a parsed batch while reusing the lookup and write statements.
    pub fn upsert_nodes(&mut self, nodes: &[Node]) -> Result<Vec<NodeId>, StorageError> {
        let ids = {
            let mut candidates = self
                .conn
                .prepare_cached(
                    "SELECT id, signature, line_start FROM nodes
                     WHERE repo_id = ?1 AND path = ?2 AND symbol = ?3 AND kind = ?4",
                )
                .map_err(backend_err)?;
            let mut update = self
                .conn
                .prepare_cached(
                    "UPDATE nodes SET line_start = ?1, line_end = ?2, signature = ?3 \
                     WHERE id = ?4",
                )
                .map_err(backend_err)?;
            let mut insert = self
                .conn
                .prepare_cached(
                    "INSERT INTO nodes (repo_id, path, symbol, kind, line_start, line_end, \
                     signature)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) RETURNING id",
                )
                .map_err(backend_err)?;

            nodes
                .iter()
                .map(|node| {
                    let rows = candidates
                        .query_map(
                            params![node.repo_id, node.path, node.symbol, node.kind],
                            |row| {
                                Ok((
                                    row.get::<_, i64>(0)? as NodeId,
                                    row.get::<_, String>(1)?,
                                    row.get::<_, u32>(2)?,
                                ))
                            },
                        )
                        .map_err(backend_err)?
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(backend_err)?;
                    let existing = rows
                        .iter()
                        .find(|(_, signature, _)| signature == &node.signature)
                        .or_else(|| {
                            rows.iter()
                                .find(|(_, _, line_start)| *line_start == node.line_start)
                        });
                    if let Some((id, _, _)) = existing {
                        update
                            .execute(params![node.line_start, node.line_end, node.signature, id])
                            .map_err(backend_err)?;
                        Ok(*id)
                    } else {
                        insert
                            .query_row(
                                params![
                                    node.repo_id,
                                    node.path,
                                    node.symbol,
                                    node.kind,
                                    node.line_start,
                                    node.line_end,
                                    node.signature
                                ],
                                |row| row.get::<_, i64>(0),
                            )
                            .map(|id| id as NodeId)
                            .map_err(backend_err)
                    }
                })
                .collect::<Result<Vec<_>, _>>()?
        };

        #[cfg(feature = "fts")]
        for (node, id) in nodes.iter().zip(&ids) {
            crate::fts::replace_row(&self.conn, i64::from(*id), &node.symbol, &node.signature)?;
        }
        Ok(ids)
    }

    /// Upserts a resolved edge batch with one cached statement.
    pub fn upsert_edges(&mut self, edges: &[Edge]) -> Result<(), StorageError> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "INSERT INTO edges (source_id, target_id, kind, weight, extractor, resolution_kind)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(source_id, target_id, kind) DO UPDATE SET
                    weight = excluded.weight,
                    extractor = excluded.extractor,
                    resolution_kind = excluded.resolution_kind",
            )
            .map_err(backend_err)?;
        for edge in edges {
            stmt.execute(params![
                edge.source_id,
                edge.target_id,
                edge.kind,
                edge.weight,
                edge.extractor,
                edge.resolution_kind
            ])
            .map_err(backend_err)?;
        }
        Ok(())
    }

    /// Removes stale nodes after a changed file's stable nodes were upserted.
    pub fn purge_file_nodes_except(
        &mut self,
        repo_id: &str,
        path: &str,
        retained: &[NodeId],
    ) -> Result<u64, StorageError> {
        let retained: HashSet<NodeId> = retained.iter().copied().collect();
        let stale = {
            let mut stmt = self
                .conn
                .prepare_cached("SELECT id FROM nodes WHERE repo_id = ?1 AND path = ?2")
                .map_err(backend_err)?;
            stmt.query_map(params![repo_id, path], |row| row.get::<_, i64>(0))
                .map_err(backend_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(backend_err)?
                .into_iter()
                .map(|id| id as NodeId)
                .filter(|id| !retained.contains(id))
                .collect::<Vec<_>>()
        };
        let mut stmt = self
            .conn
            .prepare_cached("DELETE FROM nodes WHERE id = ?1")
            .map_err(backend_err)?;
        for id in &stale {
            stmt.execute(params![id]).map_err(backend_err)?;
        }
        #[cfg(feature = "fts")]
        for id in &stale {
            crate::fts::delete_row(&self.conn, i64::from(*id))?;
        }
        Ok(stale.len() as u64)
    }

    /// Records (or replaces) one consumer's expectation of a provider's
    /// boundary contract hash, plus the sorted per-symbol entries that
    /// hash was computed from — the snapshot `check-contracts` diffs a
    /// later divergence against. The `contracts` table has no unique
    /// natural key, so replacement is an
    /// explicit delete-then-insert inside one transaction — an interrupted
    /// write can't leave two rows.
    pub fn upsert_contract(
        &mut self,
        service_a: &str,
        service_b: &str,
        contract_hash: &str,
        source_commit_sha: &str,
        entries_blob: &str,
    ) -> Result<(), StorageError> {
        let tx = self.conn.transaction().map_err(backend_err)?;
        tx.execute(
            "DELETE FROM contracts WHERE service_a = ?1 AND service_b = ?2",
            params![service_a, service_b],
        )
        .map_err(backend_err)?;
        tx.execute(
            "INSERT INTO contracts (service_a, service_b, protocol, contract_hash, \
             source_commit_sha, published_at, entries_blob) VALUES (?1, ?2, 'source', ?3, ?4, \
             strftime('%s', 'now'), ?5)",
            params![
                service_a,
                service_b,
                contract_hash,
                source_commit_sha,
                entries_blob
            ],
        )
        .map_err(backend_err)?;
        tx.commit().map_err(backend_err)
    }

    /// Every contract expectation this repo (service_a) recorded, as
    /// `(provider label, expected hash, provider commit sha, entries blob)`
    /// tuples. `entries_blob` reads back as `""` for a row written before
    /// the `entries_blob` column existed, never a read error.
    pub fn contract_expectations(
        &self,
        service_a: &str,
    ) -> Result<Vec<(String, String, String, String)>, StorageError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT service_b, contract_hash, source_commit_sha, \
                 COALESCE(entries_blob, '') FROM contracts \
                 WHERE service_a = ?1 AND contract_hash IS NOT NULL",
            )
            .map_err(backend_err)?;
        let rows = stmt
            .query_map(params![service_a], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(backend_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(backend_err)
    }

    /// Commits a transaction opened by `begin_bulk_write`.
    pub fn commit_bulk_write(&self) -> Result<(), StorageError> {
        self.conn.execute_batch("COMMIT").map_err(backend_err)
    }

    /// Truncates the WAL file, flushing all pages to the main database file.
    /// This is strictly required before moving/renaming the database file
    /// via POSIX `rename(2)` so that the `-wal` and `-shm` files aren't left behind.
    pub fn checkpoint_wal(&self) -> Result<(), StorageError> {
        self.conn
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
            .map_err(backend_err)
    }

    /// Rewrites the database file with its free pages reclaimed. Call only
    /// on a connection with no open transaction (after `commit_bulk_write`)
    /// — opt-in (`WEAVE_COMPACT_REBUILD=1`) before the rebuild file is
    /// promoted: a fresh full index measured 19.9% free pages, and `VACUUM`
    /// cut its size by 21% (Phase 19, PERF-G19). Off by default pending a
    /// decision on the added index time this costs on a large repository.
    pub fn compact(&self) -> Result<(), StorageError> {
        self.conn.execute_batch("VACUUM").map_err(backend_err)
    }

    /// Growth-aware checkpoint valve, wired into `weave-graph-cli`'s
    /// periodic `rotate_staged_write` rotations (not the final pre-rename
    /// flush, which keeps the unconditional blocking `checkpoint_wal`):
    /// a non-blocking `PASSIVE` checkpoint on every call, escalating
    /// to a blocking `TRUNCATE` only if `PASSIVE` is falling behind by more
    /// than [`WAL_HARD_CHECKPOINT_FRAMES`] frames — `PASSIVE` never blocks,
    /// so a sustained bulk write can outpace it; this is the pressure-relief
    /// valve for that case, checked in frames (`wal_checkpoint`'s own `log`/
    /// `checkpointed` columns) rather than a raw file-size stat.
    pub fn checkpoint_wal_if_needed(&self) -> Result<(), StorageError> {
        let (_busy, log_frames, checkpointed_frames): (i64, i64, i64) = self
            .conn
            .query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .map_err(backend_err)?;
        if log_frames - checkpointed_frames > WAL_HARD_CHECKPOINT_FRAMES {
            self.checkpoint_wal()?;
        }
        Ok(())
    }

    /// Stages a crash-safe copy of this database at `dest_path` via SQLite's
    /// online backup API. Unlike a raw file copy this includes un-checkpointed
    /// WAL content, and it copies page-by-page so peak memory stays bounded
    /// regardless of database size.
    pub fn backup_to(&self, dest_path: &Path) -> Result<(), StorageError> {
        let mut dest = Connection::open(dest_path).map_err(backend_err)?;
        let backup = rusqlite::backup::Backup::new(&self.conn, &mut dest).map_err(backend_err)?;
        backup
            .run_to_completion(256, std::time::Duration::from_millis(5), None)
            .map_err(backend_err)?;
        Ok(())
    }

    /// Rebuilds the FTS5 symbol index from every current `nodes` row —
    /// call after writing nodes, inside the same bulk-write transaction.
    #[cfg(feature = "fts")]
    pub fn rebuild_fts_index(&self) -> Result<(), StorageError> {
        crate::fts::rebuild(&self.conn)
    }

    /// Backfills a node's `body`/`doc_comment` FTS columns — call after
    /// the node's own `symbol_name`/`signature` row already exists
    /// (written automatically by `upsert_node`), with source-derived
    /// text this crate has no file access to compute itself.
    #[cfg(feature = "fts")]
    pub fn upsert_fts_text(
        &self,
        id: NodeId,
        symbol: &str,
        signature: &str,
        body: &str,
        doc_comment: &str,
    ) -> Result<(), StorageError> {
        crate::fts::upsert_text(
            &self.conn,
            i64::from(id),
            symbol,
            signature,
            body,
            doc_comment,
        )
    }

    pub fn search_symbol_nodes(
        &self,
        match_expr: &str,
        limit: usize,
        visible: Option<&dyn Fn(&Node) -> bool>,
    ) -> Result<Vec<Node>, StorageError> {
        #[cfg(feature = "fts")]
        {
            // Adaptive over-fetch: grow the candidate window until `limit`
            // visible hits are found or the index is exhausted, so a
            // masked-heavy ranking can never underfill the page. Masking
            // stays a query-layer closure — one RBAC guard, no SQL copy.
            let mut factor = 4usize;
            loop {
                let candidate_limit = limit.saturating_mul(factor).max(limit);
                let mut nodes = crate::fts::search_nodes(&self.conn, match_expr, candidate_limit)?;
                // Exhaustion is judged on the unfiltered count: a filtered
                // `nodes.len()` reflects masking, not index depth.
                let raw_count = nodes.len();
                if let Some(visible) = visible {
                    nodes.retain(visible);
                }
                let exhausted = raw_count < candidate_limit;
                if nodes.len() >= limit || exhausted || factor >= 256 {
                    nodes.truncate(limit);
                    return Ok(nodes);
                }
                factor = factor.saturating_mul(4);
            }
        }
        #[cfg(not(feature = "fts"))]
        {
            let _ = (match_expr, limit, visible);
            Err(StorageError::Backend(
                "this storage backend does not support symbol search".to_string(),
            ))
        }
    }

    /// Bounded, case-insensitive literal-substring scan over `symbol`/
    /// `signature`/`path`, pushed into SQLite rather than materializing
    /// every node into process memory — `weave search`'s FTS-miss fallback
    /// calls this instead of `all_nodes()` (Core Invariant 4: a no-hit query
    /// must not be the worst-case memory path). Same adaptive-oversample
    /// loop as `search_symbol_nodes`, bounded by `candidate_limit`, never
    /// the whole table.
    pub fn search_nodes_literal(
        &self,
        query_lower: &str,
        limit: usize,
        visible: Option<&dyn Fn(&Node) -> bool>,
    ) -> Result<Vec<Node>, StorageError> {
        let escaped = query_lower
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("%{escaped}%");
        let mut factor = 4usize;
        loop {
            let candidate_limit = limit.saturating_mul(factor).max(limit);
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT id, repo_id, path, symbol, kind, line_start, line_end, signature
                     FROM nodes
                     WHERE lower(symbol) LIKE ?1 ESCAPE '\\'
                        OR lower(signature) LIKE ?1 ESCAPE '\\'
                        OR lower(path) LIKE ?1 ESCAPE '\\'
                     ORDER BY id
                     LIMIT ?2",
                )
                .map_err(backend_err)?;
            let rows = stmt
                .query_map(params![pattern, candidate_limit as i64], row_to_node)
                .map_err(backend_err)?;
            let mut nodes = rows
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(backend_err)?;
            let raw_count = nodes.len();
            if let Some(visible) = visible {
                nodes.retain(visible);
            }
            let exhausted = raw_count < candidate_limit;
            if nodes.len() >= limit || exhausted || factor >= 256 {
                nodes.truncate(limit);
                return Ok(nodes);
            }
            factor = factor.saturating_mul(4);
        }
    }

    /// Persists one `weave pr-review` run (`pr_review_runs`, unconditional
    /// table — V12). History only: never consulted by scoring itself, so a
    /// write failure here must not fail the review it's recording.
    /// Findings/waived ids are stored as opaque JSON text, not normalized
    /// rows — this is a read-mostly audit log, not a queried index.
    pub fn record_pr_review_run(
        &self,
        base: &str,
        head: &str,
        risk: &str,
        findings_json: &str,
        waived_ids_json: &str,
        reason: Option<&str>,
    ) -> Result<(), StorageError> {
        self.conn
            .execute(
                "INSERT INTO pr_review_runs
                    (base, head, risk, findings_json, waived_ids_json, reason, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, strftime('%s', 'now'))",
                params![base, head, risk, findings_json, waived_ids_json, reason],
            )
            .map_err(backend_err)?;
        Ok(())
    }

    /// Past `weave pr-review` runs, newest first, bounded by `limit` —
    /// read-only, never touched by scoring.
    pub fn list_pr_review_runs(
        &self,
        limit: usize,
    ) -> Result<Vec<PrReviewRunRecord>, StorageError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT base, head, risk, findings_json, waived_ids_json, reason, created_at
                 FROM pr_review_runs ORDER BY created_at DESC, id DESC LIMIT ?1",
            )
            .map_err(backend_err)?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(PrReviewRunRecord {
                    base: row.get(0)?,
                    head: row.get(1)?,
                    risk: row.get(2)?,
                    findings_json: row.get(3)?,
                    waived_ids_json: row.get(4)?,
                    reason: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })
            .map_err(backend_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(backend_err)
    }

    /// Rebuilds the `vec_chunks` semantic index
    /// from `chunks` — `(node_id, chunk_text)` pairs the caller already
    /// built from source file spans; this crate owns no file I/O.
    #[cfg(feature = "vector")]
    pub fn rebuild_vector_index(
        &self,
        embedder: &dyn weave_graph_core::embedding::EmbeddingProvider,
        chunks: &[(NodeId, String)],
    ) -> Result<(), StorageError> {
        crate::vector::rebuild(&self.conn, embedder, chunks)
    }

    /// Rebuilds vectors without retaining every source chunk in memory.
    #[cfg(feature = "vector")]
    pub fn rebuild_vector_index_streaming(
        &self,
        embedder: &dyn weave_graph_core::embedding::EmbeddingProvider,
        produce: impl FnOnce(
            &mut dyn FnMut(NodeId, &str) -> Result<(), StorageError>,
        ) -> Result<(), StorageError>,
    ) -> Result<(), StorageError> {
        crate::vector::rebuild_streaming(&self.conn, embedder, produce)
    }

    #[cfg(feature = "vector")]
    pub fn upsert_vector_index_streaming(
        &self,
        embedder: &dyn weave_graph_core::embedding::EmbeddingProvider,
        produce: impl FnOnce(
            &mut dyn FnMut(NodeId, &str) -> Result<(), StorageError>,
        ) -> Result<(), StorageError>,
    ) -> Result<(), StorageError> {
        crate::vector::upsert_streaming(&self.conn, embedder, produce)
    }

    /// Deletes vector rows for paths that must not leave the repository.
    #[cfg(feature = "vector")]
    pub fn purge_vector_paths(&self, excluded_paths: &[String]) -> Result<u64, StorageError> {
        crate::vector::purge_excluded_paths(&self.conn, excluded_paths)
    }

    /// Visits nodes grouped by path so a caller can retain one source file.
    #[cfg(any(feature = "vector", feature = "fts"))]
    pub fn for_each_node_by_path(
        &self,
        f: &mut dyn FnMut(Node) -> Result<(), StorageError>,
    ) -> Result<(), StorageError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, repo_id, path, symbol, kind, line_start, line_end, signature \
                 FROM nodes ORDER BY path, line_start, id",
            )
            .map_err(backend_err)?;
        let mut rows = stmt.query([]).map_err(backend_err)?;
        while let Some(row) = rows.next().map_err(backend_err)? {
            f(row_to_node(row).map_err(backend_err)?)?;
        }
        Ok(())
    }

    #[cfg(any(feature = "vector", feature = "fts"))]
    pub fn for_each_node_in_paths(
        &self,
        paths: &[String],
        f: &mut dyn FnMut(Node) -> Result<(), StorageError>,
    ) -> Result<(), StorageError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, repo_id, path, symbol, kind, line_start, line_end, signature \
                 FROM nodes WHERE path = ?1 ORDER BY line_start, id",
            )
            .map_err(backend_err)?;
        for path in paths {
            let mut rows = stmt.query(params![path]).map_err(backend_err)?;
            while let Some(row) = rows.next().map_err(backend_err)? {
                f(row_to_node(row).map_err(backend_err)?)?;
            }
        }
        Ok(())
    }

    /// Records (or replaces) one doc link, optionally carrying a
    /// provider-signed `Provenance` record. The CLI
    /// never calls this with a record — a host application wires the
    /// real `ProvenanceProvider`; unsigned links stay renderable as
    /// plain edges without provenance.
    #[cfg(feature = "provenance")]
    pub fn upsert_doc_link(
        &mut self,
        doc_id: NodeId,
        section: &str,
        target_node_id: NodeId,
        kind: &str,
        provenance: Option<&weave_graph_core::provenance::Provenance>,
    ) -> Result<(), StorageError> {
        crate::doc_provenance::upsert_doc_link(
            &mut self.conn,
            doc_id,
            section,
            target_node_id,
            kind,
            provenance,
        )
    }

    /// Every doc link whose provenance columns are populated, in `id`
    /// order — the read side `weave report`/`weave export` render from.
    #[cfg(feature = "provenance")]
    pub fn doc_links_with_provenance(
        &self,
    ) -> Result<Vec<crate::doc_provenance::DocLinkProvenance>, StorageError> {
        crate::doc_provenance::doc_links_with_provenance(&self.conn)
    }
}

fn row_to_node(row: &rusqlite::Row) -> rusqlite::Result<Node> {
    Ok(Node {
        id: row.get::<_, i64>(0)? as NodeId,
        repo_id: row.get(1)?,
        path: row.get(2)?,
        symbol: row.get(3)?,
        kind: row.get(4)?,
        line_start: row.get::<_, i64>(5)? as u32,
        line_end: row.get::<_, i64>(6)? as u32,
        signature: row.get(7)?,
    })
}

const EDGE_COLUMNS: &str = "id, source_id, target_id, kind, weight, extractor, resolution_kind";

fn row_to_edge(row: &rusqlite::Row) -> rusqlite::Result<Edge> {
    Ok(Edge {
        id: row.get::<_, i64>(0)? as EdgeId,
        source_id: row.get::<_, i64>(1)? as NodeId,
        target_id: row.get::<_, i64>(2)? as NodeId,
        kind: row.get(3)?,
        weight: row.get(4)?,
        extractor: row.get(5)?,
        resolution_kind: row.get(6)?,
    })
}

const NOTE_COLUMNS: &str = "id, target_node_id, moniker, kind, tier, author, content, \
     content_hash, stale, expires_at, created_at";

fn note_from_row(row: &rusqlite::Row) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        target_node_id: row.get::<_, Option<i64>>(1)?.map(|v| v as NodeId),
        moniker: row.get(2)?,
        kind: row.get(3)?,
        tier: NoteTier::parse(&row.get::<_, String>(4)?),
        author: row.get(5)?,
        content: row.get(6)?,
        content_hash: row.get(7)?,
        stale: row.get::<_, i64>(8)? != 0,
        expires_at: row.get(9)?,
        created_at: row.get(10)?,
    })
}

const TRACE_SPAN_COLUMNS: &str = "trace_id, span_id, parent_span_id, service, name, symbol, \
     path, start_us, duration_us, status_code";

fn trace_span_from_row(row: &rusqlite::Row) -> rusqlite::Result<TraceSpan> {
    Ok(TraceSpan {
        trace_id: row.get(0)?,
        span_id: row.get(1)?,
        parent_span_id: row.get(2)?,
        service: row.get(3)?,
        name: row.get(4)?,
        symbol: row.get(5)?,
        path: row.get(6)?,
        start_us: row.get(7)?,
        duration_us: row.get(8)?,
        status_code: row.get(9)?,
    })
}

impl Storage for SqliteStorage {
    fn get_node(&self, id: NodeId) -> Result<Option<Node>, StorageError> {
        self.conn
            .query_row(
                "SELECT id, repo_id, path, symbol, kind, line_start, line_end, signature
                 FROM nodes WHERE id = ?1",
                params![id],
                row_to_node,
            )
            .optional()
            .map_err(backend_err)
    }

    fn get_edges(&self, node_id: NodeId) -> Result<Vec<Edge>, StorageError> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {EDGE_COLUMNS} FROM edges WHERE source_id = ?1"
            ))
            .map_err(backend_err)?;
        let rows = stmt
            .query_map(params![node_id], row_to_edge)
            .map_err(backend_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(backend_err)
    }

    fn get_callers(&self, node_id: NodeId) -> Result<Vec<Edge>, StorageError> {
        // idx_edges_target (V2 migration) makes this O(k) not O(E).
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {EDGE_COLUMNS} FROM edges WHERE target_id = ?1"
            ))
            .map_err(backend_err)?;
        let rows = stmt
            .query_map(params![node_id], row_to_edge)
            .map_err(backend_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(backend_err)
    }

    fn all_nodes(&self) -> Result<Vec<Node>, StorageError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, repo_id, path, symbol, kind, line_start, line_end, signature FROM nodes ORDER BY id")
            .map_err(backend_err)?;
        let rows = stmt.query_map([], row_to_node).map_err(backend_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(backend_err)
    }

    /// A direct indexed-scan-free `LIMIT 1` lookup — no `symbol`-only
    /// index exists yet (the natural-key index has `symbol` third, not
    /// leading, so it doesn't serve this query), but this still avoids
    /// the Rust-side `Vec<Node>` allocation `all_nodes()` needs for every
    /// non-matching row, which is what actually drove the measured
    /// PERF-G16 RSS cost. A dedicated `symbol` index would additionally
    /// help latency at very large graphs — not added here, tracked as a
    /// follow-up rather than bundled into this fix.
    fn get_node_by_symbol(&self, symbol: &str) -> Result<Option<Node>, StorageError> {
        self.conn
            .query_row(
                "SELECT id, repo_id, path, symbol, kind, line_start, line_end, signature \
                 FROM nodes WHERE symbol = ?1 LIMIT 1",
                params![symbol],
                row_to_node,
            )
            .optional()
            .map_err(backend_err)
    }

    fn all_edges(&self) -> Result<Vec<Edge>, StorageError> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {EDGE_COLUMNS} FROM edges ORDER BY source_id, target_id"
            ))
            .map_err(backend_err)?;
        let rows = stmt.query_map([], row_to_edge).map_err(backend_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(backend_err)
    }

    fn edge_count(&self) -> Result<usize, StorageError> {
        self.conn
            .query_row("SELECT COUNT(*) FROM edges", [], |row| row.get::<_, i64>(0))
            .map(|count| count as usize)
            .map_err(backend_err)
    }

    fn node_count(&self) -> Result<usize, StorageError> {
        self.conn
            .query_row("SELECT COUNT(*) FROM nodes", [], |row| row.get::<_, i64>(0))
            .map(|count| count as usize)
            .map_err(backend_err)
    }

    fn for_each_node(&self, f: &mut dyn FnMut(Node)) -> Result<(), StorageError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, repo_id, path, symbol, kind, line_start, line_end, signature FROM nodes ORDER BY id")
            .map_err(backend_err)?;
        let mut rows = stmt.query([]).map_err(backend_err)?;
        while let Some(row) = rows.next().map_err(backend_err)? {
            f(row_to_node(row).map_err(backend_err)?);
        }
        Ok(())
    }

    fn for_each_edge(&self, f: &mut dyn FnMut(Edge)) -> Result<(), StorageError> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {EDGE_COLUMNS} FROM edges ORDER BY source_id, target_id"
            ))
            .map_err(backend_err)?;
        let mut rows = stmt.query([]).map_err(backend_err)?;
        while let Some(row) = rows.next().map_err(backend_err)? {
            f(row_to_edge(row).map_err(backend_err)?);
        }
        Ok(())
    }

    fn upsert_node(&mut self, node: &Node) -> Result<NodeId, StorageError> {
        self.upsert_nodes(std::slice::from_ref(node))
            .map(|ids| ids[0])
    }

    fn upsert_edge(&mut self, edge: &Edge) -> Result<u32, StorageError> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "INSERT INTO edges (source_id, target_id, kind, weight, extractor, resolution_kind)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(source_id, target_id, kind) DO UPDATE SET
                    weight = excluded.weight,
                    extractor = excluded.extractor,
                    resolution_kind = excluded.resolution_kind
                 RETURNING id",
            )
            .map_err(backend_err)?;

        stmt.query_row(
            params![
                edge.source_id,
                edge.target_id,
                edge.kind,
                edge.weight,
                edge.extractor,
                edge.resolution_kind
            ],
            |row| row.get::<_, i64>(0),
        )
        .map(|id| id as EdgeId)
        .map_err(backend_err)
    }

    fn query_path(&self, from: NodeId, to: NodeId) -> Result<Option<Vec<NodeId>>, StorageError> {
        if from == to {
            return Ok(Some(vec![from]));
        }
        let mut predecessor: HashMap<NodeId, NodeId> = HashMap::new();
        predecessor.insert(from, from);
        let mut queue = VecDeque::from([from]);

        while let Some(current) = queue.pop_front() {
            for edge in self.get_edges(current)? {
                if predecessor.contains_key(&edge.target_id) {
                    continue;
                }
                predecessor.insert(edge.target_id, current);
                if edge.target_id == to {
                    let mut path = vec![to];
                    let mut cur = current;
                    while cur != from {
                        path.push(cur);
                        cur = predecessor[&cur];
                    }
                    path.push(from);
                    path.reverse();
                    return Ok(Some(path));
                }
                queue.push_back(edge.target_id);
            }
        }
        Ok(None)
    }

    fn schema_version(&self) -> Result<u32, StorageError> {
        schema_version(&self.conn)
    }

    fn purge_file_edges(&mut self, repo_id: &str, path: &str) -> Result<u64, StorageError> {
        // Bidirectional purge required by Core Invariant 3.
        // Outbound-only delete leaves orphaned inbound edges from other files.
        let rows = self
            .conn
            .execute(
                "DELETE FROM edges
                  WHERE source_id IN (SELECT id FROM nodes WHERE repo_id = ?1 AND path = ?2)
                     OR target_id IN (SELECT id FROM nodes WHERE repo_id = ?1 AND path = ?2)",
                params![repo_id, path],
            )
            .map_err(backend_err)?;
        Ok(rows as u64)
    }

    fn purge_file_nodes(&mut self, repo_id: &str, path: &str) -> Result<u64, StorageError> {
        #[cfg(feature = "fts")]
        crate::fts::purge_path(&self.conn, repo_id, path)?;
        let rows = self
            .conn
            .execute(
                "DELETE FROM nodes WHERE repo_id = ?1 AND path = ?2",
                params![repo_id, path],
            )
            .map_err(backend_err)?;
        Ok(rows as u64)
    }

    fn upsert_unresolved_refs(
        &mut self,
        repo_id: &str,
        path: &str,
        refs: &[String],
    ) -> Result<(), StorageError> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "INSERT INTO unresolved_refs (repo_id, path, short_name) VALUES (?1, ?2, ?3)",
            )
            .map_err(backend_err)?;
        for r in refs {
            stmt.execute(params![repo_id, path, r])
                .map_err(backend_err)?;
        }
        Ok(())
    }

    fn purge_file_unresolved_refs(
        &mut self,
        repo_id: &str,
        path: &str,
    ) -> Result<u64, StorageError> {
        let rows = self
            .conn
            .execute(
                "DELETE FROM unresolved_refs WHERE repo_id = ?1 AND path = ?2",
                params![repo_id, path],
            )
            .map_err(backend_err)?;
        Ok(rows as u64)
    }

    fn get_files_with_unresolved_refs(
        &self,
        repo_id: &str,
        short_name: &str,
    ) -> Result<Vec<String>, StorageError> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT path FROM unresolved_refs WHERE repo_id = ?1 AND short_name = ?2",
            )
            .map_err(backend_err)?;
        let paths = stmt
            .query_map(params![repo_id, short_name], |row| row.get(0))
            .map_err(backend_err)?
            .collect::<Result<Vec<String>, _>>()
            .map_err(backend_err)?;
        Ok(paths)
    }

    fn get_unresolved_refs_for_path(
        &self,
        repo_id: &str,
        path: &str,
    ) -> Result<Vec<String>, StorageError> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT short_name FROM unresolved_refs WHERE repo_id = ?1 AND path = ?2",
            )
            .map_err(backend_err)?;
        let names = stmt
            .query_map(params![repo_id, path], |row| row.get(0))
            .map_err(backend_err)?
            .collect::<Result<Vec<String>, _>>()
            .map_err(backend_err)?;
        Ok(names)
    }

    fn pin_note(&self, note: &Note) -> Result<i64, StorageError> {
        self.conn
            .query_row(
                "INSERT INTO notes (target_node_id, moniker, kind, tier, author, content, \
                 content_hash, stale, expires_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 RETURNING id",
                params![
                    note.target_node_id.map(|v| v as i64),
                    note.moniker,
                    note.kind,
                    note.tier.as_str(),
                    note.author,
                    note.content,
                    note.content_hash,
                    note.stale as i64,
                    note.expires_at,
                    note.created_at,
                ],
                |row| row.get(0),
            )
            .map_err(backend_err)
    }

    fn all_notes(&self) -> Result<Vec<Note>, StorageError> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {NOTE_COLUMNS} FROM notes ORDER BY created_at, id"
            ))
            .map_err(backend_err)?;
        let rows = stmt.query_map([], note_from_row).map_err(backend_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(backend_err)
    }

    fn recall_notes(&self, now: i64) -> Result<Vec<Note>, StorageError> {
        // Read-time TTL filter, not a background sweep.
        // Orphaned notes are included — reported, never silently dropped.
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {NOTE_COLUMNS} FROM notes
                 WHERE tier = 'crystallized' OR expires_at > ?1
                 ORDER BY created_at DESC, id"
            ))
            .map_err(backend_err)?;
        let rows = stmt
            .query_map(params![now], note_from_row)
            .map_err(backend_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(backend_err)
    }

    fn reattach_note(
        &self,
        id: i64,
        target_node_id: Option<NodeId>,
        stale: bool,
    ) -> Result<(), StorageError> {
        self.conn
            .execute(
                "UPDATE notes SET target_node_id = ?1, stale = ?2 WHERE id = ?3",
                params![target_node_id.map(|v| v as i64), stale as i64, id],
            )
            .map_err(backend_err)?;
        Ok(())
    }

    fn delete_expired_notes(&self, now: i64) -> Result<u64, StorageError> {
        let rows = self
            .conn
            .execute(
                "DELETE FROM notes WHERE tier = 'ephemeral' AND expires_at <= ?1",
                params![now],
            )
            .map_err(backend_err)?;
        Ok(rows as u64)
    }

    fn upsert_trace_span(&self, span: &TraceSpan) -> Result<(), StorageError> {
        self.conn
            .execute(
                "INSERT INTO trace_spans (trace_id, span_id, parent_span_id, service, name, \
                 symbol, path, start_us, duration_us, status_code)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(trace_id, span_id) DO UPDATE SET
                     parent_span_id = excluded.parent_span_id,
                     service = excluded.service,
                     name = excluded.name,
                     symbol = excluded.symbol,
                     path = excluded.path,
                     start_us = excluded.start_us,
                     duration_us = excluded.duration_us,
                     status_code = excluded.status_code",
                params![
                    span.trace_id,
                    span.span_id,
                    span.parent_span_id,
                    span.service,
                    span.name,
                    span.symbol,
                    span.path,
                    span.start_us,
                    span.duration_us,
                    span.status_code,
                ],
            )
            .map_err(backend_err)?;
        Ok(())
    }

    fn all_trace_spans(&self) -> Result<Vec<TraceSpan>, StorageError> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {TRACE_SPAN_COLUMNS} FROM trace_spans ORDER BY start_us, id"
            ))
            .map_err(backend_err)?;
        let rows = stmt
            .query_map([], trace_span_from_row)
            .map_err(backend_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(backend_err)
    }

    /// Ranked node ids for an FTS5 `MATCH` expression, best match first.
    #[cfg(feature = "fts")]
    fn search_symbols(
        &self,
        match_expr: &str,
        limit: usize,
        visible: Option<&dyn Fn(&Node) -> bool>,
    ) -> Result<Vec<NodeId>, StorageError> {
        self.search_symbol_nodes(match_expr, limit, visible)
            .map(|nodes| nodes.into_iter().map(|node| node.id).collect())
    }

    /// Every matching node, no ranking or `LIMIT` — `weave_find_all`'s
    /// exhaustive substrate (P10.4).
    #[cfg(feature = "fts")]
    fn find_all_symbols(&self, pattern: &str) -> Result<Vec<Node>, StorageError> {
        crate::fts::search_nodes_exhaustive(&self.conn, pattern)
    }

    /// Three-stage semantic search: binary ANN oversampled by
    /// `oversample`, reranked against int8 distance, capped at `limit`.
    /// `visible` (SEC-01), when given, is applied to the reranked
    /// candidates before the `limit` cap — never after — so a masked hit
    /// never displaces a visible one out of the returned set.
    #[cfg(feature = "vector")]
    fn search_vector(
        &self,
        embedder: &dyn weave_graph_core::embedding::EmbeddingProvider,
        query_text: &str,
        limit: usize,
        oversample: usize,
        visible: Option<&dyn Fn(&Node) -> bool>,
    ) -> Result<Vec<NodeId>, StorageError> {
        crate::vector::search(&self.conn, embedder, query_text, limit, oversample, visible)
    }

    /// POL-02: self-KNN over already-embedded chunks, no fresh query text.
    #[cfg(feature = "vector")]
    fn find_similar_node_pairs(
        &self,
        scope_ids: &[NodeId],
        threshold: f32,
        oversample: usize,
    ) -> Result<Vec<(NodeId, NodeId, f32)>, StorageError> {
        crate::vector::find_similar_pairs(&self.conn, scope_ids, threshold, oversample)
    }
}

#[cfg(test)]
mod tests;
