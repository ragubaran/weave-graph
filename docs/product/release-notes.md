# Release Notes

## `v1.0.3` — Opt-In Learned Semantic Embeddings (`vector-bge`)

**Release**: tag `v1.0.3`, `release/v1.0.3` branch. Archives are built and published by `.github/workflows/release.yml` on tag push.

### 1. Phase 8: Learned Embeddings (`--features vector-bge`)

- **Offline BGE provider**: `BAAI/bge-small-en-v1.5` (384-dim, `[CLS]`-pooled, L2-normalized) runs locally on CPU via `candle`. Selected with `[vector] provider = "bge"` and used by `weave index`, `weave search --semantic`, and MCP `weave_search_semantic`.
- **Checksummed model install**: `weave vector pull-bge-model --sha256-config <digest> --sha256-tokenizer <digest> --sha256-model <digest>` refuses any file whose sha256 doesn't match the digest you pass. Downloads go to an unpredictable temp file next to the destination, never a fixed `/tmp` path. `weave vector status` reports whether the files are installed.
- **Model fingerprint**: the vector index records the sha256 of the model it was built with; querying with a different model is rejected.
- **Held-out quality gate**: `weave vector doctor` reports `Recall@3`/`nDCG@3` on a fixed corpus and exits non-zero on failure. The real weights score `100%` / `1.000`. The corpus is easy enough that a hash provider also passes, so treat PASS as a topic-separation check.

### 2. Packaging

