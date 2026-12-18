# Architecture & Crate Layout

`weave-graph` is a pure-Rust workspace organized around strict crate boundaries, deterministic execution, and compile-time feature isolation.

## Workspace Crates

- **`weave-graph-core`** — Domain types (`Node`, `Edge`), the `Storage` trait (backend-agnostic persistence), and `CsrGraph` (integer-compacted CSR adjacency with `roaring` bitmap traversal). Pure helpers for mapping a `git diff` onto symbols and for reading comment blocks sit here too, as text-only functions. Zero I/O and zero network dependencies; every other crate depends on this one, never the reverse.
- **`weave-graph-parse`** — Tree-sitter grammars and extractors producing `WiringCard` symbols and raw call/structural references. `ProjectIndex` resolves references to edges by short symbol name with deterministic per-repo monikers (`path#qualified.symbol`).
- **`weave-graph-store-sqlite`** — Default `Storage` implementation (`rusqlite`, bundled SQLite, WAL mode for local writable DBs, non-WAL for read-only snapshots). Includes ordered schema migrations, contentless-delete FTS5 (`symbol_fts`), and optional `sqlite-vec` tables.
- **`weave-graph-store-turso`** — Alternate `Storage` implementation on embedded libSQL (`turso` feature, library-only).
- **`weave-graph-mcp`** — Model Context Protocol server exposing 8 unconditional deterministic tools (`weave_repo_map`, `weave_file_api`, `weave_trace_calls`, `weave_impact_radius`, `weave_working_tree_impact`, `weave_check_freshness`, `weave_explore`, `weave_verify`) plus feature-gated tools (`weave_find_all`, `weave_search_semantic`, `weave_policy_lint`, `weave_pin_note`, `weave_recall_notes`, `weave_hygiene`) over stdio and loopback HTTP.
- **`weave-graph-cli`** — Main `weave` executable binary, query engine, indexing pipeline (`edges.spill` single-pass spill + parallel Rayon parsing), PR blast-radius (`weave blast`), and optional feature modules (`docs`, `federation`, `notes`, `watch`, `viz`, `slm`, `pr-review`, `hygiene`, `hub`).
- **`weave-graph-hub`** — Dependency-free HTTP/1.1 client for optional self-hosted snapshot sync (`weave sync pull|push`, `hub` feature).
- **`weave-graph-python`** — PyO3 bindings packaged as a separate `pip install`-able wheel (`python` feature); zero dependency from the native `weave` binary.

The SQLite store is authoritative; `CsrGraph` is a derived read structure rebuilt lazily when graph traversals require it.

---

## Build Tiers & Cargo Features

| Feature | Tier | Default / Optional | Flag | Summary |
| :--- | :--- | :--- | :--- | :--- |
| Core Engine | Both | **Default** | `--no-default-features` | Core-language Tree-sitter AST indexing, SQLite store, CSR graph, `weave query`, `weave blast`, `weave import-scip`, loopback MCP |
| `docs` | Standard + Custom | **Default** (`team`) | `--features docs` | Markdown/Obsidian wikilinks, backtick rationales, `.canvas` export |
| `federation` | Standard + Custom | **Default** (`team`) | `--features federation` | Multi-repo subgraph composition, contract hashing, Tarjan SCC checks, `weave verify` |
| `fts` | Standard + Custom | **Default** (`team`) | `--features fts` | BM25 lexical search (`weave search`), `weave_find_all` |
| `vector` | Standard + Custom | **Default** (`team`) | `--features vector` | `sqlite-vec` vector retrieval (`weave_search_semantic`) |
| `rbac` | Custom | **Default** (`custom`) | `--features rbac` | Query-layer node masking (`--as`), SCIM 2.0 provisioning, IdP sync |
| `policy-lint` | Custom | **Default** (`custom`) | `--features policy-lint` | YAML architectural boundary rules (`.weave/policy.yaml`), drift analytics |
| `pr-review` | Custom | **Default** (`custom`) | `--features pr-review` | Deterministic risk-scored PR review (`weave pr-review`), waivers, JSON/HTML, history |
| `hub` / `hub-provenance` | Custom | **Default** (`custom`) | `--features hub` | Self-hosted snapshot sync (`weave sync`) + HMAC/Ed25519 signing |
| `provenance` | Custom | **Default** (`custom`) | `--features provenance` | Snapshot and note provenance primitives |
| `otel` | Custom | **Default** (`custom`) | `--features otel` | OTLP JSON trace import (`weave traces`) and graph overlays |
| `hygiene` | Standalone | **Optional** | `--features hygiene` | AST + 40-dim SimHash code hygiene scorer (`weave hygiene`, `weave_hygiene`) |
| `notes` / `watch` / `viz` / `slm` | Standalone | **Optional** | `--features <name>` | Pinned notes, file watcher, HTML visualizer, local SLM intent router (`weave ask`) |

Convenience bundles in `crates/weave-graph-cli/Cargo.toml`:
- `team = ["docs", "federation", "fts", "vector"]` (`weave` release binary)
- `custom = ["team", "hub", "hub-provenance", "provenance", "rbac", "otel", "policy-lint", "fts", "vector", "pr-review"]` (`weave-custom` release binary)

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
