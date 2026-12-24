# Weave Graph (`weave`): Product Requirements & Capability Specification

> **Document Role**: Authoritative Business & Functional Product Specification (Lead Business Analyst)  
> **Current Production Baseline**: Release [`v1.0.2`](https://github.com/ragubaran/weave-graph/releases/tag/v1.0.2) (adds signed build provenance + Sigstore signing; `v1.0.1` remains the baseline for all Phase 1–17 "Delivered" rows below)  
> **Companion Engineering Roadmap**: [`docs/impl.md`](impl.md) (Phase 1–19 milestone tracker & verification evidence)  
> **Empirical Performance Baseline**: [`docs/performancev1.md`](performancev1.md) · **Open / Deferred Register**: [`docs/issues.md`](issues.md)

---

## 1. Executive Summary & Business Problem

### 1.1 Business Problem
Engineering organizations adopting AI coding assistants (Claude Code, Cursor, Codex, Windsurf, Copilot) and automated CI governance face three structural bottlenecks:

1. **Context-Window Waste & Refactoring Regressions**: Without a deterministic call and reference graph, AI coding agents rely on multi-turn text `grep` loops—burning token budgets, missing indirect callers, and introducing breaking changes across shared modules.
2. **Data-Sovereignty & Compliance Barriers**: Regulated enterprises (financial services, healthcare, defense, and private SaaS monorepos) prohibit uploading proprietary source code to third-party cloud indexers or external embedding APIs.
3. **Heavyweight Tooling Overhead**: Language-server clusters and JVM/Node-based static analyzers frequently consume gigabytes of RAM, fail on polyglot repositories, or lack deterministic CI risk-gating semantics.

### 1.2 Product Value Proposition
**Weave Graph (`weave`)** is an ultra-lightweight, deterministic, 100% offline code-intelligence and architecture-governance engine built in pure Rust:

- **Instant Structural Context for AI Agents & Developers**: Parses multi-language repositories via Tree-sitter into an embedded SQLite database (`.weave/graph.db`) and a 32-bit Compressed Sparse Row (`CompactCsr`) graph, answering callers, callees, shortest paths, and transitive blast radius in milliseconds over CLI or a localhost-only Model Context Protocol (MCP) server.
- **Zero Cloud Egress & Predictable Resource Envelope**: Executes 100% deterministically on CPU with zero LLM or network dependencies in the core tier (`12.84 MiB` core binary, `57 MiB` peak RSS at `500,000` symbols — passing the `<= 80 MiB` budget).
- **Deterministic PR Risk & Architecture Governance**: Consolidates change blast radius, cross-repository contract drift, YAML architectural boundary linting, AI-code invariant checks, and code-hygiene scoring into portable CI gates (`weave blast`, `weave verify`, `weave pr-review`).

---

## 2. Target Stakeholders & Packaging Tiers

Weave Graph strictly separates **compile-time packaging tiers** (which capabilities are linked into the binary) from **runtime repository topology** (`weave init --mode single` vs. `--mode multiple`). Capabilities an organization does not use cost zero binary bloat, zero idle RAM, and zero attack surface.

### 2.1 Stakeholder Personas

| Persona | Primary Pain Point | Primary Surface | Recommended Tier |
| :--- | :--- | :--- | :--- |
| **Individual Developer & AI Agent Host** | High token consumption, slow `grep` discovery, broken callers during refactors | `weave init`, `weave index`, `weave query`, `weave serve --mcp` | **Standard (`weave`)** |
| **Multi-Repo / Platform Tech Lead** | Cross-repo API drift, undocumented Markdown/ADR links, unreviewed PR blast radius | `weave link`, `weave check-contracts`, `weave verify`, `weave blast` | **Standard (`weave`)** |
| **Regulated Enterprise / SecOps Architect** | Air-gapped execution, path-scoped access control, enforceable layer rules, CI audit trail | `weave pr-review`, `weave policy`, `weave rbac`, `weave sync`, `weave traces` | **Self-Hosted (`weave-custom`)** |

### 2.2 Prebuilt Distribution Variants (`v1.0.1`)

There are exactly two release tiers. Automated GitHub Releases (`.github/workflows/release.yml`) ship one prebuilt binary per tier across 6 OS/CPU targets (`x86_64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`). Both are built without `--no-default-features`, so both carry `lang-extended`:

| Release Tier | Binary / Build Flag | Linux `x86_64` Size, as published | Same build with `--no-default-features` | Included Capabilities |
| :--- | :--- | ---: | ---: | :--- |
| **Standard** | `weave` (`--features team`) | `44.50 MiB` | `13.63 MiB` | Core + `lang-extended` (21 extra Tree-sitter grammars), `docs` (Markdown/Obsidian wikilinks & `.canvas`), `federation` (multi-repo contracts & `weave verify`), `fts` (SQLite FTS5 BM25 + `weave_find_all`), `vector` (`sqlite-vec` plumbing), `viz` (`weave viz`), `watch` (`weave watch`) |
| **Custom** | `weave-custom` (`--features custom`) | `44.95 MiB` | `14.08 MiB` | `team` + `rbac` (query-layer masking + SCIM 2.0), `policy-lint` (`.weave/policy.yaml`), `pr-review` (`weave pr-review`), `hub` + `hub-provenance` (signed snapshot sync), `provenance`, `otel`, `framework-routes` (route extraction for Flask, Spring Boot, Axum, Gin) |

Not release tiers, both built from source:

- **Minimal core build** — `--no-default-features`, `12.84 MiB` on Linux `x86_64`: 8 core Tree-sitter languages + long-tail fallback extractor, SQLite WAL store, `CompactCsr`, `weave query`, `weave blast`, `weave import-scip`, `weave hooks`, 8 unconditional MCP tools. It is the size and memory envelope the CI budget gates measure.
- **Optional add-ons** — `--features <flag>` on top of either tier (`+28 KiB` for `hygiene`, `+1.49 MiB` for `vector-bge`): `hygiene` (AST + SimHash code hygiene), `vector-bge` (offline `BAAI/bge-small-en-v1.5` semantic embeddings), `notes`, `slm` (`weave ask` / `weave journal`), `http-compression`, and `github-auth` (which pulls in `rbac`, so it belongs on Custom). `framework-routes` is also a standalone opt-in on Standard (it ships by default on Custom). `python` (PyO3 wheel via `maturin`) is its own artifact.

### 2.3 Runtime Topology Modes (`.weave/config.toml`)

Both `weave` and `weave-custom` support the same two runtime modes:
1. **`mode = "single"`** *(default)*: Standalone repository or monorepo indexed into `.weave/graph.db` (or a relocated `[storage] home` directory).
2. **`mode = "multiple"`**: Composes isolated local repository subgraphs via `[federation] linked_repos` without requiring a central server.

---

## 3. Non-Negotiable Operational & Security Requirements

Every release and phase deliverable is governed by nine mandatory business and engineering invariants:

1. **Zero-LLM Deterministic Core**: Graph construction, parsing, SQLite persistence, and MCP tools execute 100% deterministically without an LLM or network dependency.
2. **Crash-Resilient Atomic Indexing**: Bulk rebuilds stage into `.weave/graph.db.rebuild` (using single-pass `edges.spill` temporary call-site spill files protected against symlink TOCTOU) and atomically `rename(2)` over `.weave/graph.db`. Interrupted runs never corrupt the active database.
3. **Bidirectional Edge Integrity**: Incremental file updates purge both outbound (`source_id`) and inbound (`target_id`) edges before re-inserting symbols, preventing orphaned callers.
4. **Strict Resource Envelope**: Peak indexing memory must not exceed `80 MiB` RAM on the `500,000`-symbol benchmark gate (`57 MiB` verified on Linux), and core binaries must stay `< 15 MiB`.
5. **Zero Network in Base Tier**: Default/core builds link zero HTTP or network-runtime crates.
6. **Loopback-Only MCP Default**: `weave serve --mcp` binds exclusively to `127.0.0.1` / loopback unless an explicit override flag is supplied by the operator.
7. **Query-Layer RBAC Enforcement**: When `rbac` is compiled in and `--as <subject>` is active, visibility masking is enforced inside the storage/traversal boundary—never as an export-only filter—so CLI queries, reports, blast radius, hygiene, and MCP tools share one uniform security guard.
8. **Compile-Time Feature Isolation**: Enabling optional features must not regress default-build query latency or idle RSS (`scripts/feature_isolation.sh` CI gate).
9. **Empirical Ground Truth**: Documentation, CLI help, and benchmarks report only implemented capabilities and reproducible measurements.

---

## 4. Authoritative Configuration Contract

Only sections corresponding to active workflows need to be declared in `.weave/config.toml`; omitted sections remain inert.

```toml
mode = "single"                        # "single" | "multiple"

[storage]
home = "/optional/central/vault/repo"  # overrides <repo>/.weave/ (also via WEAVE_HOME)

[federation]                           # feature: federation (in `weave` & `weave-custom`)
linked_repos = ["../shared-auth"]
staleness_policy = "warn"              # "warn" | "strict" | "ignore"

[vector]                               # feature: vector (in `weave` & `weave-custom`)
allow_mock = false                     # gates mock-fnv-v1 writes to vec_chunks (default: false)
# provider = "bge"                     # opt-in learned embeddings (feature: vector-bge)

[watch]                                # feature: watch (standalone opt-in)
enabled = true
debounce_ms = 2000
blast_radius_ceiling = 200

[report]
format = "all"                         # "canvas" | "html" | "all"
auto_open = false

[viz]                                  # feature: viz (standalone opt-in)
report_type = "static"                 # "static" | "server"

[rbac]                                 # feature: rbac (in `weave-custom`)
require_identity = true                # requires `--as <subject>` on `weave serve --mcp`

[rbac.users]
"alice@corp.internal" = ["internal", "allow-drift"]
"contractor@partner.io" = ["guest"]

[rbac.scim]
token = "<bearer-secret>"              # authenticates `weave rbac serve-scim`

[hub]                                  # feature: hub (in `weave-custom`)
url = "http://weave-hub.internal:8080"
snapshot_retention = 20
token = "<bearer-secret>"

[slm]                                  # feature: slm (standalone opt-in)
model = "qwen2.5-coder-0.5b"           # local GGUF model name under ~/.cache/weave/models/
```

Declarative governance files (evaluated when `policy-lint` / `federation` are compiled in):
- **`.weave/policy.yaml`**: Architectural layer ownership and forbidden cross-module dependency rules (`weave policy lint`, `weave policy drift`).
- **`.weave/contracts.yml`**: Submodule boundary rules (`submodules.*`), unresolved phantom-symbol rules (`ai.phantom_symbols.*`), direct-caller guard allowlists (`required_guards`), and AI-code safety invariants (`ai.invariants.*`).

---

## 5. Portfolio Capability Matrix (`Phases 1–19`)

Every phase below maps 1-to-1 to the engineering delivery roadmap in [`docs/impl.md`](impl.md):

| Phase | Capability Domain | Build Tier / Flag | Business Outcome | Delivery Status |
| :--- | :--- | :--- | :--- | :--- |
| **Phase 1** | Core Engine & Developer Experience | Standard, Custom | Deterministic AST indexing, SQLite WAL store, CSR traversal, CLI queries, `weave report`, localhost MCP server | **Delivered (`v1.0.0`)** |
| **Phase 2** | Multi-Asset & Ecosystem Federation | `team` + add-ons (`notes`, `watch`, `viz`, `slm`, `python`, `hub`) | Markdown/Obsidian graph, multi-repo contracts, `weave blast`, local git hooks, pinned notes, watcher, HTML viz | **Delivered (`v1.0.0` / `v1.0.1`)** |
| **Phase 3** | Self-Hosted Enterprise Governance | `custom` (`rbac`, `policy-lint`, `otel`, `hub-provenance`, `fts`, `vector`) | Query-layer RBAC + SCIM 2.0, YAML boundary linting, OTLP trace overlays, signed hub registry, lexical/vector retrieval | **Delivered (`v1.0.1`)** |
| **Phase 4** | Developer Performance, Review Evidence & CI Gates | Standard, Custom (`fts`; `http-compression` add-on) | `<80 MiB` 500k RSS (`57 MiB`), single-pass `edges.spill`, bounded fan-out, lazy MCP CSR, `weave blast` review bundle, gzip transport | **Delivered (`v1.0.1`)** |
| **Phase 5** | Generative Local Assistant & Vision Ingestion | `slm` (generative extension) | Explicit-only local generative Q&A worker (building on Phase 2's shipped deterministic `weave ask` router); vision ingestion deferred | **Held (Product Decision)** |
| **Phase 6** | CLI Turso Backend Selector | `turso` (library-only today) | User-facing CLI flag to select embedded `libSQL`; deferred until Turso ships a full-feature release and gains adoption (also pending write parity vs. `rusqlite` and dual-`sqlite3.c` symbol isolation) | **Deferred (Turso Full-Feature Release)** |
| **Phase 7** | Search Precision & Storage Tuning | Standard, Custom (`fts`) | FTS5 `body`/`doc_comment` + contentless-delete `content=''`, `contentless_delete=1`, fuzzy symbol suggestions, WAL checkpoint valve, literal grep fallback | **Delivered (`v1.0.1`)** |
| **Phase 8** | Learned Semantic Embeddings (BGE) | `vector-bge` (optional add-on) | Offline checksum-verified `bge-small-en-v1.5` provider (`[vector] provider = "bge"` across CLI & MCP `weave_search_semantic`), pull/status CLI, and held-out `Recall@3`/`nDCG@3` quality gate (`weave vector doctor`) | **Delivered (opt-in `vector-bge`)** |
| **Phase 9** | Deterministic Verification & Submodule Contracts | `custom` (`federation`, `policy-lint`, `rbac`, `hub`) | Tri-state (`pass`/`fail`/`incomplete`) `weave verify` & `weave_verify`, git submodule drift filtering, `.weave/contracts.yml` | **Delivered (`v1.0.1`)** |
| **Phase 10** | Agent Context Efficiency & SCIP Precision | Standard, Custom (`fts`; `framework-routes` add-on) | Cgroup-aware indexing budget, `weave_explore`, `weave_check_freshness`, `weave_find_all`, edge provenance, `weave import-scip`, route pilot | **Delivered (`v1.0.1`)** |
| **Phase 11** | Consolidated Risk-Scored PR Review | `pr-review` (in `weave-custom`) | Single CI review artifact (`weave pr-review`) with severity/waive/fail-on, stacked branches, multi-lane scoring, JSON/HTML, run history | **Delivered (`v1.0.1`)** |
| **Phase 12** | Extractor-Version Reindex Invalidation | Standard, Custom | `.weave/extractor_version` stamp & snapshot-cache purge ensuring parser upgrades automatically trigger clean rebuilds | **Delivered (`v1.0.1`)** |
| **Phase 13** | Tree-Sitter Accuracy & MCP Protocol Conformance | Standard, Custom | Dedicated TSX grammar, `weave query path:!<prefix>` exclusion, import-provenance filtering, Rust `REFERENCES` edges, MCP version negotiation | **Delivered (`v1.0.1`)** |
| **Phase 14** | Core-Aware Multi-Threaded Indexing | Standard, Custom | Arena `StringInterner`, inline `ProjectIndex`, overlapped Rayon producer/SQLite writer, deferred index rebuild, `WEAVE_INDEX_TIMINGS=1` | **Delivered (`v1.0.1`)** |
| **Phase 15** | Pluggable Code Hygiene Scorer | `hygiene` (optional add-on) | Zero-dependency AST + 40-dim SimHash hygiene analyzer (`weave hygiene`, `weave_hygiene`, `weave pr-review --hygiene`) | **Delivered (`v1.0.1`)** |
| **Phase 16** | Long-Tail Language Fallback Tier | Standard, Custom | Deterministic regex symbol extraction for Perl, Groovy, Julia, F#, Clojure, OCaml, assembly, Protobuf, GraphQL, CMake, `Makefile`, `Dockerfile` | **Delivered (`v1.0.1`)** |
| **Phase 17** | Deterministic Security for AI-Generated Code | Custom (`pr-review`, `policy-lint`) | Guardrail-file tampering blocker in `pr-review`, plus undocumented-`unsafe`, panic-macro, `#[allow]`, citation, and secret-pattern checks in `weave verify` | **Delivered (`v1.0.1`)** |
| **Phase 18** | Agent Token Efficiency & Precise Blast Radius | Standard, Custom | Fewer agent tokens and round trips per question (signatures in wiring cards, static MCP `instructions`, lossless grouped output, paging), and smaller, more accurate PR blast reports (hunk-level touched symbols, wider test detection, one-pass caller traversal) | **Delivered** |
| **Phase 19** | Graph Accuracy, Index Footprint & Agent Workflow Skills | Standard, Custom + release CI | Blast radius that crosses crate boundaries and sees calls inside macros, a phantom check that suppresses standard-library noise, smaller indexes on repositories with large data files, honestly measured and gated release archives, agent skill files for weave's own workflows, and signed build provenance for release archives | **Delivered (`v1.0.2`)** |

---

## 6. Functional Specifications by Phase

### Phase 1 — Core Engine & Developer Experience *(Delivered)*
- **Business Goal**: Provide every developer and local AI coding agent with zero-configuration, offline structural code intelligence in a single binary.
- **Functional Scope**:
  - Multi-language Tree-sitter extraction producing symbol spans, signatures (`WiringCard`), and call/type edges resolved via `ProjectIndex`.
  - Authoritative SQLite WAL persistence (`weave-graph-store-sqlite`) with forward-checked schema migrations (`v1`–`v12`), atomic staged full rebuilds, and git-diff incremental reindexing with bidirectional edge cleanup.
  - Read-optimized 32-bit `CompactCsr` adjacency lists (`roaring` bitmaps) powering `weave query` (`callers`, `callees`, `impact`, `path`), `weave report` (Markdown + Obsidian JSON Canvas), and `weave export`.
  - Loopback-default `weave serve --mcp` with automatic external-reindex live reload and per-tool `max_tokens` progressive context shedding.

### Phase 2 — Multi-Asset Knowledge & Ecosystem Federation *(Delivered)*
- **Business Goal**: Connect source code to architectural documentation, sibling microservice repositories, and pull-request blast-radius workflows without requiring hosted infrastructure.
- **Functional Scope**:
  - **`docs`**: Streaming `pulldown-cmark` parser indexing Markdown notes, Obsidian wikilinks (`[[Note#Heading]]`), and backtick code references (`EXPLAINS_RATIONALE`).
  - **`federation`**: Local multi-repo graph composition (`weave link`), persisted composite subgraphs (`weave query-federated`, `weave report-federated`), Tarjan SCC cycle detection, public API contract hashing (`weave check-contracts`), and deprecation impact plans (`weave plan-migration`).
  - **PR Blast Radius & Git Hooks (both tiers)**: `weave blast --base <ref>` computes affected symbols, callers, tests, and contract surfaces; `weave hooks install` wires offline `pre-push` checks.
  - **Optional Productivity Modules**: Pinned symbol notes with content-hash staleness (`notes`), debounced file-watcher with blast-radius ceiling (`watch`), offline HTML visualizer (`viz`), deterministic terminal intent router (`slm`: `weave ask`, `weave journal`, `weave slm review-rules`), PyO3 analytics wheel (`python`), and snapshot sync client (`hub`).

### Phase 3 — Self-Hosted Enterprise Governance *(Delivered)*
- **Business Goal**: Enable regulated enterprises to deploy AI-assisted code intelligence inside air-gapped VPCs with enforceable access controls, architectural rules, and auditability.
- **Functional Scope**:
  - **`rbac`**: Path-scoped visibility policies (`[rbac.users]`), storage/query-layer node masking (`--as <subject>`, `--require-as`), waiver privilege enforcement (`"allow-drift"`), and RFC 7643 SCIM 2.0 user/group provisioning (`weave rbac serve-scim`).
  - **`policy-lint`**: Declarative YAML boundary enforcement (`weave policy lint`) and architectural drift/orphan reporting (`weave policy drift`, distinguishing RBAC-masked inbound edges from true orphans).
  - **`otel`**: OTLP JSON span ingestion (`weave traces`) overlaying p50/p95 latency and error rates onto graph nodes.
  - **`hub` & `hub-provenance`**: Self-hosted `weave-registry` with per-repo disk-spool partitioning, 5 MiB chunked uploads, bearer token auth, and pre-commit `HMAC-SHA256` / `Ed25519` signature verification.
  - **`fts` & `vector`**: BM25 full-text search with developer synonym expansion (`weave search`) and `sqlite-vec` quantized vector retrieval scaffolding (`[vector] allow_mock` gated).

### Phase 4 — Developer Performance, Evidence-Based Review & CI Gates *(Delivered)*
- **Business Goal**: Guarantee predictable memory, disk, and latency envelopes across laptops, CI containers, and million-symbol monorepos.
- **Functional Scope**:
  - Single-pass `edges.spill` indexing (eliminating duplicate Tree-sitter parsing), bounded `AMBIGUOUS_HEURISTIC` candidate expansion, lazy MCP `CsrGraph` loading, and `[vector] allow_mock = false` default gating.
  - Evidence-complete `weave blast` review payloads (`indexed_sha`, RBAC-filtered `candidate_tests`, `dynamic_edges`, `unresolved_refs`).
  - Size-checked HTTP gzip compression (`http-compression` / Hub snapshot transfer) and reproducible CI profile/envelope gates (`scripts/profile_matrix.sh`, `scripts/pipeline_rss.sh`, `scripts/feature_isolation.sh`).

### Phase 5 — Explicit On-Demand Generative Local Assistant *(Held by Product Decision)*
- **Business Scope**: Extends Phase 2's shipped deterministic `weave ask` router with an explicit-invocation-only local generative Q&A worker (never invoked during indexing, watch, or MCP calls), enforcing RBAC before prompt assembly. Vision/diagram ingestion (`P5.2`) is independently deferred with no committed schedule.

### Phase 6 — CLI Turso Storage Selector *(Deferred Until Turso Full-Feature Release)*
- **Business Scope**: Keeps `weave-graph-store-turso` as a tested Rust library crate while deferring any CLI `--backend turso` selector until Turso ships a full-feature release and gains adoption, embedded `libSQL` closes its 15–25% batch-insert gap against `rusqlite`, and static `sqlite3.c` symbol collisions within a single binary are resolved.

### Phase 7 — Search Precision & Storage Tuning *(Delivered)*
- **Business Goal**: Maximize lexical search recall and minimize SQLite disk amplification on large codebases.
- **Functional Scope**: Contentless-delete FTS5 (`content=''`, `contentless_delete=1`, eliminating `890 MiB` of duplicated text on `torvalds/linux`), `body`/`doc_comment` indexing, case-insensitive/Levenshtein symbol-resolution suggestions across CLI and MCP, growth-based WAL checkpointing, Python/Conda virtualenv marker exclusions (`pyvenv.cfg`, `conda-meta`), literal grep fallback on zero FTS hits, and `direct` vs. `metadata` evidence labels on semantic results.

### Phase 8 — Learned Semantic Embeddings (`BAAI/bge-small-en-v1.5`) *(Delivered — Opt-In `vector-bge`)*
- **Business Goal**: Provide 100% offline neural semantic code search for teams that build with `--features vector-bge`, without inflating default release binaries or imposing CPU embedding latency on structural/FTS workflows.
- **Functional Scope**:
  - Offline `BgeEmbeddingProvider` (`candle` BERT, 384-dim `[CLS]`-pooled, L2-normalized) with SHA-256 model fingerprint enforcement (`validate_model_id` rejects stale/mismatched vector indexes) and `[vector] provider = "bge"` routing across `weave index`, `weave search --semantic`, and MCP `weave_search_semantic`.
  - Checksum-verified model management (`weave vector pull-bge-model` with caller-supplied SHA-256 digests and temp-file atomic install, plus `weave vector status`) and held-out `Recall@3` / `nDCG@3` quality gate (`weave vector doctor`, passing `100%` / `1.000` on real `BAAI/bge-small-en-v1.5` weights).
  - Kept strictly opt-in (`--features vector-bge`, `+1.49 MiB` stripped binary delta; excluded from prebuilt `weave` / `weave-custom` archives) because CPU-only BGE indexing costs `~1,365×` more wall time than structural/FTS indexing (`2,894.8 s` on this repo's `1,259` chunks) and `weave vector doctor`'s fixed 10-snippet gate separates distinct topics rather than close paraphrases (measured in [`performancev2.md`](performancev2.md) §4).

### Phase 9 — Deterministic Verification & Submodule Contract Checking *(Delivered)*
- **Business Goal**: Catch AI-hallucinated symbol calls and cross-submodule contract regressions deterministically before code enters review.
- **Functional Scope**: Tri-state (`pass` / `fail` / `incomplete`) `weave verify` CLI and `weave_verify` MCP tool, automatic `.gitmodules` boundary discovery, consumer-scoped submodule drift checks, declarative `.weave/contracts.yml` (`required_guards`, `submodules.*`, `ai.phantom_symbols.*`), and optional `github-auth` identity resolution.

### Phase 10 — Agent Context Efficiency & SCIP Precision Import *(Delivered)*
- **Business Goal**: Reduce AI-agent round trips while clearly distinguishing compiler-exact edges from static heuristics.
- **Functional Scope**: Linux cgroup v2 memory/CPU admission budgeting, one-call budgeted `weave_explore`, live working-tree `weave_check_freshness`, exhaustive `weave_find_all`, persisted edge provenance (`extractor`, `resolution_kind`, `precise: true` filtering), composable `path:`/`lang:`/`kind:`/`edge:` query filters, zero-dependency `.scip` protobuf precision importer (`weave import-scip`), and opt-in `framework-routes` extraction (Flask, Spring Boot, Axum, Gin).

### Phase 11 — Consolidated Risk-Scored PR Review *(Delivered)*
- **Business Goal**: Give CI pipelines and human reviewers one deterministic, auditable risk verdict per pull request (`weave-custom`).
- **Functional Scope**: `weave pr-review` computing a fixed-threshold risk score (`low`/`medium`/`high`/`critical`) and portable `blocker`/`warning`/`info` findings across blast radius, oversized-diff advisories, contract drift, policy violations, and phantom symbols—complete with RBAC-checked `--waive`/`--reason`, `--fail-on`, stacked-branch (`--stack-base`) and multi-lane (`--lane`) analysis, `--format markdown|json|html`, `--check-remote`, and queryable SQLite run history (`--history`).

### Phase 12 — Extractor-Version-Aware Reindex Invalidation *(Delivered)*
- **Business Goal**: Prevent stale graph edges from surviving binary upgrades when source files themselves have not changed.
- **Functional Scope**: `.weave/extractor_version` stamp (`EXTRACTOR_VERSION`) checked across both `try_fast_path` and incremental reindex, automatically purging `.weave/cache/` branch snapshots and forcing a clean rebuild on version mismatch.

### Phase 13 — Tree-Sitter Accuracy & MCP Protocol Conformance *(Delivered)*
- **Business Goal**: Eliminate silent symbol drops in JSX/TSX codebases, false cross-package call edges, and MCP handshake incompatibilities.
- **Functional Scope**: Dedicated `Language::Tsx` routing, `weave query path:!<prefix>` exclusions, imported-symbol module provenance filtering (TS/JS, Python, Rust), Rust function-as-value `REFERENCES` edges, and dynamic MCP protocol version negotiation (`2025-06-18`, `2025-03-26`, `2024-11-05`) with strict JSON-RPC `2.0` validation.

### Phase 14 — Core-Aware Multi-Threaded Indexing *(Delivered)*
- **Business Goal**: Scale indexing throughput linearly with available CPU cores while keeping 500k-symbol peak RAM comfortably below `80 MiB`.
- **Functional Scope**: Randomized arena `StringInterner`, dense inline `ProjectIndex::first_candidate`, Rayon-parallel node/edge construction overlapped with a dedicated SQLite writer thread, core-scaled parse chunks, deferred non-unique index creation on staged rebuilds, and `WEAVE_INDEX_THREADS` / `WEAVE_INDEX_TIMINGS=1` observability.

### Phase 15 — Pluggable Code Hygiene Scorer *(Delivered)*
- **Business Goal**: Quantify structural code smells and copy-paste duplication alongside graph symbols for agent self-check and PR review without adding third-party dependencies.
- **Functional Scope**: Opt-in `hygiene` Cargo feature (`+28.19 KiB`) implementing `HygieneAnalyzer` and `AstHygieneAnalyzer` (Tree-sitter AST metrics + 40-dim SimHash duplicate-block detection), exposed via `weave hygiene`, RBAC-enforced `weave_hygiene` MCP tool, and `weave pr-review --hygiene`.

### Phase 16 — Long-Tail Language Fallback Tier *(Delivered)*
- **Business Goal**: Provide symbol-level visibility in polyglot enterprise repositories containing build scripts, schemas, and legacy languages outside the 29 Tree-sitter grammars.
- **Functional Scope**: Deterministic regex fallback symbol extraction for allowlisted extensions (Perl, Groovy, Julia, F#, Clojure, OCaml, assembly, Protobuf, GraphQL, CMake, `Makefile`, `Dockerfile`) with zero impact on the Tree-sitter hot path.

### Phase 17 — Deterministic Security & Invariants for AI-Generated Code *(Delivered)*
- **Business Goal**: Prevent autonomous coding agents from bypassing repository guardrails, leaking credentials, or introducing unsafe/panicking production code.
- **Functional Scope**: `guardrail_modified_finding` (`Severity::Blocker` in `weave pr-review` whenever `.weave/contracts.yml`, `.weave/policy.yaml`, or `.weave/config.toml` is modified) plus deterministic `weave verify` audits (`[ai.invariants]`): undocumented `unsafe` blocks, library panic macros (`unwrap`/`expect`/`panic!`), `#[allow(...)]` lint suppressions, doc-file/date citations in code comments, and hardcoded secret patterns.

### Phase 18 — Agent Token Efficiency & Precise Blast Radius *(Delivered)*
- **Business Goal**: Cut the tokens and round trips an AI agent spends per code question, and make PR blast-radius reports smaller and more accurate. No savings figure is published until a per-request harness measures it.
- **Functional Scope**:
  - **MCP surface**:
    - `weave_file_api` renders declaration signatures.
    - `initialize` returns a static `instructions` string.
    - Tool descriptions say when to use each tool.
    - `trace_calls` and `impact_radius` group hops by file before shedding.
    - `weave_impact_radius` takes `direction` (`callers` default, `callees`, `both`).
    - `weave_explore` takes `focus` (`interface`/`behavior`).
    - `weave_find_all` takes `offset`.
  - **`weave blast`**:
    - Hunk-level touched symbols when the index matches the PR head, with explicit file-level fallback and a `precision` field.
    - Rust/JVM/Jest/RSpec test layouts.
    - Capped markdown lists.
    - One multi-seed CSR traversal per report.
  - **Measurement**: a per-request token harness (`tiktoken-rs` dev-dependency only; results in [`performancev1.md`](performancev1.md) §8) and a multi-repo federation benchmark on eight separately indexed microservices (`scripts/bench_federation.sh`; §9).
  - **Also shipped**: `weave_working_tree_impact` (blast radius of uncommitted edits in one call), an upper-bound token estimate behind every `max_tokens` budget, an 8,000-token default ceiling when a caller sets none, opt-in doc-comment summaries in wiring cards, and `trace_calls` defaulting to one hop.
  - **CI**: PRs to `develop` run CI, superseded PR runs are cancelled, docs-only PRs skip the jobs, and a `pr-review` job posts the blast-radius review on this repo's own PRs; the markdown report lists at most 50 findings.
  - **Evaluations**: five independent-ground-truth evaluations, each with its own reproduction command and limitations in [`performancev1.md`](performancev1.md) §10 — call-graph accuracy against `rust-analyzer scip` edges (63% recall on callable targets), phantom-symbol false positives and mutation recall (4/6, two real misses found), test-selection recall for blast (3/9 overall when first measured, one mutation at 3/3), an LLM-free answer-sufficiency check (18/18 on signatures), and hunk-vs-file blast shrink over 15 real commits (65% smaller, the size invariant held on all 15). The gaps they found were root-caused in Phase 19: Rust calls inside macro arguments (`format!`, `assert!`, `assert_eq!`) are never recorded, which explains both phantom-check misses and every test-selection miss (an earlier "same-file multi-caller" diagnosis was wrong), and Rust imports from sibling workspace crates are treated as external.
  - **Built, not run**: `scripts/eval_agent_adoption.py` (P18.17), a manual, billed agent-adoption protocol. Its MCP plumbing was verified live at zero cost; running the actual model comparison needs live, billed calls, so it stays out of CI and is deferred by choice. Details in [`performancev1.md`](performancev1.md) §10.6.

### Phase 19 — Graph Accuracy, Index Footprint & Agent Workflow Skills *(Delivered)*
- **Business Goal**: Fix the measured accuracy and footprint gaps behind Phase 18's evaluations before building more on the graph, and give agents ready-made workflows for weave's own tools. No improvement is claimed until the Phase 18 evaluations are re-run after the change.
- **Functional Scope**:
  - **Call-graph accuracy** *(delivered, 2026-12-19)*:
    - Rust imports from sibling workspace crates resolve as internal, so blast radius crosses crate boundaries for imported symbols.
    - Calls inside macro arguments are recorded, labeled heuristic.
    - The phantom-symbol check suppresses a standard-library/prelude allowlist on Rust files as a recognized non-issue, and its message states only what is actually checked (no dependency manifest is read, so that claim is gone, not reclassified as a separate status).
    - Re-running the Phase 18 evaluations this targeted: P18.14 recall 4/6 → 6/6 (false positives −24%), P18.15 recall 3/9 → 7/9, P18.13 (single-crate) recall 0.63 → 0.94. A new finding, not in this plan originally: Rust's extractor never indexed a top-level `const` as a symbol, which explained the one P18.15 row still missed. Fixed as `GRAPH-04` (`issues.md`): `const`/`static` items are now indexed, and P18.15 re-run gave 9/9.
  - **Index footprint** *(delivered, 2026-12-19)*:
    - A length bound on stored signatures — in the shared helper and, found while verifying, in each data-file extractor's own independent signature construction.
    - No FTS body for keys in data files (JSON, YAML, TOML, properties); a byte bound on other FTS bodies.
    - Compaction of the staged rebuild before it is published — built, opt-in (`WEAVE_COMPACT_REBUILD=1`). Measured on six large repositories: 6.8–16.2% smaller database for 3.4–5.1% more index time; whether to enable it by default is open.
    - The generated `coverage.json` is no longer tracked.
    - Measured on this repository's own index: `41.77 MiB → 7.01 MiB` (`-83%`), with the pathological file still physically present.
  - **Robustness** *(delivered, 2026-12-20)*: `weave index` no longer aborts on deeply nested generated source (it crashed `rust-lang/rust` and `llvm/llvm-project`); parsing runs on 256 MiB stacks.
  - **Release artifacts** *(delivered)*:
    - CI measures and gates the exact configurations that ship (Cargo defaults on) against the `< 50 MiB` extended target, and every size claim names its artifact.
    - Signed build provenance and a keyless Sigstore signature for every release archive, verified against the real `v1.0.2` release.
    - Per-language grammar features: `lang-extended` split into 21 independent Cargo features, same defaults — a from-source build can now trim languages it doesn't need.
  - **Agent workflow skills** (ideas from a prior-art review of an agent-skills repository): skill files for explore, change, review and verify that branch on `weave verify`'s `pass`/`fail`/`incomplete` exit codes and name the edition they need, checked by a test against the real CLI; a listing of what a file can call before an agent writes the call; an untested-change finding in `weave pr-review`. Solver-backed refactor-equivalence proofs were considered and not adopted.
  - **Performance investigations**: real-repository memory against Core Invariant 4 (`kubernetes` exceeds 80 MiB at 211,159 symbols while the synthetic 500k gate passes), and the `callers` vs. `callees` latency asymmetry on `torvalds/linux`.
  - **Baseline**: [`performancev1.md`](performancev1.md) §11; issue IDs in [`issues.md`](issues.md#phase-19-findings-2026-12-18); milestones P19.1–P19.18 in [`impl.md`](impl.md) §19.

---

## 7. Service-Level Objectives & Verified Baselines (`v1.0.1`, re-measured `v1.0.2`)

Target SLOs are strictly distinguished from empirical measurements verified on a 6-vCPU Linux `x86_64` VM (`11 GiB` RAM, Rust `1.100.0`; full methodology in [`docs/performancev1.md`](performancev1.md)). The `v1.0.1` column is the originally verified release baseline; `v1.0.2` is a direct re-measurement on the same VM after P19.9/P19.10 landed (no indexing or query code changed in that span):

| Metric | Target SLO | Verified `v1.0.1` Measurement | Re-measured `v1.0.2` | Status |
| :--- | :--- | :--- | :--- | :--- |
| **Core Binary Size** (`--no-default-features`) | `< 15.00 MiB` | `12.84 MiB` (`13,465,904` B; `9.67 MiB` on macOS ARM64) | **`12.98 MiB`** (`13,611,056` B) | **Met** |
| **Standard / Custom Binary Size** (`team` / `custom`) | `< 15.00 MiB` (8-lang) / `< 50 MiB` (ext) | 8-language (`--no-default-features`): `13.45 MiB` (`team`) / `13.89 MiB` (`custom`). Shipped `v1.0.1` archives (Cargo defaults on, extended languages; `x86_64-unknown-linux-gnu`, unpacked): `44.51 MiB` (`weave`, `46,674,280` B) / `44.95 MiB` (`weave-custom`, `47,135,176` B) — no CI gate yet (P19.8). | 8-language: **`13.68 MiB`** (`team`, `14,346,344` B) / **`14.14 MiB`** (`custom`, `14,831,464` B). Shipped `v1.0.2` archives: **`44.55 MiB`** (`weave`, `46,717,768` B) / **`45.02 MiB`** (`weave-custom`, `47,202,504` B) — CI-gated at `50 MiB` since P19.8. | **Met** (both targets) |
| **500k-Symbol Peak Indexing RSS** | `<= 80.0 MiB` | `57.0 MiB` (`scripts/pipeline_rss.sh`, `14.21 s` wall clock) | **`60.0 MiB`** | **Met** |
| **500k-Symbol MCP Session Peak RSS** | `<= 80.0 MiB` | `13.0 MiB` (`200` queries, `3 ms/query` avg) | **`24.0 MiB`** (`200` queries, `~25 ms/query` avg) — `weave_impact_radius`'s default direction changed `callees` → `callers` in Phase 18 (P18.11); `callers` is an unbounded-depth BFS (PERF-G21), so this is the known cost of that intentional default, confirmed by re-running the same session with an explicit `"direction":"callees"` argument, which reproduces `13.0 MiB` / `3 ms/query` exactly — not a regression. | **Met** |
| **Local `callers(...)` Query Latency & Recall** | `< 15 ms`, `100%` exact recall | **`7.46–9.06 ms`** CLI (`1.64–2.83 ms/call` batched MCP), **`100.0%`** recall (`8/8` TP) | **Met** |
| **~500 MB Monorepo (`kubernetes/kubernetes`, `383 MiB`)** | Crash-safe, sub-500 MiB DB | **`1m16.40s`**, `209.4 MiB` RSS, **`303.5 MiB`** DB (`core`); `2m00.56s`, `399.2 MiB` DB (`custom`) | **Met** |
| **1 GB+ Monorepo (`torvalds/linux`, `1.9 GiB`, `1.36M` syms)** | Crash-safe, bounded DB | **`5m01.33s`**, `307.8 MiB` RSS, **`972.7 MiB`** DB (`core`); `8m46.20s`, **`1.31 GiB`** DB (`custom`) | **Met** |
| **Workspace & Per-Crate Test Coverage** | `>= 90.0%` lines per crate | **`>= 90.0%`** across every crate (default, `--all-features`, and `weave-graph-python` `96.72%`) | **Met** |
| **Optional Feature Isolation** | `0` default latency regression, `<= 8 MiB` RSS | **All 14 optional features pass** `scripts/feature_isolation.sh` in CI | **Met** |