`vector-bge` is **not** in the prebuilt `weave` or `weave-custom` archives, which are built with the same `team`/`custom` feature sets as `v1.0.2`. Build from source with `--features team,vector-bge` or `--features custom,vector-bge`. It adds `+1.49 MiB` to the 8-language `team` binary (`13.69 MiB` → `15.19 MiB`), and CPU embedding makes indexing much slower (`2,894.8 s` for this repository's `1,259` chunks). Measurements: [`performancev2.md`](../performancev2.md) §4.

### 3. Fixes

- `weave_search_semantic` and `weave search --semantic` now honor the configured `[vector] provider` instead of always using the mock.
- Long chunks are truncated to BERT's 512-token position limit instead of failing.
- Closed a symlink/temp-file race in both the `slm` and `vector-bge` model downloads.

### 4. Re-measured Performance

Binary sizes, 500k-symbol envelope, and `kubernetes`/`linux` index time and size were re-measured on this code (`5154e33`) on the Linux VM: see [`performancev1.md`](../performancev1.md) §§1–7.

---

## `v1.0.2` — Signed Build Provenance & Sigstore Release Signing

**Published Release**: [GitHub Release `v1.0.2`](https://github.com/ragubaran/weave-graph/releases/tag/v1.0.2) (`release/v1.0.2` branch, 12 cross-platform binary archives + `SHA256SUMS.txt`).

### 1. Release Pipeline Hardening (P19.10)

- **Signed Build Provenance**: `.github/workflows/release.yml`'s `publish-release` job now runs `actions/attest-build-provenance` over every published `.tar.gz`/`.zip`, producing a SLSA v1 provenance attestation per archive, verifiable with `gh attestation verify <archive> --repo ragubaran/weave-graph`.
- **Keyless Sigstore Signing**: Each archive is also signed with `cosign sign-blob --yes --bundle <archive>.sigstore.json`, verifiable with `cosign verify-blob` against the GitHub Actions OIDC identity (commands in [`docs/release.md`](../release.md)). Both commands were run against the real `v1.0.2` release and passed.
- **Pinned Third-Party Actions**: `sigstore/cosign-installer`, `actions/attest-build-provenance`, and `softprops/action-gh-release` are now pinned to full commit SHAs (tag kept as a trailing comment), closing a security-review finding on the unpinned installer.
- **Idempotent `release/<tag>` Branch Creation**: `prepare-tag` now always checks for and pushes a `release/<tag>` branch regardless of how the tag arrived (manual tag push, not just `workflow_dispatch`), fixing a gap found while releasing `v1.0.2`.

### 2. Binary Size Re-Measurement (`v1.0.2` vs `v1.0.1`)

No indexing, query, or MCP code changed in this release — only CI/release tooling. Real re-measurements on the same build host show small, expected growth from new CI steps and no code size change:

- `weave-core` (`--no-default-features`): **`12.98 MiB`** (`13,611,056` B; `v1.0.1`: `12.84 MiB`)
- `weave` (`--no-default-features --features team`): **`13.68 MiB`** (`14,346,344` B; `v1.0.1`: `13.45 MiB`)
- `weave-custom` (`--no-default-features --features custom`): **`14.14 MiB`** (`14,831,464` B; `v1.0.1`: `13.89 MiB`)
- `weave` (published, Cargo defaults on): **`44.55 MiB`** (`46,717,768` B; `v1.0.1`: `44.51 MiB`)
- `weave-custom` (published, Cargo defaults on): **`45.02 MiB`** (`47,202,504` B; `v1.0.1`: `44.95 MiB`)

All deltas are well inside the `< 15 MiB` core / `< 50 MiB` extended CI-gated budgets (P19.8).

### 3. MCP Benchmark Note

Re-running `scripts/pipeline_rss.sh`'s 500k-symbol MCP session shows `24 MiB` peak RSS / `~25 ms` avg query latency, up from `v1.0.1`'s documented `13 MiB` / `~3 ms`. This is **not a regression**: Phase 18 (P18.11) changed `weave_impact_radius`'s default `direction` from `callees` to `callers` to match `weave blast`'s semantics, and `callers` is an unbounded-depth BFS (already documented as PERF-G21). Re-running the same session with an explicit `"direction":"callees"` argument reproduces the original `13 MiB` / `~3 ms` numbers exactly.

---

## `v1.0.1` — Multi-Core Spill Indexing, Bounded Fan-Out, Contentless-Delete FTS5, Risk-Scored PR Review, SCIP Import, AI-Code Verification & Pluggable Code Hygiene

**Published Release**: [GitHub Release `v1.0.1`](https://github.com/ragubaran/weave-graph/releases/tag/v1.0.1) (`release/v1.0.1` branch, 12 cross-platform binary archives + `SHA256SUMS.txt`).

### 1. Indexing, Storage & MCP Performance (`v1.0.1`)

Empirical benchmarks on a 6-vCPU Linux x86_64 VM (`11 GiB` RAM; full report in [`docs/performancev1.md`](../performancev1.md)):

- **Single-Pass `edges.spill` Pipeline**: `full_reindex` now writes compact unresolved call-site tuples to a temporary spill file (`edges.spill`, protected against symlink-following TOCTOU) during Pass 1 instead of re-parsing every file with Tree-sitter in Pass 2 — cutting `torvalds/linux` Pass 2 (`edges_ms`) by **`3.19×`** (`232.9 s → 72.9 s`) and total `weave-core` wall-clock time by **`40.8%`** (`8m28.83s → 5m01.33s`, **`307.8 MiB`** peak RSS, **`972.7 MiB`** `.weave/graph.db` across `1,363,307` symbols).
- **Bounded `AMBIGUOUS_HEURISTIC` Fan-Out**: Caps heuristic candidate expansion on ubiquitous method names (`String`, `Error`, `New`, `DeepCopy`), reducing `kubernetes/kubernetes` (`383 MiB`) indexing from `~27m` / `9.86 GiB` DB (`91.8M` edges) to **`1m16.40s` (`21.2×` faster)**, **`209.4 MiB`** peak RSS, and **`303.5 MiB`** `.weave/graph.db` (`1.75M` edges).
- **Contentless-Delete FTS5 & Gated Mock Vectors**: `symbol_fts` now uses SQLite contentless-delete mode (`content=''`, `contentless_delete=1`) and `vec_chunks` writes are gated behind `[vector] allow_mock = true` (default `false`), reducing `torvalds/linux` `weave-custom` DB size by **`2.27×`** (`2.98 GiB → 1.31 GiB`).
- **Lazy CSR Loading in `weave serve --mcp`**: Defers `CsrGraph` construction until a multi-hop graph tool requires it, eliminating startup timeouts on large monorepos (`3.77–3.96 s` on `kubernetes/kubernetes`).
- **500k-Symbol Resource Envelope (`<= 80 MiB`)**: Arena-backed `StringInterner` (hardened with per-instance `RandomState`) and dense inline `ProjectIndex::first_candidate` bring 500,000-symbol full CLI indexing peak RSS to **`57 MiB`** on Linux (`13 MiB` for a 200-query MCP session).

### 2. New Features & Correctness Improvements

- **Consolidated Risk-Scored PR Review (`weave pr-review`, feature `pr-review` in `weave-custom`)**:
  - Deterministic blast-radius risk header plus aggregated findings from `check-contracts`, `policy-lint`, guardrail-tampering detection (`.weave/contracts.yml`, `.weave/policy.yaml`, `.weave/config.toml`), phantom-symbol verification, and optional `--hygiene`.
  - Supports `--waive <id> --reason <text>`, `--fail-on`, stacked branches (`--stack-base`), multi-lane scoring (`--lane`), `--format markdown|json|html`, `--check-remote`, and persisted run history (`--history [<n>]`).
- **AI-Generated Code Verification (`weave verify`, `.weave/contracts.yml` `[ai.invariants]`)**:
  - Deterministic AST/source checks for undocumented `unsafe` blocks, library panic macros (`unwrap`/`expect`/`panic!`), `#[allow(...)]` lint suppressions, doc-file/date citations in code comments, and hardcoded secret patterns.
- **Pluggable Code Hygiene Scorer (`--features hygiene`)**:
  - Zero-dependency `HygieneAnalyzer` trait and `AstHygieneAnalyzer` combining Tree-sitter AST smells with 40-dimensional SimHash duplicate-block detection (`weave hygiene`, MCP `weave_hygiene`, and `weave pr-review --hygiene`), adding only `+28.19 KiB` when compiled in.
- **Zero-Dependency SCIP Precision Importer (`weave import-scip <file>`)**:
  - Base-tier protobuf wire decoder that merges compiler-exact `.scip` call/reference edges into `.weave/graph.db` with explicit edge provenance.
- **Long-Tail Language Fallback Tier**:
  - Deterministic regex symbol extraction for allowlisted languages outside the 29 Tree-sitter grammars (Perl, Groovy, Julia, F#, Clojure, OCaml, assembly, Protobuf, GraphQL, CMake, `Makefile`, `Dockerfile`).
- **Tree-Sitter, Query & MCP Conformance**:
  - `.tsx` files route to `LANGUAGE_TSX`; `weave query` supports `path:!<prefix>` exclusions; external-package import bindings prevent false local call resolution; Rust function-as-value `REFERENCES` edges are indexed; and `weave serve --mcp` dynamically negotiates MCP protocol versions (`2025-06-18`, `2025-03-26`, `2024-11-05`).
- **Extractor-Version-Aware Reindex Invalidation & Local Pre-Push Hook**:
  - `.weave/extractor_version` automatically invalidates stale indexes and `.weave/cache/` snapshots across parser upgrades; `weave hooks install` / `uninstall` manages an offline `pre-push` git hook.
- **RBAC & Registry Hardening**:
  - Added `--require-as` / `[rbac] require_identity = true`, RBAC-enforced waiver checks (`"allow-drift"`), `[rbac.scim] token` bearer auth, RFC 7643 SCIM object-array role parsing, `[hub] token` / `--auth-token`, and `--provenance-key-file` with `--provenance-provider hmac|ed25519`.

### 3. Verified `v1.0.1` Binary Sizes & Release Matrix

`.github/workflows/release.yml` publishes `weave` (`--features team`) and `weave-custom` (`--features custom`) archives across 6 targets (`x86_64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`). Uncompressed stripped Linux `x86_64` binaries (`--no-default-features` 8-core-language profile):
- `weave-core` (`--no-default-features`): **`12.84 MiB`** (`13,465,904` B)
- `weave` (`--no-default-features --features team`): **`13.45 MiB`** (`14,104,104` B)
- `weave-custom` (`--no-default-features --features custom`): **`13.89 MiB`** (`14,566,984` B)

---

## `v1.0.0` — Initial Release

Tag `v1.0.0`, commit `7d2b8b9`.

### Core & Phase 2 Capabilities
- Deterministic Tree-sitter AST graph, bundled SQLite WAL persistence with schema migrations, staged crash-safe rebuilds (`graph.db.rebuild` + atomic `rename(2)`), bidirectional edge purge on incremental reindex, integer-compacted CSR adjacency with `roaring` bitmaps, `weave query`, `weave report`, `weave export`, `weave blast --base <ref>`, and localhost-only `weave serve --mcp`.
- Optional Cargo features: `docs`, `federation` (`weave check-contracts`), `provenance`, `notes`, `watch`, `viz`, `hub`, `slm`, `turso` (library crate), and `python` (PyO3 wheel via `maturin`).

### Engineering Quality Gates
- `cargo fmt --check` and `cargo clippy --workspace --all-targets --all-features -- -D warnings` clean.
- Workspace and per-crate line coverage `>= 90%` verified via `cargo-llvm-cov`.
- Feature isolation verified across all optional features (`scripts/feature_isolation.sh`). See [`docs/impl.md`](../impl.md) and [`docs/performancev1.md`](../performancev1.md) for the complete verification record.
