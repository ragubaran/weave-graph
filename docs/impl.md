# Weave Graph (`weave`): Engineering Roadmap & Milestone Delivery Tracker

> **Document Role**: Engineering Roadmap & Release Gate Tracker (Product Management)  
> **Production Release Baseline**: [`v1.0.2`](https://github.com/ragubaran/weave-graph/releases/tag/v1.0.2) (12 cross-platform binary archives + `SHA256SUMS.txt`, signed build provenance + Sigstore `cosign` signature per archive; prior release [`v1.0.1`](https://github.com/ragubaran/weave-graph/releases/tag/v1.0.1))  
> **Business & Functional Specification**: [`docs/plan.md`](plan.md) (synchronized 1-to-1 across Phases 1–19)  
> **Empirical Performance & Profiling Report**: [`docs/performancev1.md`](performancev1.md) · **Issue & Deferred Register**: [`docs/issues.md`](issues.md)

---

## Executive Portfolio Delivery Summary (`Phases 1–19`)

| Phase | Roadmap Workstream | Milestones | Target Build Tier | Release Exit Gate | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Phase 1** | Core Engine & Developer Experience | `M1.0–M1.9` | Standard, Custom | `<15 MiB` binary, bidirectional edge purge, atomic staged rebuild, loopback MCP | ✅ **Done** (`v1.0.0`) |
| **Phase 2** | Multi-Asset Knowledge & Ecosystem Federation | `M2.0–M2.17` | `team` + optional add-ons | Obsidian wikilinks/canvas, multi-repo contracts, `weave blast`, git hooks, `notes`/`watch`/`viz`/`slm`/`python`/`hub` | ✅ **Done** (`v1.0.0` / `v1.0.1`) |
| **Phase 3** | Self-Hosted Enterprise Governance | `M3.0–M3.10` | `custom` (`weave-custom`) | Query-layer RBAC + SCIM 2.0, `policy-lint`, `otel`, signed `hub-provenance`, `fts`/`vector`, waivers | ✅ **Done** (`v1.0.1`) |
| **Phase 4** | Developer Performance, Review Evidence & CI Gates | `P4-A..P4-H` | Standard, Custom (`fts`; `http-compression` add-on) | `57 MiB <= 80 MiB` 500k RSS, `edges.spill`, `MAX_HEURISTIC_CANDIDATES=16`, lazy MCP CSR, `vector.allow_mock` gate | ✅ **Done** (`v1.0.1`) |
| **Phase 5** | Generative Local Assistant & Vision Ingestion | `P5.1–P5.2` | `slm` (generative worker) | Explicit-only local Q&A worker & RBAC prompt guard (builds on M2.4 router); vision ingestion deferred | ⏸️ **Held** (Product Decision) |
| **Phase 6** | CLI Turso Backend Selector | `P6.1` | `turso` (library-only today) | CLI backend selector deferred until Turso ships a full-feature release and gains adoption (pending libSQL write parity and dual-`sqlite3.c` symbol isolation) | ⏸️ **Deferred** (Turso Full-Feature Release) |
| **Phase 7** | Search Precision & Storage Tuning | `M7.1–M7.11` | Standard, Custom (`fts`) | Contentless-delete FTS5 (`content=''`, `contentless_delete=1`), fuzzy resolver, WAL checkpoint valve, grep fallback | ✅ **Done** (`v1.0.1`) |
| **Phase 8** | Learned Semantic Embeddings (`bge-small-en-v1.5`) | `P8.1` | `vector-bge` (optional add-on) | Offline checksummed BGE provider (`[vector] provider = "bge"` across CLI & MCP), pull/status CLI, and held-out `Recall@3`/`nDCG@3` quality gate (`weave vector doctor`) verified against real weights | ✅ **Done** (opt-in `vector-bge`) |
| **Phase 9** | Deterministic Verification & Submodule Contracts | `P9.1–P9.5` | `custom` (`federation`, `policy-lint`, `rbac`) | Tri-state `weave verify` & `weave_verify`, `.gitmodules` boundary contracts, `.weave/contracts.yml` | ✅ **Done** (`v1.0.1`) |
| **Phase 10** | Agent Context Efficiency & SCIP Precision Import | `P10.1–P10.9` | Standard, Custom (`fts`; `framework-routes` add-on) | Cgroup v2 budget, `weave_explore`, `weave_check_freshness`, `weave_find_all`, provenance, `weave import-scip` | ✅ **Done** (`v1.0.1`) |
| **Phase 11** | Consolidated Risk-Scored PR Review | `P11.1–P11.11` | `pr-review` (in `weave-custom`) | `weave pr-review` risk header, waivers, stacked branches, multi-lane, JSON/HTML, remote check, SQLite history | ✅ **Done** (`v1.0.1`) |
| **Phase 12** | Extractor-Version-Aware Reindex Invalidation | `P12.1–P12.2` | Standard, Custom | `.weave/extractor_version` check + `.weave/cache/` snapshot invalidation on parser upgrade | ✅ **Done** (`v1.0.1`) |
| **Phase 13** | Tree-Sitter Accuracy & MCP Protocol Conformance | `P13.1–P13.5` | Standard, Custom | `Language::Tsx` grammar, `path:!<prefix>` filter, import provenance, Rust `REFERENCES` edges, MCP version negotiation | ✅ **Done** (`v1.0.1`) |
| **Phase 14** | Core-Aware Multi-Threaded Indexing | `P14.1–P14.4` | Standard, Custom | Randomized arena `StringInterner`, inline `ProjectIndex`, overlapped Rayon/SQLite pipeline, `WEAVE_INDEX_TIMINGS=1` | ✅ **Done** (`v1.0.1`) |
| **Phase 15** | Pluggable Code Hygiene Scorer | `P15.1–P15.4` | `hygiene` (optional add-on) | Zero-dep `AstHygieneAnalyzer` (Tree-sitter + 40-dim SimHash), `weave hygiene`, `weave_hygiene`, `pr-review --hygiene` | ✅ **Done** (`v1.0.1`) |
| **Phase 16** | Long-Tail Language Fallback Tier | `P16.1–P16.3` | Standard, Custom | Deterministic regex symbol extractor for 12+ long-tail languages/build files; remote VM corpus benchmark | ✅ **Done** (`v1.0.1`) |
| **Phase 17** | Deterministic Security for AI-Generated Code | `P17.1–P17.4` | Custom (`pr-review`, `policy-lint`) | Guardrail-tampering blocker in `pr-review`, plus secret-pattern, `unsafe`, panic, `#[allow]`, and citation audits | ✅ **Done** (`v1.0.1`) |
| **Phase 18** | Agent Token Efficiency & Precise Blast Radius | `P18.0–P18.20` | Standard, Custom | Signed wiring cards, static MCP `instructions`, lossless grouped tiers, `impact_radius` direction, hunk-level `weave blast`, multi-seed traversal, `weave_working_tree_impact`; six evaluations built, five run with independent ground truth | ✅ **Done** (21 of 21 items addressed; P18.17's script is built and its plumbing verified, but the billed model calls themselves are deliberately not run) |
| **Phase 19** | Graph Accuracy, Index Footprint & Agent Workflow Skills | `P19.1–P19.19` | Standard, Custom + release CI | Workspace-crate imports and macro-argument calls now resolve, phantom check suppresses std/prelude noise, bounded signatures/FTS bodies, opt-in compacted rebuilds, `coverage.json` untracked, `weave pr-review`'s report redesigned for developers and now flags untested exported changes, Rust `enum`/`trait`/`type`/`union`/`macro_rules!` items now indexed, shipped archives gated at 50 MiB in CI, real-repository memory and `callers`/`callees` latency both profiled, file-level `IMPORTS` edges now resolve, a tracked `skills/` directory covers explore/change/review/verify, a new `weave_imports` MCP tool lists a file's callable imports before a write, per-language grammar features let a from-source build trim the languages it doesn't need, and release archives now carry build provenance and a keyless signature, verified against the real `v1.0.2` release | ✅ **Done** (19 of 19, verified in [`performancev1.md`](performancev1.md) §12; findings surfaced on the way: GRAPH-04, ROBUST-01, GRAPH-05, RELEASE-02, GRAPH-06 all fixed) |

---

## 1. Phase 1: Core Engine & Developer Experience (`weave-core`) ✅ Done

### M1.0 — Workspace Scaffold ✅ Done
- [x] Multi-crate Rust 2024 workspace (`weave-graph-core`, `weave-graph-parse`, `weave-graph-store-sqlite`, `weave-graph-mcp`, `weave-graph-cli`, plus optional `weave-graph-store-turso`, `weave-graph-hub`, `weave-graph-python`, `weave-graph-wasm`).
- [x] `#![deny(unsafe_code)]` enforced by default across workspace crates; production release profile configured with fat LTO, `codegen-units = 1`, `panic = "abort"`, and symbol stripping.

### M1.1 — Storage Trait & Bundled SQLite Backend ✅ Done
- [x] Backend-agnostic `Storage` trait (`Node`, `Edge`, `StorageError`) in `weave-graph-core` with zero I/O or network dependencies.
- [x] `SqliteStorage` (`rusqlite` with `bundled` SQLite, WAL journal mode for local writable databases) and ordered forward-checked schema migrations (`v1` through `v12`), rejecting databases created by newer binary schemas.

### M1.2 — Core Tree-Sitter AST Extraction & Query-VM Engine ✅ Done
- [x] Dedicated Tree-sitter extractors for the 8 core languages (`Rust`, `Python`, `TypeScript`/`TSX`, `JavaScript`, `Go`, `Java`, `C`, `C++`) emitting `WiringCard` symbol definitions (`line_start`, `line_end`, `signature`) and raw call/structural references.
- [x] Deterministic per-repository monikers (`path#qualified.symbol`) resolved via `ProjectIndex` (`SameFileExact`, `UniqueGlobalExact`, `AmbiguousHeuristic`).
- [x] Query-VM engine and structured config/markup extractors supporting additional grammars behind `lang-extended`.

### M1.3 — Compact CSR Graph Model (`CompactCsr`) ✅ Done
- [x] 32-bit integer-compacted Compressed Sparse Row (`u32` row offsets, `u32` column targets, dense `index_to_id: Vec<NodeId>`) paired with `roaring` bitmaps for multi-hop reachability, shortest-path (`path(a, b)`), and transitive impact radius (`impact(sym)`), constructing reverse CSR on demand for caller traversals.

### M1.4 — Crash-Resilient & Bidirectional Incremental Reindexing ✅ Done
- [x] **Bidirectional Edge Purge (Core Invariant 3)**: Every incremental file reindex purges both outbound (`source_id`) and inbound (`target_id`) edges before re-inserting AST symbols, verified by mutual-reference regression tests asserting zero orphaned edge endpoints.
- [x] **Crash-Safe Atomic Full Rebuilds (Core Invariant 2)**: Large rebuilds stage into `.weave/graph.db.rebuild`, sync durability before promotion, and atomically swap over `.weave/graph.db` via `rename(2)`.
- [x] Git-diff dirty-set resolution (`last_indexed_sha` → `HEAD` + working tree) with automatic full-rebuild bailout when large file shares change.

### M1.5 — Local Storage & Network-Filesystem Safety ✅ Done
- [x] Advisory lock protection (`.weave/index.lock`) preventing concurrent indexer corruption.
- [x] Custom vault relocation via `[storage] home` and `WEAVE_HOME`.
- [x] Network-filesystem detection (`statfs` for NFS/SMB/CIFS/FUSE) refusing unsafe WAL writes on shared mounts and supporting non-WAL read-only snapshots.

### M1.6 — Core CLI Workflows ✅ Done
- [x] `weave init [--mode single|multiple]` scaffolding `.weave/config.toml`, non-destructively merging `.mcp.json`, and configuring `.gitignore` / `.ignore`.
- [x] `weave index [--incremental]`, `weave status`, `weave query "<expr>"`, `weave export <symbol>`, and `weave config get|set`.
- [x] Directory and dotfile exclusions skipping build/tool caches (`.git`, `target`, `node_modules`, `.weave`, `dist`, `build`, hidden dotfiles).

### M1.7 — Localhost MCP Server (`weave serve --mcp`) ✅ Done
- [x] Stdio and HTTP JSON-RPC 2.0 MCP server defaulting strictly to loopback (`127.0.0.1`), requiring an explicit flag to bind externally (Core Invariant 6).
- [x] Core structural tools: `weave_repo_map`, `weave_file_api`, `weave_trace_calls`, and `weave_impact_radius`.

### M1.8 — Level-of-Detail Reporting & Obsidian Canvas Export ✅ Done
- [x] `weave report` generating `WEAVE_REPORT.md` architectural summaries and Louvain-clustered, 200-node-budgeted JSON Canvas (`.canvas`) maps verified in Obsidian.

### M1.9 — Phase 1 Quality & Benchmark Exit Gate ✅ Done
- [x] Criterion benchmark suites (`parser_throughput`, `csr_memory`, `sqlite_latency`, `indexing_throughput`) established per crate.
- [x] Core dependency closure verified free of network/LLM crates (`scripts/verify_core_closure.sh`), clippy `-D warnings` clean, and workspace line coverage `>= 90%`.

---

## 2. Phase 2: Multi-Asset Knowledge & Ecosystem Federation ✅ Done

### M2.0 — Markdown & ADR Knowledge Graph (`docs`) ✅ Done
- [x] Pure-CPU `pulldown-cmark` streaming parser (zero regex markdown hacks) extracting Obsidian wikilinks (`[[Note]]`, `[[Note#Section]]`), frontmatter tags/aliases, and backtick code references (`EXPLAINS_RATIONALE` edges linking ADRs/docs to symbols).

### M2.1 — Local Multi-Repository Federation (`federation`) ✅ Done
- [x] `weave link` composing isolated local repository subgraphs into persisted `.weave/federation/<partner>.db` composite graphs (zero network calls), queryable via `weave query-federated` and `weave report-federated`, with Tarjan SCC cross-repo cycle handling.

### M2.2 — Boundary Contract Hashing & Drift Gate ✅ Done
- [x] Deterministic signature hashing over exported public symbols and `weave check-contracts` CI verification against `[federation] linked_repos` (`staleness_policy = "warn" | "strict" | "ignore"`).

### M2.3 — Document & Note Provenance Primitives (`provenance`) ✅ Done
- [x] `ProvenanceProvider` trait and cryptographic content-digest primitives for graph links and pinned notes.

### M2.4 — Deterministic Terminal Intent Router (`slm`) ✅ Done
- [x] `IntentRouter` trait with zero-RAM `FuzzyRouter` deterministic fallback and subprocess-isolated `LlamaCliRouter` (`llama-cli` with `120s` hard kill deadline, `0 MB` idle RSS when uninvoked).
- [x] CLI commands: `weave ask "<question>"` (grounds routed symbols against the indexed symbol table before executing `weave query`), `weave slm pull <model> --sha256 <digest>`, `weave slm list`, `weave slm doctor`, `weave slm review-rules`, and deterministic `weave journal [--since <ref>]`.

### M2.5 — Snapshot Synchronization Client (`hub`) ✅ Done
- [x] Dependency-free HTTP/1.1 snapshot client (`weave-graph-hub`) powering `weave sync pull` and `weave sync push` for CI hydration and delta publishing.

### M2.6 — Team CI Onboarding Templates ✅ Done
- [x] GitHub Actions cache and incremental-index workflow templates generated during `weave init --mode multiple`.

### M2.7 — Embedded libSQL Storage Crate (`weave-graph-store-turso`) ✅ Done
- [x] Full `Storage` trait and schema-migration implementation over embedded `libSQL` (`turso`), verified by round-trip and 500k-symbol memory tests (`55 MiB` RSS on Linux) as a standalone Rust library crate.

### M2.8 — PyO3 Python Bindings (`weave-graph-python`) ✅ Done
- [x] `WeaveGraph` Python extension class (`python` feature, built via `maturin`) verified at **`96.72%` line coverage** (`10/10` unit tests + CPython 3.12 wheel E2E test on Linux).

### M2.9 — Module-Level Graph Compression for Agent Orientation ✅ Done
- [x] `weave_repo_map(module=true)` collapsing file-level graphs into Louvain community clusters with cross-module edge counts to fit large-repo orientation inside ~200 tokens.

### M2.10 — Cross-Agent Pinned Symbol Notes (`notes`) ✅ Done
- [x] Ephemeral (24h TTL) and crystallized symbol notes (`weave note pin|list`, MCP `weave_pin_note` / `weave_recall_notes`) with content-hash staleness detection and moniker-based reattachment across reindexes.

### M2.11 — Auto-Reindex File Watcher (`watch`) ✅ Done
- [x] Debounced filesystem watcher (`weave index --watch` and background MCP watcher) guarded by `blast_radius_ceiling` to defer massive branch-switch rebuilds safely.

### M2.12 — PR Blast-Radius Comment Mode (`weave blast`) ✅ Done
- [x] Always-available `weave blast --base <ref>` computing changed symbols, directional callers/callees, exported contract surface, and Markdown/JSON PR summaries offline.

### M2.13 — Offline Interactive HTML Visualizer (`viz`) ✅ Done
- [x] `weave report --html` / `[viz] report_type = "static" | "server"` rendering zero-dependency standalone SVG/HTML graph explorers.

### M2.14 — Extended Multi-Language Grammar Pack (`lang-extended`) ✅ Done
- [x] 21 additional optional Tree-sitter grammars (`Bash`, `C#`, `CSS`, `Dart`, `Elixir`, `Haskell`, `HTML`, `JSON`, `Kotlin`, `Lua`, `PHP`, `PowerShell`, `Properties`, `R`, `Ruby`, `Scala`, `SQL`, `Swift`, `TOML`, `YAML`, `Zig`), cleanly gated behind `lang-extended` so `--no-default-features` compiles the compact `<15 MiB` 8-language core binary.

### M2.15 — MCP Live Reload on External Reindex ✅ Done
- [x] Bounded (~500 ms) `stat()` freshness check inside `McpHandler` automatically reopening `.weave/graph.db` whenever an external `weave index` swaps the database file.

### M2.16 — Token-Budgeted Progressive MCP Shedding ✅ Done
- [x] Optional `max_tokens` parameter across `weave_repo_map`, `weave_file_api`, `weave_trace_calls`, and `weave_impact_radius`, progressively shedding from full detail → symbol names → file/module summaries.

### M2.17 — Offline Local Pre-Push Hook (`weave hooks`) ✅ Done
- [x] `weave hooks install [--base <ref>] [--force]` and `weave hooks uninstall` managing worktree-safe `pre-push` git hooks running `weave blast` and `weave check-contracts --submodules` locally.

---

## 3. Phase 3: Self-Hosted Enterprise Governance (`weave-custom`) ✅ Done

### M3.0 — Query-Layer RBAC Enforcement (`rbac`) ✅ Done
- [x] `Identity`, `AuthProvider`, and `RbacGuard` enforcing path-scoped visibility inside the storage and traversal layer (Core Invariant 7) across `weave query`, `weave report`, `weave export`, `weave blast`, and `weave serve --mcp` (`--as <subject>`, `--require-as`, `[rbac] require_identity = true`).

### M3.1 — Centralized Graph Registry (`weave-registry`) ✅ Done
- [x] Self-hosted snapshot registry with per-`repo_id` partitioned disk spooling, 5 MiB `Content-Range` chunked uploads, `--max-snapshot-bytes` enforcement, retention pruning, and `--auth-token` bearer authentication.

### M3.2 — Declarative Architectural Policy Linter (`policy-lint`) ✅ Done
- [x] `.weave/policy.yaml` layer-boundary evaluator (`weave policy lint`, MCP `weave_policy_lint`) and architectural drift/orphan analyzer (`weave policy drift`, annotating `(has hidden inbound edges)` under RBAC masking).

### M3.3 — OpenTelemetry Runtime Trace Overlay (`otel`) ✅ Done
- [x] `weave traces` importing OTLP JSON trace files into `trace_spans` and overlaying node-level latency percentiles and error rates onto queries and reports.

### M3.4 — SCIM 2.0 Directory Provisioning & GitHub Token Identity ✅ Done
- [x] Loopback SCIM 2.0 server (`weave rbac serve-scim` with optional `[rbac.scim] token` bearer auth and RFC 7643 object-array role parsing) plus optional `github-auth` (`WEAVE_GITHUB_TOKEN` `/user`, `/user/orgs`, `/user/teams` role mapping).

### M3.5 — Cross-Repo Deprecation & Migration Planner ✅ Done
- [x] `weave plan-migration <symbol>` enumerating downstream files, line spans, and consumer repositories requiring updates across federated graphs.

### M3.6 — Cryptographic Hub Snapshot Provenance (`hub-provenance`) ✅ Done
- [x] Pre-commit snapshot signature verification on `weave-registry` and `weave sync push` (`--provenance-key-file <path>`, `--provenance-provider hmac|ed25519`) using `HmacSnapshotProvenanceVerifier` (`HMAC-SHA256`) and `Ed25519SnapshotProvenanceVerifier` (`Ed25519`).

### M3.7 — Lexical FTS5 Search & `sqlite-vec` Retrieval Plumbing (`fts`, `vector`) ✅ Done
- [x] `weave search` powered by SQLite FTS5 BM25 ranking with AST developer-synonym expansion (`fts`) and quantized `sqlite-vec` candidate storage + RBAC-pre-filtered reciprocal-rank fusion (`vector`).

### M3.8 — Release Packaging Matrix & WASM Target ✅ Done
- [x] Cross-platform GitHub Release pipeline (`.github/workflows/release.yml`, `Cross.toml`) building and publishing `weave` (`team`) and `weave-custom` (`custom`) across all 6 Linux/macOS/Windows targets (`v1.0.1` live with `SHA256SUMS.txt`), plus `weave-graph-wasm` (`155.6 KB` WASM target).

### M3.9 — Directional Blast Radius & Granular Contract Diffs ✅ Done
- [x] `weave blast --direction callers|callees|both --depth <N>` and symbol-level signature diffing on exported contracts.

### M3.10 — Auditable CI Waiver Controls ✅ Done
- [x] Uniform `--skip` / `--allow-drift` / `--waive` reason-logged bypass controls enforcing the `"allow-drift"` RBAC role whenever `[rbac.users]` configures waiver privileges.

---

## 4. Phase 4: Developer Performance, Evidence-Based Review & CI Gates ✅ Done

### P4-A — Reproducible Profile Matrix & Linux Baseline Gates ✅ Done
- [x] Automated profile verification (`scripts/profile_matrix.sh`, `scripts/verify_core_closure.sh`, `scripts/verify_envelope.sh`) verified on 6-vCPU Linux `x86_64` (`vmi3759337`, Rust `1.100.0`): `weave-core` `12.84 MiB`, `weave` (`team`) `13.45 MiB`, `weave-custom` (`custom`) `13.89 MiB` — all `< 15 MiB`.

### P4-B — Bounded 500k-Symbol Indexing & Memory Envelope (`<= 80 MiB`) ✅ Done
- [x] Fixed-size ordered parse batches (`PARSE_CHUNK`), interned `u32` edge endpoints (`ProjectIndex::resolve_ids`), and `scripts/pipeline_rss.sh` CI gate: 500,000-symbol full CLI indexing peaks at **`57 MiB` RSS** (`14.21 s` on 6-vCPU Linux), `sqlite_mem_500k` at **`52 MiB`**, and a 200-query MCP session at **`13 MiB`** (`3 ms/query` avg), closing `PERF-G16`.

### P4-C — Evidence-Complete `weave blast` Review Bundle ✅ Done
- [x] `weave blast` emits `indexed_sha`, RBAC-filtered `candidate_tests`, `dynamic_edges`, and `unresolved_refs` alongside touched symbols, callers/callees, and contract surfaces for deterministic CI review.

### P4-F — Quantized Vector & Hybrid RRF Scale Benchmarks ✅ Done
- [x] Deterministic reciprocal-rank fusion with stable tie-breaking and batch-joined RBAC visibility filtering (`PERF-G15` N+1 lookup eliminated), benchmarked across `1,000`–`100,000` chunks on Linux (`fts` `1.20 ms`, `vector` `3.50 ms`, `hybrid RRF` `4.71 ms`).

### P4-G — Size-Checked HTTP Gzip Compression (`http-compression`) ✅ Done
- [x] Gzip response compression (`> 1,024 B` crossover) for MCP HTTP (`4.08×`–`15.27×` JSON reduction) and Hub snapshot transfers (`4.06×` `.db` reduction, automatic raw fallback on pre-compressed archives).

### P4-H — Large-Monorepo Indexing & MCP Latency Hardening (`v1.0.1`) ✅ Done
- [x] **Single-Pass `edges.spill` Pipeline**: Pass 1 spills unresolved call-sites to `.weave/edges.spill` (hardened against symlink-following TOCTOU), eliminating Pass 2's duplicate Tree-sitter parse (`torvalds/linux` `edges_ms` `232.9 s → 72.9 s`, **`3.19×` faster**; full `weave-core` index **`5m01.33s`**, `307.8 MiB` RSS, `972.7 MiB` DB).
- [x] **Capped `AMBIGUOUS_HEURISTIC` Fan-Out (`MAX_HEURISTIC_CANDIDATES = 16`)**: Over-cap ambiguous short names route to `unresolved_refs`, cutting `kubernetes/kubernetes` (`383 MiB`) `weave-core` indexing from `~27m` / `9.86 GiB` DB (`91.8M` edges) to **`1m16.40s` (`21.2×` faster)**, `209.4 MiB` RSS, and **`303.5 MiB`** DB (`1.75M` edges).
- [x] **Lazy `CsrGraph` Construction in `McpHandler`**: Defers CSR loading until multi-hop tools execute, eliminating `> 25 s` MCP startup timeouts (`3.77–3.96 s` cold session on `kubernetes/kubernetes`).
- [x] **Default-Off Mock Vector Population (`[vector] allow_mock = false`)**: Skips writing placeholder `mock-fnv-v1` hashes into `vec_chunks` unless explicitly opted in.
- [x] **Contentless-Delete FTS5 (`content=''`, `contentless_delete=1`)**: Eliminates duplicated `body`/`doc_comment` text storage in `symbol_fts_content` while preserving rowid `DELETE` and full-row `UPDATE` support, shrinking `torvalds/linux` `weave-custom` `.weave/graph.db` from `2.98 GiB` to **`1.31 GiB`** (**`2.27×` smaller**; full data in [`docs/performancev1.md`](performancev1.md)).

---

## 5. Phase 5: Explicit On-Demand Local Assistant & Vision Ingestion ⏸️ Held

- [ ] **P5.1 — Generative Local Q&A Worker (`slm` extension)**: Held by product decision. Phase 2 (`M2.4`) already ships deterministic `weave ask` query routing; adding a free-form prose/refactoring local model worker requires explicit model-artifact provisioning and RBAC-keyed response caching off the default developer path.
- [ ] **P5.2 — Vision / Architecture Diagram Ingestion**: Held and deferred with no committed timeline; never part of `weave index`.

---

## 6. Phase 6: CLI Turso Backend Selector ⏸️ Deferred (Until Turso Full-Feature Release)

- [ ] **P6.1 — CLI Storage Selector (`--backend turso`)**: Deferred until Turso ships a full-feature release and gains adoption. `weave-graph-store-turso` (`M2.7`) is complete and tested at the library layer, but embedded `libSQL` currently measures ~15–25% slower on batch inserts than `rusqlite` and statically collides with `rusqlite`'s bundled `sqlite3.c` symbols if linked into a single CLI binary (`CORE-01` in [`docs/issues.md`](issues.md)).

---

## 7. Phase 7: Search Precision & Storage Tuning (`M7.1–M7.11`) ✅ Done

- [x] **M7.1 — FTS Body & Doc-Comment Indexing**: Indexes function bodies and doc comments into `symbol_fts` alongside symbol names and signatures.
- [x] **M7.2 — Fuzzy Symbol-Resolution Suggestions**: Shared case-insensitive, short-name, and Levenshtein suggestion fallback across CLI and MCP tools.
- [x] **M7.3 — Local WAL Journal Verification**: Verified WAL mode for local `.weave/graph.db` and non-WAL mode for exported read-only snapshots.
- [x] **M7.4 — Full-Rebuild-Only FTS5 `optimize`**: Runs FTS5 B-tree merge optimization exclusively on full rebuilds to keep incremental reindexes fast.
- [x] **M7.5 / P4-H.5 — Contentless-Delete `symbol_fts`**: Upgraded `symbol_fts` to `content=''`, `contentless_delete=1` (SQLite `>= 3.43`), cutting FTS disk footprint by ~79–81% on large repositories.
- [x] **M7.6 — Content-Marker Environment Exclusions**: Automatically skips directories containing `pyvenv.cfg` or `conda-meta`.
- [x] **M7.7 — Search Evidence-Authority Labels**: Tags `weave_search_semantic` results as `[direct]` (literal symbol/path match) vs. `[metadata]`.
- [x] **M7.8 — Growth-Based WAL Checkpoint Valve**: Periodic `checkpoint_wal_if_needed` rotations during staged writes plus final `TRUNCATE`, preventing unbounded WAL growth at 500k+ symbols.
- [x] **M7.9 — CSR Traversal Depth Bounds**: Audited and bounded multi-hop CSR reachability call sites.
- [x] **M7.10 — SQLite `cache_size` Pragma Benchmark**: Benchmarked across 500k and 50M rows; retained SQLite's safe default due to scale-dependent variance.
- [x] **M7.11 — Literal Grep Fallback on Zero FTS Hits**: Automatically falls back to deterministic literal substring scan (`search_nodes_literal`) when lexical FTS returns zero matches.

---

## 8. Phase 8: Learned Semantic Embeddings (`BAAI/bge-small-en-v1.5`) ✅ Done

Quantized `sqlite-vec` storage, generation metadata tables, and RBAC-filtered RRF (`M3.7`, `P4-F`) were already complete going into this phase. Shipped as an opt-in source-build feature (`--features vector-bge`, `+1.49 MiB` stripped binary delta) outside default `team` / `custom` release archives so structural and FTS-only users pay zero binary or CPU-indexing overhead.

- [x] **P8.1a — Offline BGE Embedding Provider (`vector-bge`)**: `BgeEmbeddingProvider` (`candle` BERT, `[CLS]`-pooled, L2-normalized, 384-dim, matching `vector`'s existing dimension) loads real `config.json`/`tokenizer.json`/`model.safetensors`, wired through `[vector] provider = "bge"` across `weave index`, `weave search --semantic`, and MCP `weave_search_semantic`. `fingerprint()` is a real computed sha256 of the loaded model file plus model id and dimension count — `vector.rs`'s existing `validate_model_id` rejects a query against an index built under a different model. Verified end-to-end (real forward pass, correct 384-dim L2-normalized output, relative-similarity check, and full self-repo CLI + MCP retrieval in [`performancev2.md`](performancev2.md) §4) against the real published `BAAI/bge-small-en-v1.5` weights.
- [x] **P8.1b — Checksum-Verified Model Distribution (`weave vector pull-bge-model` / `weave vector status`)**: Downloads each asset into a securely-created, unpredictable temp file in the destination's own directory (no `/tmp` fallback, no symlink-followable fixed path) and verifies the caller-supplied sha256 before installing; no "known good" checksum is hardcoded in the binary — the caller supplies the publisher's digest every time, same discipline as `slm::pull_model`.
- [x] **P8.1c — Held-Out Code `Recall@k` / `nDCG` Quality Gate (`weave vector doctor`)**: Ranks a fixed, synthetic 10-snippet corpus against 6 held-out natural-language queries by cosine similarity on the loaded provider's own embeddings; reports `Recall@3`/`nDCG@3` and a PASS/FAIL verdict, exiting non-zero on failure. Run against the real downloaded `bge-small-en-v1.5` weights: `Recall@3 = 100%`, `nDCG@3 = 1.000`, PASS.
  - **Known limitation & opt-in boundary**: the fixed corpus's topics share almost no vocabulary, so a non-semantic FNV hash provider also passes (`Recall@3 = 100%`, `nDCG@3 = 0.938`; see `vector_bge::tests::mock_fnv_hash_embeddings_also_pass_the_held_out_gate`), meaning PASS shows the provider separates maximally-distinct topics rather than close paraphrases; and CPU-only BGE indexing costs `2,894.8 s` on `1,259` chunks (`~1,365×` mock) — see [`performancev2.md`](performancev2.md) §4.2–§4.3.

---

## 9. Phase 9: Deterministic Verification & Submodule Contracts ✅ Done

- [x] **P9.1 — Git Submodule Discovery & Boundary Representation**: Parses `.gitmodules` and gitlink tree entries (`Clean`, `Bumped`, `Dirty`, `Uninitialized`) to synthesize automatic submodule contract boundaries.
- [x] **P9.2 — Consumer-Scoped Submodule Drift Gate**: `weave check-contracts --submodules` blocks only when parent-repository call sites actually consume a drifted submodule symbol.
- [x] **P9.3 — Tri-State Pre-Flight Verifier (`weave verify`)**: Evaluates phantom symbols, submodule encapsulation leaks, and stale submodule commits under a deterministic `pass` / `fail` / `incomplete` proof model.
- [x] **P9.4 — Declarative `.weave/contracts.yml` & `weave_verify` MCP Tool**: Configures `submodules.*`, `ai.phantom_symbols.*`, and direct-caller `required_guards` allowlists; exposes single-file `weave_verify` over MCP.
- [x] **P9.5 — Enterprise Governance Gap Closure**: Closed `POL-02`, `POL-04`, `POL-05`, `RBAC-01`, `FED-01`, and `HUB-03` across `rbac`, `policy-lint`, `federation`, and `hub`.

---

## 10. Phase 10: Agent Context Efficiency & SCIP Precision Import ✅ Done

- [x] **P10.1 — Cgroup v2 Memory-Bounded Admission Control**: Container-aware memory/CPU detection (`/sys/fs/cgroup/memory.max`, `cpu.max`) verified inside Linux cgroup v2 (`--memory=256m --cpus=2`) alongside the `57 MiB` 500k-symbol RSS gate.
- [x] **P10.2 — One-Call Budgeted `weave_explore` MCP Tool**: Composes repo overview, wiring card, call trace, impact radius, and exact source excerpt under one `max_tokens` ceiling with RBAC pre-filtering.
- [x] **P10.3 — Live Working-Tree `weave_check_freshness` MCP Tool**: Reports `Fresh`, `Behind`, `Dirty`, or `Unknown` against `HEAD` and `git status --porcelain`.
- [x] **P10.4 — Exhaustive Symbol-Aware `weave_find_all` MCP Tool**: Deterministic text search across indexed bodies/doc comments grouped by enclosing symbol with `path`, `language`, and `kind` filters (`fts`).
- [x] **P10.5 — Edge Provenance & Confidence Filtering**: Persists `extractor` and `resolution_kind` (`SAME_FILE_EXACT`, `UNIQUE_GLOBAL_EXACT`, `AMBIGUOUS_HEURISTIC`, `SCIP_PRECISE`), surfacing `[heuristic]` markers and `precise: true` filtering in `weave_trace_calls`.
- [x] **P10.6 — Zero-Dependency SCIP Precision Importer (`weave import-scip`)**: Pure-Rust protobuf wire decoder (`crates/weave-graph-parse/src/scip.rs`) importing compiler-exact `.scip` occurrences and relationships into `.weave/graph.db`.
- [x] **P10.7 — Composable Query Grammar Filters**: Supports `path:<prefix>`, `lang:<ext>`, `kind:<kind>`, and `edge:<kind>` filters in `weave query`.
- [x] **P10.8 — Opt-In Framework Route Extraction (`framework-routes`)**: Standalone `--features framework-routes` extractor emitting `route` nodes and handler edges for Flask (Python), Spring Boot (Java), Axum (Rust), and Gin (Go).
- [x] **P10.9 — Container-Aware Rayon Thread Scaling**: Clamps parser worker threads to cgroup CPU quotas automatically (`WEAVE_INDEX_THREADS` override supported).

---

## 11. Phase 11: Consolidated Risk-Scored PR Review (`pr-review`) ✅ Done

- [x] **P11.1 — Deterministic Fixed-Threshold Risk Score**: Computes reproducible `low` / `medium` / `high` / `critical` PR risk levels over `BlastReport` metrics with zero ML/LLM variance.
- [x] **P11.2 — `weave pr-review` CLI Subcommand (`weave-custom`)**: Consolidates blast radius and risk summary into one portable CI artifact (`--features pr-review`, isolated via `scripts/feature_isolation.sh`).
- [x] **P11.3 — Severity Model, `--waive`, & `--fail-on`**: Maps `blocker` / `warning` / `info` findings to CI annotation levels (`failure` / `warning` / `notice`) with reason-logged, RBAC-authorized waivers.
- [x] **P11.4 — Multi-Gate Finding Aggregation**: Unifies `check-contracts`, `policy lint`, and `weave verify` findings into one review report.
- [x] **P11.5 — Stable `--format json` Integration Schema**: Emits machine-readable `risk` and `findings` payloads alongside blast-radius metadata for downstream automation.
- [x] **P11.6 — Oversized-PR Advisory**: Emits deterministic split advisories when touched symbol/file counts exceed reviewable thresholds.
- [x] **P11.7 — Stacked-Branch Scoring (`--stack-base <ref|auto>`)**: Scores stacked PR branches incrementally against their nearest ancestor branch using standard Git refs.
- [x] **P11.8 — Multi-Lane Scoring (`--lane <ref>`)**: Evaluates independent work lanes in parallel within one invocation.
- [x] **P11.9 — Standalone `--format html` Artifact**: Generates self-contained offline HTML PR review reports.
- [x] **P11.10 — Opt-In Remote Staleness Check (`--check-remote`)**: Detects when the target base branch is behind `origin` before scoring.
- [x] **P11.11 — Queryable Review Audit History (`--history [<n>]`)**: Persists review verdicts and waivers in SQLite (`v12` `pr_review_runs` table) for read-only compliance queries.

---

## 12. Phase 12: Extractor-Version-Aware Reindex Invalidation ✅ Done

- [x] **P12.1 — `EXTRACTOR_VERSION` Stamp (`.weave/extractor_version`)**: Forces a clean full rebuild whenever the binary's AST extraction version advances, closing the case where parser logic changes without source-file diffs.
- [x] **P12.2 — Branch Snapshot-Cache Purge on Version Mismatch**: Clears `.weave/cache/*.idx` commit snapshots alongside `.weave/extractor_version` updates so stale pre-upgrade branch caches are never restored.

---

## 13. Phase 13: Tree-Sitter Accuracy & MCP Protocol Conformance ✅ Done

- [x] **P13.1 — Dedicated TSX Grammar Routing (`Language::Tsx`)**: Routes `.tsx` files to `LANGUAGE_TSX`, preventing JSX-containing functions from being dropped as syntax errors.
- [x] **P13.2 — Negative Path Filter (`path:!<prefix>`)**: Composable path exclusion in `weave query` (e.g., `impact(foo) path:src path:!tests`).
- [x] **P13.3 — External-Import Provenance & Rust `REFERENCES` Edges**: Tracks imported symbol module specifiers (`ImportedSymbol`) across TS/JS, Python, and Rust to block false external-package local matches, and extracts Rust function-as-value `REFERENCES` edges.
- [x] **P13.4 — C/C++ Call-Edge Confidence Parity**: Verified C/C++ call resolution parity across `SameFileExact`, `UniqueGlobalExact`, and `AmbiguousHeuristic`.
- [x] **P13.5 — Dynamic MCP Protocol Negotiation & JSON-RPC Validation**: Negotiates `2025-06-18`, `2025-03-26`, and `2024-11-05` in `initialize`, reports `CARGO_PKG_VERSION`, and rejects malformed JSON-RPC versions with `-32600`.

---

## 14. Phase 14: Core-Aware Multi-Threaded Indexing ✅ Done

- [x] **P14.1 — Arena `StringInterner` & Dense Inline `ProjectIndex`**: Replaced per-string heap allocations and `HashMap<u32, Vec<u32>>` buckets with a randomized-seed contiguous arena and inline `first_candidate: Vec<u32>` + collision-only overflow, cutting 500k-symbol resolver RAM by ~144 MiB (`57 MiB` total CLI peak RSS on Linux).
- [x] **P14.2 — Overlapped Parallel Parse / Single-Writer SQLite Pipeline**: Moves node/edge construction into Rayon worker threads overlapped with a bounded `sync_channel(1)` SQLite writer, core-scaled chunking, relaxed rebuild durability with explicit pre-rename `fsync`, and deferred secondary index creation (`~3×` speedup on macOS, `2.01×` on 6-vCPU Linux).
- [x] **P14.3 — Thread Override & Per-Stage Telemetry**: Added `WEAVE_INDEX_THREADS`, `WEAVE_INDEX_TIMINGS=1` (`nodes_ms`, `project_index_ms`, `edges_ms`, `recreate_indexes_ms`, `optional_ms`, `promote_ms`, `total_ms`), and rewired `indexing_throughput` Criterion benchmarks (`235.35 ms` median for 500 files, `-61.07%`).
- [x] **P14.4 — Sharded Multi-Writer Evaluation (Closed as Unneeded)**: Stage timings confirmed single-writer SQLite overlapped with Rayon + `edges.spill` leaves `recreate_indexes_ms` at `< 4%` of wall clock on `torvalds/linux`, avoiding multi-DB node-ID remapping complexity.

---

## 15. Phase 15: Pluggable Code Hygiene Scorer (`hygiene`) ✅ Done

- [x] **P15.1 — Core `HygieneAnalyzer` Trait & `AstHygieneAnalyzer`**: Implemented zero-dependency Tree-sitter AST smell analysis (nesting depth, empty `catch`/`except`, special-case chains, restatement comments, line density) + 40-dimensional SimHash duplicate-block detection in `weave-graph-core` and `weave-graph-parse`.
- [x] **P15.2 — CLI & RBAC-Aware MCP Surfaces**: Shipped `weave hygiene` (`--file`, `--threshold`, `--fail-below`, `--format text|json`) and `weave_hygiene` MCP tool enforcing `RbacGuard` visibility (`6.86 ms` per file).
- [x] **P15.3 — `weave pr-review --hygiene` Integration**: Surfaces hygiene regressions on PR-touched files (`Severity::Warning`, escalating to `Severity::Blocker` inside exported touched symbols).
- [x] **P15.4 — Coverage & Feature-Isolation Verification**: Verified `>= 90%` per-crate `--all-features` coverage, `+28.19 KiB` binary delta, and `scripts/feature_isolation.sh hygiene` `PASS` (`0 us` latency delta).

---

## 16. Phase 16: Long-Tail Language Fallback Tier ✅ Done

- [x] **P16.1 — Deterministic Regex Fallback Symbol Extractor**: Added `crates/weave-graph-parse/src/extract/fallback.rs` (`100%` line coverage, `+16.09 KiB` core binary delta) covering Perl, Groovy, Julia, F#, Clojure, OCaml, assembly, Protobuf, GraphQL, CMake, `Makefile`, and `Dockerfile`.
- [x] **P16.2 — Polyglot Corpus Remote VM Benchmark**: Verified clean completion (`exit 0`, `792,879` symbols) on `microsoft/vscode` (`20,495` files) on the 6-vCPU Linux VM.
- [x] **P16.3 — Zero-Regression Hot-Path Verification**: Confirmed `parse_file` invokes `fallback.rs` exclusively when `Language::from_path` returns `None`, leaving all 29 Tree-sitter language paths untouched.

---

## 17. Phase 17: Deterministic Security for AI-Generated Code ✅ Done

- [x] **P17.1 — Guardrail-Tampering Blocker (`guardrail_modified`)**: Emits `Severity::Blocker` in `weave pr-review` whenever a diff modifies `.weave/contracts.yml`, `.weave/policy.yaml`, or `.weave/config.toml` (waivable only through RBAC-authorized `--waive`).
- [x] **P17.2 — Deterministic Secret-Pattern Audit (`secret_patterns`)**: Scans source literals for AWS access keys (`AKIA...`), PEM private keys, and high-entropy credential assignments without echoing matched secret values.
- [x] **P17.3 — `AGENTS.md` Engineering Invariant Audits (`unsafe_surface`, `suppression_and_citations`)**: Flags undocumented `unsafe` blocks, non-test library panic macros (`unwrap`/`expect`/`panic!`/`todo!`), `#[allow(...)]` attributes, and doc/milestone/date citations in source comments, configurable via `[ai.invariants]` in `.weave/contracts.yml`.
- [x] **P17.4 — Workspace Coverage & Feature-Isolation Gate**: Verified `>= 90%` line coverage across every workspace crate and `PASS` across all 14 optional features in `scripts/feature_isolation.sh`.

---

## 18. Phase 18: Agent Token Efficiency & Precise Blast Radius ✅ Done

Savings are claimed only from per-request measurements (P18.0, Core Invariant 9); the planned evaluations below use ground truth independent of the code under test.

- [x] **P18.0 — Per-Request Token Harness**: `crates/weave-graph-cli/tests/token_harness.rs`, with `tiktoken-rs` as a dev-dependency only (approved), measures `cl100k`/`o200k` tokens per task, calls per task, `tools/list` + `instructions` size and estimator error, and fails if either fixed cost passes a tripwire. It covers the parse fixtures (runs in CI) and this workspace (`--ignored`). Results are in [`performancev1.md`](performancev1.md) §8. On real source, "read one function" uses a median 0.24× the tokens of a full-file read (76% fewer) and `weave_explore` uses 0.47× of read plus grep in one call instead of two (53% fewer). One-hop `trace_calls` is 0.92× a `grep` (8% fewer); two hops is 3.5×. On one-file-per-language fixtures weave costs more (1.1× to 1.8×).
- [x] **P18.1 — Tool-Definition Diet & Static `instructions`**: Tool descriptions now lead with when to use each tool and carry no milestone codes or implementation jargon. `initialize` returns a static `instructions` string naming the core tools. Guarded by `tool_definitions_carry_no_internal_milestone_codes` and `handle_initialize`.
- [x] **P18.2 — Signatures in Wiring Cards**: `weave_file_api` (and `weave_explore`'s file-API section) renders each symbol's declaration signature, capped at 160 characters. New first shedding tier: signatures → spans → names → counts.
- [x] **P18.3 — Upper-Bound Token Estimator**: `estimate_tokens` is now 2.5 bytes plus one per line. Across the P18.0 samples it was at or above the larger of the `cl100k`/`o200k` counts every time (282/282 workspace, 128/128 fixtures; median 1.45–1.50×), and the harness asserts that on every run. The whitespace count it replaces was a median 0.25× of BPE and never an upper bound. All `max_tokens` budgets share it.
- [x] **P18.4 — Server-Side Default Ceiling**: A call that omits `max_tokens` is re-rendered under 8,000 estimated tokens only when its output exceeds that; smaller output is returned unchanged and an explicit `max_tokens` always wins. Covers repo map, file API, trace calls, impact radius, explore and find-all. `weave_trace_calls` also defaults to depth 1 now, since the harness showed depth 2 returning more than twice a one-hop `grep`.
- [x] **P18.5 — `weave_explore` `focus`**: `"behavior"` keeps the source excerpt longest; omitted `focus` keeps the existing order and output.
- [x] **P18.6 — Grouped-by-File Tier & `weave_find_all` `offset`**: `trace_calls` and `impact_radius` group hops by file before any lossy shedding. `find_all` truncation names the next page (`offset=K`), and `offset` skips rows already returned.
- [x] **P18.7 — Opt-In Doc Summary in Wiring Cards**: `weave_file_api` takes `docs: true` and adds each symbol's first doc-comment sentence, read from disk at query time (never for a file that holds an RBAC-hidden symbol, and never for a path that did not match an indexed symbol). The comment reader moved to `weave_graph_core::doc_comment` so the FTS backfill and the MCP tool share one implementation; it lives in core because the MCP crate cannot depend on the parse crate. New first shedding tier: docs → signatures → spans → names → counts. Python docstrings are not picked up.
- [x] **P18.8 — Hunk-Level `weave blast`**: When the index was built at `head`, only the innermost symbols overlapping a `git diff -U0` hunk count as touched. Dirty or hunk-less files fall back to file-level, and the report's `precision` field (`"hunk"`/`"file"`) says which applied.
- [x] **P18.9 — Blast Test Layouts & Bounded Markdown**: Candidate tests now include Rust `tests.rs`/`test.rs`, `test/` and `__tests__/` directories and `*_spec.*` files. Markdown caps changed-file and module-member lists at 20 entries (JSON keeps all).
- [x] **P18.10 — Working-Tree Blast for Agents**: New `weave_working_tree_impact` MCP tool: diffs the working tree against `HEAD`, matches the old-side line ranges to indexed spans, and returns touched symbols, dependents (default callers) and candidate tests in one call. A file falls back to file-level unless every indexed signature sits on the `HEAD` line the index claims, and the result says how many files did. The diff parsing, innermost-symbol selection and test-path detection moved to `weave_graph_core::changes`, shared with `weave blast`. The MCP crate already ran `git` for `weave_check_freshness`, so no new dependency direction.
- [x] **P18.11 — `weave_impact_radius` `direction`**: `callers` (default, decided 2026-12-18 to match `weave blast`: what depends on the symbol), `callees` (what it depends on, header-tagged `[callees]`) or `both`. `weave_explore`'s impact section follows the default. `weave query impact()` and the Python binding still walk callees.
- [x] **P18.12 — Multi-Seed Graph Traversal**: `CsrGraph::callers_within_many` / `reachable_within_many` replace per-symbol loops in `weave blast` and `watch`. Callers mode now transposes the CSR once per report instead of once per touched symbol. The CLI's direct `roaring` dependency is removed.

Planned evaluations. Each uses ground truth that is independent of the code under test and names the command that reproduces it:

- [x] **P18.13 — SCIP-Grounded Call-Graph Accuracy**: `crates/weave-graph-cli/tests/call_graph_accuracy.rs` (`--ignored`, needs `rust-analyzer`). Against callable-only ground truth decoded independently from `rust-analyzer scip`, weave's own edges reached 63% recall (53% at exact-confidence only). Results and the "not only calls" ground-truth caveat are in `docs/performancev1.md` §10.1.
- [x] **P18.14 — Phantom-Symbol Mutation Eval**: `scripts/eval_phantom_symbols.sh`. 2,526 `phantom_symbols` findings on 1,203 clean indexed symbols (all false positives, by definition). Recall on six real mutated call sites: 4/6 overall, by class in `docs/performancev1.md` §10.2. Two mutations (a nonexistent name and a one-letter-dropped near-miss) were not flagged. Root cause, found in Phase 19: both call sites sit inside `format!(...)` arguments, where the Rust extractor records no calls, so the names never reach the check (P19.2); it is not leniency toward near-matches.
- [x] **P18.15 — Test-Selection Recall**: `crates/weave-graph-cli/tests/test_selection_recall.rs` (`--ignored`). Five real mutations in `weave-graph-core`, each checked against a real `cargo test` run; overall recall 3/9 (0.33) when first measured, 7/9 after P19.2 and 9/9 (1.00) after GRAPH-04's fix (`performancev1.md` §12.4, §12.8). Root cause of the misses, found in Phase 19 (an earlier "same-file multi-caller" diagnosis was wrong): the failing tests reach the mutated code only through calls inside `assert!`/`assert_eq!` arguments, which the Rust extractor does not record, so no caller edge exists (P19.2). The same cause explains the `changes.rs` row first left unexplained. See `docs/performancev1.md` §10.3.
- [x] **P18.16 — Answer-Sufficiency Eval (no LLM)**: `crates/weave-graph-cli/tests/answer_sufficiency.rs`, runs in normal CI. Ground truth re-derived from raw source text and a lexical scan, never from weave's own fields or edges. 18/18 signatures matched the real declaration line; caller/callee presence agreed with a lexical scan on 13/18 and 9/18 (`docs/performancev1.md` §10.4).
- [x] **P18.17 — Agent Adoption Protocol (manual, billed)**: `scripts/eval_agent_adoption.py`. The same task set with and without the weave MCP server, logging tool-call share, API-reported input tokens and test pass, with repeats and variance; `--dry-run` reviews the plan and cost with no network access. Built and its MCP plumbing verified live at zero cost (discovered all 10 tools, matched a real signature verbatim); **not run** — every call is a real, billed Anthropic API request, and running it was the user's explicit choice to defer. Opt-in; never part of CI. Details and the third call-graph gap this surfaced (root-caused in Phase 19 as workspace-crate imports treated as external, P19.1) in `docs/performancev1.md` §10.6.
- [x] **P18.18 — Hunk-vs-File Shrink Over Repo History**: `scripts/eval_blast_history.sh`, run against 15 real non-merge commits from this repo's own history via `git worktree`. Hunk ≤ file held on 15/15 commits; 14/15 reached true hunk precision; 65% overall size reduction (29–93% per commit). Re-run 2026-12-20 on a fresh full clone at `5f818f9` (the 15 newest non-merge commits touching `crates/`, a window shifted by this branch's own commits, so not the same 15): hunk ≤ file 15/15, hunk precision 15/15, 73% smaller overall (3,972 vs 14,512 impacted symbols). `docs/performancev1.md` §10.5, §12.9.
- [x] **P18.19 — Multi-Repo Federation Benchmark**: `scripts/bench_federation.sh` links each of the eight spring-petclinic-microservices services, each as its own weave repo, pairwise (28 pairs) and times index, link, federated reads and contract checks. Results and limits are in [`performancev1.md`](performancev1.md) §9. Link time was about 2× the two repos' cold index time and does not run incrementally; no pair used more than 21 MiB.
- [x] **P18.20 — CI: Cancel, Skip, and Review This Repo's Own PRs**: `ci.yml` now also runs on PRs to `develop`, cancels a superseded PR run (never a `main` push), and skips every job when a PR only touches `docs/`, `*.md` or `LICENSE`. A new `pr-review` job builds the `custom` tier, indexes the merge commit, runs `weave pr-review --fail-on blocker`, and posts one sticky PR comment (not for fork PRs, whose token is read-only). Dogfooding found a 342 KB report from 969 unresolved-reference warnings on Rust std names, so the markdown now lists at most 50 findings (blockers always) and the workflow trims to the comment limit and uploads the full report. The warnings themselves are a pre-existing false-positive problem in the phantom-symbol check and are not fixed here; Phase 19 found they also include real workspace symbols imported across crates (P19.1, P19.3).

---

## 19. Phase 19: Graph Accuracy, Index Footprint & Agent Workflow Skills ✅ Done

Every item below starts from a finding measured on 2026-12-18 (the baseline, with reproduction commands, is in [`performancev1.md`](performancev1.md) §11; open issues are registered in [`issues.md`](issues.md#phase-19-findings-2026-12-18)). Improvements are claimed only from re-running the Phase 18 evaluations after the change (P19.16), never from the fix alone. All of P19.1–P19.19 are done, verified in [`performancev1.md`](performancev1.md) §12 (2026-12-19 through 2026-12-21).

Call-graph accuracy (blast radius depends on these edges):

- [x] **P19.1 — Workspace-Crate Imports Resolve as Internal (Rust)**: A Rust `use` records only its first path segment as the module (`use_root_segment` in `extract/rust.rs`). For `use weave_graph_core::changes::touched_by_ranges` that is `weave_graph_core`, which `file_matches_module` never matches against `crates/weave-graph-core/src/...`, so `is_blocked_external_import` (`resolve.rs`) treats the call as external: it is recorded as unresolved and gets no edge. On this repo's own index, `blast.rs` records `touched_by_ranges`, `Hunks` and `is_test_path` as unresolved, and `Storage` accounts for 84 unresolved rows. Effect: for a symbol brought in by `use` from a sibling crate, a change to it does not reach that crate's callers (calls through a fully qualified path were not checked). Fixed: `crate_root_matches` (`resolve.rs`) treats a candidate's file as matching the import when the path component right before `/src/` equals the `use`'s root segment (hyphens as underscores) — generic over any Cargo-style layout, no hardcoded crate names. Exit met: `sibling_workspace_crate_import_resolves_not_external` and `unrelated_single_segment_import_still_blocked_as_external` (`resolve/tests.rs`) (GRAPH-01, Closed).
- [x] **P19.2 — Calls Inside Macro Arguments (Rust)**: The Rust extractor handles `macro_invocation` only for `env!`/`option_env!`; a call inside `format!`, `assert!`, `assert_eq!` or `vec!` arguments is a token tree, not a `call_expression`, so it is never recorded. This one cause explains every P18.15 miss and both P18.14 misses (see the corrected P18.14/P18.15 entries above). Fixed: `record_macro_token_calls` (`extract/rust.rs`) walks every macro's token tree; an `identifier` immediately followed by a sibling `token_tree` is call-shaped and recorded as a heuristic free call, recursing into nested groups. Exit met: P18.14 recall 4/6 → 6/6, P18.15 recall 3/9 → 7/9, P18.13 (single-crate) recall 0.63 → 0.94 (GRAPH-02, Closed; `performancev1.md` §12.3–§12.5). One P18.15 row (the `SUMMARY_CHARS` mutation) was still a miss for a newly found, different reason — a top-level Rust `const` was never indexed as a symbol at all, so there was no symbol for a hunk touching only it to match; the call graph itself was checked live and is correct. This replaced (not confirmed) what an earlier diagnosis guessed for that row. Registered as GRAPH-04 and fixed afterwards: `const_item` and `static_item` are indexed as `SymbolKind::Constant` (`"constant"`), and P18.15 re-run gave 9/9 (1.00) (`performancev1.md` §12.8).
- [x] **P19.3 — Phantom Check Separates "Missing" from "Can't Judge"**: The 2,526 findings P18.14 measured on clean code are dominated by standard-library method names (`map`, `new`, `to_string`, `iter`, `collect`, `unwrap` lead the unresolved list), which no type-free resolver can judge. Fixed, narrower than planned: a 90-entry Rust std/prelude allowlist (`RUST_STD_PRELUDE`, `verify.rs`) is excluded from findings outright on a Rust file, as a recognized non-issue — not reclassified to `incomplete`, which this schema (bare unresolved name, no origin) can't support without a separate change. The finding message's false "declared dependencies" claim is removed; no manifest is read anywhere, and that part of the original idea (matching an unresolved name against a project's actual dependency list) needs tracking which import produced each unresolved reference, left for a future schema change rather than fabricated here. Idea's origin: a prior-art review of an agent-skills repository whose checker compiles against a declared environment. Exit met on what was built: false positives 2,526 → 1,915, recall held at 6/6 (GRAPH-03, Closed narrower than planned).

Index footprint (measured on this repo's own index, `performancev1.md` §11.1):

- [x] **P19.4 — Bounded Signatures**: `signature_spanning` / `signature_by_body_kind` (`extract/util.rs`) read to the node's end when it has no body, so a JSON key stores its entire value. A committed 3 MB `coverage.json` produced three nodes holding 4,067,105 of the index's 4,302,534 signature bytes (94.5%); the largest is 3,090,578 characters. Fixed in two places: the shared `collapse_and_cap` helper bounds every grammar-based extractor at 2,000 characters, **and** (found while verifying — the generic helper alone did not cover the actual measured case) the four query-VM data-file extractors (JSON, YAML, TOML, properties), each of which built its own unbounded first-line signature independently, now share a new `first_line_capped` helper instead. Exit met: max stored signature 3,090,578 chars → 366 bytes on re-index; `query_vm_json_signature_is_capped_for_a_huge_minified_value` regression test (PERF-G17, Closed).
- [x] **P19.5 — Bounded FTS Body, None for Data Keys**: The FTS `body` is the node's full source span (`index.rs`), and nested JSON keys each re-index their whole subtree. That one file made `symbol_fts_data` 24.08 MiB of a 41.77 MiB index; re-indexing without it gave 6.55 MiB. Fixed: `body` is empty for JSON/YAML/TOML/properties nodes (detected by `Language::from_path`), capped at 4,000 characters otherwise. Exit met for this repository: self-index 41.77 MiB → 7.01 MiB (`-83%`) with the pathological file still present; `full_reindex_does_not_index_a_large_data_file_value_as_fts_text` regression test. **Not done**: a large-repo before/after (it needs a build from before the change). Measured instead, absolute, on six large repositories with the shipped `weave`: the optional stage (docs, vector chunks, FTS text) is 34–76% of a full index (`performancev1.md` §12.10). PERF-G18 stays Closed for this repository.
- [x] **P19.6 — Compact the Staged Rebuild Before Publishing**: A fresh full index had 2,128 of 10,694 pages free (19.9%). `VACUUM` took it from 41.77 to 33.13 MiB (−21%); an FTS5 `optimize` merge added nothing measurable (−0.05 MiB) and is not proposed. Built: `SqliteStorage::compact()` (plain `VACUUM` on the already-open rebuild connection, not `VACUUM INTO` — simpler once the connection was already in hand) runs before `promote_rebuild` only behind `WEAVE_COMPACT_REBUILD=1`, timed and reported alongside the existing `WEAVE_INDEX_TIMINGS=1` stages as `compact_ms`. Measured at scale on `vscode`, `go`, `rust`, `kubernetes`, `linux` and `llvm` (`performancev1.md` §12.10): the database is 6.8–16.2% smaller, `compact_ms` is 4.0–32.6 s (3.4–5.1% of the index time), node and edge counts are identical, and peak RSS moved −2.7% to +8.6% without a consistent direction. It stays off by default: turning it on is a decision for the owner, and `compact()` errors currently abort the rebuild instead of degrading to a warning (PERF-G19).
- [x] **P19.7 — Stop Tracking Generated `coverage.json`**: A 3,090,728-byte llvm-cov output, committed in `c1b6101` and present on `main`, `develop` and `release/v1.0.1` — 30× larger than any other tracked file, and indexed by every tool that reads the tree. Done: `git rm --cached`, added to `.gitignore`; history left unchanged (REPO-01, Closed).

Release artifacts:

- [x] **P19.8 — Measure and Gate the Archives That Ship**: `release.yml` builds with `--features team|custom` and Cargo defaults on (`default = ["lang-extended"]`), so the published `v1.0.1` `x86_64-unknown-linux-gnu` binaries are 46,674,280 B (`weave`, 44.51 MiB) and 47,135,176 B (`weave-custom`, 44.95 MiB) unpacked — inside plan §7's `< 50 MiB` extended target, with no CI gate on it. The artifact-budget job gates only the `core` profile (13,584,680 B). Several docs reported the 8-language `--no-default-features` sizes (13.45 / 13.89 MiB) as the shipped tiers: `README.md` (binary-size line and tier table), `docs/product/getting-started.md`, `docs/product/features.md`, `issues.md` PERF-G03 and `performancev1.md` §1–§2. Done 2026-12-20 (docs half): the size claims in `README.md`, `getting-started.md`, `features.md` and `plan.md` §2.2 name their artifact, and the docs describe the two release tiers only (`performancev1.md` §1–§2 and `issues.md` PERF-G03 still quote the 8-language sizes, which they label as `--no-default-features` builds). `team` gained `viz`/`watch` and `custom` also gained `framework-routes` after `v1.0.1` shipped (§2.2); the 8-language sizes are now 14,291,368 B / 14,759,656 B (13.63 / 14.08 MiB), measured on the branch, not yet re-tagged. Closed 2026-12-20 (CI gate): `release.yml`'s `build-binaries` job (the exact matrix that produces every published archive) now checks each built binary against 52,428,800 bytes (50 MiB) right after the build step and before packaging, failing that matrix entry over budget. Current branch sizes measured while adding the gate: `team` 46,703,080 B (44.55 MiB), `custom` 47,182,280 B (45.00 MiB) — both pass, with headroom. Exit met (RELEASE-02, Closed).
- [x] **P19.17 — Index Rust `enum`, `trait`, `type` and `union` Items (GRAPH-05)**: Found closing GRAPH-04. A probe file declaring an `enum`, a `trait`, a `type` alias, a `union` and a `macro_rules!` indexed as only its `struct` and `function`, so a hunk touching one of those items has no symbol to match in `weave_working_tree_impact` or `weave blast`. Fixed: `extract/rust.rs` now records `enum_item`/`union_item`/`type_item`/`macro_definition` as the new `SymbolKind::{Enum,Union,TypeAlias,Macro}`, and `trait_item` as `SymbolKind::Trait` (pushing its own scope, so a trait's default methods qualify under the trait name the way `impl` blocks already did). A side effect: `impl Trait for Type` now has a real `Greet` symbol to resolve its `IMPLEMENTS` edge against, where before the edge target was never indexed. Exit met: on this repo's own index, symbols rose 4,325 → 4,411 (+86: 45 enums, 27 type aliases, 12 traits, 1 union, 1 macro) and edges 23,709 → 23,851 (+142, mostly now-resolving `IMPLEMENTS` edges); P18.15 re-run held at 9/9 (1.00); the 500k-symbol synthetic gate (unaffected, its corpus is plain functions) stayed at 60 MiB, inside the 80 MiB budget (`performancev1.md` §12.14).
- [x] **P19.18 — Index Deeply Nested Source Without Aborting (ROBUST-01)**: Found measuring P19.6 at scale: `weave index` aborted the process with a stack overflow on `rust-lang/rust` and `llvm/llvm-project`, and on a synthetic expression nested ~2,000 (Rust) to ~5,000 (JavaScript, Python, Go, Java) levels. Fixed: the parser pool and every command's thread get a 256 MiB stack (`EXTRACT_STACK_BYTES`), with a fallback to default stacks; regression test `parser_pool_survives_a_deeply_nested_source_file`. Exit met: both repositories index to completion (`performancev1.md` §12.11).
- [x] **P19.19 — `weave pr-review`'s Report Redesigned for a Human Reader**: Measured on this PR's own diff against `origin/develop` (1,842 impacted symbols, 49 exported symbols, 79 files): the posted comment was 28,119 bytes and 1,300 findings, every one `warning` severity — 1,243 of them one-finding-per-unresolved-name in Rust files, which is noise a Rust build already rejects, not a missing symbol (GRAPH-05 names among them). `module_label` (`weave-graph-core/src/modules.rs`) broke ties with `HashMap::into_iter().max_by_key()`, so the same diff could label a module differently run to run. The "Exported contract surface touched" section listed `Cargo.toml` keys and shell-script function names next to real library API, and "Candidate tests" listed fixture helpers (`Repo::new`, `Fixture::write`) alongside real tests. Fixed, seven changes in `blast.rs`/`blast/render.rs`/`pr_review.rs`/`pr_review/render.rs`/`modules.rs`: (1) a Rust/Go/Java/C/C++ unresolved reference is `info`, not `warning` — those languages reject an undefined name at compile time, so the resolver failed to follow a call, nothing is missing; (2) phantom findings group per file (`Finding.items: Vec<String>`) instead of one per name; (3) findings sort by severity, then rule, then id, so real warnings and blockers always lead; (4) `module_label` sorts candidates by count desc then name asc before taking the first, a deterministic tie-break, and module rows in the report are sorted by impact with duplicate labels numbered and each row naming its top-3 affected files; (5) the exported-touched section splits into "Exported API touched" (real source) and "Scripts and config keys" (`is_support_path`: build/config/data files) so a Cargo.toml key is never shown as library API; (6) `is_runnable_test` only counts a free function named `test_*` or in a test path, and a method only when both; (7) the report leads with a `Next steps` list and collapses long sections behind `<details>` (`collapse: bool` threaded through every renderer). Exit met: re-running `weave-custom pr-review --format json`/`--format md` against the same diff gave 61 findings (6 warning, 55 info) and a 17,579-byte comment (−37.5%), with deterministic module labels and no fixture helper in the test list; `cargo test --workspace --features custom,hygiene` 514/514, `cargo llvm-cov -p weave-graph-cli --features custom,hygiene` 92.38% lines.
- [x] **P19.9 — Per-Language Grammar Features**: Compiled grammar libraries total 39.19 MiB (code + data, 28 located); six `lang-extended` grammars alone are 21.46 MiB (C# 5.06, Scala 3.71, Haskell 3.62, Swift 3.50, Kotlin 3.25, SQL 2.32). Decided (user-confirmed): split `lang-extended` into 21 individual Cargo features, same defaults — `team`/`custom` keep enabling all of them, published archives unchanged. Fixed: each of the 21 grammars gates only its own `dep:tree-sitter-x`; `lang-extended` is their union; every `Language` variant, dispatch arm and shared helper gated on it moved to the owning feature (or, for the 5 variants riding a core-only grammar, stayed on `lang-extended`). Exit met: a release build without the six heaviest languages is 23,367,344 B (22.29 MiB) against 45,978,032 B (43.85 MiB) with every language — 21.56 MiB smaller, matching the estimate; the trimmed binary indexes a real `.py`+`.yaml` pair correctly (`performancev1.md` §12.22).
- [x] **P19.10 — Signed Release Provenance**: `release.yml` publishes archives plus `SHA256SUMS.txt` only. Added build-provenance attestation and keyless signing for the archives, with the verification command documented and run once against a real release. `publish-release` now runs `actions/attest-build-provenance` over every `.tar.gz`/`.zip` and keylessly signs each with `cosign sign-blob --bundle` (Sigstore public-good instance, GitHub Actions OIDC, no private key); `docs/release.md` §6/§7 document the `gh attestation verify` / `cosign verify-blob` commands. Third-party actions in the touched job (`attest-build-provenance`, `cosign-installer`, `action-gh-release`) are pinned to a commit SHA, tag kept as a comment — flagged by automated security review since two of them now run with `id-token`/`attestations` write. Exit met for provenance: `gh attestation verify weave-v1.0.2-x86_64-unknown-linux-gnu.tar.gz --repo ragubaran/weave-graph` passed (exit 0) against the real `v1.0.2` release, decoding to a SLSA v1 provenance statement naming all 12 published archives by SHA-256 digest and a builder id of `https://github.com/ragubaran/weave-graph/.github/workflows/release.yml@refs/tags/v1.0.2`. `cosign verify-blob` against the `.sigstore.json` bundle (the agent session had no `cosign` binary available and automated policy declined to fetch and run one) was run by the repo owner against the real `v1.0.2` archive and its signature checked out, closing the second verification command. Follow-up found while cutting `v1.0.2`: `prepare-tag` only pushed the `release/<tag>` branch on manual `workflow_dispatch` with `create_tag: true`, so the ordinary `git push origin main --tags` path this release actually used (§7 of `docs/release.md`) left no `release/v1.0.2` branch — made by hand, then fixed so `prepare-tag` pushes it unconditionally (idempotent: skipped if the branch already exists on `origin`) regardless of how the tag arrived.

Agent workflow skills (from the same prior-art review):

- [x] **P19.11 — Agent Skill Files**: A tracked `skills/` directory with one workflow per task: explore, change (impact before the edit, working-tree impact and candidate tests after), review and verify. Each file says when to use it and which sibling to use instead; each steps through `weave verify`'s `pass`/`fail`/`incomplete` exit codes (0/1/2) and names the edition it needs (`weave verify` needs `federation`, shipped in `weave`/Standard; `weave pr-review` and `weave policy` need `pr-review`/`policy-lint`, `weave-custom`/Custom only — `review.md` points Standard-tier users at `weave blast` instead). Exit met: `skill_files_never_name_an_unknown_weave_subcommand` (`main.rs`'s `tests.rs`) reads the compiled `clap::Command` tree via `Cli::command()` and fails if any `weave <subcommand>`/`weave <subcommand> <nested>` mentioned across `skills/*.md` isn't a real node in it — runs under `--features custom,hygiene` (the build with every mentioned subcommand compiled in). Any adoption effect is measured only through P18.17's billed protocol as an added variant, never asserted; not measured here.
- [x] **P19.12 — Callable-API Listing Before a Write**: For one file, list the exported signatures of the modules it imports, so an agent sees what exists before writing a call — prevention, where P19.3 is detection. Depends on P19.1 and GRAPH-06 (`performancev1.md` §12.19), whose module anchors give the stored graph real file-to-file `IMPORTS` edges to build this on. Fixed: new MCP tool `weave_imports` follows a file's `<module>` anchor's `IMPORTS` edges and returns each target's signature, grouped by file, through the same `WiringCard` shape `weave_file_api` already renders — unfiltered by exported-visibility rules, since `weave-graph-mcp` deliberately does not depend on `weave-graph-parse` (which owns `contract::visibility_rule`) and a resolved `IMPORTS` edge already implies "the thing actually imported." Exit met: token cost measured with the P18.0 harness (`token_harness.rs`) against this repo's own crates — reading every imported file's full source (today's only option) costs a median 5,096 cl100k tokens per file; `weave_imports` returns the same information in one call for a median 128 cl100k tokens, a ~40x reduction (`performancev1.md` §12.21).
- [x] **P19.13 — Untested-Change Finding in `weave pr-review`**: Flag changed symbols with no test caller in the graph. Depends on P19.2, since test calls sit inside assertions. Fixed: `BlastReport.untested_touched` (`blast.rs`) is `exported_touched` filtered to symbols with no `CALLS_EXACT`/`CALLS_DYNAMIC` caller edge whose source passes `is_runnable_test` — scoped to exported symbols only, the same boundary `exported_touched` already draws (a changed private helper has no public contract at stake). `pr_review.rs`'s `untested_change_findings` groups per file, `warning` severity, same shape as `verify_findings`. Exit met: of P18.15's five mutations, four sit inside already-private helpers (`bfs_within_many`, `comment_lines_above`, a module-private `const`), correctly out of this exported-only check's scope; the one `pub fn` among them (`is_test_path`, confirmed by P18.15 to have a real test caller) is correctly never flagged (precision). Recall confirmed with a dedicated fixture: `untested_touched_flags_an_exported_symbol_with_no_test_caller` (`blast/tests.rs`) builds a real two-function PR where one function has a real (non-naming-convention) test caller and its sibling has none — only the sibling is flagged.

Considered, not adopted: solver-backed equivalence proofs for refactors. They work for small side-effect-free expression languages, not for the general-purpose languages weave indexes, and a solver is a heavy native dependency against Core Invariants 4 and 8. The closest honest substitute — exported-contract hash, signatures and caller sets all unchanged — stays unscheduled.

Performance investigations (measure first, decide after):

- [x] **P19.14 — Real-Repository Memory vs. Core Invariant 4**: Profiled (`performancev1.md` §12.17): re-indexed `kubernetes` from scratch with the real shipped-default binary (`--features custom`, `lang-extended`+`fts`+`vector` all Cargo defaults), 1,252,050 symbols. Core graph-building (parse/project-index/edge-resolve/index-recreate) peaks at only 323.1 MiB — the `optional` stage (FTS5 + vector embeddings, on by default in every shipped tier) peaks at 1,022.1 MiB and consumes 71.0% of total wall time, the real driver behind the invariant's real-world overshoot. Profiling only; the product decision (real-corpus gate vs. restated scope) is still open (PERF-G20).
- [x] **P19.15 — `callers` Latency Asymmetry on `torvalds/linux`**: Profiled (`performancev1.md` §12.18): not a direction-based bug but two orthogonal cost drivers. `callees`/`impact` rebuild the full CSR (`CsrGraph::load`) on every call, a cost scaling with total repo edge count. `callers` runs an unbounded-depth BFS, one SQL round-trip per node, scaling with the queried symbol's caller-closure size — confirmed to not finish in 120 s for a 162,770-caller hub symbol. Cross-validated on `linux` and `kubernetes`, matching the original measurement for these reasons. Profiling only, no fix (PERF-G21).
- [x] **P19.16 — Exit Gate: Re-Run the Phase 18 Evaluations**: After P19.1–P19.7, P18.13, P18.14, P18.15 and P18.16 were re-run and recorded before/after in `performancev1.md` §12. P18.18 was first left unmeasured (no fresh full clone was available) and re-run afterwards on a fresh clone: hunk ≤ file 15/15, hunk precision 15/15, 73% smaller (`performancev1.md` §12.9).

---

## 20. Cross-Phase Dependency & Delivery Topology

```mermaid
flowchart LR
    P1["Phase 1: Core Engine ✅"] --> P2["Phase 2: Ecosystem & Federation ✅"]
    P2 --> P3["Phase 3: Enterprise Governance ✅"]
    P1 --> P4["Phase 4: Performance & Spill Hardening ✅"]
    P3 --> P7["Phase 7: Search & FTS5 Tuning ✅"]
    P3 --> P9["Phase 9: Verification & Submodules ✅"]
    P4 --> P10["Phase 10: Agent Efficiency & SCIP ✅"]
    P9 --> P11["Phase 11: Risk-Scored PR Review ✅"]
    P1 --> P12["Phase 12: Extractor Version Gate ✅"]
    P1 --> P13["Phase 13: TSX, Provenance & MCP Spec ✅"]
    P4 --> P14["Phase 14: Multi-Core Arena Pipeline ✅"]
    P11 --> P15["Phase 15: Pluggable Code Hygiene ✅"]
    P1 --> P16["Phase 16: Long-Tail Language Fallback ✅"]
    P9 --> P17["Phase 17: AI-Code Security Audits ✅"]
    P10 --> P18["Phase 18: Agent Token Efficiency & Precise Blast ✅"]
    P18 --> P19["Phase 19: Graph Accuracy, Footprint & Agent Skills ✅"]
    P7 --> P8["Phase 8: Learned BGE Embeddings ✅"]
    P2 -.-> P5["Phase 5: Generative Local Assistant ⏸️ Held"]
    P2 -.-> P6["Phase 6: CLI Turso Selector ⏸️ Deferred (Turso Full-Feature)"]
```
