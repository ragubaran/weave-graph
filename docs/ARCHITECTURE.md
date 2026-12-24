# Architecture & Crate Layout

`weave-graph` is a pure-Rust workspace organized around strict crate boundaries, deterministic execution, and compile-time feature isolation.

## Workspace Crates

- **`weave-graph-core`** — Domain types (`Node`, `Edge`), the `Storage` trait (backend-agnostic persistence), and `CsrGraph` (integer-compacted CSR adjacency with `roaring` bitmap traversal). Pure helpers for mapping a `git diff` onto symbols and for reading comment blocks sit here too, as text-only functions. Zero I/O and zero network dependencies; every other crate depends on this one, never the reverse.
- **`weave-graph-parse`** — Tree-sitter grammars and extractors producing `WiringCard` symbols and raw call/structural references. `ProjectIndex` resolves references to edges by short symbol name with deterministic per-repo monikers (`path#qualified.symbol`). 8 core languages (Rust, Python, JavaScript, TypeScript/TSX, Go, Java, C, C++) build unconditionally; the rest are gated behind `lang-extended`, which is on by default — see Release Tiers below.
- **`weave-graph-store-sqlite`** — Default `Storage` implementation (`rusqlite`, bundled SQLite, WAL mode for local writable DBs, non-WAL for read-only snapshots). Includes ordered schema migrations, contentless-delete FTS5 (`symbol_fts`), and optional `sqlite-vec` tables.
- **`weave-graph-store-turso`** — Alternate `Storage` implementation on embedded libSQL (`turso` feature, library-only).
- **`weave-graph-mcp`** — Model Context Protocol server exposing 8 unconditional deterministic tools (`weave_repo_map`, `weave_file_api`, `weave_trace_calls`, `weave_impact_radius`, `weave_working_tree_impact`, `weave_check_freshness`, `weave_explore`, `weave_verify`) plus feature-gated tools (`weave_find_all`, `weave_search_semantic`, `weave_policy_lint`, `weave_pin_note`, `weave_recall_notes`, `weave_hygiene`) over stdio and loopback HTTP.
- **`weave-graph-cli`** — Main `weave` executable binary, query engine, indexing pipeline (`edges.spill` single-pass spill + parallel Rayon parsing), PR blast-radius (`weave blast`), and optional feature modules (`docs`, `federation`, `notes`, `watch`, `viz`, `slm`, `pr-review`, `hygiene`, `hub`).
- **`weave-graph-hub`** — Dependency-free HTTP/1.1 client for optional self-hosted snapshot sync (`weave sync pull|push`, `hub` feature).
- **`weave-graph-python`** — PyO3 bindings packaged as a separate `pip install`-able wheel (`python` feature); zero dependency from the native `weave` binary.
- **`weave-graph-wasm`** — `wasm-bindgen` CSR query engine (`CsrGraph`, Louvain clustering) compiled to a browser-loadable `cdylib`, for in-browser graph exploration without a server round trip; zero dependency from the native `weave` binary.

The SQLite store is authoritative; `CsrGraph` is a derived read structure rebuilt lazily when graph traversals require it.

---

## Dependency Direction

```mermaid
flowchart LR
    cli[weave-graph-cli] --> mcp[weave-graph-mcp]
    cli --> parse[weave-graph-parse]
    cli --> sqlite[weave-graph-store-sqlite]
    cli -.->|hub feature| hub[weave-graph-hub]
    mcp --> parse
    mcp --> sqlite
    parse --> core[weave-graph-core]
    sqlite --> core
    turso[weave-graph-store-turso] --> core
    mcp --> core
    hub --> core
    python[weave-graph-python] --> sqlite
    python --> core
    wasm[weave-graph-wasm] --> core
```

- `weave-graph-core` depends on no other workspace crate. Backends implement its `Storage` trait and know nothing of each other; the parser never touches storage.
- `weave-graph-cli` is the composition root: it is the only crate that wires parsing, storage and the MCP server together.
- `weave-graph-python`, `weave-graph-wasm` and `weave-graph-store-turso` are leaf consumers; nothing in the native `weave` binary depends on them.

## Indexing Pipeline

`weave index` (`crates/weave-graph-cli/src/index.rs`) never writes into the live database during a full rebuild:

1. Files are discovered and parsed on a bounded Rayon pool into `ParsedFile`s (symbols, raw calls, structural edges, imported names). Every command, and that pool, runs on a thread with a 256 MiB stack, because extractors recurse once per AST level and generated sources nest thousands deep.
2. Nodes are written to `.weave/graph.db.rebuild` (`nodes_ms`) while each file's unresolved call sites spill to `edges.spill`; `ProjectIndex` is built from the node set (`project_index_ms`).
3. The spill is replayed once to resolve names into `CALLS_EXACT`, `CALLS_DYNAMIC` or `AMBIGUOUS_HEURISTIC` edges (`edges_ms`), without re-parsing. Secondary indexes are recreated (`recreate_indexes_ms`).
4. Feature-gated stages run next (`optional_ms`: Markdown docs, note and trace carry-over, vector chunks, FTS text); then the WAL is checkpointed, the file optionally compacted (`WEAVE_COMPACT_REBUILD=1`, `compact_ms`), and `promote_rebuild` renames it over `graph.db`. `promote_ms` covers the checkpoint, compaction and rename together.

An incremental reindex purges a file's edges in both directions (`Storage::purge_file_edges`) before re-inserting, so a re-parsed file can never leave an edge pointing at a node that no longer exists. `WEAVE_INDEX_TIMINGS=1` prints every stage above.

## Where the Core Invariants Are Enforced

| Invariant | Enforced in | Checked by |
| :--- | :--- | :--- |
| Bidirectional edge integrity | `Storage::purge_file_edges` (`weave-graph-core`), SQLite implementation in `weave-graph-store-sqlite` | `reindex_one_of_two_mutually_referencing_files_leaves_zero_dangling_edges` (`tests/incremental_reindex.rs`) |
| Crash-resilient rebuilds | `promote_rebuild` and `Storage::open_rebuild` | `failed_incremental_promotion_preserves_the_active_graph`, `stale_rebuild_files_are_removed_before_both_reindex_paths` (`index/tests.rs`) |
| Loopback-only MCP | `validate_loopback_bind` (`weave-graph-mcp/src/transport.rs`) | `validate_loopback_bind_*` (`transport/tests.rs`) |
| Resource envelope | bounded parse chunks and worker count (`resource_budget.rs`) | `scripts/verify_envelope.sh`, `scripts/pipeline_rss.sh` |
| Feature isolation | per-feature Cargo gates | `scripts/feature_isolation.sh` (CI) |
| Line coverage ≥ 90% per crate | — | `scripts/per_crate_coverage.sh`, CI per-crate gate |

## Extension Points

- **A language**: add a `Language` variant (`from_path` and `grammar`) in `weave-graph-parse/src/language.rs`; hand-write `extract/<lang>.rs` or route it through the generic `query_vm` extractor; gate any new grammar crate under `lang-extended` in `weave-graph-parse/Cargo.toml`; add a fixture and test.
- **An MCP tool**: add a `ToolDefinition` and its dispatch arm in `weave-graph-mcp/src/handler.rs`, behind the owning feature's `cfg`; update the unconditional-tool count in [mcp-integration.md](product/mcp-integration.md).
- **A storage backend**: implement `weave_graph_core::Storage` (`weave-graph-store-turso` is the second implementation).
- **A CLI command**: add a variant to `Commands`. Almost all of the clap enum is unconditional by design (`Viz` is the exception); gate the dispatch arm and answer with `feature_not_compiled` when the feature is absent, so `weave --help` lists every command.

---

## Release Tiers & Cargo Features

There are two release tiers, each a prebuilt binary (`.github/workflows/release.yml`): **Standard** (`weave`, built with `--features team`) and **Custom** (`weave-custom`, built with `--features custom`). Both also carry Cargo's `default` feature set (`lang-extended`). `--no-default-features` is a smaller build profile used for the size and memory envelope, not a third tier; an *optional* feature is in neither bundle and layers onto either tier from source.

| Feature | Tier | Default / Optional | Flag | Summary |
| :--- | :--- | :--- | :--- | :--- |
| Core Engine | Standard, Custom | **Default** | always compiled | 8-language Tree-sitter AST indexing, SQLite store, CSR graph, `weave query`, `weave blast`, `weave import-scip`, loopback MCP |
| `lang-extended` | Standard, Custom | **Default** | `--no-default-features` to drop | 21 further Tree-sitter grammars (C#, Kotlin, Swift, Scala, Zig, Ruby, PHP, Bash, PowerShell, Lua, HTML, CSS, R, Elixir, Haskell, Dart, SQL, and the JSON, YAML, TOML and properties data formats) behind 38 non-core `Language` variants, plus the query-based extractor for them; dropping it gives the smaller 8-language build |
| `docs` | Standard, Custom | **Default** (`team`) | `--features docs` | Markdown/Obsidian wikilinks, backtick rationales, `.canvas` export |
| `federation` | Standard, Custom | **Default** (`team`) | `--features federation` | Multi-repo subgraph composition, contract hashing, Tarjan SCC checks, `weave verify` |
| `fts` | Standard, Custom | **Default** (`team`) | `--features fts` | BM25 lexical search (`weave search`), `weave_find_all` |
| `vector` | Standard, Custom | **Default** (`team`) | `--features vector` | `sqlite-vec` vector retrieval (`weave_search_semantic`) |
| `rbac` | Custom | **Default** (`custom`) | `--features rbac` | Query-layer node masking (`--as`), SCIM 2.0 provisioning, IdP sync |
| `policy-lint` | Custom | **Default** (`custom`) | `--features policy-lint` | YAML architectural boundary rules (`.weave/policy.yaml`), drift analytics |
| `pr-review` | Custom | **Default** (`custom`) | `--features pr-review` | Deterministic risk-scored PR review (`weave pr-review`), waivers, JSON/HTML, history |
| `hub` / `hub-provenance` | Custom | **Default** (`custom`) | `--features hub` | Self-hosted snapshot sync (`weave sync`) + HMAC/Ed25519 signing |
| `provenance` | Custom | **Default** (`custom`) | `--features provenance` | Snapshot and note provenance primitives |
| `otel` | Custom | **Default** (`custom`) | `--features otel` | OTLP JSON trace import (`weave traces`) and graph overlays |
| `hygiene` | Standard, Custom | **Optional** | `--features hygiene` | AST + 40-dim SimHash code hygiene scorer (`weave hygiene`, `weave_hygiene`) |
| `vector-bge` | Standard, Custom | **Optional** | `--features vector-bge` | Offline `BAAI/bge-small-en-v1.5` embeddings for `vector` (`[vector] provider = "bge"`, `weave vector pull-bge-model`/`status`/`doctor`) |
| `notes` | Standard, Custom | **Optional** | `--features notes` | Pinned notes (`weave_pin_note`, `weave_recall_notes`) |
| `watch` | Standard, Custom | **Default** (`team`) | `--features watch` | Background file watcher |
| `viz` | Standard, Custom | **Default** (`team`) | `--features viz` | `weave viz` browser graph viewer |
| `slm` | Standard, Custom | **Optional** | `--features slm` | Local SLM intent router (`weave ask`, `weave slm`, `weave journal`) |
| `framework-routes` | Standard, Custom | **Default** on Custom, **Optional** on Standard | `--features framework-routes` | `route` nodes and handler edges for Flask (Python), Spring Boot (Java), Axum (Rust), and Gin (Go) |
| `http-compression` | Standard, Custom | **Optional** | `--features http-compression` | gzip negotiation on the MCP HTTP transport |
| `github-auth` | Custom | **Optional** | `--features github-auth` | GitHub identity lookup for `rbac` actor resolution; implies `rbac`, so it is not a clean add-on to a Standard build |

Optional features are in neither bundle; they layer onto either tier, e.g. `--features team,notes` or `--features custom,slm`. The per-feature availability, including the cases above that differ, is in [features.md](product/features.md).

Convenience bundles in `crates/weave-graph-cli/Cargo.toml`:
- `team = ["docs", "federation", "fts", "vector", "viz", "watch"]` (`weave` release binary)
- `custom = ["team", "hub", "hub-provenance", "provenance", "rbac", "otel", "policy-lint", "fts", "vector", "pr-review", "framework-routes"]` (`weave-custom` release binary)

---

## Local Verification & Coverage Gates

Run the workspace pre-commit check (mirrors CI):

```bash
cargo fmt --check && \
cargo clippy --workspace --all-targets -- -D warnings && \
cargo test --workspace && \
cargo llvm-cov --workspace --fail-under-lines 90
```

Per-crate `>= 90%` all-feature coverage gate:

```bash
cargo llvm-cov --workspace --all-features --exclude weave-graph-python --fail-under-lines 90
```

See [AGENTS.md](../AGENTS.md) for the non-negotiable engineering invariants and [docs/product/](product/README.md) for end-user guides.
